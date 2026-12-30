//! `--diagnose`: a report a user can attach to an issue. No addresses, names or serials.

use crate::{battery, protocol, system};
use std::sync::{Arc, Mutex};

const LISTEN: std::time::Duration = std::time::Duration::from_secs(15);

pub fn run() -> std::io::Result<()> {
    let mut out = format!(
        "airpods-tray {} ({})\nWindows build {}\nUI language 0x{:04x}\n",
        env!("CARGO_PKG_VERSION"),
        std::env::consts::ARCH,
        system::windows_build(),
        system::ui_language(),
    );
    let paired = system::paired();
    out += &format!("paired Apple audio devices: {}\n", paired.len());
    for &(model, address) in &paired {
        let node = battery::headset_node(address);
        out += &format!(
            "  model 0x{model:04x} connected={} hands_free_node={} hands_free_audio={:?}\n",
            system::is_connected(address),
            node.is_some(),
            node.as_deref().and_then(battery::hands_free_enabled),
        );
    }
    out += &format!("USB charging cases: {}\n", battery::case_nodes().len());
    out += "packets heard (rssi, bytes without the encrypted tail):\n";
    let seen = Arc::new(Mutex::new(Vec::<String>::new()));
    let sink = seen.clone();
    let watcher = system::Watcher::start(move |data, _, rssi| {
        let line = format!(
            "{rssi:4} {:02x?} {:?}",
            &data[..11.min(data.len())],
            protocol::parse(data)
        );
        if let Ok(mut lines) = sink.lock()
            && lines.len() < 40
        {
            lines.push(line);
        }
    });
    match watcher {
        Ok(_watcher) => std::thread::sleep(LISTEN),
        Err(e) => out += &format!("  watcher failed: {e}\n"),
    }
    if let Ok(lines) = seen.lock() {
        out += &lines.join("\n");
    }
    std::fs::write("airpods-tray-diagnose.txt", out)
}
