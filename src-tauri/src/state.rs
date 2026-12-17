//! Shared application state.

use chrono::{DateTime, Local};
pub use khvylyna_core::StatusSnapshot;
use std::{
    sync::{Arc, Mutex},
    time::Instant,
};
use tauri::AppHandle;

use crate::app::next_skip_date;
use crate::core::audio::{AudioEngine, CeremonyAudioBackend};
use crate::core::ntp_service::NtpService;
use crate::core::settings::{PersonalDate, Settings, SettingsExt};

use crate::error::Result;

rust_i18n::i18n!("locales");

use rust_i18n::t;

/// Whether a ceremony was started by the scheduler or by the Test button.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CeremonyKind {
    Scheduled,
    Test,
}

/// Lifecycle phase of an active ceremony.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CeremonyPhase {
    SettingUp,
    Playing,
    Finishing,
}

/// Runtime lifecycle state for one active ceremony.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ActiveCeremony {
    pub id: u64,
    pub kind: CeremonyKind,
    pub phase: CeremonyPhase,
    pub stop_requested: bool,
    pub started_at: Instant,
    pub duration_ms: Option<u64>,
    /// System volume captured by this ceremony before applying an override.
    pub previous_system_volume: Option<u8>,
}

impl ActiveCeremony {
    pub fn new(id: u64, kind: CeremonyKind) -> Self {
        Self {
            id,
            kind,
            phase: CeremonyPhase::SettingUp,
            stop_requested: false,
            started_at: Instant::now(),
            duration_ms: None,
            previous_system_volume: None,
        }
    }

    pub fn elapsed_ms(&self) -> u64 {
        self.started_at.elapsed().as_millis().min(u64::MAX as u128) as u64
    }
}

/// Ceremony state that can outlive, or run without, a Tauri activity.
#[derive(Debug)]
pub struct CeremonyRuntime {
    inner: Mutex<Inner>,
    app: Mutex<Option<AppHandle>>,
    pub ntp_service: NtpService,
    pub audio: Arc<dyn CeremonyAudioBackend>,
    /// Settings preview samples. Android plays them in its native player.
    #[cfg(not(target_os = "android"))]
    pub voice_preview: crate::core::voice_preview::VoicePreview,
}

impl CeremonyRuntime {
    pub(crate) fn new(
        settings: Settings,
        #[cfg(not(target_os = "android"))] app: AppHandle,
    ) -> Self {
        let ntp_service = NtpService::new(settings.ntp_server.clone());
        Self {
            inner: Mutex::new(Inner {
                settings,
                ..Inner::default()
            }),
            app: Mutex::new(None),
            ntp_service,
            audio: Arc::new(AudioEngine::new(
                #[cfg(not(target_os = "android"))]
                app,
            )),
            #[cfg(not(target_os = "android"))]
            voice_preview: Default::default(),
        }
    }

    pub(crate) fn attach_app(&self, app: AppHandle) {
        *self.app.lock().expect("runtime app mutex poisoned") = Some(app);
    }

    pub(crate) fn app(&self) -> Option<AppHandle> {
        self.app.lock().expect("runtime app mutex poisoned").clone()
    }

    pub(crate) fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.inner.lock().expect("ceremony runtime mutex poisoned")
    }
}

/// Runtime state and settings persistence for a Tauri instance.
#[derive(Debug)]
pub struct AppState {
    pub(crate) runtime: Arc<CeremonyRuntime>,
    settings_mutex: Mutex<()>,
    pub app_handle: AppHandle,
}

impl std::ops::Deref for AppState {
    type Target = CeremonyRuntime;

    fn deref(&self) -> &Self::Target {
        &self.runtime
    }
}

#[derive(Default)]
pub struct Inner {
    pub settings: Settings,
    pub active_ceremony: Option<ActiveCeremony>,
    pub ceremony_id_counter: u64,
    pub last_activation: Option<DateTime<Local>>,
    pub pending_update: Option<tauri_plugin_updater::Update>,
    pub pending_restart: bool,
}

impl std::fmt::Debug for Inner {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Inner")
            .field("settings", &self.settings)
            .field("active_ceremony", &self.active_ceremony)
            .field("ceremony_id_counter", &self.ceremony_id_counter)
            .field("last_activation", &self.last_activation)
            .field(
                "pending_update",
                &self.pending_update.as_ref().map(|u| &u.version),
            )
            .field("pending_restart", &self.pending_restart)
            .finish()
    }
}

/// Put a store key back to its previous in-memory value after a failed `save`.
fn restore_store_value(
    store: &tauri_plugin_store::Store<tauri::Wry>,
    key: &str,
    previous: Option<serde_json::Value>,
) {
    match previous {
        Some(val) => store.set(key.to_string(), val),
        None => {
            store.delete(key);
        }
    }
}

impl AppState {
    pub fn new(app_handle: AppHandle) -> Self {
        let settings = Settings::load_from_store(&app_handle);
        Self::new_with_settings(app_handle, settings)
    }

    pub fn new_with_settings(app_handle: AppHandle, settings: Settings) -> Self {
        #[cfg(target_os = "android")]
        let runtime = crate::platform::android::headless::runtime(settings);
        #[cfg(not(target_os = "android"))]
        let runtime = Arc::new(CeremonyRuntime::new(settings, app_handle.clone()));
        Self {
            runtime,
            settings_mutex: Mutex::new(()),
            app_handle,
        }
    }

    /// Exposes the runtime state to Tauri commands and desktop integrations.
    pub fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.runtime.lock()
    }

    /// Atomically mutate settings with a serialized read-modify-persist-apply cycle.
    ///
    /// This serializes concurrent settings writes via a dedicated settings lock,
    /// preventing stale snapshot overwrites, while ensuring the runtime state lock
    /// is NOT held during disk I/O.
    pub fn update_settings<F>(&self, modify: F) -> Result<Settings>
    where
        F: FnOnce(&mut Settings),
    {
        let _guard = self.settings_mutex.lock().expect("settings_mutex poisoned");
        let old_settings = {
            let inner = self.lock();
            inner.settings.clone()
        };
        let mut settings = old_settings.clone();
        modify(&mut settings);
        if settings == old_settings {
            return Ok(settings);
        }
        settings
            .validate()
            .map_err(|e| crate::AppError::Settings(e.to_string()))?;
        settings.save_to_store(&self.app_handle)?;
        self.apply_settings_update(settings.clone());
        #[cfg(target_os = "android")]
        if let Err(error) = crate::platform::android::audio::update_volume(&settings) {
            log::warn!("Failed to apply saved Android player volume: {error}");
        }
        Ok(settings)
    }

    /// Atomically update settings and, optionally, personal dates with a single store write.
    ///
    /// Both values are staged in the store and flushed by one `save`, so a failed write
    /// never leaves settings and dates from different sources. On failure the in-memory
    /// store values are restored and the runtime state is left untouched.
    pub fn update_settings_and_personal_dates<F>(
        &self,
        modify: F,
        personal_dates: Option<&[PersonalDate]>,
    ) -> Result<Settings>
    where
        F: FnOnce(&mut Settings),
    {
        use tauri_plugin_store::StoreExt;

        let _guard = self.settings_mutex.lock().expect("settings_mutex poisoned");
        let mut settings = {
            let inner = self.lock();
            inner.settings.clone()
        };
        modify(&mut settings);
        settings
            .validate()
            .map_err(|e| crate::AppError::Settings(e.to_string()))?;

        // Serialize everything first so nothing is staged if serialization fails.
        let settings_val = serde_json::to_value(&settings)?;
        let dates_val = personal_dates.map(serde_json::to_value).transpose()?;

        let store = self
            .app_handle
            .store("settings.json")
            .map_err(|e| crate::AppError::Settings(e.to_string()))?;
        let previous_settings = store.get("settings");
        let previous_dates = store.get("personal_dates");

        store.set("settings".to_string(), settings_val);
        if let Some(val) = dates_val {
            store.set("personal_dates".to_string(), val);
        }
        if let Err(e) = store.save() {
            restore_store_value(&store, "settings", previous_settings);
            restore_store_value(&store, "personal_dates", previous_dates);
            return Err(crate::AppError::Settings(e.to_string()));
        }

        self.apply_settings_update(settings.clone());
        #[cfg(target_os = "android")]
        if let Err(error) = crate::platform::android::audio::update_volume(&settings) {
            log::warn!("Failed to apply saved Android player volume: {error}");
        }
        Ok(settings)
    }

    /// Persist personal dates under the same lock that serializes all settings writes.
    ///
    /// Without the lock a plain `set` + `save` could interleave with
    /// [`Self::update_settings_and_personal_dates`] and overwrite its dates. On a failed
    /// write the in-memory store value is restored.
    pub fn save_personal_dates(&self, personal_dates: &[PersonalDate]) -> Result<()> {
        use tauri_plugin_store::StoreExt;

        let _guard = self.settings_mutex.lock().expect("settings_mutex poisoned");
        let val = serde_json::to_value(personal_dates)?;
        let store = self
            .app_handle
            .store("settings.json")
            .map_err(|e| crate::AppError::Settings(e.to_string()))?;
        let previous = store.get("personal_dates");

        store.set("personal_dates".to_string(), val);
        if let Err(e) = store.save() {
            restore_store_value(&store, "personal_dates", previous);
            return Err(crate::AppError::Settings(e.to_string()));
        }
        Ok(())
    }

    /// Atomically update settings in runtime state and apply necessary side-effects.
    ///
    /// If settings have not changed, this is a no-op.
    pub fn apply_settings_update(&self, new_settings: Settings) {
        #[cfg(target_os = "android")]
        let mut schedule_generation = None;
        let (old_settings, changed) = {
            let mut inner = self.lock();
            let old = inner.settings.clone();
            if old == new_settings {
                (old, false)
            } else {
                #[cfg(target_os = "android")]
                if old.ceremony_enabled != new_settings.ceremony_enabled
                    || old.weekdays_only != new_settings.weekdays_only
                    || old.skip_date != new_settings.skip_date
                {
                    schedule_generation =
                        Some(crate::platform::android::schedule::next_configuration_generation());
                }
                inner.settings = new_settings.clone();
                (old, true)
            }
        };

        if !changed {
            return;
        }

        if old_settings.autostart_enabled != new_settings.autostart_enabled {
            log::info!(
                "Autostart setting changed: {} -> {}",
                old_settings.autostart_enabled,
                new_settings.autostart_enabled
            );
            crate::platform::apply_autostart_enabled(
                &self.app_handle,
                new_settings.autostart_enabled,
            );
        }

        #[cfg(target_os = "android")]
        if let Some(generation) = schedule_generation {
            let settings = new_settings.clone();
            let ceremony_turned_on =
                !old_settings.ceremony_enabled && new_settings.ceremony_enabled;
            tauri::async_runtime::spawn(async move {
                // Ask first, so that the notification of the service is allowed to show.
                if ceremony_turned_on {
                    match crate::platform::android::permission::request_notifications(false).await {
                        Ok(true) => {}
                        Ok(false) => log::warn!(
                            "Notifications are not allowed, the wake-up notification stays hidden"
                        ),
                        Err(e) => log::warn!("Failed to ask for notifications: {}", e),
                    }
                }
                let _ = tauri::async_runtime::spawn_blocking(move || {
                    if let Err(e) =
                        crate::platform::android::schedule::configure(&settings, generation)
                    {
                        log::warn!("Failed to update the wake-up alarm: {}", e);
                    }
                })
                .await;
            });
        }

        let ntp_server_changed = old_settings.ntp_server != new_settings.ntp_server;
        if ntp_server_changed {
            log::info!(
                "NTP server changed: {} -> {}",
                old_settings.ntp_server,
                new_settings.ntp_server
            );
            self.ntp_service.set_server(new_settings.ntp_server.clone());
        }

        if ((old_settings.system_time_only != new_settings.system_time_only) || ntp_server_changed)
            && !new_settings.system_time_only
        {
            log::info!("NTP configuration changed, triggering immediate sync");
            let ntp = self.ntp_service.clone();
            let app_handle = self.app_handle.clone();
            tauri::async_runtime::spawn(async move {
                let _ = ntp.sync().await;
                use tauri::Emitter;
                let _ = app_handle.emit("ntp-synced", ());
            });
        }
    }

    #[cfg(target_os = "android")]
    pub(crate) fn schedule_configuration(&self) -> (Settings, u64) {
        let inner = self.lock();
        let settings = inner.settings.clone();
        let generation = crate::platform::android::schedule::next_configuration_generation();
        (settings, generation)
    }
}

impl AppState {
    /// Returns the current ceremony and time status together.
    pub fn get_snapshot(&self) -> StatusSnapshot {
        let inner = self.lock();
        self.snapshot_from(&inner)
    }

    pub(crate) fn snapshot_from(&self, inner: &Inner) -> StatusSnapshot {
        let skip_target = next_skip_date(Local::now(), inner.settings.weekdays_only);

        let ntp_status = if inner.settings.system_time_only {
            Some(t!("ntp_disabled").to_string())
        } else {
            self.ntp_service
                .last_sync_time()
                .map(|dt| dt.format("%H:%M:%S").to_string())
                .or_else(|| Some(t!("ntp_syncing").to_string()))
        };

        StatusSnapshot {
            ceremony_active: inner.active_ceremony.is_some(),
            ceremony_is_test: inner
                .active_ceremony
                .is_some_and(|ceremony| ceremony.kind == CeremonyKind::Test),
            ceremony_id: inner.active_ceremony.map(|ceremony| ceremony.id),
            ceremony_elapsed_ms: inner.active_ceremony.map(|ceremony| ceremony.elapsed_ms()),
            ceremony_duration_ms: inner
                .active_ceremony
                .and_then(|ceremony| ceremony.duration_ms),
            skip_tomorrow: inner.settings.skip_date == Some(skip_target),
            last_activation: inner
                .last_activation
                .map(|dt| dt.format("%H:%M:%S").to_string()),
            last_ntp_sync: ntp_status,
        }
    }
}

#[cfg(test)]
mod volume_restoration_tests {
    use super::*;
    use crate::core::CeremonyManager;
    use crate::core::settings::{AnnouncementVoice, AnthemVoice, PresetBlock};
    use crate::platform::Platform;
    use std::time::Duration;

    #[derive(Debug)]
    struct NoPlayback;

    impl CeremonyAudioBackend for NoPlayback {
        fn stop(&self) {}
        fn stop_baseline(&self) -> u64 {
            0
        }
        fn get_duration(&self, _filename: &str) -> Result<Duration> {
            unreachable!()
        }
        fn play_blocks(
            &self,
            _blocks: &[PresetBlock],
            _volume: u8,
            _voice: AnnouncementVoice,
            _anthem_voice: AnthemVoice,
            _start_counter: u64,
        ) -> Result<()> {
            unreachable!()
        }
        fn estimate_duration(
            &self,
            _blocks: &[PresetBlock],
            _voice: AnnouncementVoice,
            _anthem_voice: AnthemVoice,
        ) -> Result<Duration> {
            unreachable!()
        }
        fn get_announcement_filename(&self, _voice: AnnouncementVoice) -> String {
            unreachable!()
        }
        fn get_bell_filename(&self, _voice: AnnouncementVoice) -> String {
            unreachable!()
        }
    }

    struct RecordingPlatform {
        restored: Arc<Mutex<Vec<u8>>>,
        fail_restore: bool,
    }

    #[async_trait::async_trait]
    impl Platform for RecordingPlatform {
        fn get_volume(&self) -> Result<u8> {
            unreachable!()
        }
        fn set_volume(&self, level: u8) -> Result<()> {
            self.restored.lock().expect("restored volumes").push(level);
            if self.fail_restore {
                Err(crate::AppError::Platform("restoration failed".into()))
            } else {
                Ok(())
            }
        }
        fn is_muted(&self) -> Result<bool> {
            unreachable!()
        }
        fn set_mute(&self, _mute: bool) -> Result<()> {
            unreachable!()
        }
        #[cfg(desktop)]
        async fn pause_media(&self) -> Result<Vec<String>> {
            unreachable!()
        }
        #[cfg(desktop)]
        async fn resume_media(&self, _players: Vec<String>) -> Result<()> {
            unreachable!()
        }
    }

    fn fixture(previous_volume: Option<u8>) -> (Arc<CeremonyRuntime>, Arc<Mutex<Vec<u8>>>) {
        let settings = Settings {
            volume_priority: false,
            headphone_volume_enabled: true,
            auto_unmute: false,
            resume_after_ceremony: false,
            ..Settings::default()
        };
        let mut active = ActiveCeremony::new(1, CeremonyKind::Test);
        active.phase = CeremonyPhase::Playing;
        active.previous_system_volume = previous_volume;
        let runtime = CeremonyRuntime {
            ntp_service: NtpService::new(settings.ntp_server.clone()),
            inner: Mutex::new(Inner {
                settings,
                active_ceremony: Some(active),
                ..Inner::default()
            }),
            app: Mutex::new(None),
            audio: Arc::new(NoPlayback),
            #[cfg(not(target_os = "android"))]
            voice_preview: Default::default(),
        };
        (Arc::new(runtime), Arc::new(Mutex::new(Vec::new())))
    }

    fn platform(restored: &Arc<Mutex<Vec<u8>>>, fail_restore: bool) -> Box<dyn Platform> {
        Box::new(RecordingPlatform {
            restored: Arc::clone(restored),
            fail_restore,
        })
    }

    #[tokio::test]
    async fn captured_volume_is_restored_even_after_priority_is_disabled() {
        let (runtime, restored) = fixture(Some(37));
        CeremonyManager::finish_ceremony(Arc::clone(&runtime), platform(&restored, false), 1).await;
        assert_eq!(*restored.lock().expect("restored volumes"), [37]);
        assert!(runtime.lock().active_ceremony.is_none());
    }

    #[tokio::test]
    async fn a_later_ceremony_cannot_restore_an_earlier_capture() {
        let (runtime, restored) = fixture(Some(37));
        CeremonyManager::finish_ceremony(Arc::clone(&runtime), platform(&restored, false), 1).await;
        {
            let mut inner = runtime.lock();
            inner.settings.volume_priority = true;
            inner.active_ceremony = Some(ActiveCeremony::new(2, CeremonyKind::Test));
        }
        CeremonyManager::finish_ceremony(Arc::clone(&runtime), platform(&restored, false), 2).await;
        assert_eq!(*restored.lock().expect("restored volumes"), [37]);
        assert!(runtime.lock().active_ceremony.is_none());
    }

    #[tokio::test]
    async fn a_mismatched_finish_keeps_the_active_ceremonys_capture() {
        let (runtime, restored) = fixture(Some(37));
        CeremonyManager::finish_ceremony(Arc::clone(&runtime), platform(&restored, false), 2).await;
        assert!(restored.lock().expect("restored volumes").is_empty());
        let active = runtime.lock().active_ceremony.expect("active ceremony");
        assert_eq!(active.phase, CeremonyPhase::Playing);
        assert_eq!(active.previous_system_volume, Some(37));
    }

    #[tokio::test]
    async fn a_failed_restore_is_not_reused_by_repeated_finish() {
        let (runtime, restored) = fixture(Some(37));
        CeremonyManager::finish_ceremony(Arc::clone(&runtime), platform(&restored, true), 1).await;
        CeremonyManager::finish_ceremony(Arc::clone(&runtime), platform(&restored, false), 1).await;
        assert_eq!(*restored.lock().expect("restored volumes"), [37]);
        assert!(runtime.lock().active_ceremony.is_none());
    }
}
