//! Commands of the native audio player.

use super::device;
use crate::error::{AppError, Result};
use serde::Deserialize;
use serde_json::json;
use std::sync::Mutex;
use std::time::Duration;

/// Serializes volume updates with enqueue's settings read and native command.
pub(super) static VOLUME_COMMAND_LOCK: Mutex<()> = Mutex::new(());

#[derive(Deserialize)]
struct IdleResponse {
    idle: bool,
}

#[derive(Deserialize)]
struct DurationResponse {
    #[serde(rename = "durationMs")]
    duration_ms: u64,
}

/// Queues a bundled recording behind the ones already queued.
///
/// `volume` is the player gain from 0.0 to 1.0.
pub fn enqueue(name: &str, volume: f32, generation: u64) -> Result<()> {
    let _volume_guard = VOLUME_COMMAND_LOCK
        .lock()
        .map_err(|_| AppError::Platform("Android audio volume lock is unavailable".into()))?;
    let settings = device::data_dir()
        .map(|directory| {
            crate::core::settings::read_store_settings(&directory.join("settings.json"))
        })
        .transpose()
        .unwrap_or_else(|error| {
            log::warn!("Failed to read headphone volume settings: {error}");
            None
        });
    let headphone_volume = settings
        .as_ref()
        .filter(|settings| settings.headphone_volume_enabled)
        .map(|settings| f32::from(settings.headphone_volume.min(100)) / 100.0);
    let volume = settings.as_ref().map_or(volume, |settings| {
        f32::from(settings.volume.min(100)) / 100.0
    });
    device::call(
        "enqueueAudio",
        json!({
            "name": name,
            "generation": generation.to_string(),
            "volume": volume,
            "headphoneVolume": headphone_volume,
            "volumePriority": settings.as_ref().is_some_and(|settings| settings.volume_priority),
        }),
    )
}

/// Applies persisted volume settings to the native player without restarting playback.
pub fn update_volume(settings: &crate::Settings) -> Result<()> {
    let _volume_guard = VOLUME_COMMAND_LOCK
        .lock()
        .map_err(|_| AppError::Platform("Android audio volume lock is unavailable".into()))?;
    let headphone_volume = settings
        .headphone_volume_enabled
        .then(|| f32::from(settings.headphone_volume.min(100)) / 100.0);
    device::call(
        "updateAudioVolume",
        json!({
            "volume": f32::from(settings.volume.min(100)) / 100.0,
            "headphoneVolume": headphone_volume,
            "volumePriority": settings.volume_priority,
        }),
    )
}

/// Returns true when nothing plays and nothing is queued.
pub fn is_idle() -> Result<bool> {
    let response: IdleResponse = device::call("isAudioIdle", json!({}))?;
    Ok(response.idle)
}

/// Stops the playback and drops the queue.
pub fn stop(generation: u64) -> Result<()> {
    let _volume_guard = VOLUME_COMMAND_LOCK
        .lock()
        .map_err(|_| AppError::Platform("Android audio volume lock is unavailable".into()))?;
    device::call("stopAudio", json!({ "generation": generation.to_string() }))
}

/// Stops previews during setup, even if playback is cancelled before begin_ceremony.
pub fn suspend_previews(ceremony_id: u64) -> Result<()> {
    device::call(
        "suspendVoicePreviews",
        json!({ "ceremonyId": ceremony_id.to_string() }),
    )
}

/// Starts native volume ownership for one ceremony and playback generation.
pub fn begin_ceremony(ceremony_id: u64, generation: u64) -> Result<()> {
    let _volume_guard = VOLUME_COMMAND_LOCK
        .lock()
        .map_err(|_| AppError::Platform("Android audio volume lock is unavailable".into()))?;
    device::call(
        "beginAudioCeremony",
        json!({
            "ceremonyId": ceremony_id.to_string(),
            "generation": generation.to_string(),
        }),
    )
}

/// Ends native volume ownership only if this ceremony still owns the player.
pub fn end_ceremony(ceremony_id: u64) -> Result<()> {
    let _volume_guard = VOLUME_COMMAND_LOCK
        .lock()
        .map_err(|_| AppError::Platform("Android audio volume lock is unavailable".into()))?;
    device::call(
        "endAudioCeremony",
        json!({ "ceremonyId": ceremony_id.to_string() }),
    )
}

/// Returns the length of a bundled recording.
pub fn duration(name: &str) -> Result<Duration> {
    let response: DurationResponse = device::call("getAudioDuration", json!({ "name": name }))?;
    Ok(Duration::from_millis(response.duration_ms))
}
