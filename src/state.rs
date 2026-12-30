//! What we believe about our AirPods, built from noisy advertisements. No OS calls here.

use crate::protocol::{Adv, Pod};
use std::time::{Duration, Instant};

const POD_TTL: Duration = Duration::from_secs(90);
const CASE_TTL: Duration = Duration::from_secs(600);
/// A different sender may take over after this much silence from the current one.
const SOURCE_TTL: Duration = Duration::from_secs(10);
const EAR_DEBOUNCE: Duration = Duration::from_millis(800);
/// A new sender may take over only from this close...
const MIN_RSSI: i16 = -75;
/// ...but the first one may be weaker: desktop PCs often hear their own pods faintly.
const ACQUIRE_RSSI: i16 = -85;

#[derive(Default)]
pub struct Tracker {
    source: Option<(u64, i16, Instant)>,
    left: Option<(Pod, Instant)>,
    right: Option<(Pod, Instant)>,
    case: Option<(u8, bool, Instant)>,
    /// (pods in ear, since)
    ears: Option<(u8, Instant)>,
    stable_ears: Option<u8>,
}

#[derive(Default, Debug, PartialEq)]
pub struct Status {
    pub left: Option<(u8, bool)>,
    pub right: Option<(u8, bool)>,
    pub case: Option<(u8, bool)>,
}

impl Tracker {
    /// Returns false when the packet looks like somebody else's AirPods.
    pub fn update(&mut self, adv: Adv, model: u16, address: u64, rssi: i16, now: Instant) -> bool {
        if adv.model != model || rssi == -127 {
            return false;
        }
        match self.source {
            Some((a, old_rssi, seen)) if a != address && now - seen < SOURCE_TTL => {
                // Addresses rotate and both pods can broadcast: accept a new sender only if it
                // agrees with what we have, or is clearly closer.
                if rssi < MIN_RSSI || (!self.agrees(&adv) && rssi < old_rssi + 10) {
                    return false;
                }
            }
            Some((a, ..)) if a == address => {}
            _ if rssi < ACQUIRE_RSSI => return false,
            _ => {}
        }
        self.source = Some((address, rssi, now));
        for (slot, pod) in [(&mut self.left, adv.left), (&mut self.right, adv.right)] {
            if pod.battery.is_some() {
                *slot = Some((pod, now));
            }
        }
        if let Some(b) = adv.case_battery {
            self.case = Some((b, adv.case_charging, now));
        }
        let ears = adv.left.in_ear as u8 + adv.right.in_ear as u8;
        if self.ears.is_none_or(|(n, _)| n != ears) {
            self.ears = Some((ears, now));
        }
        true
    }

    /// At least one pod must be comparable and none may contradict.
    fn agrees(&self, adv: &Adv) -> bool {
        let pairs = [(self.left, adv.left), (self.right, adv.right)];
        let mut compared = pairs
            .iter()
            .filter_map(|(old, new)| Some(old.and_then(|o| o.0.battery)?.abs_diff(new.battery?)))
            .peekable();
        compared.peek().is_some() && compared.all(|diff| diff <= 20)
    }

    pub fn status(&self, now: Instant) -> Status {
        let pod = |p: Option<(Pod, Instant)>| {
            p.filter(|(_, t)| now - *t < POD_TTL)
                .and_then(|(p, _)| Some((p.battery?, p.charging)))
        };
        Status {
            left: pod(self.left),
            right: pod(self.right),
            case: self
                .case
                .filter(|c| now - c.2 < CASE_TTL)
                .map(|c| (c.0, c.1)),
        }
    }

    /// Debounced change of the number of pods in ear, as (before, after).
    pub fn ear_change(&mut self, now: Instant) -> Option<(u8, u8)> {
        let (n, since) = self.ears?;
        if now - since < EAR_DEBOUNCE {
            return None;
        }
        let before = self.stable_ears.replace(n)?;
        (before != n).then_some((before, n))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::{parse, sample};

    fn adv(status: u8, pods: u8) -> Adv {
        parse(&sample(status, pods, 0x09)).unwrap()
    }

    #[test]
    fn rejects_strangers_and_expires() {
        let (mut t, start) = (Tracker::default(), Instant::now());
        assert!(
            !t.update(adv(0x20, 0x88), 0x2024, 1, -40, start),
            "other model"
        );
        assert!(!t.update(adv(0x20, 0x88), 0x2013, 1, -90, start), "too far");
        assert!(t.update(adv(0x20, 0x88), 0x2013, 1, -50, start));
        assert!(
            !t.update(adv(0x20, 0x22), 0x2013, 2, -50, start),
            "disagreeing sender"
        );
        assert!(
            t.update(adv(0x20, 0x87), 0x2013, 3, -50, start),
            "rotated address"
        );
        assert!(
            t.update(adv(0x20, 0x22), 0x2013, 2, -50, start + SOURCE_TTL),
            "old sender gone"
        );
        assert_eq!(t.status(start + SOURCE_TTL).left, Some((20, false)));
        assert_eq!(t.status(start + SOURCE_TTL + POD_TTL).left, None);
    }

    #[test]
    fn ear_changes_are_debounced() {
        let (mut t, start) = (Tracker::default(), Instant::now());
        let ms = |n| start + Duration::from_millis(n);
        t.update(adv(0x2A, 0x88), 0x2013, 1, -50, ms(0));
        assert_eq!(
            t.ear_change(ms(1000)),
            None,
            "first reading is the baseline"
        );
        t.update(adv(0x22, 0x88), 0x2013, 1, -50, ms(2000));
        assert_eq!(t.ear_change(ms(2500)), None);
        t.update(adv(0x2A, 0x88), 0x2013, 1, -50, ms(2600));
        assert_eq!(t.ear_change(ms(4000)), None, "flap is ignored");
        t.update(adv(0x22, 0x88), 0x2013, 1, -50, ms(5000));
        assert_eq!(t.ear_change(ms(6000)), Some((2, 1)));
    }
}
