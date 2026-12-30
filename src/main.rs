#![cfg_attr(not(test), windows_subsystem = "windows")]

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
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize};
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::w;

const ID_EAR: usize = 1;
const ID_AUTOSTART: usize = 2;
const ID_EXIT: usize = 3;
/// Look for connect/disconnect every this many one-second ticks.
const DEVICE_EVERY: u32 = 3;

#[derive(Default)]
struct App {
    tracker: Arc<Mutex<Tracker>>,
    watcher: Option<system::Watcher>,
    media: media::Media,
    /// Model id of the connected AirPods.
    connected: Option<u16>,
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

/// Lowest pod percentage, or a dash.
fn badge(s: &Status) -> String {
    let low = [s.left, s.right].into_iter().flatten().map(|p| p.0).min();
    low.map_or_else(|| "—".into(), |p| p.to_string())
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
        let connected = system::paired()
            .into_iter()
            .find(|&(_, a)| system::is_connected(a))
            .map(|d| d.0);
        if connected != self.connected {
            // Never show one device's numbers for another.
            self.reset();
            self.connected = connected;
        }
    }

    fn tick(&mut self, window: HWND) {
        if self.ticks.is_multiple_of(DEVICE_EVERY) {
            self.refresh_device();
        }
        self.ticks = self.ticks.wrapping_add(1);

        // Restarting a dead watcher here covers radio off/on and driver resets.
        if self.watcher.as_ref().is_some_and(|w| !w.alive()) {
            self.watcher = None;
        }
        if let (None, Some(model)) = (&self.watcher, self.connected) {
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
        self.render(window);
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
    let (ear, auto) = (system::ear_pause(), system::autostart());
    let chosen = tray::menu(
        window,
        &info,
        &[
            (ID_EAR, "Kulaktan çıkınca duraklat", ear),
            (ID_AUTOSTART, "Windows ile başlat", auto),
            (ID_EXIT, "Çıkış", false),
        ],
    );
    match chosen {
        ID_EAR => {
            system::set_ear_pause(!ear);
            with_app(|a| a.media.reset());
        }
        ID_AUTOSTART => system::set_autostart(!auto),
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
        WM_TIMER => with_app(|a| a.tick(window)),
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
        WM_ENDSESSION => tray::remove(window),
        WM_DESTROY => {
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
        with_app(|a| a.tick(window));
        SetTimer(Some(window), 1, 1000, None);
        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).0 > 0 {
            DispatchMessageW(&message);
        }
    }
    Ok(())
}
