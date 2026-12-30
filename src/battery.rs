//! Publishes a percentage on a device node so Windows Settings shows it.
//! Undocumented property; writing it needs elevation.

use crate::system::{subkeys, wide};
use windows::Win32::Devices::DeviceAndDriverInstallation::*;
use windows::Win32::Devices::Properties::DEVPROPTYPE;
use windows::Win32::Foundation::DEVPROPKEY;
use windows::core::{GUID, PCWSTR};

const BATTERY: DEVPROPKEY = DEVPROPKEY {
    fmtid: GUID::from_u128(0x104EA319_6EE2_4701_BD47_8DDBF425BBE5),
    pid: 2,
};
const DEVPROP_TYPE_EMPTY: u32 = 0;
const DEVPROP_TYPE_BYTE: u32 = 3;

/// The Hands-Free node of the headset with this address.
pub fn headset_node(address: u64) -> Option<String> {
    const ENUM: &str = r"SYSTEM\CurrentControlSet\Enum\BTHENUM";
    let address = format!("{address:012X}");
    subkeys(ENUM)
        .into_iter()
        .filter(|class| {
            let c = class.to_uppercase();
            c.starts_with("{0000111E-") && c.contains("_VID&0001004C_")
        })
        .find_map(|class| {
            let instance = subkeys(&format!("{ENUM}\\{class}"))
                .into_iter()
                .find(|i| i.to_uppercase().contains(&address))?;
            Some(format!("BTHENUM\\{class}\\{instance}"))
        })
}

/// The charging case, present only while it is plugged in over USB.
// shortcut: knows one case product id (AirPods 3), add others when seen.
pub fn case_nodes() -> Vec<String> {
    const ID: &str = r"USB\VID_05AC&PID_139C";
    subkeys(&format!(r"SYSTEM\CurrentControlSet\Enum\{ID}"))
        .into_iter()
        .map(|instance| format!("{ID}\\{instance}"))
        .collect()
}

/// `None` removes the value. False when the node is absent or we lack rights.
pub fn publish(id: &str, percent: Option<u8>) -> bool {
    let id = wide(id);
    let mut node = 0;
    let value = percent.map(|p| [p.min(100)]);
    unsafe {
        if CM_Locate_DevNodeW(&mut node, PCWSTR(id.as_ptr()), CM_LOCATE_DEVNODE_NORMAL)
            != CR_SUCCESS
        {
            return false;
        }
        let kind = if value.is_some() {
            DEVPROP_TYPE_BYTE
        } else {
            DEVPROP_TYPE_EMPTY
        };
        CM_Set_DevNode_PropertyW(
            node,
            &BATTERY,
            DEVPROPTYPE(kind),
            value.as_ref().map(|v| &v[..]),
            0,
        ) == CR_SUCCESS
    }
}
