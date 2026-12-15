//! Local model manifest schema + validation (PLAN §4.5).

use std::collections::BTreeMap;
use std::path::{Component, Path};

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Schema version understood by [`LocalModelManifest::parse`].
pub const MANIFEST_SCHEMA_VERSION: u32 = 1;

/// Engine identifier understood by this build.
pub const ENGINE_SHERPA_ONNX: &str = "sherpa-onnx";

/// Built-in engine architectures (PLAN §4.5 / `EngineRegistry::builtin`).
pub const SUPPORTED_ARCHITECTURES: &[&str] = &["nemo_transducer", "whisper"];

/// Capabilities advertised by a local model.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ModelCapabilities {
    /// Whisper models can translate to English (`task=translate`).
    #[serde(default)]
    pub translate: bool,
}

/// One model artifact on disk (`files[]` entry).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ModelFile {
    /// Relative path inside the model directory.
    pub path: String,
    /// Expected file size in bytes; must be > 0.
    pub size: u64,
    /// Expected SHA-256 as 64 lowercase hex characters.
    pub sha256: String,
    /// Download URL; optional for imported folder manifests.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
}

/// Runtime knobs passed through to the sherpa recognizer.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct RuntimeConfig {
    #[serde(skip_serializing_if = "is_default_num_threads")]
    pub num_threads: u32,
    #[serde(skip_serializing_if = "is_default_provider")]
    pub provider: String,
    /// Encoder input feature dimension. `None` means auto-detect from the
    /// encoder ONNX graph at load time (falling back to [`DEFAULT_FEATURE_DIM`]).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub feature_dim: Option<u32>,
    #[serde(skip_serializing_if = "is_default_sample_rate")]
    pub sample_rate: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub decoding_method: Option<String>,
}

fn is_default_num_threads(v: &u32) -> bool {
    *v == DEFAULT_NUM_THREADS
}
fn is_default_provider(v: &String) -> bool {
    v == DEFAULT_PROVIDER
}
fn is_default_sample_rate(v: &u32) -> bool {
    *v == DEFAULT_SAMPLE_RATE
}

pub const DEFAULT_NUM_THREADS: u32 = 4;
pub const DEFAULT_PROVIDER: &str = "cpu";
/// Opt-in Apple CoreML execution provider (macOS only at runtime; other
/// platforms fall back to CPU with a warning — see `engines::sherpa`).
pub const PROVIDER_COREML: &str = "coreml";
/// Execution providers accepted in `runtime.provider`.
pub const SUPPORTED_PROVIDERS: &[&str] = &[DEFAULT_PROVIDER, PROVIDER_COREML];
/// Fallback feature dimension when `runtime.feature_dim` is omitted and the
/// encoder ONNX graph cannot be inspected (Whisper's 80-bin mel frontend).
pub const DEFAULT_FEATURE_DIM: u32 = 80;
pub const DEFAULT_SAMPLE_RATE: u32 = 16000;

impl Default for RuntimeConfig {
    fn default() -> Self {
        Self {
            num_threads: DEFAULT_NUM_THREADS,
            provider: DEFAULT_PROVIDER.to_string(),
            feature_dim: None,
            sample_rate: DEFAULT_SAMPLE_RATE,
            decoding_method: None,
        }
    }
}

/// `manifest.json` for a local ASR model (PLAN §4.5).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct LocalModelManifest {
    pub schema: u32,
    pub id: String,
    pub name: String,
    pub version: String,
    pub license: String,
    pub engine: String,
    pub architecture: String,
    pub languages: Vec<String>,
    pub capabilities: ModelCapabilities,
    pub files: Vec<ModelFile>,
    pub config: BTreeMap<String, String>,
    #[serde(default)]
    pub runtime: RuntimeConfig,
}

/// Validation / parse errors for local model manifests.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum ManifestError {
    #[error("invalid manifest JSON: {0}")]
    Json(String),
    #[error("unsupported manifest schema {0} (expected {MANIFEST_SCHEMA_VERSION})")]
    UnsupportedSchema(u32),
    #[error("unsupported engine '{0}' (expected '{ENGINE_SHERPA_ONNX}')")]
    UnsupportedEngine(String),
    #[error("unsupported architecture '{0}' (expected one of: nemo_transducer, whisper)")]
    UnsupportedArchitecture(String),
    #[error("invalid model id '{0}': must match ^[a-z0-9][a-z0-9._-]{{0,63}}$, not be '.' or '..', and not end in '.tmp' or '.old'")]
    InvalidId(String),
    #[error("invalid path '{0}': must be relative and contain no '..' components")]
    InvalidPath(String),
    #[error("invalid sha256 for '{path}': expected 64 lowercase hex characters")]
    InvalidSha256 { path: String },
    #[error("invalid size for '{path}': must be greater than 0")]
    InvalidSize { path: String },
    #[error("invalid url for '{path}': must start with https://")]
    InsecureUrl { path: String },
    #[error("config entry '{key}' references '{value}', which is not listed in files[]")]
    ConfigNotCovered { key: String, value: String },
    #[error("languages must not be empty")]
    EmptyLanguages,
    #[error("runtime.num_threads must be greater than 0")]
    InvalidNumThreads,
    #[error("unsupported runtime.provider '{0}' (expected 'cpu' or 'coreml')")]
    UnsupportedProvider(String),
    #[error("bundled catalog is invalid: {0}")]
    Catalog(String),
}

impl ManifestError {
    /// Stable, language-independent error code for the UI/i18n table.
    pub fn code(&self) -> &'static str {
        match self {
            ManifestError::UnsupportedArchitecture(_) => "unsupported_architecture",
            ManifestError::InvalidId(_) => "invalid_model_id",
            ManifestError::InsecureUrl { .. } => "insecure_url",
            ManifestError::Json(_)
            | ManifestError::UnsupportedSchema(_)
            | ManifestError::UnsupportedEngine(_)
            | ManifestError::InvalidPath(_)
            | ManifestError::InvalidSha256 { .. }
            | ManifestError::InvalidSize { .. }
            | ManifestError::ConfigNotCovered { .. }
            | ManifestError::EmptyLanguages
            | ManifestError::InvalidNumThreads
            | ManifestError::UnsupportedProvider(_)
            | ManifestError::Catalog(_) => "invalid_manifest",
        }
    }
}

impl LocalModelManifest {
    /// Parse and validate a manifest JSON document.
    pub fn parse(s: &str) -> Result<Self, ManifestError> {
        let manifest: Self =
            serde_json::from_str(s).map_err(|e| ManifestError::Json(e.to_string()))?;
        manifest.validate()?;
        Ok(manifest)
    }

    /// Enforce every manifest invariant from PLAN §4.5.
    pub fn validate(&self) -> Result<(), ManifestError> {
        if self.schema != MANIFEST_SCHEMA_VERSION {
            return Err(ManifestError::UnsupportedSchema(self.schema));
        }
        if self.engine != ENGINE_SHERPA_ONNX {
            return Err(ManifestError::UnsupportedEngine(self.engine.clone()));
        }
        if !SUPPORTED_ARCHITECTURES.contains(&self.architecture.as_str()) {
            return Err(ManifestError::UnsupportedArchitecture(
                self.architecture.clone(),
            ));
        }
        if !is_valid_id(&self.id) {
            return Err(ManifestError::InvalidId(self.id.clone()));
        }
        if self.languages.is_empty() {
            return Err(ManifestError::EmptyLanguages);
        }

        for file in &self.files {
            validate_relative_path(&file.path)?;
            if file.size == 0 {
                return Err(ManifestError::InvalidSize {
                    path: file.path.clone(),
                });
            }
            if !is_valid_sha256(&file.sha256) {
                return Err(ManifestError::InvalidSha256 {
                    path: file.path.clone(),
                });
            }
            if let Some(url) = &file.url {
                if !is_https_url(url) {
                    return Err(ManifestError::InsecureUrl {
                        path: file.path.clone(),
                    });
                }
            }
        }

        for (key, value) in &self.config {
            validate_relative_path(value)?;
            if !self.files.iter().any(|f| f.path == *value) {
                return Err(ManifestError::ConfigNotCovered {
                    key: key.clone(),
                    value: value.clone(),
                });
            }
        }

        if self.runtime.num_threads == 0 {
            return Err(ManifestError::InvalidNumThreads);
        }
        if !SUPPORTED_PROVIDERS.contains(&self.runtime.provider.as_str()) {
            return Err(ManifestError::UnsupportedProvider(
                self.runtime.provider.clone(),
            ));
        }

        Ok(())
    }
}

/// `^[a-z0-9][a-z0-9._-]{0,63}$`, excluding `.` / `..` and the reserved
/// `.tmp` / `.old` scratch-directory suffixes used by the store.
pub(crate) fn is_valid_id(id: &str) -> bool {
    if id.is_empty()
        || id.len() > 64
        || id == "."
        || id == ".."
        || id.ends_with(".tmp")
        || id.ends_with(".old")
    {
        return false;
    }
    let bytes = id.as_bytes();
    let first = bytes[0];
    if !(first.is_ascii_lowercase() || first.is_ascii_digit()) {
        return false;
    }
    bytes[1..].iter().all(|b| {
        b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'.' | b'_' | b'-')
    })
}

/// Paths must stay inside the model directory: relative, no `..`, no root or
/// Windows drive prefix, and no backslash separators (portable across OSes).
fn validate_relative_path(path: &str) -> Result<(), ManifestError> {
    let invalid = || ManifestError::InvalidPath(path.to_string());
    if path.is_empty() || path.contains('\\') || path.starts_with('/') {
        return Err(invalid());
    }
    let parsed = Path::new(path);
    if parsed.is_absolute() {
        return Err(invalid());
    }
    for component in parsed.components() {
        match component {
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(invalid());
            }
            _ => {}
        }
    }
    Ok(())
}

fn is_valid_sha256(sha: &str) -> bool {
    sha.len() == 64
        && sha
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn is_https_url(url: &str) -> bool {
    url.starts_with("https://") && url.len() > "https://".len()
}

/// Parse and validate a catalog JSON array, skipping invalid entries.
///
/// A malformed top-level document or an individual entry with schema /
/// validation errors is logged via `tracing::error` and omitted instead of
/// panicking the app (F6): one bad catalog record must not crash startup or
/// hide every other model.
pub fn catalog_from_str(src: &str) -> Vec<LocalModelManifest> {
    let values: Vec<serde_json::Value> = match serde_json::from_str(src) {
        Ok(values) => values,
        Err(err) => {
            tracing::error!(error = %err, "local model catalog is not valid JSON; ignoring catalog");
            return Vec::new();
        }
    };
    values
        .into_iter()
        .filter_map(|value| {
            let id = value
                .get("id")
                .and_then(|v| v.as_str())
                .unwrap_or("<unknown>")
                .to_string();
            match serde_json::from_value::<LocalModelManifest>(value) {
                Ok(manifest) => match manifest.validate() {
                    Ok(()) => Some(manifest),
                    Err(err) => {
                        tracing::error!(id = %id, error = %err, "skipping invalid local model catalog entry");
                        None
                    }
                },
                Err(err) => {
                    tracing::error!(id = %id, error = %err, "skipping invalid local model catalog entry");
                    None
                }
            }
        })
        .collect()
}

/// Parse and validate the bundled catalog (`include_str!("catalog.json")`).
///
/// Invalid entries are skipped and logged (see [`catalog_from_str`]).
pub fn catalog() -> Vec<LocalModelManifest> {
    super::catalog::builtin_catalog()
}

/// Look up a catalog entry by id.
pub fn find_in_catalog(id: &str) -> Option<LocalModelManifest> {
    catalog().into_iter().find(|m| m.id == id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};

    const SHA_A: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    const SHA_B: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
    const COMMIT: &str = "963201ca6ea635f0c37efa8b1d1ab62f9b47cdb1";

    fn valid_manifest_json() -> Value {
        json!({
            "schema": 1,
            "id": "gigaam-v4-rnnt-int8",
            "name": "GigaAM-v4 RNN-T (RU/EN, int8)",
            "version": "2026-11-28",
            "license": "MIT",
            "engine": "sherpa-onnx",
            "architecture": "nemo_transducer",
            "languages": ["ru", "en"],
            "capabilities": { "translate": false },
            "files": [
                {
                    "path": "encoder.int8.onnx",
                    "size": 240077125u64,
                    "sha256": SHA_A,
                    "url": format!("https://example.com/resolve/{COMMIT}/encoder.int8.onnx")
                },
                {
                    "path": "decoder.onnx",
                    "size": 4600143u64,
                    "sha256": SHA_B,
                    "url": format!("https://example.com/resolve/{COMMIT}/decoder.onnx")
                },
                {
                    "path": "tokens.txt",
                    "size": 9982u64,
                    "sha256": SHA_A,
                    "url": format!("https://example.com/resolve/{COMMIT}/tokens.txt")
                }
            ],
            "config": {
                "encoder": "encoder.int8.onnx",
                "decoder": "decoder.onnx",
                "tokens": "tokens.txt"
            },
            "runtime": { "num_threads": 4, "feature_dim": 64 }
        })
    }

    fn parse_value(v: &Value) -> Result<LocalModelManifest, ManifestError> {
        LocalModelManifest::parse(&v.to_string())
    }

    #[test]
    fn manifest_error_codes_are_stable() {
        assert_eq!(
            ManifestError::UnsupportedArchitecture("ctc".into()).code(),
            "unsupported_architecture"
        );
        assert_eq!(ManifestError::InvalidId("Bad".into()).code(), "invalid_model_id");
        assert_eq!(
            ManifestError::InsecureUrl {
                path: "encoder.onnx".into()
            }
            .code(),
            "insecure_url"
        );
        assert_eq!(ManifestError::Json("bad".into()).code(), "invalid_manifest");
        assert_eq!(ManifestError::UnsupportedSchema(9).code(), "invalid_manifest");
        assert_eq!(
            ManifestError::UnsupportedEngine("x".into()).code(),
            "invalid_manifest"
        );
        assert_eq!(
            ManifestError::InvalidPath("../x".into()).code(),
            "invalid_manifest"
        );
        assert_eq!(
            ManifestError::InvalidSha256 {
                path: "x".into()
            }
            .code(),
            "invalid_manifest"
        );
        assert_eq!(
            ManifestError::InvalidSize {
                path: "x".into()
            }
            .code(),
            "invalid_manifest"
        );
        assert_eq!(
            ManifestError::ConfigNotCovered {
                key: "encoder".into(),
                value: "x".into()
            }
            .code(),
            "invalid_manifest"
        );
        assert_eq!(ManifestError::EmptyLanguages.code(), "invalid_manifest");
        assert_eq!(ManifestError::InvalidNumThreads.code(), "invalid_manifest");
        assert_eq!(
            ManifestError::UnsupportedProvider("gpu".into()).code(),
            "invalid_manifest"
        );
        assert_eq!(ManifestError::Catalog("bad".into()).code(), "invalid_manifest");
    }

    #[test]
    fn round_trip_valid_manifest() {
        let v = valid_manifest_json();
        let manifest = parse_value(&v).expect("valid manifest must parse");
        assert_eq!(manifest.id, "gigaam-v4-rnnt-int8");
        assert_eq!(manifest.files.len(), 3);
        assert_eq!(manifest.runtime.num_threads, 4);
        assert_eq!(manifest.runtime.feature_dim, Some(64));
        assert_eq!(manifest.runtime.provider, "cpu");
        assert_eq!(manifest.runtime.sample_rate, 16000);
        assert_eq!(manifest.runtime.decoding_method, None);

        let serialized = serde_json::to_string(&manifest).unwrap();
        let reparsed = LocalModelManifest::parse(&serialized).unwrap();
        assert_eq!(manifest, reparsed);
    }

    #[test]
    fn runtime_defaults_apply_when_absent() {
        let mut v = valid_manifest_json();
        v.as_object_mut().unwrap().remove("runtime");
        let manifest = parse_value(&v).unwrap();
        assert_eq!(manifest.runtime, RuntimeConfig::default());
        assert_eq!(manifest.runtime.num_threads, 4);
        assert_eq!(manifest.runtime.provider, "cpu");
        assert_eq!(manifest.runtime.feature_dim, None);
        assert_eq!(manifest.runtime.sample_rate, 16000);
        assert_eq!(manifest.runtime.decoding_method, None);
    }

    #[test]
    fn runtime_optional_fields_default_when_partial() {
        let mut v = valid_manifest_json();
        v["runtime"] = json!({ "num_threads": 2 });
        let manifest = parse_value(&v).unwrap();
        assert_eq!(manifest.runtime.num_threads, 2);
        assert_eq!(manifest.runtime.feature_dim, None);
        assert_eq!(manifest.runtime.sample_rate, 16000);
        assert_eq!(manifest.runtime.provider, "cpu");
    }

    #[test]
    fn feature_dim_none_is_omitted_and_explicit_value_round_trips() {
        let mut v = valid_manifest_json();
        v.as_object_mut()
            .unwrap()
            .get_mut("runtime")
            .unwrap()
            .as_object_mut()
            .unwrap()
            .remove("feature_dim");
        let manifest = parse_value(&v).unwrap();
        assert_eq!(manifest.runtime.feature_dim, None);
        let serialized = serde_json::to_string(&manifest).unwrap();
        assert!(
            !serialized.contains("feature_dim"),
            "None feature_dim must be omitted: {serialized}"
        );
        assert_eq!(LocalModelManifest::parse(&serialized).unwrap(), manifest);

        // Old manifests with an explicit numeric feature_dim still parse.
        let explicit = parse_value(&valid_manifest_json()).unwrap();
        assert_eq!(explicit.runtime.feature_dim, Some(64));
        let serialized = serde_json::to_string(&explicit).unwrap();
        assert!(serialized.contains("\"feature_dim\":64"), "{serialized}");
    }

    #[test]
    fn import_manifest_without_url_passes() {
        let mut v = valid_manifest_json();
        for file in v["files"].as_array_mut().unwrap() {
            file.as_object_mut().unwrap().remove("url");
        }
        let manifest = parse_value(&v).expect("import manifest without urls must parse");
        assert!(manifest.files.iter().all(|f| f.url.is_none()));
        // Re-serializing must not invent url fields and must round-trip.
        let serialized = serde_json::to_string(&manifest).unwrap();
        assert!(!serialized.contains("\"url\""));
        assert_eq!(LocalModelManifest::parse(&serialized).unwrap(), manifest);
    }

    #[test]
    fn reject_schema_not_one() {
        for bad in [0u32, 2u32] {
            let mut v = valid_manifest_json();
            v["schema"] = json!(bad);
            assert!(matches!(
                parse_value(&v),
                Err(ManifestError::UnsupportedSchema(n)) if n == bad
            ));
        }
    }

    #[test]
    fn reject_unknown_engine() {
        let mut v = valid_manifest_json();
        v["engine"] = json!("onnxruntime");
        assert!(matches!(
            parse_value(&v),
            Err(ManifestError::UnsupportedEngine(_))
        ));
    }

    #[test]
    fn reject_unknown_architecture() {
        let mut v = valid_manifest_json();
        v["architecture"] = json!("ctc");
        assert!(matches!(
            parse_value(&v),
            Err(ManifestError::UnsupportedArchitecture(_))
        ));
    }

    #[test]
    fn accept_whisper_architecture() {
        let mut v = valid_manifest_json();
        v["architecture"] = json!("whisper");
        assert!(parse_value(&v).is_ok());
    }

    #[test]
    fn reject_parent_dir_file_path() {
        let mut v = valid_manifest_json();
        v["files"][0]["path"] = json!("../a");
        v["config"]["encoder"] = json!("../a");
        assert!(matches!(
            parse_value(&v),
            Err(ManifestError::InvalidPath(_))
        ));
    }

    #[test]
    fn reject_embedded_parent_dir_in_path() {
        let mut v = valid_manifest_json();
        v["files"][0]["path"] = json!("sub/../a");
        v["config"]["encoder"] = json!("sub/../a");
        assert!(matches!(
            parse_value(&v),
            Err(ManifestError::InvalidPath(_))
        ));
    }

    #[test]
    fn reject_absolute_file_path() {
        let mut v = valid_manifest_json();
        v["files"][0]["path"] = json!("/etc/passwd");
        v["config"]["encoder"] = json!("/etc/passwd");
        assert!(matches!(
            parse_value(&v),
            Err(ManifestError::InvalidPath(_))
        ));
    }

    #[test]
    fn reject_parent_dir_config_path_even_if_in_files() {
        let mut v = valid_manifest_json();
        v["files"][0]["path"] = json!("../a");
        v["config"]["encoder"] = json!("../a");
        assert!(parse_value(&v).is_err());
    }

    #[test]
    fn reject_absolute_config_path() {
        let mut v = valid_manifest_json();
        v["config"]["encoder"] = json!("/abs/encoder.onnx");
        assert!(matches!(
            parse_value(&v),
            Err(ManifestError::InvalidPath(_))
        ));
    }

    #[test]
    fn reject_sha256_wrong_length() {
        for bad in ["abc", &"a".repeat(63), &"a".repeat(65)] {
            let mut v = valid_manifest_json();
            v["files"][0]["sha256"] = json!(bad);
            assert!(matches!(
                parse_value(&v),
                Err(ManifestError::InvalidSha256 { .. })
            ));
        }
    }

    #[test]
    fn reject_sha256_non_hex_or_uppercase() {
        for bad in [
            "g".repeat(64),
            "A".repeat(64),
            "a".repeat(63) + "z",
        ] {
            let mut v = valid_manifest_json();
            v["files"][0]["sha256"] = json!(bad);
            assert!(matches!(
                parse_value(&v),
                Err(ManifestError::InvalidSha256 { .. })
            ));
        }
    }

    #[test]
    fn reject_size_zero() {
        let mut v = valid_manifest_json();
        v["files"][0]["size"] = json!(0);
        assert!(matches!(
            parse_value(&v),
            Err(ManifestError::InvalidSize { .. })
        ));
    }

    #[test]
    fn reject_http_url() {
        let mut v = valid_manifest_json();
        v["files"][0]["url"] = json!("http://example.com/encoder.onnx");
        assert!(matches!(
            parse_value(&v),
            Err(ManifestError::InsecureUrl { .. })
        ));
    }

    #[test]
    fn reject_non_https_scheme_url() {
        for bad in ["file:///etc/passwd", "ftp://example.com/a", "example.com/a"] {
            let mut v = valid_manifest_json();
            v["files"][0]["url"] = json!(bad);
            assert!(matches!(
                parse_value(&v),
                Err(ManifestError::InsecureUrl { .. })
            ));
        }
    }

    #[test]
    fn reject_config_not_covered_by_files() {
        let mut v = valid_manifest_json();
        v["config"]["encoder"] = json!("missing.onnx");
        assert!(matches!(
            parse_value(&v),
            Err(ManifestError::ConfigNotCovered { .. })
        ));
    }

    #[test]
    fn reject_empty_languages() {
        let mut v = valid_manifest_json();
        v["languages"] = json!([]);
        assert!(matches!(
            parse_value(&v),
            Err(ManifestError::EmptyLanguages)
        ));
    }

    #[test]
    fn reject_invalid_ids() {
        let long_id = "a".repeat(65);
        let cases: Vec<&str> = vec![
            "../evil",
            "a/b",
            "..",
            ".",
            "",
            "UPPER",
            "-leading-dash",
            "with space",
            "x.tmp",
            "model.tmp",
            "x.old",
            long_id.as_str(),
        ];
        for id in cases {
            let mut v = valid_manifest_json();
            v["id"] = json!(id);
            let res = parse_value(&v);
            assert!(
                matches!(res, Err(ManifestError::InvalidId(_))),
                "id {id:?} must be rejected, got {res:?}"
            );
        }
    }

    #[test]
    fn is_valid_id_boundaries_direct() {
        for id in ["a", "0", "a.b_c-d", "model.v2", &"a".repeat(64)] {
            assert!(is_valid_id(id), "id {id:?} must be accepted");
        }
        for id in [
            "",
            ".",
            "..",
            "../evil",
            "a/b",
            "UPPER",
            "-leading-dash",
            "with space",
            ".hidden",
            "x.tmp",
            "x.old",
            &"a".repeat(65),
        ] {
            assert!(!is_valid_id(id), "id {id:?} must be rejected");
        }
        // `.tmp` / `.old` only rejected as suffixes, not as interior segments.
        for id in ["my.tmp.model", "tmp", "old"] {
            assert!(is_valid_id(id), "id {id:?} must be accepted");
        }
    }

    #[test]
    fn accept_valid_ids_at_boundaries() {
        for id in ["a", "0", "a.b_c-d", "model.v2", &"a".repeat(64)] {
            let mut v = valid_manifest_json();
            v["id"] = json!(id);
            assert!(parse_value(&v).is_ok(), "id {id:?} must be accepted");
        }
        // `.tmp` / `.old` only rejected as suffixes, not as interior segments.
        for id in ["my.tmp.model", "tmp", "old"] {
            let mut v = valid_manifest_json();
            v["id"] = json!(id);
            assert!(parse_value(&v).is_ok(), "id {id:?} must be accepted");
        }
    }

    #[test]
    fn reject_zero_num_threads() {
        let mut v = valid_manifest_json();
        v["runtime"]["num_threads"] = json!(0);
        assert!(matches!(
            parse_value(&v),
            Err(ManifestError::InvalidNumThreads)
        ));
    }

    #[test]
    fn reject_unknown_providers() {
        for bad in ["cuda", "directml", "openvino", ""] {
            let mut v = valid_manifest_json();
            v["runtime"]["provider"] = json!(bad);
            assert!(
                matches!(
                    parse_value(&v),
                    Err(ManifestError::UnsupportedProvider(_))
                ),
                "provider {bad:?} must be rejected"
            );
        }
    }

    #[test]
    fn accept_coreml_provider_and_round_trip() {
        let mut v = valid_manifest_json();
        v["runtime"]["provider"] = json!("coreml");
        let manifest = parse_value(&v).expect("coreml provider must be accepted");
        assert_eq!(manifest.runtime.provider, "coreml");
        let serialized = serde_json::to_string(&manifest).unwrap();
        assert!(serialized.contains("\"provider\":\"coreml\""), "{serialized}");
        assert_eq!(LocalModelManifest::parse(&serialized).unwrap(), manifest);
    }

    #[test]
    fn cpu_provider_is_omitted_from_serialized_runtime() {
        let v = valid_manifest_json();
        let manifest = parse_value(&v).unwrap();
        assert_eq!(manifest.runtime.provider, "cpu");
        let serialized = serde_json::to_string(&manifest).unwrap();
        assert!(
            !serialized.contains("\"provider\""),
            "default cpu provider must stay omitted: {serialized}"
        );
    }

    #[test]
    fn decoding_method_round_trips() {
        let mut v = valid_manifest_json();
        v["runtime"]["decoding_method"] = json!("greedy_search");
        let manifest = parse_value(&v).unwrap();
        assert_eq!(
            manifest.runtime.decoding_method.as_deref(),
            Some("greedy_search")
        );
        let serialized = serde_json::to_string(&manifest).unwrap();
        assert_eq!(LocalModelManifest::parse(&serialized).unwrap(), manifest);
    }

    #[test]
    fn invalid_json_is_rejected_with_typed_error() {
        assert!(matches!(
            LocalModelManifest::parse("{not json"),
            Err(ManifestError::Json(_))
        ));
    }

    #[test]
    fn catalog_from_str_skips_broken_entries_and_keeps_valid_ones() {
        let valid = valid_manifest_json();
        let mut broken = valid_manifest_json();
        broken["id"] = json!("broken-entry");
        broken["schema"] = json!(99);
        let mut malformed = valid_manifest_json();
        malformed["id"] = json!("malformed-entry");
        malformed["files"][0]["path"] = json!("../escape");
        let src = json!([valid, broken, malformed]).to_string();

        let entries = catalog_from_str(&src);
        assert_eq!(entries.len(), 1, "broken entries must be skipped: {entries:?}");
        assert_eq!(entries[0].id, "gigaam-v4-rnnt-int8");
    }

    #[test]
    fn catalog_from_str_handles_invalid_json_without_panicking() {
        assert!(catalog_from_str("{not json").is_empty());
        assert!(catalog_from_str("{}").is_empty());
        // An entry missing required fields is skipped; a valid sibling remains.
        let valid = valid_manifest_json();
        let src = json!([valid, { "id": "missing-fields" }]).to_string();
        let entries = catalog_from_str(&src);
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].id, "gigaam-v4-rnnt-int8");
    }

    #[test]
    fn catalog_parses_and_both_entries_are_valid() {
        let entries = catalog();
        assert_eq!(entries.len(), 2, "catalog must contain both entries");
        let ids: Vec<&str> = entries.iter().map(|m| m.id.as_str()).collect();
        assert!(ids.contains(&"gigaam-v4-rnnt-int8"));
        assert!(ids.contains(&"whisper-large-v3-turbo-int8"));

        let gigaam = find_in_catalog("gigaam-v4-rnnt-int8").expect("gigaam in catalog");
        assert_eq!(gigaam.architecture, "nemo_transducer");
        assert_eq!(gigaam.runtime.feature_dim, Some(64));
        assert_eq!(gigaam.runtime.num_threads, 4);
        assert!(!gigaam.capabilities.translate);
        assert_eq!(gigaam.languages, vec!["ru", "en"]);

        let whisper = find_in_catalog("whisper-large-v3-turbo-int8").expect("whisper in catalog");
        assert_eq!(whisper.architecture, "whisper");
        assert!(whisper.capabilities.translate);
        assert!(whisper.languages.contains(&"ru".to_string()));
        assert!(whisper.languages.contains(&"en".to_string()));

        assert!(find_in_catalog("does-not-exist").is_none());

        // Every catalog entry must also survive serialize → parse.
        for m in &entries {
            let s = serde_json::to_string(m).unwrap();
            assert_eq!(&LocalModelManifest::parse(&s).unwrap(), m);
        }
    }

    #[test]
    fn catalog_urls_are_pinned_https_and_hashes_are_real() {
        for m in catalog() {
            assert!(!m.files.is_empty(), "{} must list files", m.id);
            for f in &m.files {
                let url = f
                    .url
                    .as_deref()
                    .unwrap_or_else(|| panic!("catalog file {} missing url", f.path));
                assert!(
                    url.starts_with("https://"),
                    "{} url must be https: {url}",
                    f.path
                );

                let commit = url
                    .split("/resolve/")
                    .nth(1)
                    .and_then(|rest| rest.split('/').next())
                    .unwrap_or_else(|| panic!("url has no /resolve/ segment: {url}"));
                assert_eq!(
                    commit.len(),
                    40,
                    "commit segment must be 40 hex chars: {url}"
                );
                assert!(
                    commit
                        .chars()
                        .all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c)),
                    "commit segment must be lowercase 40-hex: {url}"
                );

                assert_eq!(
                    f.sha256.len(),
                    64,
                    "sha256 must be 64 hex chars for {}",
                    f.path
                );
                assert!(
                    f.sha256
                        .chars()
                        .all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c)),
                    "sha256 must be lowercase hex for {}",
                    f.path
                );
                assert!(
                    !f.sha256.chars().all(|c| c == '0') && !f.sha256.contains("placeholder"),
                    "sha256 must not be a placeholder for {}",
                    f.path
                );
                assert!(f.size > 0, "size must be > 0 for {}", f.path);
            }
        }
    }
}
