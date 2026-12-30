//! Bluetooth link notifications: fires when a device connects, before its audio is ready.

use windows::Win32::Devices::Bluetooth::*;
use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND, LPARAM};
use windows::Win32::UI::WindowsAndMessaging::*;

/// Asks for WM_DEVICECHANGE link events on `window`. The handles live as long as the process.
pub fn watch(window: HWND) -> bool {
    let params = BLUETOOTH_FIND_RADIO_PARAMS {
        dwSize: size_of::<BLUETOOTH_FIND_RADIO_PARAMS>() as u32,
    };
    let mut radio = HANDLE::default();
    unsafe {
        let Ok(find) = BluetoothFindFirstRadio(&params, &mut radio) else {
            return false;
        };
        let _ = BluetoothFindRadioClose(find);
        let filter = DEV_BROADCAST_HANDLE {
            dbch_size: size_of::<DEV_BROADCAST_HANDLE>() as u32,
            dbch_devicetype: DBT_DEVTYP_HANDLE.0,
            dbch_handle: radio,
            ..Default::default()
        };
        let registered = RegisterDeviceNotificationW(
            HANDLE(window.0),
            (&raw const filter).cast(),
            DEVICE_NOTIFY_WINDOW_HANDLE,
        )
        .is_ok();
        if !registered {
            let _ = CloseHandle(radio);
        }
        registered
    }
}

/// The address that just connected, if this WM_DEVICECHANGE says so.
pub fn connected(lparam: LPARAM) -> Option<u64> {
    let header = lparam.0 as *const DEV_BROADCAST_HANDLE;
    unsafe {
        if header.is_null()
            || (*header).dbch_devicetype != DBT_DEVTYP_HANDLE.0
            || (*header).dbch_eventguid != GUID_BLUETOOTH_HCI_EVENT
        {
            return None;
        }
        let event = (&raw const (*header).dbch_data).cast::<BTH_HCI_EVENT_INFO>();
        let event = event.read_unaligned();
        (event.connected != 0).then_some(event.bthAddress)
    }
}
