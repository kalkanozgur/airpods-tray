//! Apple Continuity "proximity pairing" advertisement (reverse engineered; layout as in AirPodsDesktop).

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pod {
    /// Percent in steps of 10, `None` when not reported.
    pub battery: Option<u8>,
    pub charging: bool,
    pub in_ear: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Adv {
    pub model: u16,
    pub left: Pod,
    pub right: Pod,
    pub case_battery: Option<u8>,
    pub case_charging: bool,
}

fn percent(nibble: u8) -> Option<u8> {
    (nibble <= 10).then(|| nibble * 10)
}

/// `data` is Apple manufacturer data (company id 0x004C already removed).
pub fn parse(data: &[u8]) -> Option<Adv> {
    if data.len() != 27 || data[0] != 0x07 || data[1] != 25 {
        return None;
    }
    let status = data[5];
    // Pods have no fixed side in the packet: "current" is the one broadcasting.
    let from_left = status & 0x20 != 0;
    let flags = data[7];
    let pod = |nibble: u8, charging: bool, in_ear: bool| Pod {
        battery: percent(nibble),
        charging,
        // A charging pod can report a stray in-ear bit.
        in_ear: in_ear && !charging,
    };
    let current = pod(data[6] & 0x0F, flags & 0x10 != 0, status & 0x02 != 0);
    let other = pod(data[6] >> 4, flags & 0x20 != 0, status & 0x08 != 0);
    let (left, right) = if from_left {
        (current, other)
    } else {
        (other, current)
    };
    Some(Adv {
        model: u16::from_le_bytes([data[3], data[4]]),
        left,
        right,
        case_battery: percent(flags & 0x0F),
        case_charging: flags & 0x40 != 0,
    })
}

#[cfg(test)]
pub fn sample(status: u8, pods: u8, case_flags: u8) -> [u8; 27] {
    let mut d = [0u8; 27];
    d[..8].copy_from_slice(&[0x07, 25, 1, 0x13, 0x20, status, pods, case_flags]);
    d
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sides_follow_broadcaster() {
        // current = 7 (in ear), other = 4 (charging), case = 9
        let from_left = parse(&sample(0x22, 0x47, 0x29)).unwrap();
        assert_eq!(from_left.model, 0x2013);
        assert_eq!(
            from_left.left,
            Pod {
                battery: Some(70),
                charging: false,
                in_ear: true
            }
        );
        assert_eq!(
            from_left.right,
            Pod {
                battery: Some(40),
                charging: true,
                in_ear: false
            }
        );
        assert_eq!(from_left.case_battery, Some(90));
        let from_right = parse(&sample(0x02, 0x47, 0x29)).unwrap();
        assert_eq!(
            (from_right.right, from_right.left),
            (from_left.left, from_left.right)
        );
    }

    #[test]
    fn unknown_values_and_bad_packets() {
        let a = parse(&sample(0x2A, 0xFF, 0x1F)).unwrap();
        assert_eq!(
            (a.left.battery, a.right.battery, a.case_battery),
            (None, None, None)
        );
        assert!(!a.left.in_ear, "charging pod is never in ear");
        assert_eq!(parse(&[0x07, 25]), None);
        assert_eq!(parse(&[0x10; 27]), None);
    }
}
