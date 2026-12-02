use std::sync::{LazyLock, Mutex, mpsc};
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
    snapshot_hook: Option<(mpsc::Sender<()>, mpsc::Receiver<()>)>,
}

static HARNESS: LazyLock<Mutex<Harness>> = LazyLock::new(|| {
    Mutex::new(Harness {
        settings: Settings::default(),
        gain: 0.0,
        commands: Vec::new(),
        snapshot_hook: None,
    })
});

mod core {
    pub mod settings {
        pub fn read_store_settings(
            _path: &std::path::Path,
        ) -> crate::error::Result<crate::Settings> {
            let (settings, hook) = {
                let mut harness = crate::HARNESS.lock().expect("audio harness");
                (harness.settings.clone(), harness.snapshot_hook.take())
            };
            if let Some((snapshot_taken, resume)) = hook {
                snapshot_taken.send(()).expect("notify snapshot reader");
                resume
                    .recv_timeout(std::time::Duration::from_secs(5))
                    .expect("resume settings read");
            }
            Ok(settings)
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
        let response = {
            let mut harness = crate::HARNESS.lock().expect("audio harness");
            harness.commands.push(command.to_string());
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
                "stopAudio" => serde_json::Value::Null,
                _ => panic!("unexpected audio command: {command}"),
            }
        };
        Ok(serde_json::from_value(response)?)
    }
}

#[test]
fn saved_gain_cannot_be_overwritten_by_an_in_flight_enqueue() {
    let (snapshot_taken, snapshot_ready) = mpsc::channel();
    let (resume, resume_read) = mpsc::channel();
    let updated = Settings {
        headphone_volume_enabled: true,
        headphone_volume: 14,
        ..Settings::default()
    };
    {
        let mut harness = HARNESS.lock().expect("audio harness");
        harness.settings = Settings {
            headphone_volume: 50,
            ..updated.clone()
        };
        harness.snapshot_hook = Some((snapshot_taken, resume_read));
    }

    let enqueue = std::thread::spawn(|| audio::enqueue("recording.ogg", 0.8));
    snapshot_ready
        .recv_timeout(Duration::from_secs(5))
        .expect("enqueue captured its old settings");
    HARNESS.lock().expect("audio harness").settings = updated.clone();

    let (update_started, update_ready) = mpsc::channel();
    let (update_finished, update_done) = mpsc::channel();
    let update = std::thread::spawn(move || {
        update_started.send(()).expect("notify update start");
        let result = audio::update_volume(&updated);
        update_finished.send(()).expect("notify update completion");
        result
    });
    update_ready
        .recv_timeout(Duration::from_secs(5))
        .expect("update thread started");
    let update_overtook_enqueue = update_done.recv_timeout(Duration::from_millis(100)).is_ok();
    resume.send(()).expect("resume enqueue");
    enqueue.join().expect("enqueue thread").expect("enqueue");
    update
        .join()
        .expect("update thread")
        .expect("volume update");

    assert!(
        !update_overtook_enqueue,
        "update bypassed the settings read"
    );
    let harness = HARNESS.lock().expect("audio harness");
    assert_eq!(harness.commands, ["enqueueAudio", "updateAudioVolume"]);
    assert!((harness.gain - 0.14).abs() < 0.0001);
    drop(harness);

    assert!(audio::is_idle().expect("idle response"));
    assert_eq!(
        audio::duration("recording.ogg").expect("duration"),
        Duration::from_secs(1)
    );
    audio::stop().expect("stop response");
}
