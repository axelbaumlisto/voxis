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
use crate::transcription::local::manifest::{
    LocalModelManifest, DEFAULT_FEATURE_DIM, DEFAULT_PROVIDER, PROVIDER_COREML,
};
use crate::transcription::local::onnx_meta;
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
    let provider = effective_provider(&runtime.provider, cfg!(target_os = "macos"))?;

    // Explicit `runtime.feature_dim` always wins. When omitted, a
    // `nemo_transducer` encoder's feature dimension is read from the ONNX
    // graph metadata (e.g. 64 for GigaAM, 80 for Parakeet-like models);
    // anything unrecognised falls back to the 80-bin default.
    let encoder = resolve_config_file(m, dir, "encoder")?;
    let feature_dim = match runtime.feature_dim {
        Some(dim) => dim,
        None if m.architecture == ARCH_NEMO_TRANSDUCER => {
            onnx_meta::detect_feature_dim(Path::new(&encoder)).unwrap_or(DEFAULT_FEATURE_DIM)
        }
        None => DEFAULT_FEATURE_DIM,
    };

    let mut config = OfflineRecognizerConfig::default();
    match m.architecture.as_str() {
        ARCH_NEMO_TRANSDUCER => {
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
    config.model_config.provider = Some(provider.to_string());
    config.model_config.debug = false;
    config.feat_config.sample_rate = to_i32("runtime.sample_rate", runtime.sample_rate)?;
    config.feat_config.feature_dim = to_i32("runtime.feature_dim", feature_dim)?;
    if let Some(method) = &runtime.decoding_method {
        config.decoding_method = Some(method.clone());
    }
    Ok(config)
}

/// Resolve the manifest's `runtime.provider` to the provider string actually
/// passed to sherpa-onnx.
///
/// - `"cpu"` → `"cpu"`.
/// - `"coreml"` on macOS → `"coreml"`. The prebuilt macOS `sherpa-onnx`
///   static libraries already contain the ONNX Runtime CoreML execution
///   provider; crate `sherpa-onnx` 2.0.4 exposes no `coreml` Cargo feature
///   (only `static`/`shared`), so opting in is purely a runtime config choice.
/// - `"coreml"` on non-macOS → logged warning + `"cpu"` (CoreML is Apple-only;
///   manifests are portable, so a coreml manifest must not fail to load on
///   Linux/Windows).
/// - anything else → `InvalidManifest` (defensive: `validate()` already
///   rejects unknown providers, but `build_config` can be called on a
///   programmatically-built manifest).
pub(crate) fn effective_provider(
    requested: &str,
    is_macos: bool,
) -> Result<&'static str, EngineError> {
    match requested {
        DEFAULT_PROVIDER => Ok(DEFAULT_PROVIDER),
        PROVIDER_COREML if is_macos => Ok(PROVIDER_COREML),
        PROVIDER_COREML => {
            tracing::warn!(
                requested = %requested,
                "runtime.provider 'coreml' is only available on macOS builds; using 'cpu'"
            );
            Ok(DEFAULT_PROVIDER)
        }
        other => Err(EngineError::InvalidManifest(format!(
            "unsupported runtime.provider '{other}' (expected 'cpu' or 'coreml')"
        ))),
    }
}

/// Create a recognizer for `requested_provider`, falling back to CPU when
/// CoreML creation fails (for example a model op the CoreML EP cannot
/// execute, or a runtime image without the EP compiled in). Any other
/// provider failure is returned unchanged — there is nothing to fall back to.
pub(crate) fn create_with_provider_fallback<T, F>(
    requested_provider: &str,
    mut create: F,
) -> Result<T, EngineError>
where
    F: FnMut(&str) -> Result<T, EngineError>,
{
    match create(requested_provider) {
        Ok(created) => Ok(created),
        Err(err) if requested_provider == PROVIDER_COREML => {
            tracing::warn!(
                error = %err,
                "CoreML execution provider failed to create local recognizer; falling back to 'cpu'"
            );
            create(DEFAULT_PROVIDER)
        }
        Err(err) => Err(err),
    }
}

/// Build the recognizer for `config`, applying the CoreML → CPU fallback on
/// creation failure.
fn create_recognizer_with_provider_fallback(
    m: &LocalModelManifest,
    config: &OfflineRecognizerConfig,
) -> Result<OfflineRecognizer, EngineError> {
    let requested = config
        .model_config
        .provider
        .as_deref()
        .unwrap_or(DEFAULT_PROVIDER);
    create_with_provider_fallback(requested, |provider| {
        let mut attempt = config.clone();
        attempt.model_config.provider = Some(provider.to_string());
        create_recognizer(m, &attempt)
    })
}

fn normalize_language(language: Option<&str>) -> Option<&str> {
    language.filter(|lang| !lang.is_empty() && *lang != "auto")
}

fn to_i32(name: &str, value: u32) -> Result<i32, EngineError> {
    i32::try_from(value)
        .map_err(|_| EngineError::InvalidManifest(format!("{name} value {value} is out of range")))
}

/// Hint appended to feature-dimension mismatch errors.
const FEATURE_DIM_HINT: &str = "Set runtime.feature_dim explicitly in manifest.json (for example 64 for GigaAM or 80 for Whisper) if auto-detection does not match the encoder.";

/// True when a sherpa-onnx / ONNX Runtime error message reports an input
/// shape or dimension mismatch (which usually means the wrong `feature_dim`).
fn is_feature_dim_shape_error(message: &str) -> bool {
    let lower = message.to_ascii_lowercase();
    [
        "shape",
        "dimension",
        "dims",
        "input size",
        "size mismatch",
        "unexpected input",
    ]
    .iter()
    .any(|needle| lower.contains(needle))
}

/// Convert a shape/dimension failure message into a distinct
/// `FeatureDimMismatch` error carrying a `runtime.feature_dim` hint.
pub(crate) fn shape_mismatch_error(message: &str) -> Option<EngineError> {
    if !is_feature_dim_shape_error(message) {
        return None;
    }
    Some(EngineError::FeatureDimMismatch(format!(
        "{message}. {FEATURE_DIM_HINT}"
    )))
}

/// Map a recognizer-load failure, preserving shape mismatches as their own
/// error code.
pub(crate) fn map_load_error(message: impl Into<String>) -> EngineError {
    let message = message.into();
    shape_mismatch_error(&message).unwrap_or(EngineError::Load(message))
}

/// Map an inference failure, preserving shape mismatches as their own error
/// code.
pub(crate) fn map_infer_error(message: impl Into<String>) -> EngineError {
    let message = message.into();
    shape_mismatch_error(&message).unwrap_or(EngineError::Infer(message))
}

/// Build the recognizer for `m`/`config` and map creation failures to stable
/// engine error codes. When `feature_dim` was auto-detected (omitted in the
/// manifest) a creation failure on a transducer is almost always a shape
/// mismatch, so it gets the actionable `feature_dim_mismatch` code.
fn create_recognizer(
    m: &LocalModelManifest,
    config: &OfflineRecognizerConfig,
) -> Result<OfflineRecognizer, EngineError> {
    OfflineRecognizer::create(config).ok_or_else(|| {
        let detail = format!(
            "sherpa-onnx could not create recognizer for '{}' (architecture '{}', feature_dim={})",
            m.id, m.architecture, config.feat_config.feature_dim
        );
        if m.architecture == ARCH_NEMO_TRANSDUCER && m.runtime.feature_dim.is_none() {
            EngineError::FeatureDimMismatch(format!("{detail}. {FEATURE_DIM_HINT}"))
        } else {
            map_load_error(detail)
        }
    })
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
            .map_err(|_| map_infer_error("local recognizer state lock poisoned"))?;

        // `task` is a model-config setting in sherpa-onnx 2.0.4 (per-stream
        // `task` is ignored), so rebuild the recognizer only when the
        // translate task changes. Language is applied per stream below.
        if state.translate != translate {
            let config = build_config_for(&self.manifest, &self.dir, None, translate)?;
            let recognizer = create_recognizer_with_provider_fallback(&self.manifest, &config)?;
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
        let result = stream
            .get_result()
            .ok_or_else(|| map_infer_error("sherpa-onnx returned no recognition result"))?;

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
    let recognizer = create_recognizer_with_provider_fallback(m, &config)?;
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
        // Whisper runtime omits feature_dim → 80-bin fallback (Whisper's
        // frontend is always 80 bins; no auto-detection is attempted).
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

    fn nemo_manifest_without_feature_dim() -> Value {
        let mut v = nemo_manifest();
        v["runtime"] = json!({ "num_threads": 3, "sample_rate": 16000 });
        v
    }

    #[test]
    fn nemo_transducer_autodetects_feature_dim_from_encoder_graph() {
        use crate::transcription::local::onnx_meta::test_support::model_with_input_shape;

        let dir = tempfile::tempdir().unwrap();
        let v = nemo_manifest_without_feature_dim();
        materialize(dir.path(), &v);
        let m = parse(&v);
        assert_eq!(m.runtime.feature_dim, None);
        // GigaAM-like encoder input shape [1, 64, T].
        std::fs::write(
            dir.path().join("encoder.int8.onnx"),
            model_with_input_shape(&[Some(1), Some(64), None]),
        )
        .unwrap();

        let config = build_config(&m, dir.path()).expect("build auto config");
        assert_eq!(config.feat_config.feature_dim, 64);
    }

    #[test]
    fn explicit_feature_dim_overrides_encoder_graph() {
        use crate::transcription::local::onnx_meta::test_support::model_with_input_shape;

        let dir = tempfile::tempdir().unwrap();
        let mut v = nemo_manifest_without_feature_dim();
        v["runtime"]["feature_dim"] = json!(80);
        materialize(dir.path(), &v);
        let m = parse(&v);
        assert_eq!(m.runtime.feature_dim, Some(80));
        // The graph says 64, but the explicit manifest value wins.
        std::fs::write(
            dir.path().join("encoder.int8.onnx"),
            model_with_input_shape(&[Some(1), Some(64), None]),
        )
        .unwrap();

        let config = build_config(&m, dir.path()).expect("build explicit config");
        assert_eq!(config.feat_config.feature_dim, 80);
    }

    #[test]
    fn unreadable_encoder_graph_falls_back_to_default_80() {
        let dir = tempfile::tempdir().unwrap();
        let v = nemo_manifest_without_feature_dim();
        materialize(dir.path(), &v);
        // `materialize` writes b"stub" — not a valid ONNX protobuf.
        let m = parse(&v);

        let config = build_config(&m, dir.path()).expect("build fallback config");
        assert_eq!(config.feat_config.feature_dim, 80);
    }

    #[test]
    fn shape_error_messages_map_to_feature_dim_mismatch_with_hint() {
        for message in [
            "Got invalid dimensions for input: audio_signal",
            "Invalid input shape for encoder",
            "input size mismatch: expected 64 got 80",
        ] {
            let err = map_load_error(message);
            assert_eq!(err.code(), "feature_dim_mismatch", "message: {message}");
            let text = err.to_string();
            assert!(
                text.contains("runtime.feature_dim"),
                "mismatch error must mention runtime.feature_dim: {text}"
            );

            let err = map_infer_error(message);
            assert_eq!(err.code(), "feature_dim_mismatch", "message: {message}");
            assert!(err.to_string().contains("runtime.feature_dim"));
        }

        assert!(shape_mismatch_error("file is unreadable").is_none());
        let err = map_infer_error("decoder failed");
        assert_eq!(err.code(), "engine");
        let err = map_load_error("file is unreadable");
        assert_eq!(err.code(), "engine_load");
    }

    #[test]
    fn provider_resolution_prefers_coreml_only_on_macos() {
        assert_eq!(effective_provider("cpu", true).unwrap(), "cpu");
        assert_eq!(effective_provider("cpu", false).unwrap(), "cpu");
        assert_eq!(effective_provider("coreml", true).unwrap(), "coreml");
        // Non-macOS manifests stay portable: warn + cpu rather than failing.
        assert_eq!(effective_provider("coreml", false).unwrap(), "cpu");

        for bad in ["cuda", "directml", ""] {
            let err = effective_provider(bad, true).unwrap_err();
            assert_eq!(err.code(), "invalid_manifest", "provider {bad:?}");
        }
    }

    #[test]
    fn build_config_maps_coreml_provider_per_platform() {
        let dir = tempfile::tempdir().unwrap();
        let mut v = nemo_manifest();
        v["runtime"]["provider"] = json!("coreml");
        materialize(dir.path(), &v);
        let m = parse(&v);
        assert_eq!(m.runtime.provider, "coreml");

        let config = build_config(&m, dir.path()).expect("coreml manifest builds");
        let expected = if cfg!(target_os = "macos") { "coreml" } else { "cpu" };
        assert_eq!(config.model_config.provider.as_deref(), Some(expected));
        // Default (cpu) manifest still maps to cpu.
        let cpu_manifest = parse(&nemo_manifest());
        let cpu_config = build_config(&cpu_manifest, dir.path()).expect("cpu manifest builds");
        assert_eq!(cpu_config.model_config.provider.as_deref(), Some("cpu"));
    }

    #[test]
    fn build_config_rejects_programmatic_unknown_provider() {
        let dir = tempfile::tempdir().unwrap();
        let v = nemo_manifest();
        materialize(dir.path(), &v);
        let mut m = parse(&v);
        m.runtime.provider = "cuda".to_string();
        let err = build_config(&m, dir.path()).unwrap_err();
        assert_eq!(err.code(), "invalid_manifest");
        assert!(err.to_string().contains("cpu") && err.to_string().contains("coreml"), "{err}");
    }

    #[test]
    fn coreml_create_failure_falls_back_to_cpu() {
        let mut calls = Vec::new();
        let created = create_with_provider_fallback::<&str, _>("coreml", |provider| {
            calls.push(provider.to_string());
            if provider == "coreml" {
                Err(EngineError::Load("coreml EP unavailable".to_string()))
            } else {
                Ok("cpu-recognizer")
            }
        })
        .expect("fallback must succeed on cpu");
        assert_eq!(created, "cpu-recognizer");
        assert_eq!(calls, vec!["coreml", "cpu"]);
    }

    #[test]
    fn coreml_success_does_not_retry_on_cpu() {
        let mut calls = Vec::new();
        let created = create_with_provider_fallback::<&str, _>("coreml", |provider| {
            calls.push(provider.to_string());
            Ok("coreml-recognizer")
        })
        .expect("coreml success");
        assert_eq!(created, "coreml-recognizer");
        assert_eq!(calls, vec!["coreml"]);
    }

    #[test]
    fn cpu_create_failure_is_not_retried() {
        let mut calls = 0;
        let err = create_with_provider_fallback::<&str, _>("cpu", |_| {
            calls += 1;
            Err(EngineError::Load("cpu failed".to_string()))
        })
        .unwrap_err();
        assert_eq!(calls, 1);
        assert_eq!(err.code(), "engine_load");
    }

    #[test]
    fn fallback_returns_original_error_when_cpu_also_fails() {
        let mut calls = Vec::new();
        let err = create_with_provider_fallback::<&str, _>("coreml", |provider| {
            calls.push(provider.to_string());
            Err(EngineError::Load(format!("{provider} failed")))
        })
        .unwrap_err();
        assert_eq!(calls, vec!["coreml", "cpu"]);
        assert!(err.to_string().contains("cpu failed"), "{err}");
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
