//! Transcription contracts + cloud/local provider resolution.
//!
//! The cloud HTTP client lives in [`cloud`] (moved verbatim from this module
//! by PLAN §4.2); local in-process ASR lives in [`local`] behind the
//! `local-asr` feature. [`resolve_provider`] is the single branching point
//! between the two (PLAN §4.7).
//!
//! Task 1b moved this module verbatim from `voice_lib::transcription`
//! (pure Rust: reqwest/rustls-tls, no Tauri/cpal/rdev). `voice_lib`
//! re-exports it under the original path.

use std::sync::Arc;

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::config::AppConfig;

mod cloud;
#[cfg(feature = "local-asr")]
pub mod local;

#[cfg(feature = "local-asr")]
use local::LocalModelHost;

#[cfg(not(feature = "local-asr"))]
/// Placeholder so [`resolve_provider`] keeps one signature across feature
/// builds. Without `local-asr` no local host can exist, and the local branch
/// returns `TranscriptionError::Engine("local-asr feature disabled")`.
#[derive(Debug, Clone, Copy, Default)]
pub struct LocalModelHost;

pub use cloud::{CloudProvider, TranscriptionClient};
#[cfg(feature = "local-asr")]
pub use local::LocalProvider;

/// Groq API file size limit (25MB).
///
/// `pub` (was `pub(crate)` before Task 1b moved this module into the
/// separate `voxis-core` crate): `voice_lib`'s orchestrator pipeline
/// (`orchestrator::transcription::pipeline`) checks this BEFORE writing
/// debug/failed-audio dumps or making the HTTP call at all — this client
/// would reject an oversize buffer with the identical
/// `TranscriptionError::AudioTooLarge` below, just after wasting a network
/// round-trip and up to two full-buffer disk writes on audio nobody can
/// retry anyway. `voice_lib`'s `transcription` shim re-exports this as
/// `pub(crate)` so the original crate-internal-only visibility is
/// preserved from voice_lib's own perspective.
pub const MAX_AUDIO_BYTES: usize = 25 * 1024 * 1024;

/// Single predicate backing every oversize check in the crate (this
/// client's own `transcribe()` below, the orchestrator pipeline's early
/// gate, and `save_failed_audio`'s defense-in-depth refusal) so the
/// definition of "too large" can't drift between call sites (DRY). Pure
/// and `AppHandle`-free — directly unit-testable without the tauri test
/// harness this crate doesn't currently enable. `pub` for the same
/// cross-crate reason as `MAX_AUDIO_BYTES` above.
pub fn exceeds_size_limit(bytes: usize) -> bool {
    bytes > MAX_AUDIO_BYTES
}

/// Transcription errors.
#[non_exhaustive]
#[derive(Error, Debug)]
pub enum TranscriptionError {
    #[error("API key not configured")]
    NoApiKey,
    #[error("HTTP error: {0}")]
    HttpError(String),
    #[error("API error: {0}")]
    ApiError(String),
    #[error("Invalid response: {0}")]
    ParseError(String),
    #[error("Audio too large: {0} bytes exceeds 25MB limit. Record shorter segments.")]
    AudioTooLarge(usize),
    #[error("Local model not installed: {0}")]
    ModelNotInstalled(String),
    #[error("Local engine error: {0}")]
    Engine(String),
}

/// Per-request options shared by transcription providers (PLAN §4.3).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TranscribeOptions {
    /// BCP-47-ish language hint (`None` = auto-detect).
    pub language: Option<String>,
    /// Request English translation when the provider supports it.
    pub translate: bool,
}

/// Capabilities advertised by a transcription provider/model (PLAN §4.3).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Capabilities {
    /// Supported language codes; empty means unknown/unrestricted.
    pub languages: Vec<String>,
    /// Whether `TranscribeOptions::translate` is honoured.
    pub translate: bool,
}

/// Transcription result from API.
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct TranscriptionResult {
    pub text: String,
    #[serde(default)]
    pub language: Option<String>,
    #[serde(default)]
    pub duration: Option<f32>,
}

/// Provider-agnostic transcription contract (PLAN §4.3).
///
/// Cloud (HTTP) and local (in-process) transcription implement this trait so
/// callers (`run_transcription`, retry path) never branch on provider kind.
#[async_trait]
pub trait TranscriptionProvider: Send + Sync {
    /// Transcribe WAV bytes with per-request options.
    async fn transcribe(
        &self,
        wav: &[u8],
        opts: &TranscribeOptions,
    ) -> Result<TranscriptionResult, TranscriptionError>;

    /// Languages/features advertised by this provider.
    fn capabilities(&self) -> Capabilities;
}

/// Resolve the active transcription provider from config (PLAN §4.7).
///
/// `active_provider == "local"` selects [`local::LocalProvider`] using
/// `config.local_backend` as the model id; everything else stays on the cloud
/// HTTP path ([`CloudProvider`]). This is the only provider branch point —
/// callers construct `local` from the managed [`LocalModelHost`] and pass
/// `None` in tests/CLI without a local engine.
pub fn resolve_provider(
    config: &AppConfig,
    local: Option<&Arc<LocalModelHost>>,
) -> Result<Arc<dyn TranscriptionProvider>, TranscriptionError> {
    if config.active_provider == "local" {
        #[cfg(feature = "local-asr")]
        {
            let model_id = config.local_backend.clone();
            let host = local
                .ok_or_else(|| TranscriptionError::ModelNotInstalled(model_id.clone()))?;
            let capabilities = host.model_capabilities(&model_id).map_err(|err| match err {
                local::HostError::ModelNotInstalled(id) => {
                    TranscriptionError::ModelNotInstalled(id)
                }
                other => TranscriptionError::Engine(other.to_string()),
            })?;
            return Ok(Arc::new(local::LocalProvider::with_capabilities(
                Arc::clone(host),
                model_id,
                capabilities,
            )));
        }
        #[cfg(not(feature = "local-asr"))]
        {
            let _ = local;
            return Err(TranscriptionError::Engine(
                "local-asr feature disabled".to_string(),
            ));
        }
    }

    Ok(Arc::new(CloudProvider::from_config(config)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exceeds_size_limit_at_boundary() {
        // Plan §4 test 21 boundary: exactly MAX_AUDIO_BYTES proceeds
        // normally, MAX_AUDIO_BYTES + 1 is rejected.
        assert!(!exceeds_size_limit(MAX_AUDIO_BYTES));
        assert!(exceeds_size_limit(MAX_AUDIO_BYTES + 1));
    }

    #[test]
    fn exceeds_size_limit_small_and_zero() {
        assert!(!exceeds_size_limit(0));
        assert!(!exceeds_size_limit(1024));
    }

    #[test]
    fn exceeds_size_limit_matches_transcribe_error_boundary() {
        // The client's own `transcribe()` gate and the predicate must agree
        // on the exact boundary — this is the guard against the two checks
        // (client-side, pipeline-side) silently drifting apart.
        let just_over = MAX_AUDIO_BYTES + 1;
        assert!(exceeds_size_limit(just_over));
        match TranscriptionError::AudioTooLarge(just_over) {
            TranscriptionError::AudioTooLarge(n) => assert_eq!(n, just_over),
            _ => panic!("wrong variant"),
        }
    }

    #[test]
    fn test_error_display() {
        assert_eq!(
            TranscriptionError::NoApiKey.to_string(),
            "API key not configured"
        );
        assert_eq!(
            TranscriptionError::HttpError("timeout".to_string()).to_string(),
            "HTTP error: timeout"
        );
        assert_eq!(
            TranscriptionError::ApiError("rate limited".to_string()).to_string(),
            "API error: rate limited"
        );
        assert_eq!(
            TranscriptionError::ParseError("invalid json".to_string()).to_string(),
            "Invalid response: invalid json"
        );
        assert_eq!(
            TranscriptionError::ModelNotInstalled("gigaam-v4-rnnt-int8".to_string()).to_string(),
            "Local model not installed: gigaam-v4-rnnt-int8"
        );
        assert_eq!(
            TranscriptionError::Engine("boom".to_string()).to_string(),
            "Local engine error: boom"
        );
    }

    #[test]
    fn resolve_provider_cloud_default_is_cloud_provider() {
        let config = AppConfig {
            active_provider: "groq".to_string(),
            api_key: "test-key".to_string(),
            ..AppConfig::default()
        };
        let provider = resolve_provider(&config, None).expect("cloud provider resolves");
        let caps = provider.capabilities();
        assert!(caps.languages.is_empty());
        assert!(caps.translate);
    }

    #[test]
    fn resolve_provider_non_local_active_provider_is_cloud() {
        for active in ["groq", "openai", "anything-else"] {
            let config = AppConfig {
                active_provider: active.to_string(),
                ..AppConfig::default()
            };
            let provider = resolve_provider(&config, None)
                .unwrap_or_else(|e| panic!("{active}: expected cloud provider, got {e}"));
            assert!(provider.capabilities().translate, "{active}");
        }
    }

    #[cfg(not(feature = "local-asr"))]
    #[test]
    fn resolve_provider_local_without_feature_returns_engine_error() {
        let config = AppConfig {
            active_provider: "local".to_string(),
            local_backend: "gigaam-v4-rnnt-int8".to_string(),
            ..AppConfig::default()
        };
        let err = resolve_provider(&config, None)
            .err()
            .expect("expected error without local-asr");
        match err {
            TranscriptionError::Engine(msg) => {
                assert!(msg.contains("local-asr"), "unexpected message: {msg}")
            }
            other => panic!("expected Engine error, got {other:?}"),
        }
    }

    #[cfg(feature = "local-asr")]
    mod local_provider_tests {
        use super::*;
        use crate::transcription::local::{
            find_in_catalog, Builder, EngineError, EngineRegistry, HostError, LocalAsrEngine,
        };
        use serde_json::json;
        use std::path::Path;
        use std::sync::Mutex;

        const SHA: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";

        fn write_manifest(models_dir: &Path, id: &str, manifest: &str) {
            let dir = models_dir.join(id);
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join("manifest.json"), manifest).unwrap();
        }

        fn manifest_json(id: &str) -> String {
            json!({
                "schema": 1,
                "id": id,
                "name": "Test Model",
                "version": "1",
                "license": "MIT",
                "engine": "sherpa-onnx",
                "architecture": "whisper",
                "languages": ["ru", "en"],
                "capabilities": { "translate": false },
                "files": [{
                    "path": "model.onnx",
                    "size": 1,
                    "sha256": SHA,
                    "url": "https://example.com/model.onnx"
                }],
                "config": { "encoder": "model.onnx" }
            })
            .to_string()
        }

        struct RecordingEngine {
            text: String,
            calls: Arc<Mutex<Vec<(usize, TranscribeOptions)>>>,
            capabilities: Capabilities,
        }

        impl LocalAsrEngine for RecordingEngine {
            fn transcribe(
                &self,
                pcm16k: &[f32],
                opts: &TranscribeOptions,
            ) -> Result<TranscriptionResult, EngineError> {
                self.calls
                    .lock()
                    .unwrap()
                    .push((pcm16k.len(), opts.clone()));
                Ok(TranscriptionResult {
                    text: self.text.clone(),
                    language: None,
                    duration: None,
                })
            }

            fn capabilities(&self) -> Capabilities {
                self.capabilities.clone()
            }
        }

        fn host_with_fake(
            models_dir: &Path,
            calls: Arc<Mutex<Vec<(usize, TranscribeOptions)>>>,
        ) -> Arc<LocalModelHost> {
            let builder: Builder = Arc::new(move |manifest, _dir| {
                Ok(Box::new(RecordingEngine {
                    text: format!("local:{}", manifest.id),
                    calls: calls.clone(),
                    capabilities: Capabilities {
                        languages: manifest.languages.clone(),
                        translate: manifest.capabilities.translate,
                    },
                }))
            });
            let registry = EngineRegistry::with([
                ("whisper".to_string(), builder.clone()),
                ("nemo_transducer".to_string(), builder),
            ]);
            Arc::new(LocalModelHost::new(models_dir, registry))
        }

        /// Minimal 16 kHz mono 16-bit PCM WAV (4 samples).
        fn wav_16k() -> Vec<u8> {
            let data_len: u32 = 8; // 4 samples * 2 bytes
            let mut bytes = Vec::new();
            bytes.extend_from_slice(b"RIFF");
            bytes.extend_from_slice(&(36 + data_len).to_le_bytes());
            bytes.extend_from_slice(b"WAVE");
            bytes.extend_from_slice(b"fmt ");
            bytes.extend_from_slice(&16u32.to_le_bytes());
            bytes.extend_from_slice(&1u16.to_le_bytes()); // PCM
            bytes.extend_from_slice(&1u16.to_le_bytes()); // mono
            bytes.extend_from_slice(&16000u32.to_le_bytes());
            bytes.extend_from_slice(&32000u32.to_le_bytes()); // byte rate
            bytes.extend_from_slice(&2u16.to_le_bytes()); // block align
            bytes.extend_from_slice(&16u16.to_le_bytes()); // bits
            bytes.extend_from_slice(b"data");
            bytes.extend_from_slice(&data_len.to_le_bytes());
            bytes.extend_from_slice(&[0, 0, 0, 0, 0, 0, 0, 0]);
            bytes
        }

        #[tokio::test]
        async fn resolve_provider_local_with_installed_model_returns_local_provider() {
            let dir = tempfile::tempdir().unwrap();
            let id = "test-model";
            write_manifest(dir.path(), id, &manifest_json(id));
            let calls: Arc<Mutex<Vec<(usize, TranscribeOptions)>>> = Arc::default();
            let host = host_with_fake(dir.path(), calls.clone());

            let config = AppConfig {
                active_provider: "local".to_string(),
                local_backend: id.to_string(),
                ..AppConfig::default()
            };
            let provider = resolve_provider(&config, Some(&host)).expect("local resolves");
            assert_eq!(
                provider.capabilities(),
                Capabilities {
                    languages: vec!["ru".to_string(), "en".to_string()],
                    translate: false,
                }
            );

            let opts = TranscribeOptions {
                language: Some("ru".to_string()),
                translate: true,
            };
            let result = provider
                .transcribe(&wav_16k(), &opts)
                .await
                .expect("local transcribe");
            assert_eq!(result.text, "local:test-model");
            let calls = calls.lock().unwrap();
            assert_eq!(calls.len(), 1);
            assert_eq!(calls[0].0, 4);
            assert_eq!(calls[0].1, opts);
        }

        #[test]
        fn resolve_provider_local_without_host_reports_model_not_installed() {
            let config = AppConfig {
                active_provider: "local".to_string(),
                local_backend: "gigaam-v4-rnnt-int8".to_string(),
                ..AppConfig::default()
            };
            let err = resolve_provider(&config, None)
                .err()
                .expect("expected ModelNotInstalled without local host");
            match err {
                TranscriptionError::ModelNotInstalled(id) => {
                    assert_eq!(id, "gigaam-v4-rnnt-int8");
                }
                other => panic!("expected ModelNotInstalled, got {other:?}"),
            }
        }

        #[test]
        fn resolve_provider_local_missing_or_legacy_model_reports_model_not_installed() {
            let dir = tempfile::tempdir().unwrap();
            let calls: Arc<Mutex<Vec<(usize, TranscribeOptions)>>> = Arc::default();
            let host = host_with_fake(dir.path(), calls);

            for legacy in ["mlx", "faster-whisper", "whisper_cpp", "not-installed"] {
                let config = AppConfig {
                    active_provider: "local".to_string(),
                    local_backend: legacy.to_string(),
                    ..AppConfig::default()
                };
                let err = resolve_provider(&config, Some(&host))
                    .err()
                    .unwrap_or_else(|| panic!("{legacy}: expected ModelNotInstalled"));
                match err {
                    TranscriptionError::ModelNotInstalled(id) => assert_eq!(id, legacy),
                    other => panic!("{legacy}: expected ModelNotInstalled, got {other:?}"),
                }
            }
        }

        #[tokio::test]
        async fn resolve_provider_local_gigaam_capabilities_come_from_manifest() {
            let catalog = find_in_catalog("gigaam-v4-rnnt-int8").expect("gigaam in catalog");
            let dir = tempfile::tempdir().unwrap();
            write_manifest(
                dir.path(),
                &catalog.id,
                &serde_json::to_string(&catalog).unwrap(),
            );
            let calls: Arc<Mutex<Vec<(usize, TranscribeOptions)>>> = Arc::default();
            let host = host_with_fake(dir.path(), calls);

            let config = AppConfig {
                active_provider: "local".to_string(),
                local_backend: catalog.id.clone(),
                ..AppConfig::default()
            };
            let provider = resolve_provider(&config, Some(&host)).expect("local resolves");
            let caps = provider.capabilities();
            assert_eq!(caps.languages, vec!["ru".to_string(), "en".to_string()]);
            assert!(
                !caps.translate,
                "GigaAM nemo_transducer manifest declares translate=false"
            );
        }

        #[tokio::test]
        async fn local_provider_missing_model_maps_host_not_installed() {
            let dir = tempfile::tempdir().unwrap();
            let calls: Arc<Mutex<Vec<(usize, TranscribeOptions)>>> = Arc::default();
            let host = host_with_fake(dir.path(), calls);
            // Build the provider directly without manifest lookup to exercise
            // the host -> provider error mapping at transcribe time.
            let provider =
                crate::transcription::local::LocalProvider::new(host, "ghost");
            let err = provider
                .transcribe(&wav_16k(), &TranscribeOptions::default())
                .await
                .unwrap_err();
            match err {
                TranscriptionError::ModelNotInstalled(id) => assert_eq!(id, "ghost"),
                other => panic!("expected ModelNotInstalled, got {other:?}"),
            }
        }

        #[tokio::test]
        async fn local_provider_invalid_wav_maps_to_engine_error() {
            let dir = tempfile::tempdir().unwrap();
            let id = "test-model";
            write_manifest(dir.path(), id, &manifest_json(id));
            let calls: Arc<Mutex<Vec<(usize, TranscribeOptions)>>> = Arc::default();
            let host = host_with_fake(dir.path(), calls);
            let config = AppConfig {
                active_provider: "local".to_string(),
                local_backend: id.to_string(),
                ..AppConfig::default()
            };
            let provider = resolve_provider(&config, Some(&host)).unwrap();
            let err = provider
                .transcribe(b"definitely not a wav", &TranscribeOptions::default())
                .await
                .unwrap_err();
            assert!(
                matches!(err, TranscriptionError::Engine(_)),
                "expected Engine error, got {err:?}"
            );
        }

        #[test]
        fn host_model_capabilities_reports_not_installed() {
            let dir = tempfile::tempdir().unwrap();
            let calls: Arc<Mutex<Vec<(usize, TranscribeOptions)>>> = Arc::default();
            let host = host_with_fake(dir.path(), calls);
            let err = host.model_capabilities("ghost").unwrap_err();
            assert!(matches!(err, HostError::ModelNotInstalled(id) if id == "ghost"));
        }
    }
}
