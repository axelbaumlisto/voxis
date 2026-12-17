//! Config-related Tauri commands.

use crate::config::AppConfig;
use crate::error::{command_error_from_message, BoxedIntoCommandError, ErrorPayload};
use crate::storage::AppPaths;
use crate::{HotkeyState, OrchestratorState};
use tauri::{AppHandle, Emitter, State};

use super::get_factory;

/// Get the current app configuration.
#[tauri::command]
#[specta::specta]
pub fn get_config(paths: State<AppPaths>) -> Result<AppConfig, String> {
    get_factory(&paths).config().load().cmd_err()
}

/// Save the app configuration.
/// SRP: Uses ConfigChangeHandler trait for change detection and response.
#[tauri::command]
#[specta::specta]
pub async fn save_config(
    mut config: AppConfig,
    paths: State<'_, AppPaths>,
    hotkey_state: State<'_, HotkeyState>,
    orchestrator_state: State<'_, OrchestratorState>,
    app: AppHandle,
) -> Result<(), String> {
    use crate::config::{apply_config_changes, HotkeyChangeHandler, OverlayChangeHandler};

    tracing::info!("save_config called, hotkey: {}", config.hotkey);

    let factory = get_factory(&paths);
    let old_config = factory.config().load().unwrap_or_default();

    // Picking a preset overlay position (or margin) from Settings clears any
    // user-dragged custom position, so the preset actually takes effect
    // instead of being silently overridden by the stale drag coordinates.
    if config.overlay.position != old_config.overlay.position
        || config.overlay.margin != old_config.overlay.margin
    {
        config.overlay.custom_x = None;
        config.overlay.custom_y = None;
    }

    // Validate before saving
    let errors = crate::config::validate_config(&config);
    if !errors.is_empty() {
        let detail: Vec<String> = errors.iter().map(|e| e.wire_detail()).collect();
        return Err(ErrorPayload::new("config_validation", detail.join("; ")).to_command_error());
    }

    factory.config().save(&config).cmd_err()?;

    // Apply config change handlers (SRP: each handler handles one type of change)
    let handlers: &[&dyn crate::config::ConfigChangeHandler] =
        &[&HotkeyChangeHandler, &OverlayChangeHandler];
    apply_config_changes(
        handlers,
        &app,
        hotkey_state.inner(),
        orchestrator_state.inner(),
        &old_config,
        &config,
    )
    .await
    .map_err(|e| command_error_from_message(&e))?;

    // Emit config-changed event for UI updates
    if let Err(e) = app.emit("config-changed", ()) {
        tracing::warn!("Failed to emit config-changed: {}", e);
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    #[allow(unused_imports)]
    use super::*;
    use crate::config::AppConfig;
    use crate::storage::test_utils::create_temp_paths;

    #[test]
    fn test_get_config_returns_default_when_no_storage() {
        let (_temp_dir, paths) = create_temp_paths();
        // Access the storage directly since get_config requires State
        let factory = crate::storage::StorageFactory::new(paths);
        let config = factory.config().load().unwrap();
        assert_eq!(config, AppConfig::default());
    }

    #[test]
    fn test_config_save_and_load_roundtrip() {
        let (_temp_dir, paths) = create_temp_paths();
        let factory = crate::storage::StorageFactory::new(paths);

        let config = AppConfig {
            api_key: "test-api-key".to_string(),
            hotkey: "f12".to_string(),
            ..AppConfig::default()
        };

        factory.config().save(&config).unwrap();
        let loaded = factory.config().load().unwrap();

        assert_eq!(loaded.api_key, "test-api-key");
        assert_eq!(loaded.hotkey, "f12");
    }

    #[test]
    fn test_config_validates_hotkey() {
        let config = AppConfig {
            hotkey: "invalid_key_combo".to_string(),
            ..Default::default()
        };

        let errors = crate::config::validate_config(&config);
        assert!(
            !errors.is_empty(),
            "Invalid hotkey should produce validation errors"
        );
    }

    #[test]
    fn test_config_default_values() {
        let config = AppConfig::default();
        assert_eq!(config.hotkey, "ctrl_r");
        assert!(config.notifications);
        assert!(config.auto_type);
    }

    #[test]
    fn test_config_validates_valid_hotkey() {
        let config = AppConfig {
            hotkey: "ctrl_r".to_string(),
            ..Default::default()
        };

        let errors = crate::config::validate_config(&config);
        assert!(errors.is_empty(), "Valid hotkey should pass validation");
    }

    /// Save validation contract: corrupt/inert fields from an old config.db
    /// must not block saving the rest of the config.
    #[test]
    #[allow(clippy::field_reassign_with_default)]
    fn test_save_validation_ignores_corrupt_inert_fields() {
        let mut config = AppConfig::default();
        config.backend = "bogus".to_string();
        config.history_days = 0;
        config.overlay.size = "huge".to_string();
        config.typing_delay = 9_999;

        let errors = crate::config::validate_config(&config);
        assert!(
            errors.is_empty(),
            "inert/hidden fields must not block Save: {errors:?}"
        );
    }

    #[test]
    fn test_save_validation_rejects_preserve_limit_zero() {
        let config = AppConfig {
            retention_period: "preserve_limit".to_string(),
            retention_limit: 0,
            ..Default::default()
        };

        let errors = crate::config::validate_config(&config);
        assert_eq!(errors.len(), 1, "expected 1 error, got {errors:?}");
        assert_eq!(errors[0].field, "retention_limit");
    }
}
