//! Error handling utilities for Tauri commands.
//!
//! DRY: Provides the structured [`ErrorPayload`] wire shape and
//! [`IntoCommandError`] so commands don't leak raw OS/serde strings, absolute
//! paths, or duplicate prefixes to the UI.
//!
//! Wire shape (Tauri `error` event and command rejections): `{ code, detail }`.
//! `code` is a stable, language-independent identifier mirrored by
//! `APP_ERROR_CODES` in `src/lib/errors.ts` and the `errors.*` i18n tables.
//! `detail` is a sanitized, internal-safe fallback (never an absolute path or
//! secret) used for logs/unknown codes. Command signatures stay
//! `Result<T, String>` (so generated `src/bindings.ts` stays unchanged); the
//! string is the JSON encoding of [`ErrorPayload`], normalized back into a
//! structured object by the frontend parser.

use serde::{Deserialize, Serialize};

/// Stable, language-independent error payload shared with the frontend.
///
/// `detail` is always passed through [`sanitize_detail`] by [`ErrorPayload::new`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ErrorPayload {
    pub code: String,
    pub detail: String,
}

impl ErrorPayload {
    /// Build a structured payload with a stable code and sanitized detail.
    pub fn new(code: impl Into<String>, detail: impl Into<String>) -> Self {
        let detail = detail.into();
        Self {
            code: code.into(),
            detail: sanitize_detail(&detail),
        }
    }

    /// Classify a raw error message (OS, serde, HTTP, engine) into a typed
    /// payload. Known classes get a fixed safe detail; unknown messages keep
    /// a sanitized, length-capped version for logs/fallback.
    pub fn from_message(message: &str) -> Self {
        let trimmed = message.trim();
        if trimmed.is_empty() {
            return Self::new("unknown", "Something went wrong");
        }
        let lower = trimmed.to_ascii_lowercase();

        // Permission must win over generic device errors.
        if lower.contains("microphone permission")
            || (lower.contains("permission") && lower.contains("microphone"))
        {
            return Self::new("microphone_permission", "Microphone permission is required");
        }

        // Missing credentials before invalid credentials (401 path).
        if lower.contains("api key not configured")
            || lower.contains("api key is not configured")
            || lower.contains("no api key")
            || lower.contains("missing api key")
            || lower.contains("no groq api key")
            || lower.contains("llm api key not configured")
        {
            return Self::new("missing_api_key", "API key not configured");
        }

        if lower.contains("401")
            || lower.contains("unauthorized")
            || lower.contains("invalid api key")
            || lower.contains("incorrect api key")
            || lower.contains("invalid_api_key")
            || lower.contains("authentication failed")
        {
            return Self::new("cloud_401", "Cloud API rejected the API key");
        }

        // Cloud model missing (404/model_not_found), before local-model checks.
        if lower.contains("model_not_found")
            || lower.contains("model not found")
            || (lower.contains("model")
                && (lower.contains("does not exist") || lower.contains("404")))
        {
            return Self::new(
                "missing_model",
                "The configured transcription model was not found",
            );
        }

        if lower.contains("audio too large")
            || lower.contains("exceeds 25mb")
            || lower.contains("exceeds the 25mb")
            || lower.contains("audio too long")
        {
            return Self::new(
                "transcription_too_large",
                "Audio is too large to transcribe",
            );
        }

        if lower.contains("local model not installed")
            || lower.contains("model not installed")
            || lower.contains("modelnotinstalled")
            || lower.contains("no local model")
            || lower.contains("unknown model")
            || (lower.contains("local") && lower.contains("not installed"))
        {
            return Self::new("missing_local_model", "Local model is not installed");
        }

        if lower.contains("invalid local model")
            || lower.contains("local model is invalid")
            || lower.contains("failed to read manifest")
            || lower.contains("manifest id")
            || lower.contains("unsupported architecture")
            || lower.contains("sha256 mismatch")
            || lower.contains("corrupted")
            || lower.contains("missing file")
            || lower.contains("failed to load local")
            || lower.contains("invalid model")
        {
            return Self::new(
                "local_broken_model",
                "The active local model is invalid or incomplete",
            );
        }

        if lower.contains("no input devices")
            || lower.contains("no audio device")
            || lower.contains("could not list audio devices")
            || lower.contains("device not found")
            || lower.contains("microphone delivered no audio")
            || lower.contains("failed to get default input config")
            || lower.contains("failed to build stream")
        {
            return Self::new("no_audio_device", "Could not list audio devices");
        }

        if lower.contains("recording was interrupted") {
            return Self::new("recording_interrupted", "Recording was interrupted");
        }

        if lower.contains("no speech detected") {
            return Self::new("no_speech", "No speech detected");
        }

        if lower.contains("remote catalog") || lower.contains("catalog") {
            return Self::new("catalog_error", "Could not update the model catalog");
        }

        if lower.contains("import task failed")
            || lower.contains("import folder")
            || lower.contains("failed to import")
        {
            return Self::new("import_failed", "Could not import the local model");
        }

        if lower.contains("must be at least")
            || lower.contains("must be 0")
            || lower.contains("invalid hotkey")
            || lower.contains("invalid language")
            || lower.contains("invalid overlay")
        {
            return Self::new("config_validation", sanitize_detail(trimmed));
        }

        if lower.contains("transcription failed") {
            return Self::new("transcription_failed", sanitize_detail(trimmed));
        }

        Self::new("unknown", sanitize_detail(trimmed))
    }

    /// Encode as a JSON string for stable `Result<T, String>` command
    /// rejections. The frontend parses this back into `{ code, detail }`.
    pub fn to_command_error(&self) -> String {
        serde_json::to_string(self).unwrap_or_else(|_| {
            format!(
                "{{\"code\":\"{}\",\"detail\":\"{}\"}}",
                self.code.replace('\\', "\\\\").replace('"', "\\\""),
                self.detail.replace('\\', "\\\\").replace('"', "\\\"")
            )
        })
    }
}

impl std::fmt::Display for ErrorPayload {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.code, self.detail)
    }
}

/// Convert a raw message to a JSON-encoded structured command error.
pub fn command_error_from_message(message: &str) -> String {
    ErrorPayload::from_message(message).to_command_error()
}

/// Sanitize an error detail for display/logging: strip leading `!` noise and
/// repeated `Transcription failed:` prefixes, collapse whitespace, redact
/// absolute paths and secret-shaped tokens, and cap the length.
pub fn sanitize_detail(input: &str) -> String {
    let mut text = input.trim();
    loop {
        let trimmed = text.trim_start();
        let without_bang = trimmed.trim_start_matches('!').trim_start();
        if without_bang.len() != trimmed.len() {
            text = without_bang;
            continue;
        }
        let lower = trimmed.to_ascii_lowercase();
        if lower.starts_with("transcription failed:") {
            text = trimmed["transcription failed:".len()..].trim_start();
            continue;
        }
        if trimmed.len() != text.len() {
            text = trimmed;
            continue;
        }
        break;
    }

    let mut tokens: Vec<String> = Vec::new();
    for token in text.split_whitespace() {
        tokens.push(sanitize_token(token));
    }
    let mut joined = tokens.join(" ");
    if joined.chars().count() > 300 {
        joined = joined.chars().take(300).collect();
        joined.push('…');
    }
    joined
}

fn sanitize_token(token: &str) -> String {
    let trimmed = token.trim_matches(|c: char| {
        matches!(
            c,
            '(' | ')' | '[' | ']' | '<' | '>' | '"' | '\'' | ',' | ';' | ':'
        )
    });
    if is_absolute_path(token) || is_absolute_path(trimmed) {
        return "[path]".to_string();
    }
    if looks_secret(token) || looks_secret(trimmed) {
        return "[redacted]".to_string();
    }
    token.to_string()
}

fn is_absolute_path(token: &str) -> bool {
    if token.starts_with("file://") || token.starts_with("~/") {
        return true;
    }
    if token.starts_with('/') && !token.starts_with("//") && token.len() > 1 {
        return true;
    }
    let bytes = token.as_bytes();
    bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && (bytes[2] == b'\\' || bytes[2] == b'/')
}

fn looks_secret(token: &str) -> bool {
    let lower = token.to_ascii_lowercase();
    lower.starts_with("gsk_")
        || lower.starts_with("sk-")
        || lower.contains("api_key=")
        || lower.contains("apikey=")
        || lower.contains("token=")
        || lower.contains("password=")
        || lower.contains("secret=")
}

/// Extension trait for converting Result<T, E> to Result<T, String>.
///
/// DRY: Replaces 20+ occurrences of `.map_err(|e| e.to_string())`.
///
/// # Example
/// ```ignore
/// use crate::error::IntoCommandError;
///
/// fn my_command() -> Result<(), String> {
///     some_operation().cmd_err()?;
///     Ok(())
/// }
/// ```
pub trait IntoCommandError<T> {
    /// Convert error to structured JSON String for Tauri command return.
    fn cmd_err(self) -> Result<T, String>;
}

impl<T, E: std::error::Error> IntoCommandError<T> for Result<T, E> {
    fn cmd_err(self) -> Result<T, String> {
        self.map_err(|e| ErrorPayload::from_message(&e.to_string()).to_command_error())
    }
}

/// Extension trait for converting Result<T, Box<dyn Error>> to Result<T, String>.
pub trait BoxedIntoCommandError<T> {
    /// Convert boxed error to structured JSON String for Tauri command return.
    fn cmd_err(self) -> Result<T, String>;
}

impl<T> BoxedIntoCommandError<T> for Result<T, Box<dyn std::error::Error>> {
    fn cmd_err(self) -> Result<T, String> {
        self.map_err(|e| ErrorPayload::from_message(&e.to_string()).to_command_error())
    }
}

impl<T> BoxedIntoCommandError<T> for Result<T, Box<dyn std::error::Error + Send + Sync>> {
    fn cmd_err(self) -> Result<T, String> {
        self.map_err(|e| ErrorPayload::from_message(&e.to_string()).to_command_error())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io;

    fn decode(s: &str) -> ErrorPayload {
        serde_json::from_str(s).expect("command error must be structured JSON")
    }

    #[test]
    fn test_into_command_error_success() {
        let result: Result<i32, io::Error> = Ok(42);
        assert_eq!(result.cmd_err(), Ok(42));
    }

    #[test]
    fn test_into_command_error_failure() {
        let result: Result<i32, io::Error> =
            Err(io::Error::new(io::ErrorKind::NotFound, "file not found"));
        let cmd_result = result.cmd_err();
        assert!(cmd_result.is_err());
        let raw = cmd_result.unwrap_err();
        assert!(raw.contains("file not found"));
        let payload = decode(&raw);
        assert_eq!(payload.code, "unknown");
        assert_eq!(payload.detail, "file not found");
    }

    #[test]
    fn test_boxed_error() {
        let result: Result<i32, Box<dyn std::error::Error>> =
            Err(Box::new(io::Error::other("boxed error")));
        let cmd_result = result.cmd_err();
        assert!(cmd_result.is_err());
        assert!(cmd_result.unwrap_err().contains("boxed error"));
    }

    #[test]
    fn test_error_wire_shape_has_code_and_detail_only() {
        let payload = ErrorPayload::new("no_audio_device", "Could not list audio devices");
        let value = serde_json::to_value(&payload).unwrap();
        let obj = value.as_object().unwrap();
        assert_eq!(obj.len(), 2);
        assert_eq!(obj.get("code").unwrap(), "no_audio_device");
        assert_eq!(obj.get("detail").unwrap(), "Could not list audio devices");
        assert_eq!(decode(&payload.to_command_error()), payload);
    }

    #[test]
    fn test_error_mapping_missing_api_key() {
        let p = ErrorPayload::from_message("API key not configured");
        assert_eq!(p.code, "missing_api_key");
        assert_eq!(p.detail, "API key not configured");
    }

    #[test]
    fn test_error_mapping_cloud_401() {
        for msg in [
            "Transcription failed: API error: Invalid API key provided",
            "Transcription failed: API error: HTTP 401: unauthorized",
            "Cloud transcription unauthorized",
        ] {
            let p = ErrorPayload::from_message(msg);
            assert_eq!(p.code, "cloud_401", "{msg}");
            assert!(!p.detail.contains("401"));
        }
    }

    #[test]
    fn test_error_mapping_missing_model() {
        for msg in [
            "Transcription failed: API error: The model `whisper-x` does not exist",
            "Transcription failed: API error: model_not_found",
            "HTTP 404: model not found",
        ] {
            let p = ErrorPayload::from_message(msg);
            assert_eq!(p.code, "missing_model", "{msg}");
        }
    }

    #[test]
    fn test_error_mapping_missing_local_model() {
        for msg in [
            "Transcription failed: Local model not installed: gigaam",
            "local model not installed: gigaam",
            "unknown model: gigaam",
        ] {
            let p = ErrorPayload::from_message(msg);
            assert_eq!(p.code, "missing_local_model", "{msg}");
        }
    }

    #[test]
    fn test_error_mapping_local_broken_model() {
        for msg in [
            "Transcription failed: Local engine error: invalid local model: manifest unreadable",
            "failed to read manifest for 'gigaam': permission denied",
            "sha256 mismatch for 'encoder.onnx'",
            "model is corrupted",
        ] {
            let p = ErrorPayload::from_message(msg);
            assert_eq!(p.code, "local_broken_model", "{msg}");
        }
    }

    #[test]
    fn test_error_mapping_no_audio_device() {
        for msg in [
            "No input devices available",
            "Device not found: mic",
            "Could not list audio devices",
            "Microphone delivered no audio for 3s — check the device or pick another one in Settings",
            "Failed to build stream: device disconnected",
        ] {
            let p = ErrorPayload::from_message(msg);
            assert_eq!(p.code, "no_audio_device", "{msg}");
        }
    }

    #[test]
    fn test_error_mapping_permission_recording_and_speech() {
        assert_eq!(
            ErrorPayload::from_message(
                "Microphone permission required. Please grant access in System Settings."
            )
            .code,
            "microphone_permission"
        );
        assert_eq!(
            ErrorPayload::from_message("Recording was interrupted (audio device stopped)").code,
            "recording_interrupted"
        );
        assert_eq!(
            ErrorPayload::from_message("No speech detected — recording discarded").code,
            "no_speech"
        );
    }

    #[test]
    fn test_error_mapping_pipeline_errors() {
        assert_eq!(
            ErrorPayload::from_message("Transcription failed: Audio too large: 30000000 bytes exceeds 25MB limit").code,
            "transcription_too_large"
        );
        assert_eq!(
            ErrorPayload::from_message("Transcription failed: API error: Rate limit exceeded").code,
            "transcription_failed"
        );
        assert_eq!(
            ErrorPayload::from_message("remote catalog is not configured").code,
            "catalog_error"
        );
        assert_eq!(
            ErrorPayload::from_message("import task failed: join error").code,
            "import_failed"
        );
    }

    #[test]
    fn test_error_mapping_unknown_and_empty() {
        assert_eq!(ErrorPayload::from_message("").code, "unknown");
        let p = ErrorPayload::from_message("something unexpected happened");
        assert_eq!(p.code, "unknown");
        assert_eq!(p.detail, "something unexpected happened");
    }

    #[test]
    fn test_error_sanitizer_strips_prefixes_paths_and_secrets() {
        assert_eq!(
            sanitize_detail("! ! Transcription failed: Transcription failed: boom"),
            "boom"
        );
        let sanitized = sanitize_detail(
            "failed to read /Users/alice/.config/voxis/config.db and C:\\Users\\bob\\AppData\\voxis.db",
        );
        assert!(!sanitized.contains("/Users/"));
        assert!(!sanitized.contains("alice"));
        assert!(!sanitized.contains("C:\\Users"));
        assert!(!sanitized.contains("bob"));
        assert!(sanitized.contains("[path]"));

        let secret = sanitize_detail("Authorization: gsk_SECRET_KEY_123");
        assert!(!secret.contains("gsk_SECRET_KEY_123"));
        assert!(secret.contains("[redacted]"));
    }

    #[test]
    fn test_error_sanitizer_keeps_relative_names_and_caps_length() {
        assert_eq!(
            sanitize_detail("sha256 mismatch for 'encoder.onnx' in model 'gigaam'"),
            "sha256 mismatch for 'encoder.onnx' in model 'gigaam'"
        );
        let long = "x".repeat(600);
        let sanitized = sanitize_detail(&long);
        assert!(sanitized.chars().count() <= 301);
        assert!(sanitized.ends_with('…'));
    }
}
