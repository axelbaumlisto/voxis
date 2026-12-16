//! Local model catalog sources and merge logic (Task R6).
//!
//! Two [`CatalogSource`]s feed the visible catalog:
//!
//! - **Builtin** — the bundled `catalog.json`, embedded via `include_str!`
//!   and validated at load time ([`builtin_catalog`]).
//! - **Remote** — `<config_dir>/catalog.remote.json`, refreshed from the
//!   pinned `REMOTE_CATALOG_URL` / `REMOTE_CATALOG_SHA256` constants in
//!   `crate::config::consts` via [`refresh_catalog_from`]. The file is a JSON
//!   array of manifests using the exact same schema as `catalog.json`.
//!
//! Merge semantics ([`merge_catalog`]):
//!
//! - A remote entry with the **same id** as a builtin entry never silently
//!   overwrites it. It is only promoted when its `version` is strictly newer
//!   than the builtin version: the merged entry then carries the remote
//!   manifest (latest name/files) as the effective download target and
//!   `update_available = true`. Equal, older, or empty remote versions keep
//!   the builtin entry with `update_available = false`.
//! - Remote entries with an **unknown id** are appended as catalog entries
//!   with `is_builtin = false` and `update_available = false`.
//! - Invalid remote entries are skipped with `tracing::error` (same
//!   fault-tolerant parsing as the bundled catalog, F6).
//!
//! Versions are compared segment-by-segment on `.`: numeric segments compare
//! numerically (`1.10 > 1.2`), non-numeric segments compare
//! lexicographically (so date versions like `2026-11-28` work); missing
//! trailing segments count as `0`.

use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use thiserror::Error;

use super::manifest::{catalog_from_str, LocalModelManifest};

/// File name of the cached remote catalog inside the app config directory.
pub const REMOTE_CATALOG_FILE: &str = "catalog.remote.json";

/// Hard cap for a remote catalog download (a JSON array of manifests is
/// tiny; this only guards against a compromised/misbehaving server).
pub const MAX_REMOTE_CATALOG_BYTES: u64 = 2 * 1024 * 1024;

/// Where a catalog entry originated.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CatalogSource {
    Builtin,
    Remote,
}

/// One effective catalog entry after merging builtin and remote sources.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CatalogEntry {
    /// Effective manifest used for display and installation. For a builtin id
    /// with a newer remote version this is the remote manifest.
    pub manifest: LocalModelManifest,
    /// True only for ids present in the bundled `catalog.json`.
    pub is_builtin: bool,
    /// True when a remote entry with the same id is newer than the builtin
    /// entry. Callers may additionally compare against an installed version.
    pub update_available: bool,
}

/// Errors from refreshing/loading the remote catalog. Each maps to a stable
/// error code consumed by the frontend i18n table.
#[derive(Debug, Error)]
pub enum CatalogError {
    #[error("remote catalog is not configured (REMOTE_CATALOG_URL / REMOTE_CATALOG_SHA256 are empty)")]
    NotConfigured,
    #[error("insecure URL (https required): {0}")]
    InsecureUrl(String),
    #[error("failed to download remote catalog: {0}")]
    Http(String),
    #[error("remote catalog sha256 mismatch: expected {expected}, got {actual}")]
    ShaMismatch { expected: String, actual: String },
    #[error("invalid remote catalog: {0}")]
    InvalidManifest(String),
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
}

impl CatalogError {
    /// Stable, language-independent error code for the UI/i18n table.
    pub fn code(&self) -> &'static str {
        match self {
            CatalogError::NotConfigured => "catalog_not_configured",
            CatalogError::Http(_) => "catalog_unavailable",
            CatalogError::InsecureUrl(_) => "insecure_url",
            CatalogError::ShaMismatch { .. } => "catalog_sha_mismatch",
            CatalogError::InvalidManifest(_) => "invalid_manifest",
            CatalogError::Io(_) => "io",
        }
    }
}

/// Parse and validate the bundled catalog (`catalog.json`).
///
/// Invalid entries are skipped and logged (F6).
pub fn builtin_catalog() -> Vec<LocalModelManifest> {
    catalog_from_str(include_str!("catalog.json"))
}

/// Path of the cached remote catalog: `<config_dir>/catalog.remote.json`.
pub fn remote_catalog_path(config_dir: &Path) -> PathBuf {
    config_dir.join(REMOTE_CATALOG_FILE)
}

/// Load the cached remote catalog from `path`. A missing or unreadable file
/// yields an empty list (the builtin catalog keeps working offline).
pub fn load_remote_catalog(path: &Path) -> Vec<LocalModelManifest> {
    match fs::read_to_string(path) {
        Ok(text) => catalog_from_str(&text),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Vec::new(),
        Err(err) => {
            tracing::warn!(
                path = %path.display(),
                error = %err,
                "failed to read remote local model catalog; using builtin catalog only"
            );
            Vec::new()
        }
    }
}

/// Load the cached remote catalog for a given app config directory.
pub fn remote_catalog(config_dir: &Path) -> Vec<LocalModelManifest> {
    load_remote_catalog(&remote_catalog_path(config_dir))
}

/// Load the cached remote catalog for a model store rooted at `models_dir`
/// (`<config_dir>/models`): the cache lives next to it at
/// `<models_dir>/../catalog.remote.json`.
pub fn remote_catalog_for_models_dir(models_dir: &Path) -> Vec<LocalModelManifest> {
    match models_dir.parent() {
        Some(config_dir) => remote_catalog(config_dir),
        None => Vec::new(),
    }
}

/// Compare two manifest versions.
///
/// Returns `true` when `candidate` is strictly newer than `than`. Empty
/// versions are never considered newer (an id conflict without a version is
/// ignored, per Task R6).
pub fn version_is_newer(candidate: &str, than: &str) -> bool {
    let candidate = candidate.trim();
    let than = than.trim();
    if candidate.is_empty() || than.is_empty() {
        return false;
    }
    let a: Vec<&str> = candidate.split('.').collect();
    let b: Vec<&str> = than.split('.').collect();
    let len = a.len().max(b.len());
    for i in 0..len {
        let left = a.get(i).copied().unwrap_or("0");
        let right = b.get(i).copied().unwrap_or("0");
        match (left.parse::<u64>(), right.parse::<u64>()) {
            (Ok(x), Ok(y)) => {
                if x != y {
                    return x > y;
                }
            }
            _ => {
                if left != right {
                    return left > right;
                }
            }
        }
    }
    false
}

/// Merge builtin and remote catalog entries per the module-level rules.
pub fn merge_catalog(
    builtin: Vec<LocalModelManifest>,
    remote: Vec<LocalModelManifest>,
) -> Vec<CatalogEntry> {
    let mut remote_index: HashMap<String, usize> = HashMap::new();
    for (idx, entry) in remote.iter().enumerate() {
        remote_index.entry(entry.id.clone()).or_insert(idx);
    }
    let mut consumed = vec![false; remote.len()];
    let mut out = Vec::with_capacity(builtin.len() + remote.len());

    for base in builtin {
        let mut chosen = CatalogEntry {
            manifest: base,
            is_builtin: true,
            update_available: false,
        };
        if let Some(&idx) = remote_index.get(&chosen.manifest.id) {
            if !consumed[idx] {
                consumed[idx] = true;
                let candidate = &remote[idx];
                if version_is_newer(&candidate.version, &chosen.manifest.version) {
                    chosen.manifest = candidate.clone();
                    chosen.update_available = true;
                }
            }
        }
        out.push(chosen);
    }

    let mut appended: HashSet<String> = HashSet::new();
    for (idx, entry) in remote.into_iter().enumerate() {
        if consumed[idx] {
            continue;
        }
        // Duplicate remote ids: keep the first occurrence only.
        if !appended.insert(entry.id.clone()) {
            continue;
        }
        out.push(CatalogEntry {
            manifest: entry,
            is_builtin: false,
            update_available: false,
        });
    }
    out
}

/// Fetch, verify, validate and atomically cache the remote catalog.
///
/// `enforce_https` is `true` for the real command (https only) and `false`
/// only in unit tests using an http mock server (same pattern as
/// `ModelStore::import_url_with_https`).
///
/// The cache file is only written after the SHA-256 check and top-level JSON
/// validation succeed; on any failure the previously cached file is left
/// untouched.
pub async fn refresh_catalog_from(
    url: &str,
    sha256_pin: &str,
    config_dir: &Path,
    enforce_https: bool,
) -> Result<Vec<LocalModelManifest>, CatalogError> {
    let url = url.trim();
    let sha256_pin = sha256_pin.trim();
    if url.is_empty() || sha256_pin.is_empty() {
        return Err(CatalogError::NotConfigured);
    }
    if enforce_https && !(url.starts_with("https://") && url.len() > "https://".len()) {
        return Err(CatalogError::InsecureUrl(url.to_string()));
    }

    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(30))
        .build()
        .map_err(|e| CatalogError::Http(e.to_string()))?;
    let response = client
        .get(url)
        .send()
        .await
        .map_err(|e| CatalogError::Http(format!("{url}: {e}")))?;
    let status = response.status();
    if !status.is_success() {
        return Err(CatalogError::Http(format!(
            "HTTP {} for {url}",
            status.as_u16()
        )));
    }
    if let Some(len) = response.content_length() {
        if len > MAX_REMOTE_CATALOG_BYTES {
            return Err(CatalogError::Http(format!(
                "remote catalog too large ({len} bytes)"
            )));
        }
    }
    let bytes = response
        .bytes()
        .await
        .map_err(|e| CatalogError::Http(format!("{url}: {e}")))?;
    if bytes.len() as u64 > MAX_REMOTE_CATALOG_BYTES {
        return Err(CatalogError::Http(format!(
            "remote catalog too large ({} bytes)",
            bytes.len()
        )));
    }

    let actual = sha256_hex_bytes(&bytes);
    let expected = sha256_pin.to_ascii_lowercase();
    if actual != expected {
        return Err(CatalogError::ShaMismatch {
            expected: sha256_pin.to_string(),
            actual,
        });
    }

    let text = std::str::from_utf8(&bytes)
        .map_err(|e| CatalogError::InvalidManifest(format!("not UTF-8: {e}")))?;
    // Require a JSON array at the top level; individual invalid entries are
    // skipped with tracing by `catalog_from_str`.
    serde_json::from_str::<Vec<serde_json::Value>>(text)
        .map_err(|e| CatalogError::InvalidManifest(e.to_string()))?;
    let entries = catalog_from_str(text);

    save_remote_catalog(config_dir, &bytes)?;
    Ok(entries)
}

/// Atomically write `bytes` to `<config_dir>/catalog.remote.json` (write to a
/// sibling `.tmp` file, fsync, rename into place, clean up on failure).
pub fn save_remote_catalog(config_dir: &Path, bytes: &[u8]) -> Result<(), CatalogError> {
    fs::create_dir_all(config_dir)?;
    let path = remote_catalog_path(config_dir);
    let tmp = config_dir.join(format!("{REMOTE_CATALOG_FILE}.tmp"));
    let write_result = (|| -> std::io::Result<()> {
        let mut file = File::create(&tmp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        Ok(())
    })();
    if let Err(err) = write_result {
        let _ = fs::remove_file(&tmp);
        return Err(err.into());
    }
    if let Err(err) = fs::rename(&tmp, &path) {
        // Windows cannot rename over an existing file; fall back to a
        // remove-then-rename so updates still replace the cache.
        if path.exists() {
            if let Err(remove_err) = fs::remove_file(&path) {
                let _ = fs::remove_file(&tmp);
                return Err(remove_err.into());
            }
            if let Err(retry_err) = fs::rename(&tmp, &path) {
                let _ = fs::remove_file(&tmp);
                return Err(retry_err.into());
            }
        } else {
            let _ = fs::remove_file(&tmp);
            return Err(err.into());
        }
    }
    Ok(())
}

fn sha256_hex_bytes(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    let digest = hasher.finalize();
    let mut out = String::with_capacity(64);
    for byte in digest {
        use std::fmt::Write as _;
        let _ = write!(&mut out, "{byte:02x}");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};

    const SHA: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";

    fn manifest_value(id: &str, version: &str, name: &str) -> Value {
        json!({
            "schema": 1,
            "id": id,
            "name": name,
            "version": version,
            "license": "MIT",
            "engine": "sherpa-onnx",
            "architecture": "nemo_transducer",
            "languages": ["ru", "en"],
            "capabilities": { "translate": false },
            "files": [{
                "path": "encoder.int8.onnx",
                "size": 100u64,
                "sha256": SHA,
                "url": "https://example.com/encoder.int8.onnx"
            }],
            "config": { "encoder": "encoder.int8.onnx" },
            "runtime": { "num_threads": 4, "feature_dim": 64 }
        })
    }

    fn manifest(id: &str, version: &str, name: &str) -> LocalModelManifest {
        LocalModelManifest::parse(&manifest_value(id, version, name).to_string()).unwrap()
    }

    #[test]
    fn version_comparison_handles_numeric_and_date_versions() {
        assert!(version_is_newer("1.10", "1.2"));
        assert!(!version_is_newer("1.2", "1.10"));
        assert!(version_is_newer("2026-12-01", "2026-11-28"));
        assert!(!version_is_newer("2026-11-28", "2026-12-01"));
        assert!(version_is_newer("1.2.1", "1.2"));
        assert!(!version_is_newer("1.2", "1.2"));
        assert!(!version_is_newer("", "1.0"));
        assert!(!version_is_newer("1.0", ""));
        assert!(!version_is_newer("", ""));
    }

    #[test]
    fn remote_newer_same_id_keeps_builtin_flag_and_marks_update_with_remote_manifest() {
        let builtin = vec![manifest("gigaam", "2026-11-28", "GigaAM old")];
        let remote = vec![manifest("gigaam", "2026-12-01", "GigaAM new")];
        let merged = merge_catalog(builtin, remote);
        assert_eq!(merged.len(), 1);
        assert!(merged[0].is_builtin);
        assert!(merged[0].update_available);
        assert_eq!(merged[0].manifest.name, "GigaAM new");
        assert_eq!(merged[0].manifest.version, "2026-12-01");
    }

    #[test]
    fn remote_same_version_does_not_replace_or_flag() {
        let builtin = vec![manifest("gigaam", "2026-11-28", "Builtin name")];
        let remote = vec![manifest("gigaam", "2026-11-28", "Remote name")];
        let merged = merge_catalog(builtin, remote);
        assert_eq!(merged.len(), 1);
        assert!(merged[0].is_builtin);
        assert!(!merged[0].update_available);
        assert_eq!(merged[0].manifest.name, "Builtin name");
    }

    #[test]
    fn remote_older_or_missing_version_does_not_replace() {
        let builtin = vec![manifest("gigaam", "2026-12-01", "Builtin")];
        let remote = vec![
            manifest("gigaam", "2026-11-01", "Older remote"),
            manifest("other", "", "Missing version"),
        ];
        // Add a builtin entry whose remote conflict has an empty version.
        let mut builtin = builtin;
        builtin.push(manifest("other", "1.0", "Other builtin"));
        let merged = merge_catalog(builtin, remote);
        let gigaam = merged.iter().find(|e| e.manifest.id == "gigaam").unwrap();
        assert!(!gigaam.update_available);
        assert_eq!(gigaam.manifest.name, "Builtin");
        let other = merged.iter().find(|e| e.manifest.id == "other").unwrap();
        assert!(other.is_builtin);
        assert!(!other.update_available);
        assert_eq!(other.manifest.name, "Other builtin");
    }

    #[test]
    fn unknown_remote_ids_are_appended_as_non_builtin_entries() {
        let builtin = vec![manifest("gigaam", "1.0", "Builtin")];
        let remote = vec![
            manifest("gigaam", "1.0", "Builtin remote same"),
            manifest("extra-model", "2.0", "Extra"),
        ];
        let merged = merge_catalog(builtin, remote);
        assert_eq!(merged.len(), 2);
        assert!(merged[0].is_builtin);
        assert!(!merged[0].update_available);
        assert_eq!(merged[0].manifest.name, "Builtin");
        assert_eq!(merged[1].manifest.id, "extra-model");
        assert!(!merged[1].is_builtin);
        assert!(!merged[1].update_available);
    }

    #[test]
    fn builtin_entries_untouched_when_remote_absent() {
        let builtin = vec![
            manifest("gigaam", "1.0", "GigaAM"),
            manifest("whisper", "1.0", "Whisper"),
        ];
        let merged = merge_catalog(builtin.clone(), Vec::new());
        assert_eq!(merged.len(), 2);
        for (entry, expected) in merged.iter().zip(builtin.iter()) {
            assert!(entry.is_builtin);
            assert!(!entry.update_available);
            assert_eq!(&entry.manifest, expected);
        }
    }

    #[test]
    fn duplicate_remote_ids_keep_first_occurrence() {
        let remote = vec![
            manifest("extra", "1.0", "First"),
            manifest("extra", "2.0", "Second"),
        ];
        let merged = merge_catalog(Vec::new(), remote);
        assert_eq!(merged.len(), 1);
        assert_eq!(merged[0].manifest.name, "First");
    }

    #[test]
    fn remote_catalog_path_is_next_to_models_dir() {
        let dir = tempfile::TempDir::new().unwrap();
        let config_dir = dir.path();
        assert_eq!(
            remote_catalog_path(config_dir),
            config_dir.join("catalog.remote.json")
        );
        let models_dir = config_dir.join("models");
        assert!(remote_catalog_for_models_dir(&models_dir).is_empty());
        fs::write(
            remote_catalog_path(config_dir),
            json!([manifest_value("extra", "1.0", "Extra")]).to_string(),
        )
        .unwrap();
        let entries = remote_catalog_for_models_dir(&models_dir);
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].id, "extra");
    }

    #[test]
    fn load_remote_catalog_skips_invalid_entries_and_missing_file_is_empty() {
        let dir = tempfile::TempDir::new().unwrap();
        assert!(remote_catalog(dir.path()).is_empty());

        let valid = manifest_value("extra", "1.0", "Extra");
        let mut invalid = manifest_value("broken", "1.0", "Broken");
        invalid["schema"] = json!(99);
        let path = remote_catalog_path(dir.path());
        fs::write(&path, json!([valid, invalid]).to_string()).unwrap();
        let loaded = load_remote_catalog(&path);
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].id, "extra");
    }

    #[test]
    fn save_remote_catalog_is_atomic_and_overwrites_existing() {
        let dir = tempfile::TempDir::new().unwrap();
        let path = remote_catalog_path(dir.path());
        fs::write(&path, b"old").unwrap();

        let body = json!([manifest_value("extra", "1.0", "Extra")]).to_string();
        save_remote_catalog(dir.path(), body.as_bytes()).unwrap();

        assert_eq!(fs::read_to_string(&path).unwrap(), body);
        assert!(!dir.path().join(format!("{REMOTE_CATALOG_FILE}.tmp")).exists());
        assert_eq!(load_remote_catalog(&path).len(), 1);
    }

    #[tokio::test]
    async fn refresh_rejects_sha_mismatch_without_writing_file() {
        let mut server = mockito::Server::new_async().await;
        let body = json!([manifest_value("extra", "1.0", "Extra")]).to_string();
        let mock = server
            .mock("GET", "/catalog.json")
            .with_status(200)
            .with_body(&body)
            .create_async()
            .await;
        let dir = tempfile::TempDir::new().unwrap();
        let wrong_sha = "b".repeat(64);
        let err = refresh_catalog_from(
            &format!("{}/catalog.json", server.url()),
            &wrong_sha,
            dir.path(),
            false,
        )
        .await
        .unwrap_err();
        mock.assert_async().await;
        assert_eq!(err.code(), "catalog_sha_mismatch");
        assert!(!remote_catalog_path(dir.path()).exists());
        assert!(!dir.path().join(format!("{REMOTE_CATALOG_FILE}.tmp")).exists());
    }

    #[tokio::test]
    async fn refresh_success_verifies_sha_and_saves_catalog() {
        let mut server = mockito::Server::new_async().await;
        let body = json!([
            manifest_value("gigaam", "2026-12-01", "GigaAM new"),
            manifest_value("extra", "1.0", "Extra")
        ])
        .to_string();
        let sha = sha256_hex_bytes(body.as_bytes());
        let mock = server
            .mock("GET", "/catalog.json")
            .with_status(200)
            .with_body(&body)
            .create_async()
            .await;
        let dir = tempfile::TempDir::new().unwrap();
        let entries = refresh_catalog_from(
            &format!("{}/catalog.json", server.url()),
            &sha,
            dir.path(),
            false,
        )
        .await
        .unwrap();
        mock.assert_async().await;
        assert_eq!(entries.len(), 2);
        let path = remote_catalog_path(dir.path());
        assert_eq!(fs::read_to_string(&path).unwrap(), body);
        assert!(!dir.path().join(format!("{REMOTE_CATALOG_FILE}.tmp")).exists());
        let merged = merge_catalog(
            vec![manifest("gigaam", "2026-11-28", "GigaAM old")],
            remote_catalog(dir.path()),
        );
        assert!(merged[0].update_available);
        assert_eq!(merged[0].manifest.name, "GigaAM new");
    }

    #[tokio::test]
    async fn refresh_skips_invalid_entries_but_keeps_valid_ones() {
        let mut server = mockito::Server::new_async().await;
        let mut invalid = manifest_value("broken", "1.0", "Broken");
        invalid["schema"] = json!(99);
        let body = json!([manifest_value("extra", "1.0", "Extra"), invalid]).to_string();
        let sha = sha256_hex_bytes(body.as_bytes());
        let mock = server
            .mock("GET", "/catalog.json")
            .with_status(200)
            .with_body(&body)
            .create_async()
            .await;
        let dir = tempfile::TempDir::new().unwrap();
        let entries = refresh_catalog_from(
            &format!("{}/catalog.json", server.url()),
            &sha,
            dir.path(),
            false,
        )
        .await
        .unwrap();
        mock.assert_async().await;
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].id, "extra");
    }

    #[tokio::test]
    async fn refresh_rejects_invalid_json_and_http_errors_without_writing() {
        let mut server = mockito::Server::new_async().await;
        let body = "{}";
        let sha = sha256_hex_bytes(body.as_bytes());
        let mock = server
            .mock("GET", "/bad.json")
            .with_status(200)
            .with_body(body)
            .create_async()
            .await;
        let dir = tempfile::TempDir::new().unwrap();
        let err = refresh_catalog_from(
            &format!("{}/bad.json", server.url()),
            &sha,
            dir.path(),
            false,
        )
        .await
        .unwrap_err();
        mock.assert_async().await;
        assert_eq!(err.code(), "invalid_manifest");
        assert!(!remote_catalog_path(dir.path()).exists());

        let mock500 = server
            .mock("GET", "/down.json")
            .with_status(500)
            .create_async()
            .await;
        let err = refresh_catalog_from(
            &format!("{}/down.json", server.url()),
            &sha,
            dir.path(),
            false,
        )
        .await
        .unwrap_err();
        mock500.assert_async().await;
        assert_eq!(err.code(), "catalog_unavailable");
        assert!(!remote_catalog_path(dir.path()).exists());
    }

    #[tokio::test]
    async fn refresh_requires_url_and_sha_and_https_when_enforced() {
        let dir = tempfile::TempDir::new().unwrap();
        let err = refresh_catalog_from("", "", dir.path(), true).await.unwrap_err();
        assert_eq!(err.code(), "catalog_not_configured");

        let err = refresh_catalog_from(
            "http://example.com/catalog.json",
            &"a".repeat(64),
            dir.path(),
            true,
        )
        .await
        .unwrap_err();
        assert_eq!(err.code(), "insecure_url");
    }
}
