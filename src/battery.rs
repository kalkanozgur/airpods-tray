//! Device nodes: publishing the battery percentage and switching Hands-Free audio.
//! The battery property is undocumented; writing and disabling need elevation.

use crate::system::{subkeys, wide};
use windows::Win32::Devices::DeviceAndDriverInstallation::*;
use windows::Win32::Devices::Properties::{DEVPKEY_Device_BusReportedDeviceDesc, DEVPROPTYPE};
use windows::Win32::Foundation::DEVPROPKEY;
use windows::core::{GUID, PCWSTR};

const BATTERY: DEVPROPKEY = DEVPROPKEY {
    fmtid: GUID::from_u128(0x104EA319_6EE2_4701_BD47_8DDBF425BBE5),
    pid: 2,
};
const DEVPROP_TYPE_EMPTY: u32 = 0;
const DEVPROP_TYPE_BYTE: u32 = 3;

fn locate(id: &str) -> Option<u32> {
    let id = wide(id);
    let mut node = 0;
    let found =
        unsafe { CM_Locate_DevNodeW(&mut node, PCWSTR(id.as_ptr()), CM_LOCATE_DEVNODE_NORMAL) };
    (found == CR_SUCCESS).then_some(node)
}

/// The present Hands-Free node of the headset with this address.
pub fn headset_node(address: u64) -> Option<String> {
    const ENUM: &str = r"SYSTEM\CurrentControlSet\Enum\BTHENUM";
    let address = format!("{address:012X}");
    for class in subkeys(ENUM) {
        let upper = class.to_uppercase();
        if !upper.starts_with("{0000111E-") || !upper.contains("_VID&0001004C_") {
            continue;
        }
        // Old pairings leave keys behind, so take the first one that is actually there.
        let present = subkeys(&format!("{ENUM}\\{class}"))
            .into_iter()
            .filter(|i| i.to_uppercase().contains(&address))
            .map(|i| format!("BTHENUM\\{class}\\{i}"))
            .find(|id| locate(id).is_some());
        if present.is_some() {
            return present;
        }
    }
    None
}

fn bus_description(node: u32) -> String {
    let mut kind = DEVPROPTYPE::default();
    let mut buf = [0u8; 128];
    let mut len = buf.len() as u32;
    let read = unsafe {
        CM_Get_DevNode_PropertyW(
            node,
            &DEVPKEY_Device_BusReportedDeviceDesc,
            &mut kind,
            Some(buf.as_mut_ptr()),
            &mut len,
            0,
        )
    };
    if read != CR_SUCCESS {
        return String::new();
    }
    let text: Vec<u16> = buf[..len as usize]
        .as_chunks::<2>()
        .0
        .iter()
        .map(|&c| u16::from_le_bytes(c))
        .take_while(|&c| c != 0)
        .collect();
    String::from_utf16_lossy(&text)
}

/// Apple charging cases currently plugged in over USB.
pub fn case_nodes() -> Vec<String> {
    const ENUM: &str = r"SYSTEM\CurrentControlSet\Enum\USB";
    let mut found = Vec::new();
    for class in subkeys(ENUM) {
        // Interface children (MI_xx) repeat the parent.
        let upper = class.to_uppercase();
        if !upper.starts_with("VID_05AC&PID_") || upper.contains("&MI_") {
            continue;
        }
        for instance in subkeys(&format!("{ENUM}\\{class}")) {
            let id = format!("USB\\{class}\\{instance}");
            if locate(&id).is_some_and(|n| bus_description(n).contains("Case")) {
                found.push(id);
            }
        }
    }
    found
}

/// `None` removes the value. False when the node is absent or we lack rights.
pub fn publish(id: &str, percent: Option<u8>) -> bool {
    let value = percent.map(|p| [p.min(100)]);
    let Some(node) = locate(id) else {
        return false;
    };
    let kind = if value.is_some() {
        DEVPROP_TYPE_BYTE
    } else {
        DEVPROP_TYPE_EMPTY
    };
    unsafe {
        CM_Set_DevNode_PropertyW(
            node,
            &BATTERY,
            DEVPROPTYPE(kind),
            value.as_ref().map(|v| &v[..]),
            0,
        ) == CR_SUCCESS
    }
}

/// The Hands-Free audio devices hanging under the headset node.
fn audio_children(headset: &str) -> Vec<u32> {
    let mut found = Vec::new();
    let Some(parent) = locate(headset) else {
        return found;
    };
    let mut child = 0;
    unsafe {
        let mut next = CM_Get_Child(&mut child, parent, 0);
        while next == CR_SUCCESS {
            let mut id = [0u16; 256];
            if CM_Get_Device_IDW(child, &mut id, 0) == CR_SUCCESS
                && String::from_utf16_lossy(&id)
                    .to_uppercase()
                    .starts_with("BTHHFENUM\\")
            {
                found.push(child);
            }
            let current = child;
            next = CM_Get_Sibling(&mut child, current, 0);
        }
    }
    found
}

/// `None` when this headset has no Hands-Free audio device.
pub fn hands_free_enabled(headset: &str) -> Option<bool> {
    let node = *audio_children(headset).first()?;
    let (mut status, mut problem) = (CM_DEVNODE_STATUS_FLAGS::default(), CM_PROB::default());
    let read = unsafe { CM_Get_DevNode_Status(&mut status, &mut problem, node, 0) };
    (read == CR_SUCCESS).then_some(problem != CM_PROB_DISABLED)
}

/// Turning it off stops games from dragging the headset into low quality call audio.
pub fn set_hands_free(headset: &str, on: bool) -> bool {
    let children = audio_children(headset);
    let mut ok = !children.is_empty();
    for node in children {
        ok &= unsafe {
            if on {
                CM_Enable_DevNode(node, 0) == CR_SUCCESS
            } else {
                // Persisted, so it stays off across reconnects.
                CM_Disable_DevNode(node, CM_DISABLE_UI_NOT_OK | CM_DISABLE_PERSIST) == CR_SUCCESS
            }
        };
    }
    ok
}
