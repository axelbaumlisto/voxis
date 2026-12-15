//! Local transcription provider (PLAN §4.3 / §4.6 / Task 7).
//!
//! Adapts WAV bytes + [`TranscribeOptions`] to the long-lived
//! [`LocalModelHost`]: decode/resample to 16 kHz mono PCM, delegate to the
//! host (which lazily loads/caches the engine and runs inference on a blocking
//! thread), and translate [`HostError`] into the provider-agnostic
//! [`TranscriptionError`] contract.

use std::sync::Arc;

use async_trait::async_trait;

use super::audio::wav_to_pcm16k;
use super::host::{HostError, LocalModelHost};
use crate::transcription::{
    Capabilities, TranscribeOptions, TranscriptionError, TranscriptionProvider,
    TranscriptionResult,
};

/// Local in-process ASR provider bound to one model id on a shared host.
pub struct LocalProvider {
    host: Arc<LocalModelHost>,
    model_id: String,
    capabilities: Capabilities,
}

impl LocalProvider {
    /// Create a provider for `model_id`, reading advertised capabilities from
    /// the installed manifest (falling back to empty/default capabilities if
    /// the manifest cannot be read right now; transcription will still return
    /// the typed `ModelNotInstalled`/`Engine` error).
    pub fn new(host: Arc<LocalModelHost>, model_id: impl Into<String>) -> Self {
        let model_id = model_id.into();
        let capabilities = host.model_capabilities(&model_id).unwrap_or_default();
        Self {
            host,
            model_id,
            capabilities,
        }
    }

    /// Create a provider with already-resolved manifest capabilities (avoids a
    /// second manifest read on the `resolve_provider` hot path).
    pub(crate) fn with_capabilities(
        host: Arc<LocalModelHost>,
        model_id: impl Into<String>,
        capabilities: Capabilities,
    ) -> Self {
        Self {
            host,
            model_id: model_id.into(),
            capabilities,
        }
    }

    /// Model id this provider transcribes with.
    pub fn model_id(&self) -> &str {
        &self.model_id
    }
}

#[async_trait]
impl TranscriptionProvider for LocalProvider {
    async fn transcribe(
        &self,
        wav: &[u8],
        opts: &TranscribeOptions,
    ) -> Result<TranscriptionResult, TranscriptionError> {
        let pcm = wav_to_pcm16k(wav)
            .map_err(|e| TranscriptionError::Engine(e.to_string()))?;
        self.host
            .transcribe(&self.model_id, pcm, opts.clone())
            .await
            .map_err(|err| match err {
                HostError::ModelNotInstalled(id) => TranscriptionError::ModelNotInstalled(id),
                other => TranscriptionError::Engine(other.to_string()),
            })
    }

    fn capabilities(&self) -> Capabilities {
        self.capabilities.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transcription::local::{
        Builder, EngineError, EngineRegistry, LocalAsrEngine,
    };
    use serde_json::json;
    use std::path::Path;
    use std::sync::Mutex;

    const SHA: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";

    fn manifest_json(id: &str, translate: bool) -> String {
        json!({
            "schema": 1,
            "id": id,
            "name": "Test Model",
            "version": "1",
            "license": "MIT",
            "engine": "sherpa-onnx",
            "architecture": "whisper",
            "languages": ["ru", "en"],
            "capabilities": { "translate": translate },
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

    fn write_model(models_dir: &Path, id: &str, manifest: &str) {
        let dir = models_dir.join(id);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("manifest.json"), manifest).unwrap();
    }

    struct FakeEngine;

    impl LocalAsrEngine for FakeEngine {
        fn transcribe(
            &self,
            _pcm16k: &[f32],
            _opts: &TranscribeOptions,
        ) -> Result<TranscriptionResult, EngineError> {
            Ok(TranscriptionResult {
                text: "fake".to_string(),
                language: None,
                duration: None,
            })
        }

        fn capabilities(&self) -> Capabilities {
            Capabilities::default()
        }
    }

    fn host(models_dir: &Path) -> Arc<LocalModelHost> {
        let builder: Builder = Arc::new(|_m, _dir| Ok(Box::new(FakeEngine)));
        let registry = EngineRegistry::with(vec![("whisper".to_string(), builder)]);
        Arc::new(LocalModelHost::new(models_dir, registry))
    }

    fn wav_16k() -> Vec<u8> {
        let data_len: u32 = 4;
        let mut bytes = Vec::new();
        bytes.extend_from_slice(b"RIFF");
        bytes.extend_from_slice(&(36 + data_len).to_le_bytes());
        bytes.extend_from_slice(b"WAVE");
        bytes.extend_from_slice(b"fmt ");
        bytes.extend_from_slice(&16u32.to_le_bytes());
        bytes.extend_from_slice(&1u16.to_le_bytes());
        bytes.extend_from_slice(&1u16.to_le_bytes());
        bytes.extend_from_slice(&16000u32.to_le_bytes());
        bytes.extend_from_slice(&32000u32.to_le_bytes());
        bytes.extend_from_slice(&2u16.to_le_bytes());
        bytes.extend_from_slice(&16u16.to_le_bytes());
        bytes.extend_from_slice(b"data");
        bytes.extend_from_slice(&data_len.to_le_bytes());
        bytes.extend_from_slice(&[0, 0, 0, 0]);
        bytes
    }

    #[test]
    fn capabilities_are_read_from_manifest() {
        let dir = tempfile::tempdir().unwrap();
        write_model(dir.path(), "m", &manifest_json("m", true));
        let provider = LocalProvider::new(host(dir.path()), "m");
        assert_eq!(provider.model_id(), "m");
        assert_eq!(
            provider.capabilities(),
            Capabilities {
                languages: vec!["ru".to_string(), "en".to_string()],
                translate: true,
            }
        );
    }

    #[test]
    fn capabilities_fall_back_to_default_when_manifest_missing() {
        let dir = tempfile::tempdir().unwrap();
        let provider = LocalProvider::new(host(dir.path()), "missing");
        assert_eq!(provider.capabilities(), Capabilities::default());
    }

    #[tokio::test]
    async fn missing_model_transcribe_maps_to_model_not_installed() {
        let dir = tempfile::tempdir().unwrap();
        let provider = LocalProvider::new(host(dir.path()), "missing");
        let err = provider
            .transcribe(&wav_16k(), &TranscribeOptions::default())
            .await
            .unwrap_err();
        match err {
            TranscriptionError::ModelNotInstalled(id) => assert_eq!(id, "missing"),
            other => panic!("expected ModelNotInstalled, got {other:?}"),
        }
    }

    #[tokio::test]
    async fn transcribe_success_returns_engine_text() {
        let dir = tempfile::tempdir().unwrap();
        write_model(dir.path(), "m", &manifest_json("m", false));
        let provider = LocalProvider::new(host(dir.path()), "m");
        let result = provider
            .transcribe(&wav_16k(), &TranscribeOptions::default())
            .await
            .unwrap();
        assert_eq!(result.text, "fake");
    }

    #[tokio::test]
    async fn engine_inference_error_maps_to_engine() {
        let dir = tempfile::tempdir().unwrap();
        write_model(dir.path(), "m", &manifest_json("m", false));
        let calls = Arc::new(Mutex::new(0usize));
        let calls_for_builder = calls.clone();
        let builder: Builder = Arc::new(move |_m, _dir| {
            *calls_for_builder.lock().unwrap() += 1;
            struct Failing;
            impl LocalAsrEngine for Failing {
                fn transcribe(
                    &self,
                    _pcm16k: &[f32],
                    _opts: &TranscribeOptions,
                ) -> Result<TranscriptionResult, EngineError> {
                    Err(EngineError::Infer("infer boom".to_string()))
                }
                fn capabilities(&self) -> Capabilities {
                    Capabilities::default()
                }
            }
            Ok(Box::new(Failing))
        });
        let registry = EngineRegistry::with(vec![("whisper".to_string(), builder)]);
        let host = Arc::new(LocalModelHost::new(dir.path(), registry));
        let provider = LocalProvider::new(host, "m");
        let err = provider
            .transcribe(&wav_16k(), &TranscribeOptions::default())
            .await
            .unwrap_err();
        match err {
            TranscriptionError::Engine(msg) => {
                assert!(msg.contains("infer boom"), "unexpected message: {msg}")
            }
            other => panic!("expected Engine, got {other:?}"),
        }
        assert_eq!(*calls.lock().unwrap(), 1);
    }
}
