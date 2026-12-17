//! Config validation (from Python soupawhisper/config.py).
//!
//! DRY: Uses helper functions for common validation patterns.

use super::{
    AppConfig, COMBO_KEYS, VALID_LANGUAGES, VALID_LEARNING_MODES, VALID_MODIFIERS,
    VALID_OVERLAY_POSITIONS, VALID_PASTE_SHORTCUTS, VALID_SINGLE_HOTKEYS,
};

/// Valid history-retention policies (see `history_sqlite::cleanup_by_retention`).
pub const VALID_RETENTION_PERIODS: &[&str] =
    &["never", "preserve_limit", "days_3", "weeks_2", "months_3"];

// =============================================================================
// DRY Validation Helpers
// =============================================================================

/// Validate that a value is within a valid choices list.
/// Returns Some(ValidationError) if invalid, None if valid.
fn validate_choice(field: &str, value: &str, choices: &[&str]) -> Option<ValidationError> {
    (!choices.contains(&value)).then(|| ValidationError {
        field: field.into(),
        message: format!("Invalid {} '{}'", field, value),
    })
}

/// Validate that a value is within a range (min..=max).
/// Generic over numeric types so signed fields (`overlay.margin`) and
/// unsigned ones share the same error shape.
/// Returns Some(ValidationError) if invalid, None if valid.
fn validate_range<T>(field: &str, value: T, min: T, max: T) -> Option<ValidationError>
where
    T: PartialOrd + Copy + std::fmt::Display,
{
    (value < min || value > max).then(|| ValidationError {
        field: field.into(),
        message: format!("{} must be {}-{}, got {}", field, min, max, value),
    })
}

/// Validate that a value does not exceed a maximum.
/// Returns Some(ValidationError) if invalid, None if valid.
fn validate_max(field: &str, value: u32, max: u32) -> Option<ValidationError> {
    (value > max).then(|| ValidationError {
        field: field.into(),
        message: format!("{} must be 0-{}, got {}", field, max, value),
    })
}

/// Validate that a value is either `0` (a sentinel meaning "disabled") or
/// within a range (min..=max). DRY: `validate_range` has no "0 = exempt"
/// shape, and the recording-guard fields (`silence_timeout_ms`,
/// `max_recording_ms`) both need it — one helper instead of duplicating
/// the exemption check at each call site.
/// Returns Some(ValidationError) if invalid, None if valid.
fn validate_zero_or_range(field: &str, value: u32, min: u32, max: u32) -> Option<ValidationError> {
    (value != 0 && (value < min || value > max)).then(|| ValidationError {
        field: field.into(),
        message: format!(
            "{} must be 0 (disabled) or {}-{}, got {}",
            field, min, max, value
        ),
    })
}

/// Validate the optional custom transcription endpoint URL.
/// `None` / blank means "use the default Groq endpoint" and is valid;
/// otherwise it must parse as an absolute http(s) URL with a host
/// (parity with `SettingsPage.tsx::isApiUrlOverrideValid`).
fn validate_api_url_override(value: Option<&str>) -> Option<ValidationError> {
    let raw = value?;
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let valid = reqwest::Url::parse(trimmed)
        .map(|url| matches!(url.scheme(), "http" | "https") && url.host_str().is_some())
        .unwrap_or(false);
    (!valid).then(|| ValidationError {
        field: "api_url_override".into(),
        message: format!("Invalid api_url_override '{}': must be an http:// or https:// URL", raw),
    })
}

/// Validate the comma-separated paste-shortcut list against the known choices.
/// A list must contain at least one non-empty token and every token must be
/// one of `VALID_PASTE_SHORTCUTS`.
fn validate_paste_shortcuts(value: &str) -> Option<ValidationError> {
    let mut tokens = value.split(',').map(str::trim).filter(|s| !s.is_empty()).peekable();
    if tokens.peek().is_none() {
        return Some(ValidationError {
            field: "paste_shortcuts".into(),
            message: "paste_shortcuts must list at least one shortcut".into(),
        });
    }
    tokens.find_map(|token| validate_choice("paste_shortcuts", token, VALID_PASTE_SHORTCUTS))
}

/// Normalize legacy / unsafe persisted config values in place.
///
/// Called at the end of `ConfigSqliteStorage::load()` so every load path
/// (`get_config`, setup, `mark_first_run_complete`) sees the safe shape.
/// Legacy `retention_period = preserve_limit` with `retention_limit = 0`
/// used to wipe all history on startup; sanitize it to `never` (the limit
/// value is preserved for the UI/next save).
pub fn normalize_config(config: &mut AppConfig) {
    if config.retention_period == "preserve_limit" && config.retention_limit == 0 {
        config.retention_period = "never".to_string();
    }
}

/// Check if hotkey string is valid.
///
/// Supports:
/// - Single keys: "ctrl_r", "f12", "space"
/// - Combo keys: "ctrl+a", "alt+1", "shift+f1"
pub fn is_valid_hotkey(hotkey: &str) -> bool {
    // Check if it's a valid single hotkey
    if VALID_SINGLE_HOTKEYS.contains(&hotkey) {
        return true;
    }

    // Check for combo hotkey (modifier+key)
    if let Some((modifier, key)) = hotkey.split_once('+') {
        if !VALID_MODIFIERS.contains(&modifier) {
            return false;
        }
        // Key can be a single char or a valid single hotkey
        if key.len() == 1 && COMBO_KEYS.contains(key) {
            return true;
        }
        if VALID_SINGLE_HOTKEYS.contains(&key) {
            return true;
        }
    }

    false
}

/// Validation error for config.
#[derive(Debug, Clone, PartialEq)]
pub struct ValidationError {
    pub field: String,
    pub message: String,
}

impl ValidationError {
    /// Internal-safe wire detail (`field: message`) for the structured error
    /// payload. Validation messages are authored by us (never raw serde/OS).
    pub fn wire_detail(&self) -> String {
        format!("{}: {}", self.field, self.message)
    }
}

impl std::fmt::Display for ValidationError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.field, self.message)
    }
}

/// Validate configuration values.
///
/// Returns list of validation errors (empty if valid).
/// DRY: Uses validate_choice, validate_range, validate_max helpers.
pub fn validate_config(config: &AppConfig) -> Vec<ValidationError> {
    let mut errors = Vec::new();

    // Choice validations. Deliberately NOT validating inert/hidden fields
    // (`backend`, `overlay.size`, `typing_delay`, `history_days`): a corrupt
    // value there must never block Save of the rest of the config.
    errors.extend(validate_choice(
        "language",
        &config.language,
        VALID_LANGUAGES,
    ));
    errors.extend(validate_choice(
        "dictionary.learning_mode",
        &config.dictionary.learning_mode,
        VALID_LEARNING_MODES,
    ));
    errors.extend(validate_choice(
        "overlay.position",
        &config.overlay.position,
        VALID_OVERLAY_POSITIONS,
    ));
    errors.extend(validate_choice(
        "retention_period",
        &config.retention_period,
        VALID_RETENTION_PERIODS,
    ));

    // Range validations
    errors.extend(validate_range(
        "dictionary.learning_threshold",
        config.dictionary.learning_threshold,
        1,
        100,
    ));
    errors.extend(validate_max("hotkey_hold_ms", config.hotkey_hold_ms, 1000));
    errors.extend(validate_range("overlay.margin", config.overlay.margin, -1000, 1000));
    errors.extend(validate_max("vad.onset_frames", config.vad.onset_frames, 100));
    errors.extend(validate_max("vad.hangover_frames", config.vad.hangover_frames, 100));
    errors.extend(validate_max("vad.prefill_frames", config.vad.prefill_frames, 100));

    // Cross-field retention: `preserve_limit` requires at least one entry;
    // 0 would otherwise be a silent wipe (also guarded in cleanup).
    if config.retention_period == "preserve_limit" && config.retention_limit == 0 {
        errors.push(ValidationError {
            field: "retention_limit".into(),
            message: "retention_limit must be at least 1 when retention_period is preserve_limit"
                .into(),
        });
    }

    // Paste shortcuts / custom endpoint URL
    errors.extend(validate_paste_shortcuts(&config.paste_shortcuts));
    errors.extend(validate_api_url_override(config.api_url_override.as_deref()));

    // Recording guard (Layer 5): 0 = disabled, else must be in range.
    errors.extend(validate_zero_or_range(
        "silence_timeout_ms",
        config.silence_timeout_ms,
        5_000,
        300_000,
    ));
    errors.extend(validate_zero_or_range(
        "max_recording_ms",
        config.max_recording_ms,
        10_000,
        super::MAX_RECORDING_MS_CEILING,
    ));
    errors.extend(validate_max("min_recording_ms", config.min_recording_ms, 10_000));

    // Hotkey validation (custom logic)
    if !is_valid_hotkey(&config.hotkey) {
        errors.push(ValidationError {
            field: "hotkey".into(),
            message: format!("Invalid hotkey '{}'", config.hotkey),
        });
    }

    errors
}

#[cfg(test)]
mod tests {
    use super::*;

    // =========================================================================
    // Hotkey validation tests
    // =========================================================================

    #[test]
    fn test_valid_single_hotkeys() {
        assert!(is_valid_hotkey("ctrl_r"));
        assert!(is_valid_hotkey("ctrl_l"));
        assert!(is_valid_hotkey("alt_r"));
        assert!(is_valid_hotkey("f12"));
        assert!(is_valid_hotkey("f1"));
        assert!(is_valid_hotkey("space"));
        assert!(is_valid_hotkey("escape"));
    }

    #[test]
    fn test_valid_combo_hotkeys() {
        assert!(is_valid_hotkey("ctrl+a"));
        assert!(is_valid_hotkey("alt+1"));
        assert!(is_valid_hotkey("shift+z"));
        assert!(is_valid_hotkey("super+q"));
        assert!(is_valid_hotkey("ctrl+f1"));
        assert!(is_valid_hotkey("alt+space"));
    }

    #[test]
    fn test_invalid_hotkeys() {
        assert!(!is_valid_hotkey(""));
        assert!(!is_valid_hotkey("invalid"));
        assert!(!is_valid_hotkey("ctrl+")); // missing key
        assert!(!is_valid_hotkey("+a")); // missing modifier
        assert!(!is_valid_hotkey("win+a")); // invalid modifier
        assert!(!is_valid_hotkey("ctrl+!")); // invalid combo key
    }

    // =========================================================================
    // Config validation tests
    // =========================================================================

    #[test]
    fn test_valid_config() {
        let config = AppConfig::default();
        let errors = validate_config(&config);
        assert!(
            errors.is_empty(),
            "Default config should be valid: {:?}",
            errors
        );
    }

    /// DRY helper: build a config with one invalid field via a mutator,
    /// validate, and assert exactly one error on the expected field.
    fn assert_single_error<F: FnOnce(&mut AppConfig)>(mutator: F, expected_field: &str) {
        let mut config = AppConfig::default();
        mutator(&mut config);
        let errors = validate_config(&config);
        assert_eq!(errors.len(), 1, "expected 1 error, got {:?}", errors);
        assert_eq!(errors[0].field, expected_field);
    }

    #[test]
    fn test_invalid_language() {
        assert_single_error(|c| c.language = "invalid".into(), "language");
    }

    #[test]
    fn test_invalid_hotkey_config() {
        assert_single_error(|c| c.hotkey = "invalid_key".into(), "hotkey");
    }

    #[test]
    fn test_invalid_overlay_position() {
        assert_single_error(
            |c| c.overlay.position = "invalid".into(),
            "overlay.position",
        );
    }

    #[test]
    fn test_legacy_overlay_values_stay_valid() {
        // Old profiles carry `bottom_left` / `default`; both remain valid.
        let config = AppConfig {
            overlay: super::super::OverlayConfig {
                position: "bottom_left".into(),
                theme: "default".into(),
                ..AppConfig::default().overlay
            },
            ..AppConfig::default()
        };
        assert!(
            validate_config(&config).is_empty(),
            "legacy overlay values must stay valid"
        );
    }

    #[test]
    fn test_inert_fields_are_not_validated() {
        // Corrupt values in hidden/inert fields must not block Save.
        let config = AppConfig {
            backend: "bogus".into(),
            history_days: 0,
            typing_delay: 9_999,
            overlay: super::super::OverlayConfig {
                size: "huge".into(),
                ..AppConfig::default().overlay
            },
            ..AppConfig::default()
        };
        assert!(
            validate_config(&config).is_empty(),
            "inert/hidden fields must not produce validation errors"
        );
    }

    #[test]
    fn test_multiple_errors() {
        let config = AppConfig {
            language: "invalid".into(),
            dictionary: super::super::DictionaryConfig {
                learning_mode: "invalid".into(),
                ..AppConfig::default().dictionary
            },
            hotkey: "invalid".into(),
            ..AppConfig::default()
        };
        let errors = validate_config(&config);
        assert_eq!(errors.len(), 3);
    }

    // =========================================================================
    // Retention validation + normalization
    // =========================================================================

    #[test]
    fn test_invalid_retention_period() {
        assert_single_error(
            |c| c.retention_period = "forever".into(),
            "retention_period",
        );
    }

    #[test]
    fn test_preserve_limit_zero_rejected() {
        assert_single_error(
            |c| {
                c.retention_period = "preserve_limit".into();
                c.retention_limit = 0;
            },
            "retention_limit",
        );
    }

    #[test]
    fn test_preserve_limit_one_is_valid() {
        let config = AppConfig {
            retention_period: "preserve_limit".into(),
            retention_limit: 1,
            ..AppConfig::default()
        };
        assert!(validate_config(&config).is_empty());
    }

    #[test]
    fn test_zero_limit_is_valid_for_non_preserve_policies() {
        for policy in ["never", "days_3", "weeks_2", "months_3"] {
            let config = AppConfig {
                retention_period: policy.into(),
                retention_limit: 0,
                ..AppConfig::default()
            };
            assert!(
                validate_config(&config).is_empty(),
                "limit 0 must stay valid under '{policy}'"
            );
        }
    }

    #[test]
    fn test_normalize_preserve_limit_zero_to_never_keeps_limit() {
        let mut config = AppConfig {
            retention_period: "preserve_limit".into(),
            retention_limit: 0,
            ..AppConfig::default()
        };
        normalize_config(&mut config);
        assert_eq!(config.retention_period, "never");
        assert_eq!(config.retention_limit, 0, "limit is preserved for the UI");
        assert!(validate_config(&config).is_empty());
    }

    #[test]
    fn test_normalize_leaves_valid_configs_unchanged() {
        let mut config = AppConfig {
            retention_period: "preserve_limit".into(),
            retention_limit: 5,
            ..AppConfig::default()
        };
        let before = config.clone();
        normalize_config(&mut config);
        assert_eq!(config, before);
    }

    // =========================================================================
    // Range / enum validation for newly covered fields
    // =========================================================================

    #[test]
    fn test_overlay_margin_range() {
        for (margin, valid) in [(-1000, true), (0, true), (1000, true), (-1001, false), (1001, false)] {
            let config = AppConfig {
                overlay: super::super::OverlayConfig {
                    margin,
                    ..AppConfig::default().overlay
                },
                ..AppConfig::default()
            };
            let errors = validate_config(&config);
            if valid {
                assert!(errors.is_empty(), "margin {margin} should be valid: {errors:?}");
            } else {
                assert_eq!(errors.len(), 1, "margin {margin} should fail: {errors:?}");
                assert_eq!(errors[0].field, "overlay.margin");
            }
        }
    }

    #[test]
    fn test_hotkey_hold_ms_range() {
        let errors = validate_config(&AppConfig {
            hotkey_hold_ms: 0,
            ..AppConfig::default()
        });
        assert!(errors.is_empty(), "0 = no debounce must be valid: {errors:?}");

        let errors = validate_config(&AppConfig {
            hotkey_hold_ms: 1000,
            ..AppConfig::default()
        });
        assert!(errors.is_empty(), "upper edge must be valid: {errors:?}");

        assert_single_error(|c| c.hotkey_hold_ms = 1001, "hotkey_hold_ms");
    }

    #[test]
    fn test_vad_frame_ranges() {
        assert_single_error(|c| c.vad.onset_frames = 101, "vad.onset_frames");
        assert_single_error(|c| c.vad.hangover_frames = 101, "vad.hangover_frames");
        assert_single_error(|c| c.vad.prefill_frames = 101, "vad.prefill_frames");

        let config = AppConfig {
            vad: super::super::VadConfig {
                onset_frames: 0,
                hangover_frames: 100,
                prefill_frames: 100,
                ..AppConfig::default().vad
            },
            ..AppConfig::default()
        };
        assert!(validate_config(&config).is_empty());
    }

    #[test]
    fn test_paste_shortcuts_validation() {
        for valid in ["ctrl_shift_v", "ctrl_shift_v,shift_insert", "ctrl_v, shift_insert"] {
            let config = AppConfig {
                paste_shortcuts: valid.into(),
                ..AppConfig::default()
            };
            assert!(
                validate_config(&config).is_empty(),
                "'{valid}' should be valid"
            );
        }

        for invalid in ["", "bogus", "ctrl_shift_v,bogus"] {
            let errors = validate_config(&AppConfig {
                paste_shortcuts: invalid.into(),
                ..AppConfig::default()
            });
            assert_eq!(errors.len(), 1, "'{invalid}' should fail: {errors:?}");
            assert_eq!(errors[0].field, "paste_shortcuts");
        }
    }

    #[test]
    fn test_api_url_override_validation() {
        for valid in [
            None,
            Some(""),
            Some("   "),
            Some("http://localhost:8000/v1/audio/transcriptions"),
            Some("https://example.com/api"),
        ] {
            let config = AppConfig {
                api_url_override: valid.map(str::to_string),
                ..AppConfig::default()
            };
            assert!(
                validate_config(&config).is_empty(),
                "{valid:?} should be valid"
            );
        }

        for invalid in ["not a url", "ftp://example.com", "example.com", "https://"] {
            let errors = validate_config(&AppConfig {
                api_url_override: Some(invalid.into()),
                ..AppConfig::default()
            });
            assert_eq!(errors.len(), 1, "'{invalid}' should fail: {errors:?}");
            assert_eq!(errors[0].field, "api_url_override");
        }
    }

    // =========================================================================
    // DRY Helper tests
    // =========================================================================

    #[test]
    fn test_validate_choice_valid() {
        let result = validate_choice("field", "valid", &["valid", "other"]);
        assert!(result.is_none());
    }

    #[test]
    fn test_validate_choice_invalid() {
        let result = validate_choice("field", "invalid", &["valid", "other"]);
        assert!(result.is_some());
        let err = result.unwrap();
        assert_eq!(err.field, "field");
        assert!(err.message.contains("invalid"));
    }

    #[test]
    fn test_validate_range_valid() {
        assert!(validate_range("field", 5, 1, 10).is_none());
        assert!(validate_range("field", 1, 1, 10).is_none()); // min edge
        assert!(validate_range("field", 10, 1, 10).is_none()); // max edge
    }

    #[test]
    fn test_validate_range_invalid() {
        let below = validate_range("field", 0, 1, 10);
        assert!(below.is_some());

        let above = validate_range("field", 11, 1, 10);
        assert!(above.is_some());
    }

    #[test]
    fn test_validate_range_accepts_signed_values() {
        assert!(validate_range("field", -10_i32, -10_i32, 10_i32).is_none());
        assert!(validate_range("field", -11_i32, -10_i32, 10_i32).is_some());
    }

    #[test]
    fn test_validate_max_valid() {
        assert!(validate_max("field", 0, 100).is_none());
        assert!(validate_max("field", 50, 100).is_none());
        assert!(validate_max("field", 100, 100).is_none()); // edge
    }

    #[test]
    fn test_validate_max_invalid() {
        let result = validate_max("field", 101, 100);
        assert!(result.is_some());
        let err = result.unwrap();
        assert_eq!(err.field, "field");
        assert!(err.message.contains("101"));
    }

    #[test]
    fn test_validate_zero_or_range_zero_is_exempt() {
        assert!(validate_zero_or_range("field", 0, 5_000, 300_000).is_none());
    }

    #[test]
    fn test_validate_zero_or_range_in_range_valid() {
        assert!(validate_zero_or_range("field", 5_000, 5_000, 300_000).is_none()); // min edge
        assert!(validate_zero_or_range("field", 300_000, 5_000, 300_000).is_none()); // max edge
        assert!(validate_zero_or_range("field", 60_000, 5_000, 300_000).is_none());
    }

    #[test]
    fn test_validate_zero_or_range_out_of_range_invalid() {
        assert!(validate_zero_or_range("field", 4_999, 5_000, 300_000).is_some());
        assert!(validate_zero_or_range("field", 300_001, 5_000, 300_000).is_some());
    }

    // =========================================================================
    // Layer 5 test 24: recording-guard config validation
    // =========================================================================

    #[test]
    fn test_silence_timeout_ms_zero_disabled_is_valid() {
        let config = AppConfig {
            silence_timeout_ms: 0,
            ..AppConfig::default()
        };
        assert!(validate_config(&config).is_empty());
    }

    #[test]
    fn test_silence_timeout_ms_below_min_rejected() {
        assert_single_error(|c| c.silence_timeout_ms = 4_999, "silence_timeout_ms");
    }

    #[test]
    fn test_silence_timeout_ms_above_max_rejected() {
        assert_single_error(|c| c.silence_timeout_ms = 300_001, "silence_timeout_ms");
    }

    #[test]
    fn test_silence_timeout_ms_in_range_valid() {
        let config = AppConfig {
            silence_timeout_ms: 60_000,
            ..AppConfig::default()
        };
        assert!(validate_config(&config).is_empty());
    }

    #[test]
    fn test_max_recording_ms_zero_disabled_is_valid() {
        let config = AppConfig {
            max_recording_ms: 0,
            ..AppConfig::default()
        };
        assert!(validate_config(&config).is_empty());
    }

    #[test]
    fn test_max_recording_ms_below_min_rejected() {
        assert_single_error(|c| c.max_recording_ms = 9_999, "max_recording_ms");
    }

    #[test]
    fn test_max_recording_ms_above_ceiling_rejected() {
        assert_single_error(|c| c.max_recording_ms = 780_001, "max_recording_ms");
    }

    #[test]
    fn test_max_recording_ms_in_range_valid() {
        let config = AppConfig {
            max_recording_ms: 600_000,
            ..AppConfig::default()
        };
        assert!(validate_config(&config).is_empty());
    }

    #[test]
    fn test_min_recording_ms_range() {
        for valid in [0, 300, 10_000] {
            let config = AppConfig {
                min_recording_ms: valid,
                ..AppConfig::default()
            };
            assert!(
                validate_config(&config).is_empty(),
                "min_recording_ms {valid} should be valid"
            );
        }
        assert_single_error(|c| c.min_recording_ms = 10_001, "min_recording_ms");
    }

    #[test]
    fn test_validation_error_display() {
        let err = ValidationError {
            field: "test_field".into(),
            message: "test message".into(),
        };
        let display = format!("{}", err);
        assert!(display.contains("test_field"));
        assert!(display.contains("test message"));
    }

    #[test]
    fn test_error_validation_error_wire_detail_mapping() {
        let err = ValidationError {
            field: "retention_limit".into(),
            message: "retention_limit must be at least 1 when retention_period is preserve_limit"
                .into(),
        };
        assert_eq!(err.wire_detail(), format!("{}: {}", err.field, err.message));
    }
}
