//! Right after AirPods connect, Windows may still route sound to the speakers.
//! Hold playback until the default output is the AirPods, and log what happened.

use std::io::Write;
use std::time::{Duration, Instant};
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession as Session,
    GlobalSystemMediaTransportControlsSessionManager as Manager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as Playback,
};
use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance, STGM_READ};
use windows::core::Result;

const WINDOW: Duration = Duration::from_secs(15);
/// Consecutive steps on AirPods before we resume (one step is 100 ms).
const SETTLE: u8 = 3;

pub struct Guard {
    device: String,
    started: Instant,
    manager: Manager,
    held: Option<Session>,
    steady: u8,
    last: String,
    log: Option<std::fs::File>,
}

fn default_output() -> Result<String> {
    unsafe {
        let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let store = all
            .GetDefaultAudioEndpoint(eRender, eMultimedia)?
            .OpenPropertyStore(STGM_READ)?;
        Ok(store.GetValue(&PKEY_Device_FriendlyName)?.to_string())
    }
}

fn playing(s: &Session) -> bool {
    s.GetPlaybackInfo()
        .and_then(|i| i.PlaybackStatus())
        .is_ok_and(|p| p == Playback::Playing)
}

impl Guard {
    pub fn new(device: String) -> Result<Self> {
        // Next to the exe: only admins can write there, so the elevated log cannot be redirected.
        let log = std::env::current_exe()
            .ok()
            .and_then(|exe| std::fs::File::create(exe.with_file_name("connect.log")).ok());
        Ok(Guard {
            device,
            started: Instant::now(),
            manager: Manager::RequestAsync()?.join()?,
            held: None,
            steady: 0,
            last: String::new(),
            log,
        })
    }

    /// Call every 100 ms. False when the guard is done.
    pub fn step(&mut self) -> bool {
        let output = default_output().unwrap_or_default();
        let ours = output.contains(&self.device);
        let session = self.manager.GetCurrentSession().ok();
        let sound = session.as_ref().is_some_and(playing);
        self.note(format!(
            "output={output} playing={sound} held={}",
            self.held.is_some()
        ));

        self.steady = if ours {
            self.steady.saturating_add(1)
        } else {
            0
        };
        if let Some(held) = &self.held {
            if self.steady >= SETTLE {
                let _ = held.TryPlayAsync().and_then(|a| a.join());
                self.held = None;
            }
        } else if !ours
            && sound
            && let Some(s) = session
            && s.TryPauseAsync().and_then(|a| a.join()).unwrap_or(false)
        {
            self.held = Some(s);
        }
        // A hold that never saw the AirPods stays paused: silence beats the speakers.
        self.started.elapsed() < WINDOW
    }

    fn note(&mut self, line: String) {
        if line != self.last
            && let Some(log) = &mut self.log
        {
            let _ = writeln!(log, "{:6} ms {line}", self.started.elapsed().as_millis());
            self.last = line;
        }
    }
}
