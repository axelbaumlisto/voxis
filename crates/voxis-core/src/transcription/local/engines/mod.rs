//! Local ASR engine abstraction + architecture registry (PLAN §4.3).
//!
//! Engines are pure in-process transcribers: they take 16 kHz mono PCM and
//! return a [`TranscriptionResult`]. The [`EngineRegistry`] maps a manifest
//! `architecture` to a builder so the host can load a model directory
//! without knowing which sherpa-onnx model family backs it.

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use thiserror::Error;

use crate::transcription::local::manifest::LocalModelManifest;
use crate::transcription::{Capabilities, TranscribeOptions, TranscriptionResult};

pub mod sherpa;

/// Errors raised while loading or running a local engine.
#[derive(Debug, Error)]
pub enum EngineError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("invalid manifest: {0}")]
    InvalidManifest(String),
    #[error("unsupported architecture: {0}")]
    UnsupportedArchitecture(String),
    #[error("missing model file: {0}")]
    MissingFile(String),
    #[error("failed to load local model: {0}")]
    Load(String),
    #[error("feature dimension mismatch: {0}")]
    FeatureDimMismatch(String),
    #[error("local inference failed: {0}")]
    Infer(String),
}

impl EngineError {
    /// Stable, language-independent error code for the UI/i18n table.
    pub fn code(&self) -> &'static str {
        match self {
            EngineError::Io(_) => "io",
            EngineError::InvalidManifest(_) => "invalid_manifest",
            EngineError::UnsupportedArchitecture(_) => "unsupported_architecture",
            EngineError::MissingFile(_) => "missing_file",
            EngineError::Load(_) => "engine_load",
            EngineError::FeatureDimMismatch(_) => "feature_dim_mismatch",
            EngineError::Infer(_) => "engine",
        }
    }
}

/// In-process local ASR engine (PLAN §4.3). Streaming is out of scope, so
/// capabilities carry only languages + translate.
pub trait LocalAsrEngine: Send + Sync {
    /// Transcribe 16 kHz mono PCM samples.
    fn transcribe(
        &self,
        pcm16k: &[f32],
        opts: &TranscribeOptions,
    ) -> Result<TranscriptionResult, EngineError>;

    /// Languages and features advertised by the loaded manifest.
    fn capabilities(&self) -> Capabilities;
}

/// Factory that loads one engine instance from a manifest + model directory.
pub type Builder = Arc<
    dyn Fn(&LocalModelManifest, &Path) -> Result<Box<dyn LocalAsrEngine>, EngineError>
        + Send
        + Sync,
>;

/// Maps manifest `architecture` strings to engine builders.
pub struct EngineRegistry {
    builders: HashMap<String, Builder>,
}

impl EngineRegistry {
    /// Registry with the two bundled architectures (PLAN §4.5):
    /// `nemo_transducer` and `whisper`, both backed by sherpa-onnx.
    pub fn builtin() -> Self {
        Self::with([
            (
                "nemo_transducer".to_string(),
                Arc::new(sherpa::load) as Builder,
            ),
            ("whisper".to_string(), Arc::new(sherpa::load) as Builder),
        ])
    }

    /// Build a registry from arbitrary `(architecture, builder)` pairs
    /// (used by host tests with stateful fake engines).
    pub fn with<I>(builders: I) -> Self
    where
        I: IntoIterator<Item = (String, Builder)>,
    {
        Self {
            builders: builders.into_iter().collect(),
        }
    }

    /// Load the engine for `manifest.architecture`, or fail with
    /// [`EngineError::UnsupportedArchitecture`].
    pub fn load(
        &self,
        manifest: &LocalModelManifest,
        dir: &Path,
    ) -> Result<Box<dyn LocalAsrEngine>, EngineError> {
        let builder = self
            .builders
            .get(&manifest.architecture)
            .ok_or_else(|| EngineError::UnsupportedArchitecture(manifest.architecture.clone()))?;
        builder(manifest, dir)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicUsize, Ordering};

    const SHA: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";

    fn manifest_for(arch: &str) -> LocalModelManifest {
        let mut config = serde_json::Map::new();
        config.insert("encoder".into(), json!("encoder.onnx"));
        config.insert("decoder".into(), json!("decoder.onnx"));
        config.insert("tokens".into(), json!("tokens.txt"));
        if arch == "nemo_transducer" {
            config.insert("joiner".into(), json!("joiner.onnx"));
        }
        let mut files = vec![
            json!({ "path": "encoder.onnx", "size": 1, "sha256": SHA }),
            json!({ "path": "decoder.onnx", "size": 1, "sha256": SHA }),
            json!({ "path": "tokens.txt", "size": 1, "sha256": SHA }),
        ];
        if arch == "nemo_transducer" {
            files.push(json!({ "path": "joiner.onnx", "size": 1, "sha256": SHA }));
        }
        let v = json!({
            "schema": 1,
            "id": "test-model",
            "name": "Test",
            "version": "1",
            "license": "MIT",
            "engine": "sherpa-onnx",
            "architecture": arch,
            "languages": ["ru", "en"],
            "capabilities": { "translate": arch == "whisper" },
            "files": files,
            "config": config,
            "runtime": { "num_threads": 2 }
        });
        LocalModelManifest::parse(&v.to_string()).unwrap()
    }

    fn assert_send_sync<T: Send + Sync>() {}

    #[test]
    fn engine_error_codes_are_stable() {
        assert_eq!(
            EngineError::Io(std::io::Error::other("x")).code(),
            "io"
        );
        assert_eq!(EngineError::InvalidManifest("x".into()).code(), "invalid_manifest");
        assert_eq!(
            EngineError::UnsupportedArchitecture("ctc".into()).code(),
            "unsupported_architecture"
        );
        assert_eq!(EngineError::MissingFile("x".into()).code(), "missing_file");
        assert_eq!(EngineError::Load("x".into()).code(), "engine_load");
        assert_eq!(
            EngineError::FeatureDimMismatch("x".into()).code(),
            "feature_dim_mismatch"
        );
        assert_eq!(EngineError::Infer("x".into()).code(), "engine");
    }

    #[test]
    fn builtin_registers_both_architectures() {
        assert_send_sync::<EngineRegistry>();
        let dir = tempfile::tempdir().unwrap();
        let registry = EngineRegistry::builtin();

        for arch in ["nemo_transducer", "whisper"] {
            let m = manifest_for(arch);
            // No model files in `dir`, so the registered sherpa builder runs
            // and fails with MissingFile (rather than UnsupportedArchitecture).
            let err = registry
                .load(&m, dir.path())
                .err()
                .unwrap_or_else(|| panic!("{arch}: expected load error"));
            match err {
                EngineError::MissingFile(p) => {
                    assert!(p.contains("encoder.onnx"), "unexpected path {p}");
                }
                other => panic!("{arch}: expected MissingFile, got {other:?}"),
            }
        }
    }

    #[test]
    fn unknown_architecture_is_rejected() {
        let dir = tempfile::tempdir().unwrap();
        let mut m = manifest_for("whisper");
        m.architecture = "ctc".to_string();
        let err = EngineRegistry::builtin()
            .load(&m, dir.path())
            .err()
            .expect("unknown architecture must fail");
        match err {
            EngineError::UnsupportedArchitecture(arch) => assert_eq!(arch, "ctc"),
            other => panic!("expected UnsupportedArchitecture, got {other:?}"),
        }
    }

    struct FakeEngine {
        text: String,
        capabilities: Capabilities,
        last_opts: std::sync::Mutex<Option<TranscribeOptions>>,
    }

    impl LocalAsrEngine for FakeEngine {
        fn transcribe(
            &self,
            _pcm16k: &[f32],
            opts: &TranscribeOptions,
        ) -> Result<TranscriptionResult, EngineError> {
            *self.last_opts.lock().unwrap() = Some(opts.clone());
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

    #[test]
    fn registry_with_fake_builder_is_stateful() {
        let loads = Arc::new(AtomicUsize::new(0));
        let dir = tempfile::tempdir().unwrap();
        let expected_dir: PathBuf = dir.path().to_path_buf();

        let counter = loads.clone();
        let builder: Builder = Arc::new(move |m, d| {
            counter.fetch_add(1, Ordering::SeqCst);
            assert_eq!(m.id, "fake-model");
            assert_eq!(d, expected_dir.as_path());
            Ok(Box::new(FakeEngine {
                text: format!("fake:{}", m.architecture),
                capabilities: Capabilities {
                    languages: m.languages.clone(),
                    translate: m.capabilities.translate,
                },
                last_opts: std::sync::Mutex::new(None),
            }))
        });

        let registry = EngineRegistry::with(vec![("fake".to_string(), builder)]);
        let mut m = manifest_for("whisper");
        m.id = "fake-model".to_string();
        m.architecture = "fake".to_string();

        let engine1 = registry.load(&m, dir.path()).expect("first load");
        let engine2 = registry.load(&m, dir.path()).expect("second load");
        assert_eq!(loads.load(Ordering::SeqCst), 2);

        let opts = TranscribeOptions {
            language: Some("ru".to_string()),
            translate: true,
        };
        let result = engine1.transcribe(&[0.0; 16], &opts).unwrap();
        assert_eq!(result.text, "fake:fake");
        assert_eq!(result.language, None);
        assert_eq!(result.duration, None);

        let caps = engine2.capabilities();
        assert_eq!(caps.languages, vec!["ru", "en"]);
        assert!(caps.translate);
    }
}
