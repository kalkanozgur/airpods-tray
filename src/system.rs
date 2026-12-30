//! Paired AirPods, the BLE watcher, and our registry values.

use windows::Devices::Bluetooth::Advertisement::*;
use windows::Foundation::TypedEventHandler;
use windows::Storage::Streams::{DataReader, DataWriter, IBuffer};
use windows::Win32::Devices::Bluetooth::*;
use windows::Win32::System::Registry::*;
use windows::core::{PCWSTR, PWSTR, Result, w};

pub fn subkeys(path: &str) -> Vec<String> {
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
        // Suffixes such as "&REV_..." may follow the four hex digits.
        let Some(pid) = upper
            .split("_VID&0001004C_PID&")
            .nth(1)
            .and_then(|t| t.get(..4))
        else {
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

/// Lets the stack drop everything but AirPods status packets before they wake us.
fn airpods_filter() -> Result<BluetoothLEAdvertisementFilter> {
    // Manufacturer data (AD type 0xFF): company 0x004C, type 0x07, length 25.
    let bytes: IBuffer = {
        let writer = DataWriter::new()?;
        writer.WriteBytes(&[0x4C, 0x00, 0x07, 0x19])?;
        writer.DetachBuffer()?
    };
    let filter = BluetoothLEAdvertisementFilter::new()?;
    filter
        .BytePatterns()?
        .Append(&BluetoothLEAdvertisementBytePattern::Create(
            0xFF, 0, &bytes,
        )?)?;
    Ok(filter)
}

/// A running passive scan; dropping it stops the radio work.
pub struct Watcher(BluetoothLEAdvertisementWatcher);

impl Watcher {
    /// `heard` gets the manufacturer data, sender address and signal strength.
    pub fn start(heard: impl Fn(&[u8], u64, i16) + Send + Sync + 'static) -> Result<Self> {
        let watcher = BluetoothLEAdvertisementWatcher::new()?;
        watcher.SetScanningMode(BluetoothLEScanningMode::Passive)?;
        watcher.SetAdvertisementFilter(&airpods_filter()?)?;
        watcher.Received(&TypedEventHandler::new(
            move |_, args: windows::core::Ref<BluetoothLEAdvertisementReceivedEventArgs>| {
                let args = args.ok()?;
                for data in args.Advertisement()?.ManufacturerData()? {
                    let buffer = data.Data()?;
                    // Proximity packets are 27 bytes; anything longer is not for us.
                    let length = buffer.Length()? as usize;
                    let mut bytes = [0u8; 32];
                    if data.CompanyId()? != 0x004C || length > bytes.len() {
                        continue;
                    }
                    DataReader::FromBuffer(&buffer)?.ReadBytes(&mut bytes[..length])?;
                    heard(
                        &bytes[..length],
                        args.BluetoothAddress()?,
                        args.RawSignalStrengthInDBm()?,
                    );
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

const SETTINGS: PCWSTR = w!(r"Software\AirPodsTray");

fn setting(name: PCWSTR, default: u32) -> u32 {
    let (mut value, mut size) = (default, 4u32);
    unsafe {
        let data = Some((&raw mut value).cast());
        let _ = RegGetValueW(
            HKEY_CURRENT_USER,
            SETTINGS,
            name,
            RRF_RT_REG_DWORD,
            None,
            data,
            Some(&mut size),
        );
    }
    value
}

fn set_setting(name: PCWSTR, value: u32) {
    unsafe {
        let data = Some((&raw const value).cast());
        let _ = RegSetKeyValueW(HKEY_CURRENT_USER, SETTINGS, name, REG_DWORD.0, data, 4);
    }
}

/// Ear detection is on unless the user turned it off.
pub fn ear_pause() -> bool {
    setting(w!("EarPause"), 1) != 0
}

pub fn set_ear_pause(on: bool) {
    set_setting(w!("EarPause"), on as u32);
}

/// Game mode keeps the Hands-Free audio device off.
pub fn game_mode() -> bool {
    setting(w!("GameMode"), 0) != 0
}

pub fn set_game_mode(on: bool) {
    set_setting(w!("GameMode"), on as u32);
}

pub fn windows_build() -> String {
    let mut buf = [0u16; 16];
    let mut size = 32u32;
    unsafe {
        let _ = RegGetValueW(
            HKEY_LOCAL_MACHINE,
            w!(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion"),
            w!("CurrentBuild"),
            RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr().cast()),
            Some(&mut size),
        );
    }
    String::from_utf16_lossy(&buf)
        .trim_end_matches('\0')
        .to_string()
}

pub fn ui_language() -> u16 {
    unsafe { windows::Win32::Globalization::GetUserDefaultUILanguage() }
}

/// Turkish on a Turkish system, English everywhere else.
pub fn text(turkish: &'static str, english: &'static str) -> &'static str {
    if ui_language() & 0x3FF == 0x1F {
        turkish
    } else {
        english
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{protocol, state::Tracker};
    use std::sync::{Arc, Mutex};
    use std::time::Instant;

    /// Real hardware: `cargo test live_scan -- --ignored --nocapture` with AirPods connected.
    #[test]
    #[ignore]
    fn live_scan() {
        let devices = paired();
        let model = devices
            .iter()
            .find(|d| is_connected(d.1))
            .expect("no connected AirPods")
            .0;
        let tracker = Arc::new(Mutex::new(Tracker::default()));
        let sink = tracker.clone();
        let watcher = Watcher::start(move |data, address, rssi| {
            if let Some(adv) = protocol::parse(data) {
                sink.lock()
                    .unwrap()
                    .update(adv, model, address, rssi, Instant::now());
            }
        })
        .unwrap();
        std::thread::sleep(std::time::Duration::from_secs(20));
        assert!(watcher.alive());
        println!("{:?}", tracker.lock().unwrap().status(Instant::now()));
    }
}
