//! Desktop voice preview: a short announcement sample played through `rodio`.
//!
//! It is independent from the ceremony playback. Every sample has its own
//! session ID, and each session reports its end with one
//! `voice-preview-finished` event, like the native Android preview does.

use std::{
    fs::File,
    io::BufReader,
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};

use rodio::{Decoder, DeviceSinkBuilder, Player};
use serde_json::json;
use tauri::{AppHandle, Emitter};

use crate::error::{AppError, Result};

/// A sample is cut after this long, which is enough to judge the voice and the level.
const MAX_SAMPLE: Duration = Duration::from_secs(8);
/// How long to wait for the audio device to open.
const START_TIMEOUT: Duration = Duration::from_secs(5);

struct Session {
    id: u64,
    previous_volume: Option<u8>,
    player: Arc<Player>,
    cancelled: Arc<AtomicBool>,
}

impl Session {
    fn apply_volume(&mut self, volume: u8, priority: bool) {
        self.player.set_volume(gain(volume));
        if priority {
            #[cfg(target_os = "windows")]
            let _com = crate::platform::windows::volume::PreviewComApartment::enter();
            let platform = crate::platform::get_platform();
            if let Some(original) = self.previous_volume.or_else(|| platform.get_volume().ok())
                && platform.set_volume(volume).is_ok()
            {
                self.previous_volume = Some(original);
                return;
            }
        }
        self.restore_volume();
    }

    fn restore_volume(&mut self) {
        let Some(original) = self.previous_volume else {
            return;
        };
        #[cfg(target_os = "windows")]
        let _com = crate::platform::windows::volume::PreviewComApartment::enter();
        match crate::platform::get_platform().set_volume(original) {
            Ok(()) => self.previous_volume = None,
            Err(error) => log::warn!("Failed to restore volume after voice preview: {error}"),
        }
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.restore_volume();
    }
}

impl std::fmt::Debug for Session {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Session")
            .field("id", &self.id)
            .finish_non_exhaustive()
    }
}

// Keep reservations and publication under the same lock.
#[derive(Debug, Default)]
struct PreviewState {
    generation: u64,
    active: Option<Session>,
}

/// Owns at most one playing sample.
#[derive(Debug, Default)]
pub struct VoicePreview {
    state: Arc<Mutex<PreviewState>>,
}

impl VoicePreview {
    /// Starts a sample of the recording at `path`, replacing the current one.
    /// Returns the ID of the new session.
    ///
    /// `ceremony_active` is checked under the lock that [`VoicePreview::stop_all`]
    /// takes, so a sample can never start after the ceremony has silenced them.
    pub fn start(
        &self,
        app: AppHandle,
        path: PathBuf,
        volume: u8,
        priority: bool,
        ceremony_active: impl FnOnce() -> bool,
    ) -> Result<String> {
        let id = self.reserve_start();
        let (started_tx, started_rx) = mpsc::channel();
        let cancelled = Arc::new(AtomicBool::new(false));
        let (ready_tx, ready_rx) = mpsc::channel();
        let thread_cancelled = Arc::clone(&cancelled);
        let sessions = Arc::clone(&self.state);

        thread::spawn(move || {
            let sink = match DeviceSinkBuilder::open_default_sink() {
                Ok(sink) => sink,
                Err(e) => {
                    let _ = ready_tx.send(Err(AppError::Audio(format!(
                        "Failed to open audio stream: {e}"
                    ))));
                    return;
                }
            };
            let player = match prepare(&sink, &path) {
                Ok(player) => player,
                Err(error) => {
                    let _ = ready_tx.send(Err(error));
                    return;
                }
            };
            if ready_tx.send(Ok(Arc::clone(&player))).is_err() {
                return;
            }
            // A rejected or timed-out start drops the sender without starting playback.
            let Ok(started) = started_rx.recv() else {
                return;
            };
            wait(&player, &thread_cancelled, started);
            drop(sink);
            let mut state = sessions.lock().expect("voice preview mutex poisoned");
            if state
                .active
                .as_ref()
                .is_some_and(|session| session.id == id)
            {
                state.active.take();
            }
            drop(state);
            let _ = app.emit(
                "voice-preview-finished",
                json!({ "id": id.to_string(), "failed": false }),
            );
        });

        let player = ready_rx
            .recv_timeout(START_TIMEOUT)
            .map_err(|_| AppError::Audio("Timed out opening the audio device".into()))??;
        let mut state = self.lock_for_start(id, ceremony_active)?;
        Self::cancel(state.active.take());
        let mut session = Session {
            previous_volume: None,
            id,
            player,
            cancelled,
        };
        session.apply_volume(volume, priority);
        session.player.play();
        let started = Instant::now();
        state.active = Some(session);
        if started_tx.send(started).is_err() {
            Self::cancel(state.active.take());
            return Err(AppError::Audio("Preview worker stopped".into()));
        }
        Ok(id.to_string())
    }

    /// Applies a new level to the sample with the given ID, if it still plays.
    pub fn set_volume(&self, id: &str, volume: u8, priority: bool) {
        if let Some(session) = self.lock().active.as_mut().filter(|s| matches_id(s, id)) {
            session.apply_volume(volume, priority);
        }
    }

    /// Stops the sample with the given ID. A stale ID does nothing.
    pub fn stop(&self, id: &str) {
        let mut state = self.lock();
        if state.active.as_ref().is_some_and(|s| matches_id(s, id)) {
            Self::cancel(state.active.take());
        }
    }

    /// Cancels pending and playing samples when a ceremony begins.
    pub fn stop_all(&self) {
        let mut state = self.lock();
        state.generation += 1;
        Self::cancel(state.active.take());
    }

    // A slower device open must never replace a newer preview.
    fn reserve_start(&self) -> u64 {
        let mut state = self.lock();
        state.generation += 1;
        state.generation
    }

    fn lock_for_start(
        &self,
        id: u64,
        ceremony_active: impl FnOnce() -> bool,
    ) -> Result<std::sync::MutexGuard<'_, PreviewState>> {
        let state = self.lock();
        if ceremony_active() {
            return Err(AppError::Audio("A ceremony is active".into()));
        }
        if state.generation != id {
            return Err(AppError::Audio("Preview start cancelled".into()));
        }
        Ok(state)
    }

    fn cancel(session: Option<Session>) {
        if let Some(session) = session {
            session.cancelled.store(true, Ordering::SeqCst);
            session.player.stop();
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, PreviewState> {
        self.state.lock().expect("voice preview mutex poisoned")
    }
}

fn matches_id(session: &Session, id: &str) -> bool {
    id.parse::<u64>().is_ok_and(|id| id == session.id)
}

fn gain(volume: u8) -> f32 {
    f32::from(volume.min(100)) / 100.0
}

fn prepare(sink: &rodio::stream::MixerDeviceSink, path: &PathBuf) -> Result<Arc<Player>> {
    let player = Arc::new(Player::connect_new(sink.mixer()));
    player.pause();
    let source = Decoder::new(BufReader::new(File::open(path)?))
        .map_err(|e| AppError::Audio(format!("Failed to decode the sample: {e}")))?;
    player.append(source);
    Ok(player)
}

/// Blocks until the sample ends, is cancelled or reaches the length limit.
fn wait(player: &Player, cancelled: &AtomicBool, started: Instant) {
    while !player.empty() && !cancelled.load(Ordering::SeqCst) && started.elapsed() < MAX_SAMPLE {
        thread::sleep(Duration::from_millis(50));
    }
    player.stop();
}

#[cfg(test)]
mod tests {
    use super::VoicePreview;

    #[test]
    fn ceremony_invalidates_pending_preview_even_after_it_ends() {
        let preview = VoicePreview::default();
        let pending = preview.reserve_start();
        preview.stop_all();
        assert!(preview.lock_for_start(pending, || false).is_err());
        let next = preview.reserve_start();
        assert!(preview.lock_for_start(next, || true).is_err());
    }

    #[test]
    fn slow_device_open_cannot_replace_newer_preview() {
        let preview = VoicePreview::default();
        let slow = preview.reserve_start();
        let newer = preview.reserve_start();
        assert!(preview.lock_for_start(newer, || false).is_ok());
        assert!(preview.lock_for_start(slow, || false).is_err());
    }
}
