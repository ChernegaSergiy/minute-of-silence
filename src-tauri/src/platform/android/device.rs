//! JNI transport for Android ceremony operations that do not require Tauri.

use crate::error::{AppError, Result};
use jni::errors::ThrowRuntimeExAndDefault;
use jni::objects::{JObject, JString};
use jni::refs::Global;
use jni::strings::JNIString;
use jni::vm::JavaVM;
use jni::{Env, EnvUnowned, JValue, jni_sig, jni_str};
use serde::{Serialize, de::DeserializeOwned};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

struct Device {
    jvm: JavaVM,
    host: Global<JObject<'static>>,
    data_dir: PathBuf,
    language: String,
}

static DEVICE: OnceLock<Device> = OnceLock::new();

fn connect(
    env: &mut Env<'_>,
    host: &JObject<'_>,
    directory: &JString<'_>,
    language: &JString<'_>,
) -> jni::errors::Result<()> {
    if DEVICE.get().is_none() {
        let directory = directory.try_to_string(env)?;
        let language = language.try_to_string(env)?;
        let _ = DEVICE.set(Device {
            jvm: env.get_java_vm()?,
            host: env.new_global_ref(host)?,
            data_dir: PathBuf::from(directory),
            language,
        });
    }
    Ok(())
}

#[unsafe(no_mangle)]
extern "system" fn Java_ua_pp_khvylyna_MinuteOfSilence_CeremonyDevice_connectNative(
    mut env: EnvUnowned<'_>,
    host: JObject<'_>,
    directory: JString<'_>,
    language: JString<'_>,
) {
    env.with_env(|env| -> jni::errors::Result<()> {
        if let Err(error) = connect(env, &host, &directory, &language) {
            env.throw_new(
                jni_str!("java/lang/IllegalStateException"),
                JNIString::new(error.to_string()),
            )?;
        }
        Ok(())
    })
    .resolve::<ThrowRuntimeExAndDefault>();
}

pub(super) fn data_dir() -> Option<&'static Path> {
    DEVICE.get().map(|device| device.data_dir.as_path())
}

pub(super) fn language() -> Option<&'static str> {
    DEVICE.get().map(|device| device.language.as_str())
}

/// Invokes a native operation on the application-scoped Android host.
pub fn call<T: DeserializeOwned>(command: &str, payload: impl Serialize) -> Result<T> {
    let device = DEVICE
        .get()
        .ok_or_else(|| AppError::Platform("Android ceremony device is not connected".into()))?;
    let failure =
        |error| AppError::Platform(format!("Android command `{command}` failed: {error}"));
    let payload = serde_json::to_string(&payload)?;
    let response =
        device
            .jvm
            .attach_current_thread_for_scope(|env| -> jni::errors::Result<String> {
                let command = env.new_string(command)?;
                let payload = env.new_string(payload)?;
                let response = env
                    .call_method(
                        device.host.as_obj(),
                        jni_str!("callFromNative"),
                        jni_sig!("(Ljava/lang/String;Ljava/lang/String;)Ljava/lang/String;"),
                        &[JValue::Object(&command), JValue::Object(&payload)],
                    )?
                    .l()?;
                let response = JString::cast_local(env, response)?;
                response.try_to_string(env)
            });
    Ok(serde_json::from_str(&response.map_err(failure)?)?)
}
