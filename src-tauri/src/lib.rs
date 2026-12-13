//! Main library entry point for the Minute of Silence application.

mod app;
mod core;
mod error;
mod platform;
mod state;

use tauri::{Listener, Manager};
rust_i18n::i18n!("locales");

pub use core::settings::{AudioPreset, CONFIG_SCHEMA_VERSION, Settings, SettingsExt, UiTheme};
pub use error::{AppError, Result};
pub use state::AppState;

#[cfg(desktop)]
#[derive(serde::Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct UpdateAvailablePayload {
    version: String,
    current_version: String,
    date: Option<String>,
    body: Option<String>,
}

/// Application entry point — called from `main.rs`.
#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let mut builder = tauri::Builder::default();

    #[cfg(desktop)]
    {
        builder = builder
            .plugin(tauri_plugin_autostart::init(
                tauri_plugin_autostart::MacosLauncher::LaunchAgent,
                Some(vec!["--hidden"]),
            ))
            .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
                if let Some(w) = app.get_webview_window("main") {
                    let _ = w
                        .unminimize()
                        .and_then(|_| w.show())
                        .and_then(|_| w.set_focus());
                }
            }));
    }

    #[cfg(target_os = "android")]
    {
        builder = builder
            .plugin(crate::platform::android::bridge::init())
            .plugin(crate::platform::android::custom_tabs::init());
    }

    builder
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_shell::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(
            tauri_plugin_log::Builder::new()
                .level(log::LevelFilter::Info)
                .build(),
        )
        .plugin(tauri_plugin_store::Builder::new().build())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        .setup(|app| {
            let handle = app.handle();

            // --- 1. Localization ---
            let locale = sys_locale::get_locale().unwrap_or_else(|| "uk".to_string());
            let lang = locale.split(['-', '_']).next().unwrap_or("uk");
            rust_i18n::set_locale(lang);
            log::info!("Backend locale set to: {}, source: {}", lang, locale);

            // --- 2. State Management ---
            let settings = Settings::load_from_store(handle);
            let state = AppState::new_with_settings(handle.clone(), settings.clone());
            app.manage(state);
            app.manage(core::peer_sync::IncomingOfferQueue::default());
            app.manage(core::receiving::ReceivingState::default());
            app.state::<AppState>().runtime.attach_app(handle.clone());

            // --- 2.0. Native schedule and autostart (Android) ---
            // Off the setup thread: the calls wait for the answer of the native side.
            #[cfg(target_os = "android")]
            {
                let app_handle = handle.clone();
                let (settings, schedule_generation) =
                    app.state::<AppState>().schedule_configuration();
                tauri::async_runtime::spawn(async move {
                    if let Err(error) =
                        crate::platform::android::notification_actions::register(app_handle.clone())
                            .await
                    {
                        log::warn!("Failed to register notification actions: {error}");
                    }
                    let ceremony_enabled = settings.ceremony_enabled;
                    let _ = tauri::async_runtime::spawn_blocking(move || {
                        if let Err(e) = crate::platform::android::schedule::configure(
                            &settings,
                            schedule_generation,
                        ) {
                            log::warn!("Failed to set the wake-up alarm: {}", e);
                        }
                        crate::platform::apply_autostart_enabled(
                            &app_handle,
                            settings.autostart_enabled,
                        );
                    })
                    .await;
                    // The ceremony is on by default, so the switch may never be turned on
                    // by the user. Ask for notifications once, at the first launch, after
                    // the wake-up alarm has been configured.
                    if ceremony_enabled
                        && let Err(e) =
                            crate::platform::android::permission::request_notifications(true).await
                    {
                        log::warn!("Failed to ask for notifications: {}", e);
                    }
                });
            }

            // --- 2.1. Store Change Listener ---
            {
                let app_handle = handle.clone();
                app.listen_any("store://change", move |event: tauri::Event| {
                    log::info!("Received store change event: {:?}", event.payload());

                    let app_handle_clone = app_handle.clone();
                    tauri::async_runtime::spawn(async move {
                        let state = app_handle_clone.state::<AppState>();
                        let new_settings = Settings::load_from_store(&app_handle_clone);

                        state.apply_settings_update(new_settings);
                    });
                });
            }

            // --- 3. UI Initialization ---
            #[cfg(desktop)]
            app::tray::build_tray(app)?;

            #[cfg(target_os = "windows")]
            crate::platform::windows::theme::start_theme_watcher(handle.clone());

            #[cfg(target_os = "linux")]
            crate::platform::linux::theme::start_theme_watcher(handle.clone());

            #[cfg(desktop)]
            {
                let is_hidden = std::env::args().any(|arg| arg == "--hidden");
                let window =
                    tauri::WebviewWindowBuilder::new(app, "main", tauri::WebviewUrl::default())
                        .title("Minute of Silence")
                        .inner_size(640.0, 520.0)
                        .min_inner_size(500.0, 400.0)
                        .center()
                        .resizable(true)
                        .decorations(true)
                        .skip_taskbar(true)
                        .visible(!is_hidden)
                        .build()?;

                let main_window = window.clone();
                window.on_window_event(move |event| {
                    if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                        api.prevent_close();
                        let _ = main_window.hide();
                    }
                });

                #[cfg(target_os = "windows")]
                crate::platform::windows::power::register_power_hook(&window);
            }

            #[cfg(mobile)]
            tauri::WebviewWindowBuilder::new(app, "main", tauri::WebviewUrl::default())
                .title("Minute of Silence")
                .build()?;

            #[cfg(all(desktop, not(test)))]
            {
                let app_handle = handle.clone();
                tauri::async_runtime::spawn_blocking(move || {
                    if let Err(e) =
                        app::commands::sync_autostart_from_system(app_handle.state::<AppState>())
                    {
                        log::warn!("Failed to sync autostart from system: {}", e);
                    }
                });
            }

            // --- 4. Core Services ---
            #[cfg(not(target_os = "android"))]
            {
                let runtime = std::sync::Arc::clone(&app.state::<AppState>().runtime);
                tauri::async_runtime::spawn(core::scheduler::run(runtime));
            }

            // --- 5. Auto Update Check ---
            #[cfg(desktop)]
            {
                if crate::platform::should_check_for_updates() {
                    let handle = handle.clone();
                    tauri::async_runtime::spawn(async move {
                        use tauri_plugin_updater::UpdaterExt;
                        log::info!("Checking for updates...");
                        match handle.updater_builder().build() {
                            Ok(updater) => match updater.check().await {
                                Ok(Some(update)) => {
                                    log::info!("Update found: {:?}", update.version);

                                    let new_version = update.version.clone();
                                    let current_version = handle.package_info().version.to_string();
                                    let date = update.date.map(|d| d.to_string());
                                    let body = update.body.clone();

                                    // Save to app state
                                    {
                                        let state = handle.state::<AppState>();
                                        let mut inner = state.lock();
                                        inner.pending_update = Some(update);
                                    }

                                    // Emit event to frontend
                                    use tauri::Emitter;
                                    let _ = handle.emit(
                                        "update-available",
                                        UpdateAvailablePayload {
                                            version: new_version,
                                            current_version,
                                            date,
                                            body,
                                        },
                                    );
                                }
                                Ok(None) => {
                                    log::info!("No updates available.");
                                }
                                Err(e) => {
                                    log::error!("Failed to check for updates: {}", e);
                                }
                            },
                            Err(e) => {
                                log::error!("Failed to build updater: {}", e);
                            }
                        }
                    });
                }
            }

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            app::commands::sync_autostart_from_system,
            app::commands::notification_permission_status,
            app::commands::open_notification_settings,
            app::commands::exact_alarm_permission_status,
            app::commands::open_exact_alarm_settings,
            app::commands::open_about_link,
            app::commands::get_status,
            app::commands::sync_ntp_now,
            app::commands::skip_next,
            app::commands::unskip_next,
            #[cfg(target_os = "android")]
            app::commands::start_voice_preview,
            #[cfg(target_os = "android")]
            app::commands::update_voice_preview_volume,
            #[cfg(target_os = "android")]
            app::commands::stop_voice_preview,
            app::commands::trigger_ceremony_now,
            app::commands::finish_ceremony_now,
            app::commands::stop_test_ceremony,
            app::commands::get_log_contents,
            app::commands::check_for_updates,
            app::commands::install_update,
            app::commands::export_settings,
            app::commands::import_settings,
            app::commands::get_settings,
            app::commands::get_platform,
            app::commands::get_initial_state,
            app::commands::save_settings,
            app::commands::reset_settings,
            app::commands::set_last_shown_nearby_date,
            app::commands::get_personal_dates,
            app::commands::save_personal_dates,
            app::commands::discover_devices,
            app::commands::send_settings_to_device,
            app::commands::get_pending_settings_offer,
            app::commands::dismiss_pending_settings_offer,
            app::commands::get_receiving_settings_enabled,
            app::commands::get_receiving_pairing_code,
            app::commands::set_receiving_settings_enabled,
            app::apng::decode_apng_frames,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Minute of Silence");
}
