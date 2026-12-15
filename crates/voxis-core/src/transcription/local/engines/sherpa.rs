//! sherpa-onnx backed engine for `nemo_transducer` and `whisper` models
//! (PLAN §4.3 / §4.5, Task 5).
//!
//! `build_config` is a pure manifest → recognizer-config translation with
//! filesystem existence checks (no ONNX loading), so it is unit-testable
//! without model weights. `load` constructs the [`OfflineRecognizer`] and
//! wraps it in an engine implementing [`LocalAsrEngine`].

use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use sherpa_onnx::{
    OfflineRecognizer, OfflineRecognizerConfig, OfflineTransducerModelConfig,
    OfflineWhisperModelConfig,
};

use super::{EngineError, LocalAsrEngine};
use crate::transcription::local::audio::TARGET_RATE;
use crate::transcription::local::manifest::LocalModelManifest;
use crate::transcription::{Capabilities, TranscribeOptions, TranscriptionResult};

const ARCH_NEMO_TRANSDUCER: &str = "nemo_transducer";
const ARCH_WHISPER: &str = "whisper";

/// G0b finding: sherpa-whisper's default 6 tokens/s truncates Russian
/// speech mid-sentence; 12 tokens/s drops no words on the eval corpus.
/// This is a per-stream option in sherpa-onnx (not an
/// `OfflineWhisperModelConfig` field), set before `decode`.
const WHISPER_MAX_TOKENS_PER_SECOND: &str = "12";
/// Rust's `OfflineWhisperModelConfig::default()` leaves `tail_paddings` at
/// 0 (the C++ default is -1), which can clip the tail of an utterance.
const WHISPER_TAIL_PADDINGS: i32 = -1;

/// Build the recognizer config using default request options (no language
/// hint, transcription task).
pub(crate) fn build_config(
    m: &LocalModelManifest,
    dir: &Path,
) -> Result<OfflineRecognizerConfig, EngineError> {
    build_config_for(m, dir, None, false)
}

/// Build the recognizer config for the given language hint / translate task.
///
/// Pure apart from existence checks of the files referenced by
/// `manifest.config` (no ONNX loading).
pub(crate) fn build_config_for(
    m: &LocalModelManifest,
    dir: &Path,
    language: Option<&str>,
    translate: bool,
) -> Result<OfflineRecognizerConfig, EngineError> {
    if !matches!(m.architecture.as_str(), ARCH_NEMO_TRANSDUCER | ARCH_WHISPER) {
        return Err(EngineError::UnsupportedArchitecture(m.architecture.clone()));
    }

    let runtime = &m.runtime;
    if runtime.num_threads == 0 {
        return Err(EngineError::InvalidManifest(
            "runtime.num_threads must be greater than 0".to_string(),
        ));
    }
    if runtime.provider != "cpu" {
        return Err(EngineError::InvalidManifest(format!(
            "unsupported runtime.provider '{}' (only 'cpu' is supported)",
            runtime.provider
        )));
    }

    let mut config = OfflineRecognizerConfig::default();
    match m.architecture.as_str() {
        ARCH_NEMO_TRANSDUCER => {
            let encoder = resolve_config_file(m, dir, "encoder")?;
            let decoder = resolve_config_file(m, dir, "decoder")?;
            let joiner = resolve_config_file(m, dir, "joiner")?;
            config.model_config.transducer = OfflineTransducerModelConfig {
                encoder: Some(encoder),
                decoder: Some(decoder),
                joiner: Some(joiner),
            };
            config.model_config.model_type = Some(ARCH_NEMO_TRANSDUCER.to_string());
        }
        ARCH_WHISPER => {
            let encoder = resolve_config_file(m, dir, "encoder")?;
            let decoder = resolve_config_file(m, dir, "decoder")?;
            config.model_config.whisper = OfflineWhisperModelConfig {
                encoder: Some(encoder),
                decoder: Some(decoder),
                language: normalize_language(language).map(str::to_string),
                task: Some(if translate { "translate" } else { "transcribe" }.to_string()),
                tail_paddings: WHISPER_TAIL_PADDINGS,
                enable_token_timestamps: false,
                enable_segment_timestamps: false,
            };
        }
        _ => unreachable!("architecture checked above"),
    }
    config.model_config.tokens = Some(resolve_config_file(m, dir, "tokens")?);
    config.model_config.num_threads = to_i32("runtime.num_threads", runtime.num_threads)?;
    config.model_config.provider = Some("cpu".to_string());
    config.model_config.debug = false;
    config.feat_config.sample_rate = to_i32("runtime.sample_rate", runtime.sample_rate)?;
    config.feat_config.feature_dim = to_i32("runtime.feature_dim", runtime.feature_dim)?;
    if let Some(method) = &runtime.decoding_method {
        config.decoding_method = Some(method.clone());
    }
    Ok(config)
}

fn normalize_language(language: Option<&str>) -> Option<&str> {
    language.filter(|lang| !lang.is_empty() && *lang != "auto")
}

fn to_i32(name: &str, value: u32) -> Result<i32, EngineError> {
    i32::try_from(value)
        .map_err(|_| EngineError::InvalidManifest(format!("{name} value {value} is out of range")))
}

/// Resolve a `manifest.config[key]` entry to an absolute path and verify the
/// file exists inside `dir`.
fn resolve_config_file(
    m: &LocalModelManifest,
    dir: &Path,
    key: &str,
) -> Result<String, EngineError> {
    let rel = m
        .config
        .get(key)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| {
            EngineError::InvalidManifest(format!("manifest '{}' is missing config.{key}", m.id))
        })?;
    let path = dir.join(rel);
    match std::fs::metadata(&path) {
        Ok(meta) if meta.is_file() => Ok(path.to_string_lossy().into_owned()),
        Ok(_) => Err(EngineError::MissingFile(
            path.to_string_lossy().into_owned(),
        )),
        Err(e) if e.kind() == ErrorKind::NotFound => Err(EngineError::MissingFile(
            path.to_string_lossy().into_owned(),
        )),
        Err(e) => Err(EngineError::Io(e)),
    }
}

struct RecognizerState {
    /// Whisper task currently baked into `recognizer`.
    translate: bool,
    recognizer: OfflineRecognizer,
}

struct SherpaEngine {
    manifest: LocalModelManifest,
    dir: PathBuf,
    capabilities: Capabilities,
    state: Mutex<RecognizerState>,
}

impl LocalAsrEngine for SherpaEngine {
    fn transcribe(
        &self,
        pcm16k: &[f32],
        opts: &TranscribeOptions,
    ) -> Result<TranscriptionResult, EngineError> {
        if pcm16k.is_empty() {
            return Ok(TranscriptionResult {
                text: String::new(),
                language: None,
                duration: None,
            });
        }

        let translate = self.capabilities.translate && opts.translate;
        let mut state = self
            .state
            .lock()
            .map_err(|_| EngineError::Infer("local recognizer state lock poisoned".to_string()))?;

        // `task` is a model-config setting in sherpa-onnx 2.0.4 (per-stream
        // `task` is ignored), so rebuild the recognizer only when the
        // translate task changes. Language is applied per stream below.
        if state.translate != translate {
            let config = build_config_for(&self.manifest, &self.dir, None, translate)?;
            let recognizer = OfflineRecognizer::create(&config).ok_or_else(|| {
                EngineError::Load(format!(
                    "sherpa-onnx could not create recognizer for '{}'",
                    self.manifest.id
                ))
            })?;
            state.translate = translate;
            state.recognizer = recognizer;
        }

        let stream = state.recognizer.create_stream();
        if self.manifest.architecture == ARCH_WHISPER {
            stream.set_option("max_tokens_per_second", WHISPER_MAX_TOKENS_PER_SECOND);
            if let Some(lang) = normalize_language(opts.language.as_deref()) {
                stream.set_option("language", lang);
            }
        }
        stream.accept_waveform(TARGET_RATE as i32, pcm16k);
        state.recognizer.decode(&stream);
        let result = stream.get_result().ok_or_else(|| {
            EngineError::Infer("sherpa-onnx returned no recognition result".to_string())
        })?;

        Ok(TranscriptionResult {
            text: result.text,
            language: None,
            duration: None,
        })
    }

    fn capabilities(&self) -> Capabilities {
        self.capabilities.clone()
    }
}

/// Load a sherpa-onnx engine for `m` from model directory `dir`.
pub fn load(m: &LocalModelManifest, dir: &Path) -> Result<Box<dyn LocalAsrEngine>, EngineError> {
    let config = build_config(m, dir)?;
    let recognizer = OfflineRecognizer::create(&config).ok_or_else(|| {
        EngineError::Load(format!(
            "sherpa-onnx could not create recognizer for '{}' (architecture '{}')",
            m.id, m.architecture
        ))
    })?;
    let capabilities = Capabilities {
        languages: m.languages.clone(),
        translate: m.capabilities.translate,
    };
    Ok(Box::new(SherpaEngine {
        manifest: m.clone(),
        dir: dir.to_path_buf(),
        capabilities,
        state: Mutex::new(RecognizerState {
            translate: false,
            recognizer,
        }),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transcription::local::manifest::{catalog, find_in_catalog};
    use serde_json::{json, Value};
    use std::path::{Path, PathBuf};

    const SHA: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

    fn nemo_manifest() -> Value {
        json!({
            "schema": 1,
            "id": "gigaam-v4-rnnt-int8",
            "name": "GigaAM-v4",
            "version": "1",
            "license": "MIT",
            "engine": "sherpa-onnx",
            "architecture": "nemo_transducer",
            "languages": ["ru", "en"],
            "capabilities": { "translate": false },
            "files": [
                { "path": "encoder.int8.onnx", "size": 1, "sha256": SHA },
                { "path": "decoder.onnx", "size": 1, "sha256": SHA },
                { "path": "joiner.onnx", "size": 1, "sha256": SHA },
                { "path": "tokens.txt", "size": 1, "sha256": SHA }
            ],
            "config": {
                "encoder": "encoder.int8.onnx",
                "decoder": "decoder.onnx",
                "joiner": "joiner.onnx",
                "tokens": "tokens.txt"
            },
            "runtime": { "num_threads": 3, "feature_dim": 64, "sample_rate": 16000 }
        })
    }

    fn whisper_manifest() -> Value {
        json!({
            "schema": 1,
            "id": "whisper-large-v3-turbo-int8",
            "name": "Whisper turbo",
            "version": "1",
            "license": "MIT",
            "engine": "sherpa-onnx",
            "architecture": "whisper",
            "languages": ["ru", "en"],
            "capabilities": { "translate": true },
            "files": [
                { "path": "turbo-encoder.int8.onnx", "size": 1, "sha256": SHA },
                { "path": "turbo-decoder.int8.onnx", "size": 1, "sha256": SHA },
                { "path": "turbo-tokens.txt", "size": 1, "sha256": SHA }
            ],
            "config": {
                "encoder": "turbo-encoder.int8.onnx",
                "decoder": "turbo-decoder.int8.onnx",
                "tokens": "turbo-tokens.txt"
            },
            "runtime": { "num_threads": 4 }
        })
    }

    fn materialize(dir: &Path, m: &Value) {
        for file in m["files"].as_array().unwrap() {
            let rel = file["path"].as_str().unwrap();
            std::fs::write(dir.join(rel), b"stub").unwrap();
        }
    }

    fn parse(v: &Value) -> LocalModelManifest {
        LocalModelManifest::parse(&v.to_string()).expect("valid test manifest")
    }

    fn joined(dir: &Path, rel: &str) -> String {
        dir.join(rel).to_string_lossy().into_owned()
    }

    #[test]
    fn nemo_transducer_config_uses_manifest_paths_and_runtime() {
        let dir = tempfile::tempdir().unwrap();
        let v = nemo_manifest();
        materialize(dir.path(), &v);
        let m = parse(&v);

        let config = build_config(&m, dir.path()).expect("build nemo config");

        let transducer = &config.model_config.transducer;
        assert_eq!(
            transducer.encoder.as_deref(),
            Some(joined(dir.path(), "encoder.int8.onnx").as_str())
        );
        assert_eq!(
            transducer.decoder.as_deref(),
            Some(joined(dir.path(), "decoder.onnx").as_str())
        );
        assert_eq!(
            transducer.joiner.as_deref(),
            Some(joined(dir.path(), "joiner.onnx").as_str())
        );
        assert_eq!(
            config.model_config.tokens.as_deref(),
            Some(joined(dir.path(), "tokens.txt").as_str())
        );
        assert_eq!(
            config.model_config.model_type.as_deref(),
            Some("nemo_transducer")
        );
        assert_eq!(config.model_config.num_threads, 3);
        assert_eq!(config.model_config.provider.as_deref(), Some("cpu"));
        assert_eq!(config.feat_config.sample_rate, 16000);
        assert_eq!(config.feat_config.feature_dim, 64);
        // Whisper-only family must stay empty.
        assert!(config.model_config.whisper.encoder.is_none());
    }

    #[test]
    fn whisper_config_uses_manifest_paths_and_safe_token_settings() {
        let dir = tempfile::tempdir().unwrap();
        let v = whisper_manifest();
        materialize(dir.path(), &v);
        let m = parse(&v);

        let config = build_config(&m, dir.path()).expect("build whisper config");

        let whisper = &config.model_config.whisper;
        assert_eq!(
            whisper.encoder.as_deref(),
            Some(joined(dir.path(), "turbo-encoder.int8.onnx").as_str())
        );
        assert_eq!(
            whisper.decoder.as_deref(),
            Some(joined(dir.path(), "turbo-decoder.int8.onnx").as_str())
        );
        assert_eq!(
            config.model_config.tokens.as_deref(),
            Some(joined(dir.path(), "turbo-tokens.txt").as_str())
        );
        assert_eq!(whisper.language, None);
        assert_eq!(whisper.task.as_deref(), Some("transcribe"));
        // G0b finding: Rust struct default 0 truncates tails; force -1.
        assert_eq!(whisper.tail_paddings, -1);
        assert_eq!(config.model_config.num_threads, 4);
        assert_eq!(config.model_config.provider.as_deref(), Some("cpu"));
        assert_eq!(config.feat_config.sample_rate, 16000);
        // Catalog whisper runtime omits feature_dim → manifest default 80.
        assert_eq!(config.feat_config.feature_dim, 80);
        // Transducer family must stay empty.
        assert!(config.model_config.transducer.encoder.is_none());
    }

    #[test]
    fn whisper_translate_maps_to_task_translate() {
        let dir = tempfile::tempdir().unwrap();
        let v = whisper_manifest();
        materialize(dir.path(), &v);
        let m = parse(&v);

        let config =
            build_config_for(&m, dir.path(), Some("ru"), true).expect("build translate config");
        let whisper = &config.model_config.whisper;
        assert_eq!(whisper.task.as_deref(), Some("translate"));
        assert_eq!(whisper.language.as_deref(), Some("ru"));

        let config =
            build_config_for(&m, dir.path(), Some("ru"), false).expect("build transcribe config");
        let whisper = &config.model_config.whisper;
        assert_eq!(whisper.task.as_deref(), Some("transcribe"));
        assert_eq!(whisper.language.as_deref(), Some("ru"));

        // "auto" / empty language hints mean auto-detect.
        for lang in [None, Some("auto"), Some("")] {
            let config = build_config_for(&m, dir.path(), lang, false).expect("build auto config");
            assert_eq!(config.model_config.whisper.language, None);
            assert_eq!(
                config.model_config.whisper.task.as_deref(),
                Some("transcribe")
            );
        }
    }

    #[test]
    fn unknown_architecture_is_rejected() {
        let dir = tempfile::tempdir().unwrap();
        let mut m = parse(&whisper_manifest());
        m.architecture = "ctc".to_string();
        match build_config(&m, dir.path()) {
            Err(EngineError::UnsupportedArchitecture(arch)) => assert_eq!(arch, "ctc"),
            other => panic!("expected UnsupportedArchitecture, got {other:?}"),
        }
    }

    #[test]
    fn missing_file_reports_path() {
        let dir = tempfile::tempdir().unwrap();
        let v = nemo_manifest();
        materialize(dir.path(), &v);
        let m = parse(&v);
        std::fs::remove_file(dir.path().join("decoder.onnx")).unwrap();

        match build_config(&m, dir.path()) {
            Err(EngineError::MissingFile(path)) => {
                assert_eq!(path, joined(dir.path(), "decoder.onnx"));
            }
            other => panic!("expected MissingFile, got {other:?}"),
        }
    }

    #[test]
    fn missing_config_entry_is_invalid_manifest() {
        let dir = tempfile::tempdir().unwrap();
        let mut v = nemo_manifest();
        v["config"].as_object_mut().unwrap().remove("joiner");
        // joiner.onnx stays in files[] (files may be wider than config).
        materialize(dir.path(), &v);
        let m = parse(&v);
        match build_config(&m, dir.path()) {
            Err(EngineError::InvalidManifest(msg)) => assert!(msg.contains("joiner"), "{msg}"),
            other => panic!("expected InvalidManifest, got {other:?}"),
        }
    }

    #[test]
    fn catalog_gigaam_manifest_yields_feature_dim_64() {
        let gigaam = find_in_catalog("gigaam-v4-rnnt-int8").expect("catalog entry");
        let dir = tempfile::tempdir().unwrap();
        for rel in gigaam.config.values() {
            std::fs::write(dir.path().join(rel), b"stub").unwrap();
        }

        let config = build_config(&gigaam, dir.path()).expect("build catalog gigaam config");
        assert_eq!(config.feat_config.feature_dim, 64);
        assert_eq!(config.feat_config.sample_rate, 16000);
        assert_eq!(config.model_config.num_threads, 4);
        assert_eq!(
            config.model_config.model_type.as_deref(),
            Some("nemo_transducer")
        );
        let expected_encoder: PathBuf = dir.path().join("encoder.int8.onnx");
        assert_eq!(
            config.model_config.transducer.encoder.as_deref(),
            Some(expected_encoder.to_string_lossy().as_ref())
        );
    }

    #[test]
    fn catalog_whisper_manifest_builds() {
        let whisper = find_in_catalog("whisper-large-v3-turbo-int8").expect("catalog entry");
        let dir = tempfile::tempdir().unwrap();
        for rel in whisper.config.values() {
            std::fs::write(dir.path().join(rel), b"stub").unwrap();
        }

        let config = build_config(&whisper, dir.path()).expect("build catalog whisper config");
        assert_eq!(config.feat_config.feature_dim, 80);
        assert_eq!(config.model_config.whisper.tail_paddings, -1);
        assert_eq!(
            config.model_config.whisper.task.as_deref(),
            Some("transcribe")
        );
        assert_eq!(config.model_config.transducer.encoder, None);
        // Sanity: catalog has both entries and they are distinct architectures.
        assert_eq!(catalog().len(), 2);
    }
}
