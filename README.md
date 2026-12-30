# AirPods Tray

Small Windows tray app showing AirPods left / right / case battery, with pause on ear removal. Rust, single dependency (`windows`).

[Türkçe](README.tr.md)

- Icon: lowest pod percentage (`—` when unknown). Hover or click for left, right and case.
- Scans only while paired AirPods are connected.
- Menu: pause when a pod leaves the ear, game mode (turns the headset microphone off so games cannot drop sound quality), exit. Turkish on Turkish Windows, English otherwise.
- `airpods-tray.exe --diagnose` writes a report to attach to an issue.
- Shows the lowest pod percentage (and the case while plugged in over USB) in Windows Settings > Bluetooth.
- Runs only while AirPods are connected: it quits 15 s after they go.
- Settings live in `HKCU\Software\AirPodsTray`.

| Field | Value |
|---|---|
| Status | Prototype |
| Modules | software (Rust) |
| Started | 2026-12-30 |

Unofficial; not affiliated with Apple.

## Build

```sh
cargo test
cargo build --release   # target/release/airpods-tray.exe
cargo test live_scan -- --ignored --nocapture   # needs connected AirPods
```

## Install

From an elevated PowerShell (`-Uninstall` removes it):

```powershell
.\install.ps1
```

## Limits

- Battery comes in 10% steps (that is all AirPods broadcast).
- Another pair of the same model very close by can be mistaken for yours.
- Tested on AirPods 3 only.

## Folder structure

```text
src/          Rust
install.ps1
docs/         requirements, rules, devlog, decisions
```

## AI agent handoff

State is in `HANDOFF.md`, rules in `AGENTS.md`.

## License

GPL-3.0. The advertisement layout follows [AirPodsDesktop](https://github.com/SpriteOvO/AirPodsDesktop) (GPL-3.0).
