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
        atomic::{AtomicBool, AtomicU64, Ordering},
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
    player: Arc<Player>,
    cancelled: Arc<AtomicBool>,
}

impl std::fmt::Debug for Session {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Session")
            .field("id", &self.id)
            .finish_non_exhaustive()
    }
}

/// Owns at most one playing sample.
#[derive(Debug, Default)]
pub struct VoicePreview {
    active: Mutex<Option<Session>>,
    next_id: AtomicU64,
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
        ceremony_active: impl FnOnce() -> bool,
    ) -> Result<String> {
        let mut active = self.lock();
        if ceremony_active() {
            return Err(AppError::Audio("A ceremony is active".into()));
        }
        Self::cancel(active.take());

        let id = self.next_id.fetch_add(1, Ordering::SeqCst) + 1;
        let cancelled = Arc::new(AtomicBool::new(false));
        let (ready_tx, ready_rx) = mpsc::channel();
        let thread_cancelled = Arc::clone(&cancelled);
        let thread_app = app.clone();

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
            let player = match prepare(&sink, &path, volume) {
                Ok(player) => player,
                Err(error) => {
                    let _ = ready_tx.send(Err(error));
                    return;
                }
            };
            let _ = ready_tx.send(Ok(Arc::clone(&player)));
            wait(&player, &thread_cancelled);
            drop(sink);
            let _ = thread_app.emit(
                "voice-preview-finished",
                json!({ "id": id.to_string(), "failed": false }),
            );
        });

        let player = ready_rx
            .recv_timeout(START_TIMEOUT)
            .map_err(|_| AppError::Audio("Timed out opening the audio device".into()))??;
        *active = Some(Session {
            id,
            player,
            cancelled,
        });
        Ok(id.to_string())
    }

    /// Applies a new level to the sample with the given ID, if it still plays.
    pub fn set_volume(&self, id: &str, volume: u8) {
        if let Some(session) = self.lock().as_ref().filter(|s| matches_id(s, id)) {
            session.player.set_volume(gain(volume));
        }
    }

    /// Stops the sample with the given ID. A stale ID does nothing.
    pub fn stop(&self, id: &str) {
        let mut active = self.lock();
        if active.as_ref().is_some_and(|s| matches_id(s, id)) {
            Self::cancel(active.take());
        }
    }

    /// Stops whatever sample is playing, for example when a ceremony begins.
    pub fn stop_all(&self) {
        Self::cancel(self.lock().take());
    }

    fn cancel(session: Option<Session>) {
        if let Some(session) = session {
            session.cancelled.store(true, Ordering::SeqCst);
            session.player.stop();
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Option<Session>> {
        self.active.lock().expect("voice preview mutex poisoned")
    }
}

fn matches_id(session: &Session, id: &str) -> bool {
    id.parse::<u64>().is_ok_and(|id| id == session.id)
}

fn gain(volume: u8) -> f32 {
    f32::from(volume.min(100)) / 100.0
}

fn prepare(
    sink: &rodio::stream::MixerDeviceSink,
    path: &PathBuf,
    volume: u8,
) -> Result<Arc<Player>> {
    let player = Arc::new(Player::connect_new(sink.mixer()));
    player.set_volume(gain(volume));
    let source = Decoder::new(BufReader::new(File::open(path)?))
        .map_err(|e| AppError::Audio(format!("Failed to decode the sample: {e}")))?;
    player.append(source);
    Ok(player)
}

/// Blocks until the sample ends, is cancelled or reaches the length limit.
fn wait(player: &Player, cancelled: &AtomicBool) {
    let started = Instant::now();
    while !player.empty() && !cancelled.load(Ordering::SeqCst) && started.elapsed() < MAX_SAMPLE {
        thread::sleep(Duration::from_millis(50));
    }
    player.stop();
}
