#![cfg_attr(not(test), windows_subsystem = "windows")]

mod battery;
mod diagnose;
mod media;
mod protocol;
mod state;
mod system;
mod tray;

use state::{Status, Tracker};
use std::cell::RefCell;
use std::sync::{Arc, Mutex};
use std::time::Instant;
use windows::Win32::Foundation::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::*;
use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize};
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::w;

const ID_EAR: usize = 1;
const ID_EXIT: usize = 3;
const ID_GAME: usize = 4;
/// How often to look for a plugged-in case, in ticks.
const CASE_EVERY: u32 = 10;
/// Look for connect/disconnect every this many one-second ticks.
const DEVICE_EVERY: u32 = 3;
/// Quit after this many ticks without AirPods; the logon task starts us again on connect.
const IDLE_EXIT: u32 = 15;

#[derive(Default)]
struct App {
    tracker: Arc<Mutex<Tracker>>,
    watcher: Option<system::Watcher>,
    media: media::Media,
    /// Cached: enumerating them walks the registry.
    paired: Vec<(u16, u64)>,
    ear_pause: bool,
    /// Cached Hands-Free node of the connected headset.
    node: Option<String>,
    /// (model id, address) of the connected AirPods.
    connected: Option<(u16, u64)>,
    idle: u32,
    /// Percentages already published to Windows: headset, case.
    published: (Option<u8>, Option<u8>),
    ticks: u32,
    shown: Option<(String, String)>,
}

thread_local!(static APP: RefCell<App> = RefCell::default());
static TASKBAR_CREATED: std::sync::OnceLock<u32> = std::sync::OnceLock::new();

fn line(name: &str, value: Option<(u8, bool)>) -> String {
    match value {
        Some((percent, charging)) => format!(
            "{name}: %{percent}{}",
            if charging {
                system::text(" (şarjda)", " (charging)")
            } else {
                ""
            }
        ),
        None => format!("{name}: —"),
    }
}

fn lines(connected: bool, s: &Status) -> Vec<String> {
    if !connected {
        return vec![system::text("AirPods bağlı değil", "AirPods not connected").into()];
    }
    vec![
        line(system::text("Sol", "Left"), s.left),
        line(system::text("Sağ", "Right"), s.right),
        line(system::text("Kutu", "Case"), s.case),
    ]
}

fn lowest(s: &Status) -> Option<u8> {
    [s.left, s.right].into_iter().flatten().map(|p| p.0).min()
}

/// Lowest pod percentage, or a dash.
fn badge(s: &Status) -> String {
    lowest(s).map_or_else(|| "—".into(), |p| p.to_string())
}

impl App {
    fn status(&self) -> Status {
        self.tracker
            .lock()
            .map(|t| t.status(Instant::now()))
            .unwrap_or_default()
    }

    /// Drops everything learned so far; the next tick rebuilds it.
    fn reset(&mut self) {
        self.watcher = None;
        self.tracker = Arc::default();
        self.media.reset();
    }

    fn refresh_device(&mut self) {
        let find = |list: &[(u16, u64)]| list.iter().copied().find(|d| system::is_connected(d.1));
        let mut connected = find(&self.paired);
        if connected.is_none() {
            // Pairing may have changed since we last looked.
            self.paired = system::paired();
            connected = find(&self.paired);
        }
        if connected != self.connected {
            // Never show one device's numbers for another.
            self.unpublish();
            self.reset();
            self.connected = connected;
            self.node = None;
        }
    }

    /// Removes the headset value; the case keeps its last known one.
    fn unpublish(&mut self) {
        if let Some(node) = &self.node
            && self.published.0.is_some()
        {
            battery::publish(node, None);
        }
        self.published = (None, None);
    }

    /// Finds the headset node and applies game mode to it; runs on device ticks.
    fn adopt_node(&mut self) {
        let Some((_, address)) = self.connected else {
            return;
        };
        if self.node.is_none() {
            self.node = battery::headset_node(address);
        }
        if let Some(node) = &self.node
            && system::game_mode()
            && battery::hands_free_enabled(node) == Some(true)
        {
            battery::set_hands_free(node, false);
        }
    }

    fn publish(&mut self, status: &Status) {
        let low = lowest(status);
        if low != self.published.0
            && self
                .node
                .as_deref()
                .is_some_and(|n| battery::publish(n, low))
        {
            self.published.0 = low;
        }
        // Looking for the case walks the registry, and it is rarely plugged in.
        if self.ticks % CASE_EVERY != 1 {
            return;
        }
        let Some((percent, _)) = status.case else {
            return;
        };
        let cases = battery::case_nodes();
        if cases.is_empty() {
            // Write again after the next plug-in.
            self.published.1 = None;
        } else if Some(percent) != self.published.1 {
            for case in cases {
                if battery::publish(&case, Some(percent)) {
                    self.published.1 = Some(percent);
                }
            }
        }
    }

    /// False when there has been nothing to do for long enough to quit.
    fn tick(&mut self, window: HWND) -> bool {
        if self.ticks.is_multiple_of(DEVICE_EVERY) {
            self.refresh_device();
            self.adopt_node();
        }
        self.ticks = self.ticks.wrapping_add(1);

        // Restarting a dead watcher here covers radio off/on and driver resets.
        if self.watcher.as_ref().is_some_and(|w| !w.alive()) {
            self.watcher = None;
        }
        if let (None, Some((model, _))) = (&self.watcher, self.connected) {
            let tracker = self.tracker.clone();
            self.watcher = system::Watcher::start(move |data, address, rssi| {
                if let Some(adv) = protocol::parse(data)
                    && let Ok(mut tracker) = tracker.lock()
                {
                    tracker.update(adv, model, address, rssi, Instant::now());
                }
            })
            .ok();
        }

        let change = self
            .tracker
            .lock()
            .ok()
            .and_then(|mut t| t.ear_change(Instant::now()));
        if self.ear_pause {
            let result = match change {
                Some((before, after)) => self.media.ears_changed(before, after),
                None => self.media.tick(),
            };
            if result.is_err() {
                // No media session, or the media service restarted.
                self.media.reset();
            }
        }
        let status = self.status();
        self.publish(&status);
        self.render(window);
        self.idle = if self.connected.is_some() {
            0
        } else {
            self.idle + 1
        };
        self.idle < IDLE_EXIT
    }

    fn render(&mut self, window: HWND) {
        let status = self.status();
        let now = (
            badge(&status),
            lines(self.connected.is_some(), &status).join("\n"),
        );
        if self.shown.as_ref() != Some(&now) {
            tray::show(window, &now.0, &now.1);
            self.shown = Some(now);
        }
    }
}

/// Skips the call while a blocking media request is pumping messages.
fn with_app(f: impl FnOnce(&mut App)) {
    APP.with(|a| {
        if let Ok(mut a) = a.try_borrow_mut() {
            f(&mut a);
        }
    });
}

/// The menu runs its own message loop, so no borrow of APP may be held across it.
fn open_menu(window: HWND) {
    let mut info = Vec::new();
    with_app(|a| info = lines(a.connected.is_some(), &a.status()));
    let ear = system::ear_pause();
    let game = system::game_mode();
    let chosen = tray::menu(
        window,
        &info,
        &[
            (
                ID_EAR,
                system::text("Kulaktan çıkınca duraklat", "Pause when taken out"),
                ear,
            ),
            (
                ID_GAME,
                system::text("Oyun modu (mikrofon kapalı)", "Game mode (microphone off)"),
                game,
            ),
            (ID_EXIT, system::text("Çıkış", "Exit"), false),
        ],
    );
    match chosen {
        ID_GAME => {
            system::set_game_mode(!game);
            with_app(|a| {
                if let Some(node) = &a.node {
                    battery::set_hands_free(node, game);
                }
            });
        }
        ID_EAR => {
            system::set_ear_pause(!ear);
            with_app(|a| {
                a.ear_pause = !ear;
                a.media.reset();
            });
        }
        ID_EXIT => unsafe {
            let _ = DestroyWindow(window);
        },
        _ => {}
    }
}

/// Redraw from scratch (Explorer restarted, theme or DPI changed).
fn redraw(window: HWND) {
    with_app(|a| {
        a.shown = None;
        a.render(window);
    });
}

extern "system" fn wndproc(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match message {
        WM_TIMER => {
            let mut stay = true;
            with_app(|a| stay = a.tick(window));
            if !stay {
                // Outside the borrow: WM_DESTROY needs the app again.
                unsafe {
                    let _ = DestroyWindow(window);
                }
            }
        }
        tray::WM_TRAY => {
            if matches!(lparam.0 as u32, WM_LBUTTONUP | WM_RBUTTONUP) {
                open_menu(window);
            }
        }
        WM_POWERBROADCAST if wparam.0 as u32 == PBT_APMRESUMEAUTOMATIC => with_app(|a| {
            // Everything from before sleep is stale.
            a.reset();
            a.ticks = 0;
        }),
        WM_SETTINGCHANGE | WM_DPICHANGED => redraw(window),
        WM_ENDSESSION => {
            with_app(App::unpublish);
            tray::remove(window);
        }
        WM_DESTROY => {
            with_app(App::unpublish);
            tray::remove(window);
            unsafe { PostQuitMessage(0) };
        }
        m if Some(&m) == TASKBAR_CREATED.get() => redraw(window),
        _ => return unsafe { DefWindowProcW(window, message, wparam, lparam) },
    }
    LRESULT(0)
}

/// `--hands-free on|off`: the menu toggle for scripts. Needs elevation.
fn hands_free(on: bool) {
    system::set_game_mode(!on);
    for (_, address) in system::paired() {
        if let Some(node) = battery::headset_node(address) {
            battery::set_hands_free(&node, on);
        }
    }
}

fn main() -> windows::core::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["--diagnose"] => {
            unsafe { RoInitialize(RO_INIT_MULTITHREADED)? };
            return diagnose::run().map_err(|_| windows::core::Error::from_thread());
        }
        ["--hands-free", state @ ("on" | "off")] => {
            hands_free(state == "on");
            return Ok(());
        }
        _ => {}
    }
    unsafe {
        // Run on efficiency cores; nothing here is urgent.
        let throttle = PROCESS_POWER_THROTTLING_STATE {
            Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION,
            ControlMask: PROCESS_POWER_THROTTLING_EXECUTION_SPEED,
            StateMask: PROCESS_POWER_THROTTLING_EXECUTION_SPEED,
        };
        let _ = SetProcessInformation(
            GetCurrentProcess(),
            ProcessPowerThrottling,
            (&raw const throttle).cast(),
            size_of_val(&throttle) as u32,
        );
        // Second copy: leave quietly.
        let _single = CreateMutexW(None, false, w!("Local\\AirPodsTray"))?;
        if GetLastError() == ERROR_ALREADY_EXISTS {
            return Ok(());
        }
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        RoInitialize(RO_INIT_MULTITHREADED)?;
        TASKBAR_CREATED.get_or_init(|| RegisterWindowMessageW(w!("TaskbarCreated")));
        let instance: HINSTANCE = GetModuleHandleW(None)?.into();
        let class = WNDCLASSW {
            lpfnWndProc: Some(wndproc),
            hInstance: instance,
            lpszClassName: w!("AirPodsTray"),
            ..Default::default()
        };
        RegisterClassW(&class);
        // Hidden top-level window: message-only windows miss the broadcasts handled above.
        let window = CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            class.lpszClassName,
            class.lpszClassName,
            WS_OVERLAPPED,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(instance),
            None,
        )?;
        // We run elevated; let the unelevated Explorer reach the icon.
        for id in [tray::WM_TRAY, *TASKBAR_CREATED.get().unwrap_or(&0)] {
            let _ = ChangeWindowMessageFilterEx(window, id, MSGFLT_ALLOW, None);
        }
        with_app(|a| {
            a.ear_pause = system::ear_pause();
            a.tick(window);
        });
        // Tolerance lets Windows batch this wakeup with others.
        SetCoalescableTimer(Some(window), 1, 1000, None, 250);
        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).0 > 0 {
            DispatchMessageW(&message);
        }
    }
    Ok(())
}
