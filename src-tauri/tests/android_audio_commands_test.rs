use std::sync::{LazyLock, Mutex, TryLockError};
use std::time::Duration;

use khvylyna_core::Settings;

mod error {
    pub use minute_of_silence_lib::{AppError, Result};
}

#[path = "../src/platform/android/audio.rs"]
mod audio;

struct Harness {
    settings: Settings,
    gain: f64,
    commands: Vec<String>,
    settings_reads: usize,
    last_payload: serde_json::Value,
}

static HARNESS: LazyLock<Mutex<Harness>> = LazyLock::new(|| {
    Mutex::new(Harness {
        settings: Settings::default(),
        gain: 0.0,
        commands: Vec::new(),
        settings_reads: 0,
        last_payload: serde_json::Value::Null,
    })
});

fn assert_volume_lock_held() {
    assert!(
        matches!(
            audio::VOLUME_COMMAND_LOCK.try_lock(),
            Err(TryLockError::WouldBlock)
        ),
        "settings reads and volume commands must hold the same mutex"
    );
}

mod core {
    pub mod settings {
        pub fn read_store_settings(
            _path: &std::path::Path,
        ) -> crate::error::Result<crate::Settings> {
            crate::assert_volume_lock_held();
            let mut harness = crate::HARNESS.lock().expect("audio harness");
            harness.settings_reads += 1;
            Ok(harness.settings.clone())
        }
    }
}

mod device {
    use serde::{Serialize, de::DeserializeOwned};

    pub fn data_dir() -> Option<&'static std::path::Path> {
        Some(std::path::Path::new("."))
    }

    pub fn call<Response: DeserializeOwned>(
        command: &str,
        payload: impl Serialize,
    ) -> crate::error::Result<Response> {
        let payload = serde_json::to_value(payload)?;
        if matches!(
            command,
            "enqueueAudio"
                | "updateAudioVolume"
                | "stopAudio"
                | "beginAudioCeremony"
                | "endAudioCeremony"
        ) {
            crate::assert_volume_lock_held();
        }
        let response = {
            let mut harness = crate::HARNESS.lock().expect("audio harness");
            harness.commands.push(command.to_string());
            harness.last_payload = payload.clone();
            match command {
                "enqueueAudio" | "updateAudioVolume" => {
                    harness.gain = payload["headphoneVolume"]
                        .as_f64()
                        .or_else(|| payload["volume"].as_f64())
                        .expect("player gain");
                    serde_json::Value::Null
                }
                "isAudioIdle" => serde_json::json!({ "idle": true }),
                "getAudioDuration" => serde_json::json!({ "durationMs": 1000 }),
                "suspendVoicePreviews"
                | "stopAudio"
                | "beginAudioCeremony"
                | "endAudioCeremony" => serde_json::Value::Null,
                _ => panic!("unexpected audio command: {command}"),
            }
        };
        Ok(serde_json::from_value(response)?)
    }
}

#[test]
fn settings_reads_and_native_volume_commands_hold_the_same_lock() {
    let updated = Settings {
        headphone_volume_enabled: true,
        headphone_volume: 14,
        volume_priority: true,
        ..Settings::default()
    };
    {
        let mut harness = HARNESS.lock().expect("audio harness");
        harness.settings = Settings {
            headphone_volume: 50,
            volume_priority: false,
            ..updated.clone()
        };
    }

    audio::enqueue("recording.ogg", 0.8, 1).expect("enqueue old settings");
    assert!(audio::VOLUME_COMMAND_LOCK.try_lock().is_ok());
    assert!((HARNESS.lock().expect("audio harness").gain - 0.5).abs() < 0.0001);
    {
        let harness = HARNESS.lock().expect("audio harness");
        assert_eq!(harness.last_payload["volumePriority"], false);
        assert_eq!(harness.last_payload["generation"], "1");
    }
    HARNESS.lock().expect("audio harness").settings = updated.clone();
    audio::update_volume(&updated).expect("volume update");
    assert_eq!(
        HARNESS.lock().expect("audio harness").last_payload["volumePriority"],
        true
    );
    assert!(audio::VOLUME_COMMAND_LOCK.try_lock().is_ok());
    audio::enqueue("next-recording.ogg", 0.8, 1).expect("enqueue saved settings");
    assert_eq!(
        HARNESS.lock().expect("audio harness").last_payload["volumePriority"],
        true
    );
    assert!(audio::VOLUME_COMMAND_LOCK.try_lock().is_ok());
    let harness = HARNESS.lock().expect("audio harness");
    assert_eq!(
        harness.commands,
        ["enqueueAudio", "updateAudioVolume", "enqueueAudio"]
    );
    assert_eq!(harness.settings_reads, 2);
    assert!((harness.gain - 0.14).abs() < 0.0001);
    drop(harness);

    assert!(audio::is_idle().expect("idle response"));
    assert_eq!(
        audio::duration("recording.ogg").expect("duration"),
        Duration::from_secs(1)
    );
    audio::stop(2).expect("stop response");
    assert_eq!(
        HARNESS.lock().expect("audio harness").last_payload["generation"],
        "2"
    );
    audio::suspend_previews(1).expect("suspend previews during setup");
    {
        let harness = HARNESS.lock().expect("audio harness");
        assert_eq!(
            harness.commands.last().map(String::as_str),
            Some("suspendVoicePreviews")
        );
        assert_eq!(
            harness.last_payload,
            serde_json::json!({ "ceremonyId": "1" })
        );
    }
    audio::begin_ceremony(1, 2).expect("begin response");
    {
        let harness = HARNESS.lock().expect("audio harness");
        assert_eq!(harness.last_payload["ceremonyId"], "1");
        assert_eq!(harness.last_payload["generation"], "2");
    }
    audio::end_ceremony(1).expect("end response");
    assert_eq!(
        HARNESS.lock().expect("audio harness").last_payload["ceremonyId"],
        "1"
    );
}
