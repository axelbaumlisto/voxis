//! Commands for managing failed transcriptions.
//!
//! Provides frontend access to list and dismiss failed transcriptions
//! that are stored for potential retry.

use crate::config::AppConfig;
use crate::orchestrator::transcription::run_transcription;
use crate::storage::{
    AppPaths, ConfigSqliteStorage, FailedAudioStorage, FailedTranscription, HistorySqliteStorage,
};
use crate::transcription::LocalModelHost;
use std::sync::Arc;
use tauri::{AppHandle, Emitter, State};

/// Get all failed transcriptions.
#[tauri::command]
#[specta::specta]
pub fn get_failed_transcriptions(
    paths: State<'_, AppPaths>,
) -> Result<Vec<FailedTranscription>, String> {
    let storage = FailedAudioStorage::new(paths.config_dir())?;
    storage.list()
}

/// Dismiss (remove) a failed transcription by ID.
#[tauri::command]
#[specta::specta]
pub fn dismiss_failed_transcription(id: String, paths: State<'_, AppPaths>) -> Result<(), String> {
    let storage = FailedAudioStorage::new(paths.config_dir())?;
    storage.remove(&id)
}

/// Core retry logic — testable without Tauri state injection.
///
/// Uses `config.api_url_override` when set (e.g. for testing with mockito).
/// `local` is the managed [`LocalModelHost`] for `active_provider == "local"`
/// (or `None` in tests/CLI without a local engine).
pub async fn retry_inner(
    paths: &AppPaths,
    id: &str,
    config: &AppConfig,
    local: Option<&Arc<LocalModelHost>>,
) -> Result<String, String> {
    let storage = FailedAudioStorage::new(paths.config_dir())?;

    // Get metadata and verify it exists
    let items = storage.list()?;
    let _meta = items
        .iter()
        .find(|i| i.id == id)
        .ok_or("Failed transcription not found")?;

    // Get audio data
    let audio = storage.get_audio(id)?;

    // Retry transcription
    let result = run_transcription(config, audio, local).await?;

    // Success - add to history
    let history = HistorySqliteStorage::new(paths.history_file());
    history
        .add(&result.text, result.language.as_deref(), result.duration)
        .map_err(|e| e.to_string())?;

    // Remove from failed storage
    storage.remove(id)?;

    Ok(result.text)
}

/// Retry a failed transcription.
///
/// Loads the audio from storage, runs transcription again with current config,
/// and on success adds the result to history and removes from failed storage.
#[tauri::command]
#[specta::specta]
pub async fn retry_transcription(
    id: String,
    app: AppHandle,
    paths: State<'_, AppPaths>,
    local: State<'_, Arc<LocalModelHost>>,
) -> Result<String, String> {
    let config_storage = ConfigSqliteStorage::new(paths.config_db());
    let config: AppConfig = config_storage.load().unwrap_or_default();

    let text = retry_inner(&paths, &id, &config, Some(local.inner())).await?;

    // Emit events to update UI
    let _ = app.emit("failed-transcriptions-updated", ());
    let _ = app.emit("history-updated", ());
    let _ = app.emit("transcription", &text);

    Ok(text)
}

#[cfg(test)]
mod tests {
    use crate::storage::{AppPaths, FailedAudioParams, FailedAudioStorage, HistorySqliteStorage};
    use tempfile::TempDir;

    fn meta<'a>(
        error: &'a str,
        whisper_text: Option<&'a str>,
        provider: &'a str,
    ) -> FailedAudioParams<'a> {
        FailedAudioParams {
            error,
            whisper_text,
            provider,
            language: None,
            duration: None,
        }
    }

    #[test]
    fn test_get_failed_transcriptions_returns_empty_for_new_storage() {
        let temp = TempDir::new().unwrap();
        let paths = AppPaths::from_config_dir(temp.path().to_path_buf());
        let storage = FailedAudioStorage::new(paths.config_dir()).unwrap();
        let entries = storage.list().unwrap();
        assert!(entries.is_empty());
    }

    #[test]
    fn test_dismiss_removes_entry() {
        let temp = TempDir::new().unwrap();
        let paths = AppPaths::from_config_dir(temp.path().to_path_buf());
        let storage = FailedAudioStorage::new(paths.config_dir()).unwrap();
        let id = storage
            .save(&[0u8; 100], meta("test error", None, "groq"))
            .unwrap();
        storage.remove(&id).unwrap();
        let entries = storage.list().unwrap();
        assert!(entries.is_empty());
    }

    #[test]
    fn test_save_and_list_returns_entry() {
        let temp = TempDir::new().unwrap();
        let paths = AppPaths::from_config_dir(temp.path().to_path_buf());
        let storage = FailedAudioStorage::new(paths.config_dir()).unwrap();
        let id = storage
            .save(
                &[0u8; 100],
                FailedAudioParams {
                    error: "network error",
                    whisper_text: Some("partial text"),
                    provider: "openai",
                    language: Some("en"),
                    duration: Some(2.5),
                },
            )
            .unwrap();
        let entries = storage.list().unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].id, id);
        assert_eq!(entries[0].error, "network error");
        assert_eq!(entries[0].whisper_text.as_deref(), Some("partial text"));
        assert_eq!(entries[0].provider, "openai");
        assert_eq!(entries[0].language.as_deref(), Some("en"));
        assert_eq!(entries[0].duration, Some(2.5));
    }

    #[test]
    fn test_get_audio_returns_saved_data() {
        let temp = TempDir::new().unwrap();
        let paths = AppPaths::from_config_dir(temp.path().to_path_buf());
        let storage = FailedAudioStorage::new(paths.config_dir()).unwrap();
        let audio_data = vec![1u8, 2, 3, 4, 5];
        let id = storage
            .save(&audio_data, meta("error", None, "groq"))
            .unwrap();
        let retrieved = storage.get_audio(&id).unwrap();
        assert_eq!(retrieved, audio_data);
    }

    /// Minimal valid WAV file for testing (44 bytes header + 4 bytes data).
    fn test_audio_data() -> Vec<u8> {
        vec![
            0x52, 0x49, 0x46, 0x46, // "RIFF"
            0x24, 0x00, 0x00, 0x00, // Chunk size
            0x57, 0x41, 0x56, 0x45, // "WAVE"
            0x66, 0x6D, 0x74, 0x20, // "fmt "
            0x10, 0x00, 0x00, 0x00, // Subchunk1 size (16)
            0x01, 0x00, // Audio format (PCM)
            0x01, 0x00, // Num channels (1)
            0x44, 0xAC, 0x00, 0x00, // Sample rate (44100)
            0x88, 0x58, 0x01, 0x00, // Byte rate
            0x02, 0x00, // Block align
            0x10, 0x00, // Bits per sample (16)
            0x64, 0x61, 0x74, 0x61, // "data"
            0x04, 0x00, 0x00, 0x00, // Subchunk2 size (4)
            0x00, 0x00, 0x00, 0x00, // Audio samples
        ]
    }

    #[tokio::test]
    async fn test_retry_inner_success() {
        use super::retry_inner;
        use crate::config::AppConfig;

        // Set up mockito server
        let mut server = mockito::Server::new_async().await;
        let mock = server
            .mock("POST", "/transcriptions")
            .with_status(200)
            .with_header("content-type", "application/json")
            .with_body(r#"{"text": "Hello from retry", "language": "en", "duration": 1.5}"#)
            .create_async()
            .await;

        // Set up temp storage
        let temp = TempDir::new().unwrap();
        let paths = AppPaths::from_config_dir(temp.path().to_path_buf());

        // Save a failed transcription with valid WAV audio
        let storage = FailedAudioStorage::new(paths.config_dir()).unwrap();
        let id = storage
            .save(&test_audio_data(), meta("network error", None, "groq"))
            .unwrap();

        // Verify it exists before retry
        assert_eq!(storage.list().unwrap().len(), 1);

        // Create config with a test API key and custom URL
        let config = AppConfig {
            api_key: "test_key".to_string(),
            api_url_override: Some(format!("{}/transcriptions", server.url())),
            ..AppConfig::default()
        };

        let result = retry_inner(&paths, &id, &config, None).await;

        // Assert: result is Ok with expected text
        assert!(result.is_ok(), "retry_inner failed: {:?}", result.err());
        assert_eq!(result.unwrap(), "Hello from retry");

        // Assert: failed entry is removed
        let remaining = storage.list().unwrap();
        assert!(
            remaining.is_empty(),
            "Failed entry should be removed after successful retry"
        );

        // Assert: history entry is added
        let history = HistorySqliteStorage::new(paths.history_file());
        assert_eq!(
            history.count().unwrap(),
            1,
            "History should have exactly one entry"
        );

        mock.assert_async().await;
    }

    #[tokio::test]
    async fn test_retry_inner_transcription_failure_preserves_failed_entry() {
        use super::retry_inner;
        use crate::config::AppConfig;

        // Set up mockito server that returns an error
        let mut server = mockito::Server::new_async().await;
        let mock = server
            .mock("POST", "/transcriptions")
            .with_status(500)
            .with_body("Internal Server Error")
            .create_async()
            .await;

        let temp = TempDir::new().unwrap();
        let paths = AppPaths::from_config_dir(temp.path().to_path_buf());

        let storage = FailedAudioStorage::new(paths.config_dir()).unwrap();
        let id = storage
            .save(&test_audio_data(), meta("previous error", None, "groq"))
            .unwrap();

        let config = AppConfig {
            api_key: "test_key".to_string(),
            api_url_override: Some(format!("{}/transcriptions", server.url())),
            ..AppConfig::default()
        };

        let result = retry_inner(&paths, &id, &config, None).await;

        // Assert: result is Err
        assert!(result.is_err());

        // Assert: failed entry is NOT removed (transcription failed)
        let remaining = storage.list().unwrap();
        assert_eq!(
            remaining.len(),
            1,
            "Failed entry should be preserved on transcription error"
        );

        // Assert: no history entry added
        let history = HistorySqliteStorage::new(paths.history_file());
        assert_eq!(
            history.count().unwrap(),
            0,
            "No history entry should be added on failure"
        );

        mock.assert_async().await;
    }

    #[tokio::test]
    async fn test_retry_inner_not_found() {
        use super::retry_inner;
        use crate::config::AppConfig;

        let temp = TempDir::new().unwrap();
        let paths = AppPaths::from_config_dir(temp.path().to_path_buf());

        let config = AppConfig {
            api_key: "test_key".to_string(),
            ..AppConfig::default()
        };

        let result = retry_inner(&paths, "nonexistent-id", &config, None).await;
        assert!(result.is_err());
        assert!(result.unwrap_err().contains("not found"));
    }

    // ======================================================================
    // Local retry path (PLAN §4.6 / §5 row 7)
    // ======================================================================

    const LOCAL_SHA: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";

    fn local_manifest(id: &str) -> String {
        serde_json::json!({
            "schema": 1,
            "id": id,
            "name": "Test Local Model",
            "version": "1",
            "license": "MIT",
            "engine": "sherpa-onnx",
            "architecture": "whisper",
            "languages": ["ru", "en"],
            "capabilities": { "translate": false },
            "files": [{
                "path": "model.onnx",
                "size": 1,
                "sha256": LOCAL_SHA,
                "url": "https://example.com/model.onnx"
            }],
            "config": { "encoder": "model.onnx" }
        })
        .to_string()
    }

    struct FixedEngine {
        text: String,
    }

    impl crate::transcription::LocalAsrEngine for FixedEngine {
        fn transcribe(
            &self,
            _pcm16k: &[f32],
            _opts: &crate::transcription::TranscribeOptions,
        ) -> Result<crate::transcription::TranscriptionResult, crate::transcription::EngineError>
        {
            Ok(crate::transcription::TranscriptionResult {
                text: self.text.clone(),
                language: None,
                duration: None,
            })
        }

        fn capabilities(&self) -> crate::transcription::Capabilities {
            crate::transcription::Capabilities::default()
        }
    }

    fn local_test_host(
        models_dir: &std::path::Path,
        id: &str,
        install_manifest: bool,
    ) -> std::sync::Arc<crate::transcription::LocalModelHost> {
        if install_manifest {
            let dir = models_dir.join(id);
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join("manifest.json"), local_manifest(id)).unwrap();
        }
        let text = format!("retried:{id}");
        let builder: crate::transcription::Builder =
            std::sync::Arc::new(move |_m, _dir| Ok(Box::new(FixedEngine { text: text.clone() })));
        let registry = crate::transcription::EngineRegistry::with([("whisper".to_string(), builder)]);
        std::sync::Arc::new(crate::transcription::LocalModelHost::new(
            models_dir, registry,
        ))
    }

    #[tokio::test]
    async fn test_retry_inner_local_success() {
        use super::retry_inner;
        use crate::config::AppConfig;

        let temp = TempDir::new().unwrap();
        let paths = AppPaths::from_config_dir(temp.path().to_path_buf());
        let storage = FailedAudioStorage::new(paths.config_dir()).unwrap();
        let id = storage
            .save(
                &test_audio_data(),
                meta("local error", None, "local:test-model"),
            )
            .unwrap();

        let model_temp = TempDir::new().unwrap();
        let host = local_test_host(model_temp.path(), "test-model", true);
        let config = AppConfig {
            active_provider: "local".to_string(),
            local_backend: "test-model".to_string(),
            api_key: String::new(),
            ..AppConfig::default()
        };

        let result = retry_inner(&paths, &id, &config, Some(&host)).await;
        assert_eq!(result.unwrap(), "retried:test-model");
        assert!(storage.list().unwrap().is_empty());
        let history = HistorySqliteStorage::new(paths.history_file());
        assert_eq!(history.count().unwrap(), 1);
    }

    #[tokio::test]
    async fn test_retry_inner_local_missing_model_reports_not_installed() {
        use super::retry_inner;
        use crate::config::AppConfig;

        let temp = TempDir::new().unwrap();
        let paths = AppPaths::from_config_dir(temp.path().to_path_buf());
        let storage = FailedAudioStorage::new(paths.config_dir()).unwrap();
        let id = storage
            .save(
                &test_audio_data(),
                meta("local error", None, "local:gigaam-v4-rnnt-int8"),
            )
            .unwrap();

        let model_temp = TempDir::new().unwrap();
        let host = local_test_host(model_temp.path(), "gigaam-v4-rnnt-int8", false);
        let config = AppConfig {
            active_provider: "local".to_string(),
            local_backend: "gigaam-v4-rnnt-int8".to_string(),
            ..AppConfig::default()
        };

        let err = retry_inner(&paths, &id, &config, Some(&host))
            .await
            .unwrap_err();
        assert!(
            err.contains("Local model not installed: gigaam-v4-rnnt-int8"),
            "unexpected error: {err}"
        );
        assert_eq!(storage.list().unwrap().len(), 1);
        let history = HistorySqliteStorage::new(paths.history_file());
        assert_eq!(history.count().unwrap(), 0);
    }
}
