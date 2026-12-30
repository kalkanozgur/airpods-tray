//! Pause when a pod leaves the ear, resume only what we paused.

use std::time::{Duration, Instant};
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession as Session,
    GlobalSystemMediaTransportControlsSessionManager as Manager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as Playback,
};
use windows::core::{HSTRING, Result};

const RESUME_WINDOW: Duration = Duration::from_secs(300);

#[derive(Default)]
pub struct Media {
    manager: Option<Manager>,
    /// (app we paused, pods in ear before, when)
    paused: Option<(HSTRING, u8, Instant)>,
}

fn status(s: &Session) -> Result<Playback> {
    s.GetPlaybackInfo()?.PlaybackStatus()
}

impl Media {
    fn manager(&mut self) -> Result<Manager> {
        if self.manager.is_none() {
            self.manager = Some(Manager::RequestAsync()?.join()?);
        }
        Ok(self.manager.clone().unwrap())
    }

    fn paused_session(&mut self, app: &HSTRING) -> Result<Option<Session>> {
        for s in self.manager()?.GetSessions()? {
            if s.SourceAppUserModelId()? == *app {
                return Ok(Some(s));
            }
        }
        Ok(None)
    }

    pub fn ears_changed(&mut self, before: u8, after: u8) -> Result<()> {
        if after < before && self.paused.is_none() {
            let s = self.manager()?.GetCurrentSession()?;
            if status(&s)? == Playback::Playing && s.TryPauseAsync()?.join()? {
                self.paused = Some((s.SourceAppUserModelId()?, before, Instant::now()));
            }
        } else if let Some((app, level, _)) = self.paused.clone()
            && after >= level
        {
            self.paused = None;
            if let Some(s) = self.paused_session(&app)?
                && status(&s)? == Playback::Paused
            {
                s.TryPlayAsync()?.join()?;
            }
        }
        Ok(())
    }

    /// Forget our pause once it is old or the user has taken over.
    pub fn tick(&mut self) -> Result<()> {
        if let Some((app, _, at)) = self.paused.clone() {
            // The player needs a moment to report "paused" after we asked.
            let settled = at.elapsed() > Duration::from_secs(2);
            let taken_over = settled
                && match self.paused_session(&app)? {
                    Some(s) => status(&s)? == Playback::Playing,
                    None => true,
                };
            if taken_over || at.elapsed() > RESUME_WINDOW {
                self.paused = None;
            }
        }
        Ok(())
    }

    /// Call when the media service may have restarted or the user turned the feature off.
    pub fn reset(&mut self) {
        *self = Media::default();
    }
}
