//! Paired AirPods, the BLE watcher, and our registry values.

use crate::{protocol, state::Tracker};
use std::sync::{Arc, Mutex};
use std::time::Instant;
use windows::Devices::Bluetooth::Advertisement::*;
use windows::Foundation::TypedEventHandler;
use windows::Storage::Streams::DataReader;
use windows::Win32::Devices::Bluetooth::*;
use windows::Win32::System::Registry::*;
use windows::core::{PCWSTR, PWSTR, Result, w};

fn subkeys(path: &str) -> Vec<String> {
    let path = wide(path);
    let mut key = HKEY::default();
    let mut names = Vec::new();
    unsafe {
        if RegOpenKeyExW(
            HKEY_LOCAL_MACHINE,
            PCWSTR(path.as_ptr()),
            None,
            KEY_READ,
            &mut key,
        )
        .is_err()
        {
            return names;
        }
        let mut buf = [0u16; 256];
        loop {
            let mut len = buf.len() as u32;
            let name = Some(PWSTR(buf.as_mut_ptr()));
            if RegEnumKeyExW(
                key,
                names.len() as u32,
                name,
                &mut len,
                None,
                None,
                None,
                None,
            )
            .is_err()
            {
                break;
            }
            names.push(String::from_utf16_lossy(&buf[..len as usize]));
        }
        let _ = RegCloseKey(key);
    }
    names
}

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

/// Paired Apple/Beats audio devices as (model id, address).
pub fn paired() -> Vec<(u16, u64)> {
    const ENUM: &str = r"SYSTEM\CurrentControlSet\Enum\BTHENUM";
    let mut found = Vec::new();
    for class in subkeys(ENUM) {
        // Audio sink service only: skips iPhones and Macs, which share the vendor id.
        let upper = class.to_uppercase();
        let Some(pid) = upper.split("_VID&0001004C_PID&").nth(1) else {
            continue;
        };
        if !upper.starts_with("{0000110B-") {
            continue;
        }
        let Ok(model) = u16::from_str_radix(pid, 16) else {
            continue;
        };
        for instance in subkeys(&format!("{ENUM}\\{class}")) {
            // "...&0&AABBCCDDEEFF_C00000000"
            let address = instance
                .rsplit('&')
                .next()
                .and_then(|t| t.split('_').next());
            if let Some(address) = address.and_then(|a| u64::from_str_radix(a, 16).ok()) {
                found.push((model, address));
            }
        }
    }
    found
}

pub fn is_connected(address: u64) -> bool {
    let mut info = BLUETOOTH_DEVICE_INFO {
        dwSize: size_of::<BLUETOOTH_DEVICE_INFO>() as u32,
        ..Default::default()
    };
    info.Address.Anonymous.ullLong = address;
    unsafe { BluetoothGetDeviceInfo(None, &mut info) == 0 && info.fConnected.as_bool() }
}

/// A running passive scan; dropping it stops the radio work.
pub struct Watcher(BluetoothLEAdvertisementWatcher);

impl Watcher {
    pub fn start(model: u16, tracker: Arc<Mutex<Tracker>>) -> Result<Self> {
        let watcher = BluetoothLEAdvertisementWatcher::new()?;
        watcher.SetScanningMode(BluetoothLEScanningMode::Passive)?;
        watcher.Received(&TypedEventHandler::new(
            move |_, args: windows::core::Ref<BluetoothLEAdvertisementReceivedEventArgs>| {
                let args = args.ok()?;
                for data in args.Advertisement()?.ManufacturerData()? {
                    if data.CompanyId()? != 0x004C {
                        continue;
                    }
                    let buffer = data.Data()?;
                    let mut bytes = vec![0; buffer.Length()? as usize];
                    DataReader::FromBuffer(&buffer)?.ReadBytes(&mut bytes)?;
                    if let Some(adv) = protocol::parse(&bytes)
                        && let Ok(mut tracker) = tracker.lock()
                    {
                        tracker.update(
                            adv,
                            model,
                            args.BluetoothAddress()?,
                            args.RawSignalStrengthInDBm()?,
                            Instant::now(),
                        );
                    }
                }
                Ok(())
            },
        ))?;
        watcher.Start()?;
        Ok(Watcher(watcher))
    }

    /// False after a radio reset or a Bluetooth stack error.
    pub fn alive(&self) -> bool {
        matches!(
            self.0.Status(),
            Ok(BluetoothLEAdvertisementWatcherStatus::Started
                | BluetoothLEAdvertisementWatcherStatus::Created)
        )
    }
}

impl Drop for Watcher {
    fn drop(&mut self) {
        let _ = self.0.Stop();
    }
}

const RUN: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
const SETTINGS: PCWSTR = w!(r"Software\AirPodsTray");
const NAME: PCWSTR = w!("AirPodsTray");

pub fn autostart() -> bool {
    unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            RUN,
            NAME,
            RRF_RT_REG_SZ,
            None,
            None,
            None,
        )
        .is_ok()
    }
}

pub fn set_autostart(on: bool) {
    unsafe {
        if !on {
            let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, NAME);
        } else if let Ok(exe) = std::env::current_exe() {
            let value = wide(&format!("\"{}\"", exe.display()));
            let bytes = (value.len() * 2) as u32;
            let _ = RegSetKeyValueW(
                HKEY_CURRENT_USER,
                RUN,
                NAME,
                REG_SZ.0,
                Some(value.as_ptr().cast()),
                bytes,
            );
        }
    }
}

/// Ear detection is on unless the user turned it off.
pub fn ear_pause() -> bool {
    let (mut value, mut size) = (1u32, 4u32);
    unsafe {
        let data = Some((&raw mut value).cast());
        let _ = RegGetValueW(
            HKEY_CURRENT_USER,
            SETTINGS,
            w!("EarPause"),
            RRF_RT_REG_DWORD,
            None,
            data,
            Some(&mut size),
        );
    }
    value != 0
}

pub fn set_ear_pause(on: bool) {
    let value = on as u32;
    unsafe {
        let data = Some((&raw const value).cast());
        let _ = RegSetKeyValueW(
            HKEY_CURRENT_USER,
            SETTINGS,
            w!("EarPause"),
            REG_DWORD.0,
            data,
            4,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Real hardware: `cargo test live_scan -- --ignored --nocapture` with AirPods connected.
    #[test]
    #[ignore]
    fn live_scan() {
        let devices = paired();
        println!(
            "paired: {:x?}",
            devices
                .iter()
                .map(|d| (d.0, is_connected(d.1)))
                .collect::<Vec<_>>()
        );
        let model = devices
            .iter()
            .find(|d| is_connected(d.1))
            .expect("no connected AirPods")
            .0;
        let tracker = Arc::new(Mutex::new(Tracker::default()));
        let watcher = Watcher::start(model, tracker.clone()).unwrap();
        std::thread::sleep(std::time::Duration::from_secs(20));
        assert!(watcher.alive());
        println!("{:?}", tracker.lock().unwrap().status(Instant::now()));
    }
}
