#![cfg_attr(not(test), windows_subsystem = "windows")]

mod battery;
mod guard;
mod media;
mod protocol;
mod radio;
mod state;
mod system;
mod tray;

use state::{Status, Tracker};
use std::cell::RefCell;
use std::sync::{Arc, Mutex};
use std::time::Instant;
use windows::Win32::Foundation::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize};
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::w;

const TIMER_TICK: usize = 1;
const TIMER_GUARD: usize = 2;
const ID_EAR: usize = 1;
const ID_EXIT: usize = 3;
/// Look for connect/disconnect every this many one-second ticks.
const DEVICE_EVERY: u32 = 3;
/// Quit after this many ticks without AirPods; the logon task starts us again on connect.
const IDLE_EXIT: u32 = 15;

#[derive(Default)]
struct App {
    tracker: Arc<Mutex<Tracker>>,
    watcher: Option<system::Watcher>,
    media: media::Media,
    guard: Option<guard::Guard>,
    /// (model id, address) of the connected AirPods.
    connected: Option<(u16, u64)>,
    idle: u32,
    /// Test mode (--resident): wait for the next connection instead of quitting.
    resident: bool,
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
            if charging { " (şarjda)" } else { "" }
        ),
        None => format!("{name}: —"),
    }
}

fn lines(connected: bool, s: &Status) -> Vec<String> {
    if !connected {
        return vec!["AirPods bağlı değil".into()];
    }
    vec![
        line("Sol", s.left),
        line("Sağ", s.right),
        line("Kutu", s.case),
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
        self.guard = None;
        self.tracker = Arc::default();
        self.media.reset();
    }

    fn refresh_device(&mut self) {
        let connected = system::paired()
            .into_iter()
            .find(|&(_, a)| system::is_connected(a));
        self.connect(connected);
    }

    fn connect(&mut self, connected: Option<(u16, u64)>) {
        if connected != self.connected {
            // Never show one device's numbers for another.
            self.unpublish();
            self.reset();
            self.connected = connected;
            self.guard = connected
                .and_then(|c| system::name(c.1))
                .and_then(|name| guard::Guard::new(name).ok());
        }
    }

    /// Removes the headset value; the case keeps its last known one.
    fn unpublish(&mut self) {
        if let Some(node) = self.connected.and_then(|c| battery::headset_node(c.1))
            && self.published.0.is_some()
        {
            battery::publish(&node, None);
        }
        self.published = (None, None);
    }

    fn publish(&mut self, status: &Status) {
        let Some((_, address)) = self.connected else {
            return;
        };
        let low = lowest(status);
        if low != self.published.0
            && battery::headset_node(address).is_some_and(|n| battery::publish(&n, low))
        {
            self.published.0 = low;
        }
        // The case node comes and goes with the USB cable, so a failed write is retried.
        if let Some((percent, _)) = status.case
            && Some(percent) != self.published.1
        {
            let written = battery::case_nodes()
                .iter()
                .any(|n| battery::publish(n, Some(percent)));
            if written {
                self.published.1 = Some(percent);
            }
        }
    }

    /// False when there has been nothing to do for long enough to quit.
    fn tick(&mut self, window: HWND) -> bool {
        if self.ticks.is_multiple_of(DEVICE_EVERY) {
            self.refresh_device();
        }
        self.ticks = self.ticks.wrapping_add(1);
        if self.guard.is_some() {
            // Faster than the main tick: a second of sound on the speakers is the bug.
            unsafe {
                SetTimer(Some(window), TIMER_GUARD, 100, None);
            }
        }

        // Restarting a dead watcher here covers radio off/on and driver resets.
        if self.watcher.as_ref().is_some_and(|w| !w.alive()) {
            self.watcher = None;
        }
        if let (None, Some((model, _))) = (&self.watcher, self.connected) {
            self.watcher = system::Watcher::start(model, self.tracker.clone()).ok();
        }

        let change = self
            .tracker
            .lock()
            .ok()
            .and_then(|mut t| t.ear_change(Instant::now()));
        if system::ear_pause() {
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
        if self.resident && self.idle >= IDLE_EXIT {
            // Nothing to poll until the radio reports a connection.
            unsafe {
                let _ = KillTimer(Some(window), TIMER_TICK);
            }
        }
        self.resident || self.idle < IDLE_EXIT
    }

    /// Trusts the radio event: the connected flag can lag behind it.
    fn wake(&mut self, window: HWND, device: (u16, u64)) {
        self.connect(Some(device));
        self.ticks = 1;
        self.idle = 0;
        unsafe {
            SetTimer(Some(window), TIMER_TICK, 1000, None);
        }
        self.tick(window);
    }

    fn render(&mut self, window: HWND) {
        if self.resident && self.connected.is_none() {
            // No icon while there is nothing to show.
            tray::remove(window);
            self.shown = None;
            return;
        }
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
    let chosen = tray::menu(
        window,
        &info,
        &[
            (ID_EAR, "Kulaktan çıkınca duraklat", ear),
            (ID_EXIT, "Çıkış", false),
        ],
    );
    match chosen {
        ID_EAR => {
            system::set_ear_pause(!ear);
            with_app(|a| a.media.reset());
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
        WM_TIMER if wparam.0 == TIMER_GUARD => with_app(|a| {
            if !a.guard.as_mut().is_some_and(guard::Guard::step) {
                a.guard = None;
                unsafe {
                    let _ = KillTimer(Some(window), TIMER_GUARD);
                }
            }
        }),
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
        WM_DEVICECHANGE if wparam.0 as u32 == DBT_CUSTOMEVENT => {
            if let Some(address) = radio::connected(lparam)
                && let Some(device) = system::paired().into_iter().find(|d| d.1 == address)
            {
                with_app(|a| a.wake(window, device));
            }
        }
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

fn main() -> windows::core::Result<()> {
    unsafe {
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
        SetTimer(Some(window), TIMER_TICK, 1000, None);
        // Without the notification, resident mode would never wake: fall back to quitting.
        let resident = std::env::args().any(|a| a == "--resident") && radio::watch(window);
        with_app(|a| {
            a.resident = resident;
            a.tick(window);
        });
        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).0 > 0 {
            DispatchMessageW(&message);
        }
    }
    Ok(())
}
