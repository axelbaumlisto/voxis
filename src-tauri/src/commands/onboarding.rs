//! Tauri commands for the first-run onboarding flow (#10).
//!
//! The onboarding flow only needs three tiny operations:
//!   is_first_run()                  -> bool
//!   mark_first_run_complete()       -> ()
//!   onboarding_probe_capture()      -> () (real default-input capture probe)
//!
//! `is_first_run` / `mark_first_run_complete` touch only the
//! `first_run_completed` bool; the probe opens the default cpal input device
//! and reports a typed `ErrorPayload` on failure so the wizard can show the
//! same no-device / permission copy as Settings.

use crate::error::{BoxedIntoCommandError, ErrorPayload};
use crate::storage::AppPaths;
use cpal::traits::DeviceTrait;
use tauri::State;

use super::get_factory;

#[tauri::command]
#[specta::specta]
pub fn is_first_run(paths: State<AppPaths>) -> Result<bool, String> {
    let config = get_factory(&paths).config().load().cmd_err()?;
    Ok(!config.first_run_completed)
}

#[tauri::command]
#[specta::specta]
pub fn mark_first_run_complete(paths: State<AppPaths>) -> Result<(), String> {
    let factory = get_factory(&paths);
    let mut config = factory.config().load().cmd_err()?;
    config.first_run_completed = true;
    factory.config().save(&config).cmd_err()?;
    Ok(())
}

/// Real capture probe for the onboarding "Test microphone" button.
///
/// Opens the system default input device (via cpal) and confirms it exposes a
/// default input configuration. Returns the same structured `{ code, detail }`
/// error as every other command (T2): no device / unusable device maps to
/// `no_audio_device`, denied permission to `microphone_permission`.
#[tauri::command]
#[specta::specta]
pub fn onboarding_probe_capture() -> Result<(), String> {
    crate::commands::recording::check_microphone_permission()?;
    probe_default_capture().map_err(probe_error_to_command)
}

/// Open the default input device and check its default input config.
/// Extracted so the failure mapping is unit-testable without audio hardware.
fn probe_default_capture() -> Result<(), crate::audio::AudioError> {
    let device = crate::audio::get_device("default")?;
    device.default_input_config().map_err(|e| {
        crate::audio::AudioError::ConfigError(format!("Failed to get default input config: {e}"))
    })?;
    Ok(())
}

/// Map an audio probe error to the shared structured `{ code, detail }` string.
fn probe_error_to_command(error: crate::audio::AudioError) -> String {
    ErrorPayload::from_message(&error.to_string()).to_command_error()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::AudioError;

    fn decode(s: &str) -> ErrorPayload {
        serde_json::from_str(s).expect("probe error must be structured JSON")
    }

    #[test]
    fn test_onboarding_probe_maps_no_input_devices_to_no_audio_device() {
        let payload = decode(&probe_error_to_command(AudioError::NoInputDevices));
        assert_eq!(payload.code, "no_audio_device");
        assert!(!payload.detail.to_lowercase().contains("permission"));
    }

    #[test]
    fn test_onboarding_probe_maps_default_config_error_to_no_audio_device() {
        let payload = decode(&probe_error_to_command(AudioError::ConfigError(
            "Failed to get default input config: device busy".into(),
        )));
        assert_eq!(payload.code, "no_audio_device");
    }

    #[test]
    fn test_onboarding_probe_maps_permission_error() {
        let payload = decode(&probe_error_to_command(AudioError::ConfigError(
            "Microphone permission required. Please grant access in System Settings.".into(),
        )));
        assert_eq!(payload.code, "microphone_permission");
    }
}
