//! Local model store: catalog listing, install (download + sha256 + atomic
//! rename), BYO import (folder / URL), remove and status reporting
//! (PLAN §4.2, §4.5, §4.9).
//!
//! Model layout on disk: `<dir>/<id>/manifest.json` + model files. Temporary
//! downloads go to `<dir>/<id>.tmp/` and are removed on error/cancel.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt::Write as FmtWrite;
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use thiserror::Error;

use super::catalog::{self, CatalogEntry};
use super::manifest::{
    is_valid_id, LocalModelManifest, ManifestError, ModelCapabilities, ModelFile, RuntimeConfig,
};

// ---------------------------------------------------------------------------
// Public types
// ---------------------------------------------------------------------------

/// Current on-disk status of a local model.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ModelStatus {
    NotInstalled,
    Installed {
        path: PathBuf,
        size: u64,
        /// True when a `.verified` marker exists whose stored manifest sha256
        /// matches the current `manifest.json` (written by install/import/verify).
        verified: bool,
    },
    Broken {
        /// Stable, language-independent reason code matching the frontend
        /// error table (`settings.localModels.errors.<reason_code>`), derived
        /// from the store/manifest error taxonomy.
        reason_code: String,
        /// Human-readable detail for logs and the unknown-code fallback.
        reason: String,
    },
}

/// Internal structured broken-model reason: stable code + raw detail.
///
/// The code is derived from the existing [`ManifestError::code`] taxonomy or
/// the store's verifier classification (`size_mismatch`, `missing_file`,
/// `invalid_model`, `invalid_manifest`); `detail` keeps the English detail for
/// logs / fallback display and is sanitized before reaching the frontend.
#[derive(Debug, Clone, PartialEq, Eq)]
struct BrokenReason {
    code: &'static str,
    detail: String,
}

impl BrokenReason {
    fn new(code: &'static str, detail: impl Into<String>) -> Self {
        Self {
            code,
            detail: detail.into(),
        }
    }

    /// Manifest id inside the folder does not match the folder/model id.
    fn id_mismatch(manifest_id: &str, folder: &str) -> Self {
        Self::new(
            "invalid_model",
            format!("manifest id '{manifest_id}' does not match folder '{folder}'"),
        )
    }
}

impl From<ManifestError> for BrokenReason {
    fn from(err: ManifestError) -> Self {
        Self::new(err.code(), err.to_string())
    }
}

impl From<BrokenReason> for ModelStatus {
    fn from(broken: BrokenReason) -> Self {
        ModelStatus::Broken {
            reason_code: broken.code.to_string(),
            reason: broken.detail,
        }
    }
}

/// Entry returned by [`ModelStore::list`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LocalModelInfo {
    pub id: String,
    pub name: String,
    pub size_bytes: u64,
    pub license: String,
    pub languages: Vec<String>,
    pub capabilities: ModelCapabilities,
    pub status: ModelStatus,
    pub is_builtin: bool,
    /// True when this id comes from the merged catalog (builtin or cached
    /// remote), regardless of whether the manifest is bundled. Imported user
    /// models have `is_builtin = false` and `in_catalog = false`.
    pub in_catalog: bool,
    /// True when the merged catalog carries a newer remote manifest for this
    /// id than what is currently installed (or the builtin catalog when the
    /// model is not installed).
    pub update_available: bool,
}

/// Hook called before a model directory is removed or replaced, so the host
/// can unload an active engine session (Windows keeps model files open).
pub trait ModelUnloader: Send + Sync {
    fn unload_if(&self, id: &str) -> Result<(), StoreError>;

    /// Id of the engine currently held warm by the unloader, when known.
    ///
    /// Listing models uses this to invalidate a cached engine whose model has
    /// disappeared from disk entirely (so it no longer appears in the list).
    fn active_id(&self) -> Option<String> {
        None
    }
}

/// Default no-op unloader, used by [`ModelStore::new`] and tests.
#[derive(Debug, Default, Clone, Copy)]
pub struct NoopUnloader;

impl ModelUnloader for NoopUnloader {
    fn unload_if(&self, _id: &str) -> Result<(), StoreError> {
        Ok(())
    }
}

/// Errors returned by [`ModelStore`] and helpers.
#[derive(Debug, Error)]
pub enum StoreError {
    #[error("model not found: {0}")]
    NotFound(String),
    #[error("import folder not found: {0}")]
    PathNotFound(String),
    #[error("import path is not a folder: {0}")]
    NotADirectory(String),
    #[error("download failed: {0}")]
    Http(String),
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("invalid manifest: {0}")]
    Manifest(#[from] ManifestError),
    #[error("invalid JSON: {0}")]
    Json(String),
    #[error("sha256 mismatch for '{path}': expected {expected}, got {actual}")]
    ShaMismatch {
        path: String,
        expected: String,
        actual: String,
    },
    #[error("size mismatch for '{path}': expected {expected} bytes, got {actual}")]
    SizeMismatch {
        path: String,
        expected: u64,
        actual: u64,
    },
    #[error("id already taken: '{0}' (rename the folder or use a different id)")]
    IdCollision(String),
    #[error("model id '{0}' belongs to the catalog; use Download or Re-download on its catalog card")]
    CatalogIdReserved(String),
    #[error("invalid model id: '{0}'")]
    InvalidId(String),
    #[error(
        "unknown model layout: expected nemo_transducer (encoder*.onnx, decoder*.onnx, \
         joiner*.onnx, tokens.txt) or whisper (*encoder*.onnx, *decoder*.onnx, *tokens*.txt); \
         found: {found}"
    )]
    UnknownLayout { found: String },
    #[error("insecure URL (https required): {0}")]
    InsecureUrl(String),
    #[error("not enough disk space: need {required} bytes, available {available}")]
    NotEnoughSpace { required: u64, available: u64 },
    #[error("model '{0}' is in use; try again after the current recording finishes")]
    Busy(String),
    #[error("download cancelled: {0}")]
    Cancelled(String),
    #[error("model '{0}' is already being downloaded")]
    AlreadyDownloading(String),
    #[error("file '{path}' has no download url")]
    MissingUrl { path: String },
    #[error("file missing from import folder: {0}")]
    MissingFile(String),
    #[error("model verification failed: {0}")]
    VerifyFailed(String),
    #[error("import folder is nested too deeply (max depth {max}): {path}")]
    ImportTooDeep { path: String, max: usize },
}

impl StoreError {
    /// Stable, language-independent error code for the UI/i18n table.
    ///
    /// `Display` stays human-readable English for logs and fallbacks; this
    /// code is what the frontend maps to a localized message.
    pub fn code(&self) -> &'static str {
        match self {
            StoreError::NotFound(_) => "not_found",
            StoreError::PathNotFound(_) => "path_not_found",
            StoreError::NotADirectory(_) => "not_a_directory",
            StoreError::Http(_) => "http",
            StoreError::Io(_) => "io",
            StoreError::Manifest(err) => err.code(),
            StoreError::Json(_) => "invalid_manifest",
            StoreError::ShaMismatch { .. } => "sha_mismatch",
            StoreError::SizeMismatch { .. } => "size_mismatch",
            StoreError::IdCollision(_) => "id_taken",
            StoreError::CatalogIdReserved(_) => "catalog_id_reserved",
            StoreError::InvalidId(_) => "invalid_model_id",
            StoreError::UnknownLayout { .. } => "unsupported_architecture",
            StoreError::InsecureUrl(_) => "insecure_url",
            StoreError::NotEnoughSpace { .. } => "not_enough_space",
            StoreError::Busy(_) => "busy",
            StoreError::Cancelled(_) => "cancelled",
            StoreError::AlreadyDownloading(_) => "already_downloading",
            StoreError::MissingUrl { .. } => "missing_url",
            StoreError::MissingFile(_) => "missing_file",
            StoreError::VerifyFailed(_) => "verify_failed",
            StoreError::ImportTooDeep { .. } => "import_too_deep",
        }
    }
}

/// Persistent model store rooted at `<models_dir>`.
pub struct ModelStore {
    dir: PathBuf,
    unloader: Arc<dyn ModelUnloader>,
    /// Cancellation flags for in-flight installs/imports, keyed by model id.
    cancels: Mutex<HashMap<String, Arc<AtomicBool>>>,
}

impl ModelStore {
    /// Create a store rooted at `dir` with the default [`NoopUnloader`].
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self::with_unloader(dir, Arc::new(NoopUnloader))
    }

    /// Create a store rooted at `dir` with an unloader hook.
    ///
    /// The hook is called before an existing model directory is replaced by a
    /// reinstall and before a model is removed, so the host can drop active
    /// engine sessions (and report [`StoreError::Busy`] if still in use).
    pub fn with_unloader(dir: impl Into<PathBuf>, unloader: Arc<dyn ModelUnloader>) -> Self {
        Self {
            dir: dir.into(),
            unloader,
            cancels: Mutex::new(HashMap::new()),
        }
    }

    /// Root directory of the store.
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// List catalog entries and models found on disk.
    ///
    /// Builtin entries always come from the bundled catalog (status reflects
    /// `<dir>/<id>`). User models are discovered from `<dir>/*/manifest.json`;
    /// their manifests are untrusted and re-validated with `manifest.rs`. A
    /// folder whose manifest is invalid or whose files are missing/mis-sized is
    /// reported as [`ModelStatus::Broken`].
    pub fn list(&self) -> Result<Vec<LocalModelInfo>, StoreError> {
        let disk = self.scan_disk()?;
        let catalog_entries = self.merged_catalog();
        let catalog_ids: HashSet<&str> = catalog_entries
            .iter()
            .map(|e| e.manifest.id.as_str())
            .collect();
        let disk_by_folder: HashMap<&str, &DiskModel> =
            disk.iter().map(|d| (d.folder.as_str(), d)).collect();

        let mut out = Vec::with_capacity(catalog_entries.len() + disk.len());
        for entry in &catalog_entries {
            let cat = &entry.manifest;
            let (status, installed_version) = match disk_by_folder.get(cat.id.as_str()) {
                None => (ModelStatus::NotInstalled, None),
                Some(disk_model) => match &disk_model.parsed {
                    Ok(m) if m.id == cat.id => (
                        status_from_verified_dir(
                            &disk_model.dir,
                            m,
                            disk_model.manifest_sha.as_deref(),
                        ),
                        Some(m.version.as_str()),
                    ),
                    Ok(m) => (
                        BrokenReason::id_mismatch(&m.id, &disk_model.folder).into(),
                        None,
                    ),
                    Err(broken) => (broken.clone().into(), None),
                },
            };
            // A remote update is actionable until the installed manifest is
            // already at (or ahead of) the effective remote version.
            let update_available = entry.update_available
                && match installed_version {
                    None => true,
                    Some(version) => catalog::version_is_newer(&cat.version, version),
                };
            out.push(LocalModelInfo {
                id: cat.id.clone(),
                name: cat.name.clone(),
                size_bytes: cat
                    .files
                    .iter()
                    .fold(0u64, |acc, f| acc.saturating_add(f.size)),
                license: cat.license.clone(),
                languages: cat.languages.clone(),
                capabilities: cat.capabilities.clone(),
                status,
                is_builtin: entry.is_builtin,
                in_catalog: true,
                update_available,
            });
        }

        for disk_model in &disk {
            if catalog_ids.contains(disk_model.folder.as_str()) {
                continue;
            }
            let info = match &disk_model.parsed {
                Ok(m) => {
                    let status = if m.id != disk_model.folder {
                        BrokenReason::id_mismatch(&m.id, &disk_model.folder).into()
                    } else {
                        status_from_verified_dir(
                            &disk_model.dir,
                            m,
                            disk_model.manifest_sha.as_deref(),
                        )
                    };
                    LocalModelInfo {
                        id: disk_model.folder.clone(),
                        name: m.name.clone(),
                        size_bytes: m
                            .files
                            .iter()
                            .fold(0u64, |acc, f| acc.saturating_add(f.size)),
                        license: m.license.clone(),
                        languages: m.languages.clone(),
                        capabilities: m.capabilities.clone(),
                        status,
                        is_builtin: false,
                        in_catalog: false,
                        update_available: false,
                    }
                }
                Err(broken) => LocalModelInfo {
                    id: disk_model.folder.clone(),
                    name: disk_model.folder.clone(),
                    size_bytes: 0,
                    license: String::new(),
                    languages: Vec::new(),
                    capabilities: ModelCapabilities { translate: false },
                    status: broken.clone().into(),
                    is_builtin: false,
                    in_catalog: false,
                    update_available: false,
                },
            };
            out.push(info);
        }

        Ok(out)
    }

    /// Merged catalog (builtin + cached remote catalog next to `models_dir`).
    fn merged_catalog(&self) -> Vec<CatalogEntry> {
        let builtin = catalog::builtin_catalog();
        let remote = catalog::remote_catalog_for_models_dir(&self.dir);
        catalog::merge_catalog(builtin, remote)
    }

    /// Effective catalog entry for `id` (remote manifest when it supersedes
    /// the builtin entry, or for remote-only entries).
    fn catalog_entry(&self, id: &str) -> Option<CatalogEntry> {
        self.merged_catalog()
            .into_iter()
            .find(|entry| entry.manifest.id == id)
    }

    /// Download and install a catalog model.
    ///
    /// Uses the effective merged catalog entry, so when a newer remote
    /// manifest is available for a builtin id this downloads the remote
    /// version (catalog update without an app release, Task R6).
    pub async fn install(
        &self,
        id: &str,
        progress: impl Fn(u64, u64) + Send + Sync,
        cancel: &AtomicBool,
    ) -> Result<LocalModelManifest, StoreError> {
        let entry = self
            .catalog_entry(id)
            .ok_or_else(|| StoreError::NotFound(id.to_string()))?;
        let manifest = entry.manifest;
        self.install_manifest(&manifest, &progress, cancel).await?;
        Ok(manifest)
    }

    /// Request cancellation of an in-flight install/import for `id`.
    ///
    /// The flag is cleared once the install finishes (success, error, or
    /// cancellation); a cancel request with no active install is a no-op.
    pub fn install_cancel(&self, id: &str) {
        let map = self.lock_cancels();
        if let Some(flag) = map.get(id) {
            flag.store(true, Ordering::SeqCst);
        }
    }

    /// Import a model from a local folder (with or without `manifest.json`).
    ///
    /// * With `manifest.json`: the manifest is parsed + validated, all listed
    ///   files are sha256/size-verified on disk, and the folder is copied into
    ///   `<dir>/<id>/`.
    /// * Without `manifest.json`: the architecture is auto-detected from the
    ///   filenames (nemo_transducer or whisper), size/sha256 are computed, an
    ///   id slug is derived from the folder name, and a manifest is written.
    ///
    /// Ids that collide with the bundled catalog or an already-installed model
    /// are rejected (catalog shadowing is not allowed).
    pub fn import_folder(&self, src: &Path) -> Result<LocalModelManifest, StoreError> {
        let meta = match fs::metadata(src) {
            Ok(meta) => meta,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                return Err(StoreError::PathNotFound(src.display().to_string()));
            }
            Err(err) => return Err(StoreError::Io(err)),
        };
        if !meta.is_dir() {
            return Err(StoreError::NotADirectory(src.display().to_string()));
        }
        let manifest_path = src.join("manifest.json");
        let (manifest, explicit_manifest) = if manifest_path.is_file() {
            let text = fs::read_to_string(&manifest_path)?;
            let manifest = LocalModelManifest::parse(&text)?;
            (manifest, true)
        } else {
            (build_auto_manifest(src)?, false)
        };

        validate_model_id(&manifest.id)?;
        if self.catalog_entry(&manifest.id).is_some() {
            return Err(StoreError::CatalogIdReserved(manifest.id.clone()));
        }
        if self.dir.join(&manifest.id).exists() {
            return Err(StoreError::IdCollision(manifest.id.clone()));
        }
        if explicit_manifest {
            verify_manifest_files_on_disk(src, &manifest)?;
        }

        fs::create_dir_all(&self.dir)?;
        let target = self.dir.join(&manifest.id);
        let manifest_json =
            serde_json::to_string_pretty(&manifest).map_err(|e| StoreError::Json(e.to_string()))?;
        let manifest_sha = sha256_hex_bytes(manifest_json.as_bytes());
        let copy_result = (|| -> Result<(), StoreError> {
            copy_dir_all(src, &target, 0)?;
            fs::write(target.join("manifest.json"), &manifest_json)?;
            write_verify_marker(&target, &manifest_sha)?;
            Ok(())
        })();
        if let Err(err) = copy_result {
            let _ = fs::remove_dir_all(&target);
            return Err(err);
        }
        Ok(manifest)
    }

    /// Import a model from an HTTPS URL serving `manifest.json`.
    ///
    /// File URLs in the manifest are required and must be https (enforced by
    /// manifest validation). Files are downloaded into `<dir>/<id>.tmp/`,
    /// sha256-verified, and atomically renamed into `<dir>/<id>/`.
    pub async fn import_url(&self, url: &str) -> Result<LocalModelManifest, StoreError> {
        let cancel = AtomicBool::new(false);
        self.import_url_with(url, &|_, _| {}, &cancel, &|_| Ok(()))
            .await
    }

    /// Import a model from an HTTPS URL with progress/cancel reporting.
    ///
    /// `on_manifest` runs as soon as the manifest has been fetched and
    /// validated (before the first file is downloaded) so callers can
    /// associate in-flight progress with the real model id (URL import
    /// registers a placeholder slot until the id is known) and reject a
    /// concurrent import of the same id (F2). Returning an error aborts before
    /// any file is downloaded.
    pub async fn import_url_with(
        &self,
        url: &str,
        progress: &(dyn Fn(u64, u64) + Send + Sync),
        cancel: &AtomicBool,
        on_manifest: &(dyn Fn(&LocalModelManifest) -> Result<(), StoreError> + Send + Sync),
    ) -> Result<LocalModelManifest, StoreError> {
        self.import_url_with_https(url, true, progress, cancel, on_manifest)
            .await
    }

    /// Same as [`Self::import_url_with`] with an explicit `enforce_https`
    /// switch (production callers pass `true`; local mock-HTTP servers in
    /// tests pass `false`).
    pub async fn import_url_with_https(
        &self,
        url: &str,
        enforce_https: bool,
        progress: &(dyn Fn(u64, u64) + Send + Sync),
        cancel: &AtomicBool,
        on_manifest: &(dyn Fn(&LocalModelManifest) -> Result<(), StoreError> + Send + Sync),
    ) -> Result<LocalModelManifest, StoreError> {
        self.import_url_impl(url, enforce_https, progress, cancel, on_manifest)
            .await
    }

    async fn import_url_impl(
        &self,
        url: &str,
        enforce_https: bool,
        progress: &(dyn Fn(u64, u64) + Send + Sync),
        cancel: &AtomicBool,
        on_manifest: &(dyn Fn(&LocalModelManifest) -> Result<(), StoreError> + Send + Sync),
    ) -> Result<LocalModelManifest, StoreError> {
        if enforce_https && !is_https_url(url) {
            return Err(StoreError::InsecureUrl(url.to_string()));
        }
        let client = http_client()?;
        let response = client
            .get(url)
            .send()
            .await
            .map_err(|e| StoreError::Http(format!("{url}: {e}")))?;
        let status = response.status();
        if !status.is_success() {
            return Err(StoreError::Http(format!(
                "HTTP {} for {url}",
                status.as_u16()
            )));
        }
        let text = response
            .text()
            .await
            .map_err(|e| StoreError::Http(format!("{url}: {e}")))?;
        let manifest = LocalModelManifest::parse(&text)?;
        self.register_import_manifest(&manifest, progress, cancel, on_manifest)
            .await?;
        Ok(manifest)
    }

    /// Validate id collision / file URL rules for URL imports and install.
    async fn register_import_manifest(
        &self,
        manifest: &LocalModelManifest,
        progress: &(dyn Fn(u64, u64) + Send + Sync),
        cancel: &AtomicBool,
        on_manifest: &(dyn Fn(&LocalModelManifest) -> Result<(), StoreError> + Send + Sync),
    ) -> Result<(), StoreError> {
        validate_model_id(&manifest.id)?;
        if self.catalog_entry(&manifest.id).is_some() {
            return Err(StoreError::CatalogIdReserved(manifest.id.clone()));
        }
        if self.dir.join(&manifest.id).exists() {
            return Err(StoreError::IdCollision(manifest.id.clone()));
        }
        for file in &manifest.files {
            if file.url.is_none() {
                return Err(StoreError::MissingUrl {
                    path: file.path.clone(),
                });
            }
        }
        on_manifest(manifest)?;
        self.install_manifest(manifest, progress, cancel).await
    }

    /// Verify an installed model: validate the id, parse + validate
    /// `<dir>/<id>/manifest.json`, and check every `files[]` entry (size and
    /// sha256) on disk. Returns [`StoreError::NotFound`] when the model or its
    /// manifest is missing, and a file-specific error when a file is missing,
    /// mis-sized, or has a sha256 mismatch.
    pub fn verify(&self, id: &str) -> Result<(), StoreError> {
        let result = (|| {
            validate_model_id(id)?;
            let dir = self.dir.join(id);
            let manifest_path = dir.join("manifest.json");
            if !manifest_path.is_file() {
                return Err(StoreError::NotFound(id.to_string()));
            }
            let text = fs::read_to_string(&manifest_path)?;
            let manifest = LocalModelManifest::parse(&text)?;
            if manifest.id != id {
                return Err(StoreError::VerifyFailed(format!(
                    "manifest id '{}' does not match folder '{id}'",
                    manifest.id
                )));
            }
            match verify_manifest_files_on_disk(&dir, &manifest) {
                Ok(()) => {
                    let manifest_sha = sha256_hex_bytes(text.as_bytes());
                    write_verify_marker(&dir, &manifest_sha)?;
                    Ok(())
                }
                Err(err) => {
                    // A failed verification invalidates any previous marker so the
                    // list stops reporting the model as verified.
                    let _ = fs::remove_file(dir.join(VERIFY_MARKER_FILE));
                    Err(err)
                }
            }
        })();
        if result.is_err() {
            // Broken or deleted model: drop any warm engine so the next
            // transcription cannot keep using stale in-memory weights.
            let _ = self.unloader.unload_if(id);
        }
        result
    }

    /// Remove an installed model directory.
    ///
    /// Calls [`ModelUnloader::unload_if`] first: if it returns
    /// [`StoreError::Busy`] the directory is left intact and the error is
    /// propagated. The store does not know about the active provider config;
    /// callers reset it when needed.
    pub fn remove(&self, id: &str) -> Result<(), StoreError> {
        validate_model_id(id)?;
        let target = self.dir.join(id);
        if !target.exists() {
            return Err(StoreError::NotFound(id.to_string()));
        }
        self.unloader.unload_if(id)?;
        fs::remove_dir_all(&target)?;
        Ok(())
    }

    /// Internal: download + verify + atomically install a validated manifest.
    ///
    /// The manifest is expected to come from the validated catalog or from
    /// [`LocalModelManifest::parse`]; the model id is re-validated defensively
    /// before it is used as a directory name.
    async fn install_manifest(
        &self,
        manifest: &LocalModelManifest,
        progress: &(dyn Fn(u64, u64) + Send + Sync),
        cancel: &AtomicBool,
    ) -> Result<(), StoreError> {
        validate_model_id(&manifest.id)?;
        let id = manifest.id.clone();
        let tmp = self.dir.join(format!("{id}.tmp"));
        let internal_cancel = Arc::new(AtomicBool::new(false));
        {
            let mut map = self.lock_cancels();
            // Belt-and-suspenders duplicate guard: Tauri commands already
            // reject via the shared `DownloadsRegistry::try_begin`, but
            // `ModelStore` is a public core API and must refuse a concurrent
            // install/import of the same id on its own.
            if map.contains_key(&id) {
                return Err(StoreError::AlreadyDownloading(id));
            }
            map.insert(id.clone(), internal_cancel.clone());
        }
        let result = self
            .install_manifest_inner(manifest, progress, cancel, &internal_cancel, &tmp)
            .await;
        {
            let mut map = self.lock_cancels();
            let is_ours = map
                .get(&id)
                .map(|flag| Arc::ptr_eq(flag, &internal_cancel))
                .unwrap_or(false);
            if is_ours {
                map.remove(&id);
            }
        }
        if let Err(err) = &result {
            // Resume policy: keep the staging dir (completed files + `.part`/
            // `.part.meta`) only for transient network/IO failures when the
            // download is resumable; integrity failures (sha/size) and
            // cancellation wipe it.
            let keep_resume = matches!(err, StoreError::Http(_) | StoreError::Io(_))
                && tmp.join(RESUME_MARKER).is_file();
            if !keep_resume {
                let _ = fs::remove_dir_all(&tmp);
            }
        }
        result
    }

    async fn install_manifest_inner(
        &self,
        manifest: &LocalModelManifest,
        progress: &(dyn Fn(u64, u64) + Send + Sync),
        cancel: &AtomicBool,
        internal_cancel: &AtomicBool,
        tmp: &Path,
    ) -> Result<(), StoreError> {
        let id = &manifest.id;
        let target = self.dir.join(id);
        let old = self.dir.join(format!("{id}.old"));
        fs::create_dir_all(&self.dir)?;
        // Clean up a stale backup left by an interrupted swap. If the
        // directory cannot be removed (e.g. locked read-only files), move it
        // aside to `<id>.old-<timestamp>` and continue with the install (F7).
        cleanup_stale_old_backup(&old)?;

        let total = manifest
            .files
            .iter()
            .fold(0u64, |acc, f| acc.saturating_add(f.size));
        ensure_free_space(&self.dir, total)?;

        if target.exists() {
            self.unloader.unload_if(id)?;
        }
        if tmp.exists() {
            // A `.resume` marker means the previous attempt was interrupted by
            // a transient network/IO error and may contain completed files /
            // `.part` fragments; keep them so the next attempt resumes.
            if !tmp.join(RESUME_MARKER).is_file() {
                fs::remove_dir_all(tmp)?;
            }
        }
        fs::create_dir_all(tmp)?;

        let is_cancelled =
            || cancel.load(Ordering::SeqCst) || internal_cancel.load(Ordering::SeqCst);
        progress(0, total);
        let client = http_client()?;
        let mut downloaded = 0u64;
        for file in &manifest.files {
            if is_cancelled() {
                return Err(StoreError::Cancelled(id.clone()));
            }
            let url = file.url.as_deref().ok_or_else(|| StoreError::MissingUrl {
                path: file.path.clone(),
            })?;
            let dest = tmp.join(&file.path);
            if let Some(parent) = dest.parent() {
                fs::create_dir_all(parent)?;
            }

            // A retry may find a file already fully downloaded in the kept
            // staging dir: trust it only if size + sha256 still verify.
            if dest.is_file() {
                if verify_file(&dest, file).is_ok() {
                    downloaded = downloaded.saturating_add(file.size);
                    progress(downloaded, total);
                    continue;
                }
                let _ = fs::remove_file(&dest);
            }

            if file.size > RESUME_THRESHOLD_BYTES {
                let mut state = ResumableDownload {
                    tmp,
                    url,
                    id,
                    is_cancelled: &is_cancelled,
                    downloaded: &mut downloaded,
                    total,
                    progress,
                };
                download_resumable_file(&client, &dest, file, &mut state).await?;
                continue;
            }

            // Small files keep the original simple path: stream straight into
            // the destination (no `.part`/meta files).
            let mut response = client
                .get(url)
                .send()
                .await
                .map_err(|e| StoreError::Http(format!("{url}: {e}")))?;
            let status = response.status();
            if !status.is_success() {
                return Err(StoreError::Http(format!(
                    "HTTP {} for {url}",
                    status.as_u16()
                )));
            }
            let mut out = File::create(&dest)?;
            let mut file_bytes = 0u64;
            loop {
                if is_cancelled() {
                    return Err(StoreError::Cancelled(id.clone()));
                }
                let chunk = response
                    .chunk()
                    .await
                    .map_err(|e| StoreError::Http(format!("{url}: {e}")))?;
                let Some(chunk) = chunk else { break };
                if is_cancelled() {
                    return Err(StoreError::Cancelled(id.clone()));
                }
                // Enforce the declared per-file byte cap while streaming: a
                // malicious/compromised server must not be able to fill the
                // disk beyond what the manifest (and free-space precheck)
                // promised. Abort before writing any byte past the cap.
                let next_file_bytes = file_bytes.saturating_add(chunk.len() as u64);
                if next_file_bytes > file.size {
                    return Err(StoreError::SizeMismatch {
                        path: file.path.clone(),
                        expected: file.size,
                        actual: next_file_bytes,
                    });
                }
                out.write_all(&chunk)?;
                file_bytes = next_file_bytes;
                downloaded = downloaded.saturating_add(chunk.len() as u64);
                progress(downloaded, total);
            }
            out.flush()?;
            drop(out);
            verify_file(&dest, file)?;
        }

        if is_cancelled() {
            return Err(StoreError::Cancelled(id.clone()));
        }

        // Drop the resume marker and any stray partial artifacts so the
        // published model folder contains only manifest files + manifest.json.
        cleanup_resume_artifacts(tmp)?;

        // Write the manifest into the temp dir so the rename publishes a
        // complete model folder atomically.
        let manifest_json =
            serde_json::to_string_pretty(manifest).map_err(|e| StoreError::Json(e.to_string()))?;
        let manifest_sha = sha256_hex_bytes(manifest_json.as_bytes());
        fs::write(tmp.join("manifest.json"), &manifest_json)?;
        write_verify_marker(tmp, &manifest_sha)?;

        // Atomic swap: move the existing model aside, publish the verified
        // temp dir at `target`, then drop the backup. On rename failure the
        // old model is restored.
        //
        // F9 note: between the two renames below the model id is briefly
        // absent from disk. A host that has the engine cached keeps serving
        // from memory (the cached engine is not affected); a cold load that
        // races this window can observe `ModelNotInstalled` and succeeds on
        // retry once the swap completes. The window is two metadata-only
        // renames, so callers should treat `ModelNotInstalled` during a
        // reinstall as transient and retry.
        if target.exists() {
            fs::rename(&target, &old)?;
            if let Err(err) = fs::rename(tmp, &target) {
                let _ = fs::rename(&old, &target);
                return Err(err.into());
            }
            let _ = fs::remove_dir_all(&old);
        } else {
            fs::rename(tmp, &target)?;
        }
        Ok(())
    }

    fn lock_cancels(&self) -> std::sync::MutexGuard<'_, HashMap<String, Arc<AtomicBool>>> {
        self.cancels.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn scan_disk(&self) -> Result<Vec<DiskModel>, StoreError> {
        let entries = match fs::read_dir(&self.dir) {
            Ok(entries) => entries,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(e.into()),
        };
        let mut out = Vec::new();
        for entry in entries {
            let entry = entry?;
            if !entry.file_type()?.is_dir() {
                continue;
            }
            let folder = entry.file_name().to_string_lossy().into_owned();
            // Hidden folders are reserved; `*.tmp` are in-flight downloads,
            // `*.old` are swap backups and `*.old-<timestamp>` are stale backups
            // moved aside when deletion failed (skipped even if they contain a
            // manifest).
            if folder.starts_with('.')
                || folder.ends_with(".tmp")
                || folder.ends_with(".old")
                || is_old_backup_folder(&folder)
            {
                continue;
            }
            let dir = entry.path();
            let manifest_path = dir.join("manifest.json");
            if !manifest_path.is_file() {
                continue;
            }
            let raw = fs::read_to_string(&manifest_path);
            let (parsed, manifest_sha) = match raw {
                Ok(raw) => (
                    LocalModelManifest::parse(&raw).map_err(BrokenReason::from),
                    Some(sha256_hex_bytes(raw.as_bytes())),
                ),
                Err(e) => (
                    Err(BrokenReason::new(
                        "invalid_manifest",
                        format!("failed to read manifest.json: {e}"),
                    )),
                    None,
                ),
            };
            out.push(DiskModel {
                folder,
                dir,
                parsed,
                manifest_sha,
            });
        }
        out.sort_by(|a, b| a.folder.cmp(&b.folder));
        Ok(out)
    }

    #[cfg(test)]
    async fn import_url_for_test(&self, url: &str) -> Result<LocalModelManifest, StoreError> {
        let cancel = AtomicBool::new(false);
        self.import_url_impl(url, false, &|_, _| {}, &cancel, &|_| Ok(()))
            .await
    }

    #[cfg(test)]
    async fn import_manifest_for_test(
        &self,
        manifest: &LocalModelManifest,
    ) -> Result<(), StoreError> {
        let cancel = AtomicBool::new(false);
        self.register_import_manifest(manifest, &|_, _| {}, &cancel, &|_| Ok(()))
            .await
    }
}

struct DiskModel {
    folder: String,
    dir: PathBuf,
    parsed: Result<LocalModelManifest, BrokenReason>,
    /// SHA-256 of the raw `manifest.json` bytes, used to validate `.verified`.
    manifest_sha: Option<String>,
}

fn status_from_verified_dir(
    dir: &Path,
    manifest: &LocalModelManifest,
    manifest_sha: Option<&str>,
) -> ModelStatus {
    match verify_dir_sizes(dir, manifest) {
        Ok(size) => {
            let verified = manifest_sha
                .map(|sha| verify_marker_matches(dir, sha))
                .unwrap_or(false);
            ModelStatus::Installed {
                path: dir.to_path_buf(),
                size,
                verified,
            }
        }
        Err(broken) => broken.into(),
    }
}

/// Persistent verification marker written into `<models>/<id>/.verified`
/// after a successful install/import/verify. It ties the verified state to the
/// exact `manifest.json` content: if the manifest changes (e.g. a manual edit
/// or a different installed version), the marker is stale and `verified` is
/// reported as `false` until verified again.
const VERIFY_MARKER_FILE: &str = ".verified";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
struct VerifyMarker {
    manifest_sha256: String,
    verified_at: u64,
}

fn verify_marker_matches(dir: &Path, manifest_sha256: &str) -> bool {
    let Ok(text) = fs::read_to_string(dir.join(VERIFY_MARKER_FILE)) else {
        return false;
    };
    match serde_json::from_str::<VerifyMarker>(&text) {
        Ok(marker) => marker.manifest_sha256 == manifest_sha256,
        Err(_) => false,
    }
}

fn write_verify_marker(dir: &Path, manifest_sha256: &str) -> Result<(), StoreError> {
    let verified_at = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let marker = VerifyMarker {
        manifest_sha256: manifest_sha256.to_string(),
        verified_at,
    };
    let json = serde_json::to_string(&marker).map_err(|e| StoreError::Json(e.to_string()))?;
    fs::write(dir.join(VERIFY_MARKER_FILE), json)?;
    Ok(())
}

fn sha256_hex_bytes(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    let digest = hasher.finalize();
    let mut hex = String::with_capacity(64);
    for byte in digest {
        let _ = write!(&mut hex, "{byte:02x}");
    }
    hex
}

/// `<id>.old-<unix_timestamp>` fallback backups created when a stale `.old`
/// directory could not be removed (F7).
fn is_old_backup_folder(name: &str) -> bool {
    let Some((_, ts)) = name.rsplit_once(".old-") else {
        return false;
    };
    !ts.is_empty() && ts.bytes().all(|b| b.is_ascii_digit())
}

fn cleanup_stale_old_backup(old: &Path) -> Result<(), StoreError> {
    if !old.exists() {
        return Ok(());
    }
    match fs::remove_dir_all(old) {
        Ok(()) => Ok(()),
        Err(err) => {
            // F7: a stale `.old` must never block a install/reinstall. Move it
            // aside (best-effort) and continue; the scan ignores such backups.
            let ts = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs();
            let mut backup = old.as_os_str().to_os_string();
            backup.push(format!("-{ts}"));
            let backup = PathBuf::from(backup);
            match fs::rename(old, &backup) {
                Ok(()) => tracing::warn!(
                    path = %old.display(),
                    backup = %backup.display(),
                    error = %err,
                    "failed to delete stale .old backup; moved it aside"
                ),
                Err(rename_err) => tracing::warn!(
                    path = %old.display(),
                    error = %err,
                    rename_error = %rename_err,
                    "failed to delete or move aside stale .old backup; continuing"
                ),
            }
            Ok(())
        }
    }
}

/// Cheap status check for `list()`: confirms each declared file exists and
/// matches its declared size (sha256 is verified at install/import time).
fn verify_dir_sizes(dir: &Path, manifest: &LocalModelManifest) -> Result<u64, BrokenReason> {
    let mut total = 0u64;
    for file in &manifest.files {
        let path = dir.join(&file.path);
        match fs::metadata(&path) {
            Ok(meta) if meta.is_file() => {
                if meta.len() != file.size {
                    return Err(BrokenReason::new(
                        "size_mismatch",
                        format!(
                            "file '{}': size mismatch (expected {} bytes, found {})",
                            file.path,
                            file.size,
                            meta.len()
                        ),
                    ));
                }
                total = total.saturating_add(meta.len());
            }
            // A non-regular entry is treated like a missing model file (same
            // code/copy as the previous frontend regex table).
            Ok(_) => {
                return Err(BrokenReason::new(
                    "missing_file",
                    format!("file '{}' is not a regular file", file.path),
                ))
            }
            Err(_) => {
                return Err(BrokenReason::new(
                    "missing_file",
                    format!("missing file '{}'", file.path),
                ))
            }
        }
    }
    Ok(total)
}

fn verify_file(path: &Path, expected: &ModelFile) -> Result<(), StoreError> {
    let (actual_sha, actual_size) = sha256_file(path)?;
    if actual_size != expected.size {
        return Err(StoreError::SizeMismatch {
            path: expected.path.clone(),
            expected: expected.size,
            actual: actual_size,
        });
    }
    if actual_sha != expected.sha256 {
        return Err(StoreError::ShaMismatch {
            path: expected.path.clone(),
            expected: expected.sha256.clone(),
            actual: actual_sha,
        });
    }
    Ok(())
}

fn verify_manifest_files_on_disk(
    dir: &Path,
    manifest: &LocalModelManifest,
) -> Result<(), StoreError> {
    for file in &manifest.files {
        let path = dir.join(&file.path);
        if !path.is_file() {
            return Err(StoreError::MissingFile(file.path.clone()));
        }
        verify_file(&path, file)?;
    }
    Ok(())
}

/// Files larger than this use `.part` + meta Range-resume downloads; small
/// files keep the plain streaming path (no extra files on disk).
const RESUME_THRESHOLD_BYTES: u64 = 8_000_000;
/// Marker inside `<id>.tmp/` meaning the staging dir is resumable and must be
/// kept across transient network/IO errors.
const RESUME_MARKER: &str = ".resume";

/// Metadata persisted next to `<dest>.part` for HTTP Range resume.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
struct PartMeta {
    url: String,
    etag: Option<String>,
    last_modified: Option<String>,
    bytes: u64,
}

fn part_paths(dest: &Path) -> (PathBuf, PathBuf) {
    let mut part = dest.as_os_str().to_os_string();
    part.push(".part");
    let part = PathBuf::from(part);
    let mut meta = part.as_os_str().to_os_string();
    meta.push(".meta");
    (part, PathBuf::from(meta))
}

fn read_part_meta(path: &Path) -> Option<PartMeta> {
    let text = fs::read_to_string(path).ok()?;
    serde_json::from_str(&text).ok()
}

fn write_part_meta(path: &Path, meta: &PartMeta) -> Result<(), StoreError> {
    let json = serde_json::to_string(meta).map_err(|e| StoreError::Json(e.to_string()))?;
    fs::write(path, json)?;
    Ok(())
}

fn response_header(
    response: &reqwest::Response,
    name: reqwest::header::HeaderName,
) -> Option<String> {
    response
        .headers()
        .get(name)
        .and_then(|value| value.to_str().ok())
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

/// Remove the resume marker and any `.part` / `.part.meta` files left in the
/// staging dir before publishing a completed model folder.
fn cleanup_resume_artifacts(dir: &Path) -> Result<(), StoreError> {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e.into()),
    };
    for entry in entries {
        let entry = entry?;
        let path = entry.path();
        if entry.file_type()?.is_dir() {
            cleanup_resume_artifacts(&path)?;
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        if name == RESUME_MARKER || name.ends_with(".part") || name.ends_with(".part.meta") {
            let _ = fs::remove_file(&path);
        }
    }
    Ok(())
}

struct ResumableDownload<'a> {
    tmp: &'a Path,
    url: &'a str,
    id: &'a str,
    is_cancelled: &'a (dyn Fn() -> bool + Send + Sync),
    downloaded: &'a mut u64,
    total: u64,
    progress: &'a (dyn Fn(u64, u64) + Send + Sync),
}

/// Download one large file into `<dest>.part` with HTTP Range resume.
///
/// * If a valid `.part` + meta exist from a previous interrupted attempt, send
///   `Range: bytes=N-` and `If-Range: <etag|last-modified>`.
/// * `206 Partial Content` appends; `200 OK` (server ignored Range or the
///   validator changed) truncates and restarts from byte 0.
/// * On success the part is sha256/size-verified and renamed to `dest`.
async fn download_resumable_file(
    client: &reqwest::Client,
    dest: &Path,
    file: &ModelFile,
    state: &mut ResumableDownload<'_>,
) -> Result<(), StoreError> {
    let (part, meta_path) = part_paths(dest);
    let mut start = 0u64;
    let mut resume_meta: Option<PartMeta> = None;
    if part.is_file() {
        let part_len = fs::metadata(&part)?.len();
        if part_len == file.size {
            // Previous attempt finished the bytes but died before the rename:
            // reuse only if still intact, otherwise restart from scratch.
            if verify_file(&part, file).is_ok() {
                fs::rename(&part, dest)?;
                let _ = fs::remove_file(&meta_path);
                *state.downloaded = state.downloaded.saturating_add(file.size);
                (state.progress)(*state.downloaded, state.total);
                return Ok(());
            }
            let _ = fs::remove_file(&part);
            let _ = fs::remove_file(&meta_path);
        } else if part_len > 0 && part_len < file.size {
            if let Some(meta) = read_part_meta(&meta_path) {
                if meta.url == state.url {
                    start = part_len;
                    resume_meta = Some(PartMeta {
                        bytes: part_len,
                        ..meta
                    });
                }
            }
            if resume_meta.is_none() {
                let _ = fs::remove_file(&part);
                let _ = fs::remove_file(&meta_path);
            }
        } else {
            let _ = fs::remove_file(&part);
            let _ = fs::remove_file(&meta_path);
        }
    }

    let requested_resume = start > 0;
    let mut request = client.get(state.url);
    if requested_resume {
        request = request.header(reqwest::header::RANGE, format!("bytes={start}-"));
        if let Some(meta) = &resume_meta {
            if let Some(etag) = &meta.etag {
                request = request.header(reqwest::header::IF_RANGE, etag);
            } else if let Some(last_modified) = &meta.last_modified {
                request = request.header(reqwest::header::IF_RANGE, last_modified);
            }
        }
    }
    let mut response = request
        .send()
        .await
        .map_err(|e| StoreError::Http(format!("{}: {e}", state.url)))?;
    let status = response.status();
    let etag = response_header(&response, reqwest::header::ETAG);
    let last_modified = response_header(&response, reqwest::header::LAST_MODIFIED);

    let (mut out, mut file_bytes, mut meta_state) =
        if requested_resume && status == reqwest::StatusCode::PARTIAL_CONTENT {
            let meta = PartMeta {
                url: state.url.to_string(),
                etag: etag.or_else(|| resume_meta.as_ref().and_then(|m| m.etag.clone())),
                last_modified: last_modified
                    .or_else(|| resume_meta.as_ref().and_then(|m| m.last_modified.clone())),
                bytes: start,
            };
            write_part_meta(&meta_path, &meta)?;
            fs::write(state.tmp.join(RESUME_MARKER), b"")?;
            let out = OpenOptions::new().append(true).open(&part)?;
            *state.downloaded = state.downloaded.saturating_add(start);
            (state.progress)(*state.downloaded, state.total);
            (out, start, meta)
        } else if status.is_success() {
            // Fresh download, or the server ignored Range / the validator changed
            // (200 instead of 206): truncate and restart from byte 0.
            let meta = PartMeta {
                url: state.url.to_string(),
                etag,
                last_modified,
                bytes: 0,
            };
            if let Some(parent) = part.parent() {
                fs::create_dir_all(parent)?;
            }
            write_part_meta(&meta_path, &meta)?;
            fs::write(state.tmp.join(RESUME_MARKER), b"")?;
            let out = File::create(&part)?;
            (out, 0u64, meta)
        } else {
            return Err(StoreError::Http(format!(
                "HTTP {} for {}",
                status.as_u16(),
                state.url
            )));
        };

    loop {
        if (state.is_cancelled)() {
            return Err(StoreError::Cancelled(state.id.to_string()));
        }
        let chunk = match response.chunk().await {
            Ok(Some(chunk)) => chunk,
            Ok(None) => break,
            Err(e) => {
                meta_state.bytes = file_bytes;
                let _ = write_part_meta(&meta_path, &meta_state);
                return Err(StoreError::Http(format!("{}: {e}", state.url)));
            }
        };
        if (state.is_cancelled)() {
            return Err(StoreError::Cancelled(state.id.to_string()));
        }
        // Same per-file cap as the small-file path: never persist more bytes
        // than the manifest promised (and free-space precheck budgeted).
        let next_file_bytes = file_bytes.saturating_add(chunk.len() as u64);
        if next_file_bytes > file.size {
            return Err(StoreError::SizeMismatch {
                path: file.path.clone(),
                expected: file.size,
                actual: next_file_bytes,
            });
        }
        if let Err(err) = out.write_all(&chunk) {
            meta_state.bytes = file_bytes;
            let _ = write_part_meta(&meta_path, &meta_state);
            return Err(StoreError::Io(err));
        }
        file_bytes = next_file_bytes;
        *state.downloaded = state.downloaded.saturating_add(chunk.len() as u64);
        (state.progress)(*state.downloaded, state.total);
    }
    out.flush()?;
    drop(out);
    meta_state.bytes = file_bytes;
    let _ = write_part_meta(&meta_path, &meta_state);
    verify_file(&part, file)?;
    fs::rename(&part, dest)?;
    let _ = fs::remove_file(&meta_path);
    Ok(())
}

const MAX_REDIRECTS: usize = 10;

fn http_client() -> Result<reqwest::Client, StoreError> {
    // Follow up to MAX_REDIRECTS redirects, but never allow a scheme change
    // (e.g. https -> http downgrade). Same-scheme redirects (http -> http,
    // https -> https) are followed normally.
    let policy = reqwest::redirect::Policy::custom(|attempt| {
        if attempt.previous().len() >= MAX_REDIRECTS {
            return attempt.error("too many redirects");
        }
        if let Some(previous) = attempt.previous().last() {
            if previous.scheme() != attempt.url().scheme() {
                return attempt.error("redirect changes URL scheme");
            }
        }
        attempt.follow()
    });
    reqwest::Client::builder()
        .redirect(policy)
        .build()
        .map_err(|e| StoreError::Http(e.to_string()))
}

fn is_https_url(url: &str) -> bool {
    url.starts_with("https://") && url.len() > "https://".len()
}

fn validate_model_id(id: &str) -> Result<(), StoreError> {
    if is_valid_id(id) {
        Ok(())
    } else {
        Err(StoreError::InvalidId(id.to_string()))
    }
}

struct DetectedLayout {
    architecture: &'static str,
    encoder: String,
    decoder: String,
    joiner: Option<String>,
    tokens: String,
}

impl DetectedLayout {
    fn config(&self) -> BTreeMap<String, String> {
        let mut config = BTreeMap::new();
        config.insert("encoder".to_string(), self.encoder.clone());
        config.insert("decoder".to_string(), self.decoder.clone());
        if let Some(joiner) = &self.joiner {
            config.insert("joiner".to_string(), joiner.clone());
        }
        config.insert("tokens".to_string(), self.tokens.clone());
        config
    }

    fn ordered_paths(&self) -> Vec<String> {
        let mut paths = vec![self.encoder.clone(), self.decoder.clone()];
        if let Some(joiner) = &self.joiner {
            paths.push(joiner.clone());
        }
        paths.push(self.tokens.clone());
        paths
    }
}

fn pick_prefer_int8(candidates: &[&str]) -> Option<String> {
    if candidates.is_empty() {
        return None;
    }
    let mut sorted: Vec<&str> = candidates.to_vec();
    sorted.sort_unstable();
    if let Some(int8) = sorted
        .iter()
        .find(|name| name.ends_with(".int8.onnx") || name.contains(".int8."))
    {
        return Some((*int8).to_string());
    }
    Some(sorted[0].to_string())
}

fn detect_layout(names: &[String]) -> Option<DetectedLayout> {
    let all: Vec<&str> = names.iter().map(String::as_str).collect();

    // nemo_transducer: encoder*.onnx + decoder*.onnx + joiner*.onnx + tokens.txt
    let encoder = pick_prefer_int8(
        &all.iter()
            .copied()
            .filter(|n| n.starts_with("encoder") && n.ends_with(".onnx"))
            .collect::<Vec<_>>(),
    );
    let decoder = pick_prefer_int8(
        &all.iter()
            .copied()
            .filter(|n| n.starts_with("decoder") && n.ends_with(".onnx"))
            .collect::<Vec<_>>(),
    );
    let joiner = pick_prefer_int8(
        &all.iter()
            .copied()
            .filter(|n| n.starts_with("joiner") && n.ends_with(".onnx"))
            .collect::<Vec<_>>(),
    );
    let tokens = all.iter().copied().find(|n| *n == "tokens.txt");
    if let (Some(encoder), Some(decoder), Some(joiner), Some(tokens)) =
        (encoder, decoder, joiner, tokens)
    {
        return Some(DetectedLayout {
            architecture: "nemo_transducer",
            encoder,
            decoder,
            joiner: Some(joiner),
            tokens: tokens.to_string(),
        });
    }

    // whisper: *encoder*.onnx + *decoder*.onnx + *tokens*.txt
    let encoder = pick_prefer_int8(
        &all.iter()
            .copied()
            .filter(|n| n.contains("encoder") && n.ends_with(".onnx"))
            .collect::<Vec<_>>(),
    );
    let decoder = pick_prefer_int8(
        &all.iter()
            .copied()
            .filter(|n| n.contains("decoder") && n.ends_with(".onnx"))
            .collect::<Vec<_>>(),
    );
    let tokens = pick_prefer_int8(
        &all.iter()
            .copied()
            .filter(|n| n.contains("tokens") && n.ends_with(".txt"))
            .collect::<Vec<_>>(),
    );
    if let (Some(encoder), Some(decoder), Some(tokens)) = (encoder, decoder, tokens) {
        return Some(DetectedLayout {
            architecture: "whisper",
            encoder,
            decoder,
            joiner: None,
            tokens,
        });
    }

    None
}

fn build_auto_manifest(src: &Path) -> Result<LocalModelManifest, StoreError> {
    let folder_name = src
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| "model".to_string());
    let mut names = Vec::new();
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        if entry.file_type()?.is_file() {
            names.push(entry.file_name().to_string_lossy().into_owned());
        }
    }
    names.sort();

    let Some(layout) = detect_layout(&names) else {
        let found = if names.is_empty() {
            "(empty folder)".to_string()
        } else {
            names.join(", ")
        };
        return Err(StoreError::UnknownLayout { found });
    };

    let mut files = Vec::new();
    for rel_path in layout.ordered_paths() {
        let absolute = src.join(&rel_path);
        let (sha256, size) = sha256_file(&absolute)?;
        files.push(ModelFile {
            path: rel_path,
            size,
            sha256,
            url: None,
        });
    }

    let manifest = LocalModelManifest {
        schema: 1,
        id: slugify_id(&folder_name),
        name: folder_name,
        version: "1".to_string(),
        license: "Unknown".to_string(),
        engine: "sherpa-onnx".to_string(),
        architecture: layout.architecture.to_string(),
        languages: vec!["und".to_string()],
        capabilities: ModelCapabilities {
            translate: layout.architecture == "whisper",
        },
        files,
        config: layout.config(),
        runtime: RuntimeConfig::default(),
    };
    manifest.validate()?;
    Ok(manifest)
}

/// Maximum directory nesting allowed when importing a folder (F1).
const MAX_IMPORT_DEPTH: usize = 8;

fn copy_dir_all(src: &Path, dst: &Path, depth: usize) -> Result<(), StoreError> {
    if depth > MAX_IMPORT_DEPTH {
        return Err(StoreError::ImportTooDeep {
            path: src.display().to_string(),
            max: MAX_IMPORT_DEPTH,
        });
    }
    fs::create_dir_all(dst)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let file_type = entry.file_type()?;
        let dest = dst.join(entry.file_name());
        if file_type.is_dir() {
            copy_dir_all(&entry.path(), &dest, depth + 1)?;
        } else if file_type.is_file() {
            fs::copy(entry.path(), &dest)?;
        }
        // Symlinks are skipped so an untrusted import folder cannot escape.
    }
    Ok(())
}

/// Compute `(lowercase_hex_sha256, size_bytes)` for a file on disk.
pub fn sha256_file(path: &Path) -> Result<(String, u64), StoreError> {
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut size = 0u64;
    let mut buf = [0u8; 64 * 1024];
    loop {
        let read = file.read(&mut buf)?;
        if read == 0 {
            break;
        }
        hasher.update(&buf[..read]);
        size += read as u64;
    }
    let digest = hasher.finalize();
    let mut hex = String::with_capacity(64);
    for byte in digest {
        let _ = write!(&mut hex, "{byte:02x}");
    }
    Ok((hex, size))
}

#[cfg(unix)]
fn available_space(path: &Path) -> Option<u64> {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;

    let c_path = CString::new(path.as_os_str().as_bytes()).ok()?;
    let mut stat: libc::statvfs = unsafe { std::mem::zeroed() };
    let rc = unsafe { libc::statvfs(c_path.as_ptr(), &mut stat) };
    if rc != 0 {
        return None;
    }
    let block_size = if stat.f_frsize > 0 {
        stat.f_frsize as u64
    } else {
        stat.f_bsize as u64
    };
    Some((stat.f_bavail as u64).saturating_mul(block_size))
}

#[cfg(not(unix))]
fn available_space(_path: &Path) -> Option<u64> {
    // Portable fallback: no free-space precheck on platforms without statvfs.
    None
}

/// Check that `required` bytes are available on the filesystem holding `dir`.
pub(crate) fn ensure_free_space(dir: &Path, required: u64) -> Result<(), StoreError> {
    let mut probe = dir.to_path_buf();
    while !probe.exists() {
        match probe.parent() {
            Some(parent) if !parent.as_os_str().is_empty() => probe = parent.to_path_buf(),
            _ => return Ok(()),
        }
    }
    if let Some(available) = available_space(&probe) {
        if required > available {
            return Err(StoreError::NotEnoughSpace {
                required,
                available,
            });
        }
    }
    Ok(())
}

/// Basic Cyrillic → Latin transliteration for id slugs.
fn transliterate(lower: char) -> Option<&'static str> {
    Some(match lower {
        'а' => "a",
        'б' => "b",
        'в' => "v",
        'г' | 'ґ' => "g",
        'д' => "d",
        'е' => "e",
        'ё' => "e",
        'ж' => "zh",
        'з' => "z",
        'и' => "i",
        'й' => "y",
        'к' => "k",
        'л' => "l",
        'м' => "m",
        'н' => "n",
        'о' => "o",
        'п' => "p",
        'р' => "r",
        'с' => "s",
        'т' => "t",
        'у' => "u",
        'ф' => "f",
        'х' => "kh",
        'ц' => "ts",
        'ч' => "ch",
        'ш' => "sh",
        'щ' => "shch",
        'ъ' | 'ь' => "",
        'ы' => "y",
        'э' => "e",
        'ю' => "yu",
        'я' => "ya",
        'і' => "i",
        'ї' => "yi",
        'є' => "ye",
        _ => return None,
    })
}

/// Derive a valid model id slug from a folder name: ASCII lowercase
/// `[a-z0-9-]`, basic Cyrillic transliteration, collapsed separators,
/// truncated to 64 chars (`model` if nothing remains).
fn slugify_id(name: &str) -> String {
    let mut raw = String::new();
    for ch in name.chars() {
        for lower in ch.to_lowercase() {
            if lower.is_ascii_alphanumeric() {
                raw.push(lower.to_ascii_lowercase());
            } else if let Some(mapped) = transliterate(lower) {
                raw.push_str(mapped);
            } else {
                raw.push('-');
            }
        }
    }
    let mut out = String::new();
    for part in raw.split('-') {
        if part.is_empty() {
            continue;
        }
        if !out.is_empty() {
            out.push('-');
        }
        out.push_str(part);
    }
    if out.len() > 64 {
        out.truncate(64);
        while out.ends_with('-') {
            out.pop();
        }
    }
    if out.is_empty() {
        "model".to_string()
    } else {
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sha2::{Digest, Sha256};
    use std::collections::BTreeMap;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::atomic::Ordering;
    use std::sync::Mutex;
    use std::thread::JoinHandle;
    use std::time::Duration;

    use crate::transcription::local::manifest::{ModelFile, RuntimeConfig};

    // -----------------------------------------------------------------------
    // Test helpers
    // -----------------------------------------------------------------------

    fn sha256_hex(bytes: &[u8]) -> String {
        let mut hasher = Sha256::new();
        hasher.update(bytes);
        hasher
            .finalize()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect()
    }

    fn file_entry(path: &str, bytes: &[u8], url: Option<String>) -> ModelFile {
        ModelFile {
            path: path.to_string(),
            size: bytes.len() as u64,
            sha256: sha256_hex(bytes),
            url,
        }
    }

    fn test_manifest(id: &str, files: Vec<ModelFile>) -> LocalModelManifest {
        let mut config = BTreeMap::new();
        if let Some(first) = files.first() {
            config.insert("encoder".to_string(), first.path.clone());
        }
        LocalModelManifest {
            schema: 1,
            id: id.to_string(),
            name: format!("Test {id}"),
            version: "1".to_string(),
            license: "MIT".to_string(),
            engine: "sherpa-onnx".to_string(),
            architecture: "nemo_transducer".to_string(),
            languages: vec!["en".to_string()],
            capabilities: ModelCapabilities { translate: false },
            files,
            config,
            runtime: RuntimeConfig::default(),
        }
    }

    #[derive(Default)]
    struct RecordingUnloader {
        calls: Mutex<Vec<String>>,
        busy: AtomicBool,
    }

    impl RecordingUnloader {
        fn calls(&self) -> Vec<String> {
            self.calls.lock().unwrap().clone()
        }
    }

    impl ModelUnloader for RecordingUnloader {
        fn unload_if(&self, id: &str) -> Result<(), StoreError> {
            self.calls.lock().unwrap().push(id.to_string());
            if self.busy.load(Ordering::SeqCst) {
                Err(StoreError::Busy(id.to_string()))
            } else {
                Ok(())
            }
        }
    }

    fn store_with_unloader(dir: &Path) -> (ModelStore, Arc<RecordingUnloader>) {
        let unloader = Arc::new(RecordingUnloader::default());
        let store = ModelStore::with_unloader(dir, unloader.clone() as Arc<dyn ModelUnloader>);
        (store, unloader)
    }

    fn write_file(path: &Path, bytes: &[u8]) {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        std::fs::write(path, bytes).unwrap();
    }

    /// Test-only: production installs download from https URLs, but mockito
    /// serves http. Strip the http file URLs from an installed manifest on disk
    /// so `list()`/`parse()` see the same shape as a real https install.
    fn strip_urls_in_installed_manifest(models_dir: &Path, id: &str) {
        let path = models_dir.join(id).join("manifest.json");
        let mut manifest: LocalModelManifest =
            serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        for file in &mut manifest.files {
            file.url = None;
        }
        std::fs::write(
            &path,
            serde_json::to_string_pretty(&manifest).unwrap().as_bytes(),
        )
        .unwrap();
    }

    /// Raw TCP server that sends `body_part1`, waits, then disconnects early
    /// (declared Content-Length is larger than what is sent).
    fn spawn_dropping_server() -> (String, JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let handle = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut buf = [0u8; 2048];
            let _ = stream.read(&mut buf);
            let _ = stream.write_all(
                b"HTTP/1.1 200 OK\r\nContent-Length: 100\r\nConnection: close\r\n\r\nshort",
            );
            let _ = stream.flush();
        });
        (format!("http://{addr}/file.bin"), handle)
    }

    /// Raw TCP server that writes `first` of a response body, flushes, sleeps,
    /// then writes the rest. Used to deterministically cancel between chunks.
    fn spawn_delayed_server(first: Vec<u8>, second: Vec<u8>) -> (String, JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let total = first.len() + second.len();
        let handle = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut buf = [0u8; 2048];
            let _ = stream.read(&mut buf);
            let headers =
                format!("HTTP/1.1 200 OK\r\nContent-Length: {total}\r\nConnection: close\r\n\r\n");
            let _ = stream.write_all(headers.as_bytes());
            let _ = stream.write_all(&first);
            let _ = stream.flush();
            std::thread::sleep(Duration::from_millis(100));
            let _ = stream.write_all(&second);
            let _ = stream.flush();
        });
        (format!("http://{addr}/file.bin"), handle)
    }

    // -----------------------------------------------------------------------
    // sha256 helper
    // -----------------------------------------------------------------------

    #[test]
    fn store_error_codes_are_stable() {
        assert_eq!(StoreError::NotFound("m".into()).code(), "not_found");
        assert_eq!(
            StoreError::PathNotFound("/tmp/missing".into()).code(),
            "path_not_found"
        );
        assert_eq!(
            StoreError::NotADirectory("/tmp/file".into()).code(),
            "not_a_directory"
        );
        assert_eq!(StoreError::Http("x".into()).code(), "http");
        assert_eq!(
            StoreError::Io(std::io::Error::other("x")).code(),
            "io"
        );
        assert_eq!(
            StoreError::Manifest(ManifestError::UnsupportedArchitecture("ctc".into())).code(),
            "unsupported_architecture"
        );
        assert_eq!(
            StoreError::Manifest(ManifestError::InvalidId("Bad".into())).code(),
            "invalid_model_id"
        );
        assert_eq!(
            StoreError::Manifest(ManifestError::InsecureUrl {
                path: "x".into()
            })
            .code(),
            "insecure_url"
        );
        assert_eq!(
            StoreError::Manifest(ManifestError::EmptyLanguages).code(),
            "invalid_manifest"
        );
        assert_eq!(StoreError::Json("x".into()).code(), "invalid_manifest");
        assert_eq!(
            StoreError::ShaMismatch {
                path: "x".into(),
                expected: "a".into(),
                actual: "b".into()
            }
            .code(),
            "sha_mismatch"
        );
        assert_eq!(
            StoreError::SizeMismatch {
                path: "x".into(),
                expected: 1,
                actual: 2
            }
            .code(),
            "size_mismatch"
        );
        assert_eq!(StoreError::IdCollision("m".into()).code(), "id_taken");
        assert_eq!(
            StoreError::CatalogIdReserved("m".into()).code(),
            "catalog_id_reserved"
        );
        assert_eq!(StoreError::InvalidId("Bad".into()).code(), "invalid_model_id");
        assert_eq!(
            StoreError::UnknownLayout {
                found: "x".into()
            }
            .code(),
            "unsupported_architecture"
        );
        assert_eq!(
            StoreError::InsecureUrl("http://x".into()).code(),
            "insecure_url"
        );
        assert_eq!(
            StoreError::NotEnoughSpace {
                required: 1,
                available: 0
            }
            .code(),
            "not_enough_space"
        );
        assert_eq!(StoreError::Busy("m".into()).code(), "busy");
        assert_eq!(StoreError::Cancelled("m".into()).code(), "cancelled");
        assert_eq!(
            StoreError::AlreadyDownloading("m".into()).code(),
            "already_downloading"
        );
        assert_eq!(
            StoreError::MissingUrl {
                path: "encoder.onnx".into()
            }
            .code(),
            "missing_url"
        );
        assert_eq!(
            StoreError::MissingFile("encoder.onnx".into()).code(),
            "missing_file"
        );
        assert_eq!(
            StoreError::VerifyFailed("x".into()).code(),
            "verify_failed"
        );
        assert_eq!(
            StoreError::ImportTooDeep {
                path: "x".into(),
                max: 8
            }
            .code(),
            "import_too_deep"
        );
    }

    #[test]
    fn sha256_file_hashes_known_content() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("abc.txt");
        write_file(&path, b"abc");
        let (sha, size) = sha256_file(&path).unwrap();
        assert_eq!(size, 3);
        assert_eq!(
            sha,
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn sha256_file_missing_is_io_error() {
        let dir = tempfile::tempdir().unwrap();
        let err = sha256_file(&dir.path().join("missing.bin")).unwrap_err();
        assert!(matches!(err, StoreError::Io(_)));
    }

    // -----------------------------------------------------------------------
    // install (download via mockito)
    // -----------------------------------------------------------------------

    #[tokio::test]
    async fn install_downloads_through_redirect_and_verifies() {
        let body = b"hello-model-bytes".to_vec();
        let mut cdn = mockito::Server::new_async().await;
        let cdn_mock = cdn
            .mock("GET", "/cdn/encoder.onnx")
            .with_status(200)
            .with_body(body.clone())
            .create_async()
            .await;

        let mut origin = mockito::Server::new_async().await;
        let location = format!("{}/cdn/encoder.onnx", cdn.url());
        let origin_mock = origin
            .mock("GET", "/resolve/encoder.onnx")
            .with_status(302)
            .with_header("location", &location)
            .create_async()
            .await;

        let dir = tempfile::tempdir().unwrap();
        let (store, unloader) = store_with_unloader(dir.path());
        let url = format!("{}/resolve/encoder.onnx", origin.url());
        let manifest = test_manifest(
            "redirect-model",
            vec![file_entry("encoder.onnx", &body, Some(url))],
        );

        let progress = Mutex::new(Vec::new());
        let cb = |bytes: u64, total: u64| progress.lock().unwrap().push((bytes, total));
        let cancel = AtomicBool::new(false);
        store
            .install_manifest(&manifest, &cb, &cancel)
            .await
            .expect("install must succeed through redirect");

        origin_mock.assert_async().await;
        cdn_mock.assert_async().await;

        let target = dir.path().join("redirect-model");
        assert_eq!(std::fs::read(target.join("encoder.onnx")).unwrap(), body);
        let installed_manifest: LocalModelManifest =
            serde_json::from_str(&std::fs::read_to_string(target.join("manifest.json")).unwrap())
                .unwrap();
        assert_eq!(installed_manifest.id, "redirect-model");
        assert_eq!(installed_manifest.files.len(), 1);
        assert!(!dir.path().join("redirect-model.tmp").exists());
        assert!(unloader.calls().is_empty());
        let events = progress.into_inner().unwrap();
        assert_eq!(
            events.last().copied(),
            Some((body.len() as u64, body.len() as u64))
        );
    }

    #[tokio::test]
    async fn install_sha_mismatch_fails_and_removes_tmp() {
        let body = b"hello-model-bytes".to_vec();
        let mut server = mockito::Server::new_async().await;
        let mock = server
            .mock("GET", "/encoder.onnx")
            .with_status(200)
            .with_body(body.clone())
            .create_async()
            .await;

        let dir = tempfile::tempdir().unwrap();
        let store = ModelStore::new(dir.path());
        let mut file = file_entry(
            "encoder.onnx",
            &body,
            Some(format!("{}/encoder.onnx", server.url())),
        );
        file.sha256 = "0".repeat(64);
        let manifest = test_manifest("sha-bad", vec![file]);

        let cancel = AtomicBool::new(false);
        let err = store
            .install_manifest(&manifest, &|_, _| {}, &cancel)
            .await
            .unwrap_err();
        assert!(matches!(err, StoreError::ShaMismatch { .. }), "got {err:?}");
        mock.assert_async().await;
        assert!(!dir.path().join("sha-bad.tmp").exists());
        assert!(!dir.path().join("sha-bad").exists());
    }

    #[tokio::test]
    async fn install_size_mismatch_fails_and_removes_tmp() {
        let body = b"hello-model-bytes".to_vec();
        let mut server = mockito::Server::new_async().await;
        let _mock = server
            .mock("GET", "/encoder.onnx")
            .with_status(200)
            .with_body(body.clone())
            .create_async()
            .await;

        let dir = tempfile::tempdir().unwrap();
        let store = ModelStore::new(dir.path());
        let mut file = file_entry(
            "encoder.onnx",
            &body,
            Some(format!("{}/encoder.onnx", server.url())),
        );
        file.size += 1;
        let manifest = test_manifest("size-bad", vec![file]);

        let cancel = AtomicBool::new(false);
        let err = store
            .install_manifest(&manifest, &|_, _| {}, &cancel)
            .await
            .unwrap_err();
        assert!(
            matches!(err, StoreError::SizeMismatch { .. }),
            "got {err:?}"
        );
        assert!(!dir.path().join("size-bad.tmp").exists());
        assert!(!dir.path().join("size-bad").exists());
    }

    #[tokio::test]
    async fn install_streaming_overrun_aborts_and_removes_tmp() {
        // Server streams 16 bytes while the manifest declares 4: the download
        // loop must abort as soon as the declared per-file size is exceeded,
        // without persisting the extra bytes or publishing the model.
        let body = b"0123456789abcdef".to_vec();
        let mut server = mockito::Server::new_async().await;
        let mock = server
            .mock("GET", "/encoder.onnx")
            .with_status(200)
            .with_body(body.clone())
            .create_async()
            .await;

        let dir = tempfile::tempdir().unwrap();
        let store = ModelStore::new(dir.path());
        let manifest = test_manifest(
            "overrun-model",
            vec![file_entry(
                "encoder.onnx",
                &body[..4],
                Some(format!("{}/encoder.onnx", server.url())),
            )],
        );

        let cancel = AtomicBool::new(false);
        let err = store
            .install_manifest(&manifest, &|_, _| {}, &cancel)
            .await
            .unwrap_err();
        assert!(
            matches!(
                err,
                StoreError::SizeMismatch {
                    expected: 4,
                    actual,
                    ..
                } if actual > 4
            ),
            "expected streaming SizeMismatch, got {err:?}"
        );
        mock.assert_async().await;
        assert!(!dir.path().join("overrun-model.tmp").exists());
        assert!(!dir.path().join("overrun-model").exists());
    }

    #[tokio::test]
    async fn install_rejects_redirect_scheme_change() {
        // http -> https is a scheme change and must be rejected by the client
        // redirect policy (defense-in-depth against downgrade/escape).
        let mut server = mockito::Server::new_async().await;
        let mock = server
            .mock("GET", "/encoder.onnx")
            .with_status(302)
            .with_header("location", "https://example.com/encoder.onnx")
            .create_async()
            .await;

        let dir = tempfile::tempdir().unwrap();
        let store = ModelStore::new(dir.path());
        let manifest = test_manifest(
            "scheme-change",
            vec![file_entry(
                "encoder.onnx",
                b"x",
                Some(format!("{}/encoder.onnx", server.url())),
            )],
        );

        let cancel = AtomicBool::new(false);
        let err = store
            .install_manifest(&manifest, &|_, _| {}, &cancel)
            .await
            .unwrap_err();
        mock.assert_async().await;
        match &err {
            StoreError::Http(msg) => {
                let lower = msg.to_ascii_lowercase();
                assert!(
                    lower.contains("scheme") || lower.contains("redirect"),
                    "expected redirect scheme error, got {msg}"
                );
            }
            other => panic!("expected Http error, got {other:?}"),
        }
        assert!(!dir.path().join("scheme-change.tmp").exists());
        assert!(!dir.path().join("scheme-change").exists());
    }

    #[tokio::test]
    async fn install_http_404_fails_and_removes_tmp() {
        let mut server = mockito::Server::new_async().await;
        let mock = server
            .mock("GET", "/encoder.onnx")
            .with_status(404)
            .with_body("not found")
            .create_async()
            .await;

        let dir = tempfile::tempdir().unwrap();
        let store = ModelStore::new(dir.path());
        let manifest = test_manifest(
            "missing-model",
            vec![file_entry(
                "encoder.onnx",
                b"x",
                Some(format!("{}/encoder.onnx", server.url())),
            )],
        );

        let cancel = AtomicBool::new(false);
        let err = store
            .install_manifest(&manifest, &|_, _| {}, &cancel)
            .await
            .unwrap_err();
        assert!(
            matches!(&err, StoreError::Http(msg) if msg.contains("404")),
            "got {err:?}"
        );
        mock.assert_async().await;
        assert!(!dir.path().join("missing-model.tmp").exists());
        assert!(!dir.path().join("missing-model").exists());
    }

    #[tokio::test]
    async fn install_connection_drop_fails_and_removes_tmp() {
        let (url, handle) = spawn_dropping_server();
        let dir = tempfile::tempdir().unwrap();
        let store = ModelStore::new(dir.path());
        // Declared size must exceed what the server sends before dropping
        // (100-byte Content-Length, "short" body) so this exercises the
        // connection error rather than the streaming per-file cap.
        let manifest = test_manifest(
            "drop-model",
            vec![file_entry("encoder.onnx", &[b'x'; 100], Some(url))],
        );

        let cancel = AtomicBool::new(false);
        let err = store
            .install_manifest(&manifest, &|_, _| {}, &cancel)
            .await
            .unwrap_err();
        assert!(matches!(err, StoreError::Http(_)), "got {err:?}");
        handle.join().unwrap();
        assert!(!dir.path().join("drop-model.tmp").exists());
        assert!(!dir.path().join("drop-model").exists());
    }

    #[tokio::test]
    async fn reinstall_existing_model_calls_unload() {
        let body = b"model-v1".to_vec();
        let mut server = mockito::Server::new_async().await;
        let mock = server
            .mock("GET", "/encoder.onnx")
            .with_status(200)
            .with_body(body.clone())
            .expect(2)
            .create_async()
            .await;

        let dir = tempfile::tempdir().unwrap();
        let (store, unloader) = store_with_unloader(dir.path());
        let manifest = test_manifest(
            "reinstall-model",
            vec![file_entry(
                "encoder.onnx",
                &body,
                Some(format!("{}/encoder.onnx", server.url())),
            )],
        );
        let cancel = AtomicBool::new(false);
        store
            .install_manifest(&manifest, &|_, _| {}, &cancel)
            .await
            .unwrap();
        assert!(unloader.calls().is_empty());

        // Second install replaces the existing directory: unload hook must run.
        store
            .install_manifest(&manifest, &|_, _| {}, &cancel)
            .await
            .unwrap();
        mock.assert_async().await;
        assert_eq!(unloader.calls(), vec!["reinstall-model".to_string()]);
        assert!(dir
            .path()
            .join("reinstall-model")
            .join("manifest.json")
            .is_file());
    }

    #[tokio::test]
    async fn reinstall_cleans_stale_old_and_tmp_dirs() {
        let body = b"model-v2".to_vec();
        let mut server = mockito::Server::new_async().await;
        let mock = server
            .mock("GET", "/encoder.onnx")
            .with_status(200)
            .with_body(body.clone())
            .expect(2)
            .create_async()
            .await;

        let dir = tempfile::tempdir().unwrap();
        let store = ModelStore::new(dir.path());
        let manifest = test_manifest(
            "swap-model",
            vec![file_entry(
                "encoder.onnx",
                &body,
                Some(format!("{}/encoder.onnx", server.url())),
            )],
        );
        let cancel = AtomicBool::new(false);
        store
            .install_manifest(&manifest, &|_, _| {}, &cancel)
            .await
            .unwrap();

        // Simulate leftovers from an interrupted swap/download.
        write_file(&dir.path().join("swap-model.old/junk"), b"leftover");
        write_file(&dir.path().join("swap-model.tmp/junk"), b"leftover");

        store
            .install_manifest(&manifest, &|_, _| {}, &cancel)
            .await
            .unwrap();
        mock.assert_async().await;

        assert!(dir.path().join("swap-model/encoder.onnx").is_file());
        assert!(!dir.path().join("swap-model.old").exists());
        assert!(!dir.path().join("swap-model.tmp").exists());
    }

    #[tokio::test]
    async fn reinstall_busy_unload_aborts_with_busy() {
        let body = b"model-v1".to_vec();
        let mut server = mockito::Server::new_async().await;
        let mock = server
            .mock("GET", "/encoder.onnx")
            .with_status(200)
            .with_body(body.clone())
            .expect(1)
            .create_async()
            .await;

        let dir = tempfile::tempdir().unwrap();
        let (store, unloader) = store_with_unloader(dir.path());
        let manifest = test_manifest(
            "busy-reinstall",
            vec![file_entry(
                "encoder.onnx",
                &body,
                Some(format!("{}/encoder.onnx", server.url())),
            )],
        );
        let cancel = AtomicBool::new(false);
        store
            .install_manifest(&manifest, &|_, _| {}, &cancel)
            .await
            .unwrap();
        unloader.busy.store(true, Ordering::SeqCst);
        let err = store
            .install_manifest(&manifest, &|_, _| {}, &cancel)
            .await
            .unwrap_err();
        assert!(matches!(err, StoreError::Busy(_)), "got {err:?}");
        mock.assert_async().await;
        assert!(dir
            .path()
            .join("busy-reinstall")
            .join("encoder.onnx")
            .is_file());
        assert!(!dir.path().join("busy-reinstall.tmp").exists());
    }

    #[tokio::test]
    async fn install_rejects_id_escape() {
        let dir = tempfile::tempdir().unwrap();
        let store = ModelStore::new(dir.path());
        let cancel = AtomicBool::new(false);
        for bad_id in [
            "../evil", "a/b", "..", "", "UPPER", "-dash", "x.tmp", "x.old",
        ] {
            let manifest = test_manifest(bad_id, vec![file_entry("encoder.onnx", b"x", None)]);
            let err = store
                .install_manifest(&manifest, &|_, _| {}, &cancel)
                .await
                .unwrap_err();
            assert!(
                matches!(&err, StoreError::InvalidId(id) if id == bad_id),
                "id {bad_id:?} must be rejected, got {err:?}"
            );
        }
        // Public install with an escaped id never reaches the catalog.
        let err = store
            .install("../evil", |_, _| {}, &cancel)
            .await
            .unwrap_err();
        assert!(matches!(err, StoreError::NotFound(_)), "got {err:?}");
        assert!(!dir.path().join("evil").exists());
    }

    #[tokio::test]
    async fn install_cancel_via_flag_and_store_hook_cleans_tmp() {
        // (a) pre-set external flag cancels before any network activity.
        let dir = tempfile::tempdir().unwrap();
        let store = ModelStore::new(dir.path());
        let manifest = test_manifest(
            "cancel-pre",
            vec![file_entry(
                "encoder.onnx",
                b"x",
                Some("http://127.0.0.1:1/none".into()),
            )],
        );
        let cancel = AtomicBool::new(true);
        let err = store
            .install_manifest(&manifest, &|_, _| {}, &cancel)
            .await
            .unwrap_err();
        assert!(matches!(err, StoreError::Cancelled(_)), "got {err:?}");
        assert!(!dir.path().join("cancel-pre.tmp").exists());

        // (b) store.install_cancel(id) triggered from the progress callback.
        let first = b"12345".to_vec();
        let second = b"67890".to_vec();
        let (url, handle) = spawn_delayed_server(first.clone(), second.clone());
        let full = [first.as_slice(), second.as_slice()].concat();
        let manifest = test_manifest(
            "cancel-mid",
            vec![file_entry("encoder.onnx", &full, Some(url))],
        );
        let cancel = AtomicBool::new(false);
        let cb = |bytes: u64, _total: u64| {
            if bytes > 0 {
                store.install_cancel("cancel-mid");
            }
        };
        let err = store
            .install_manifest(&manifest, &cb, &cancel)
            .await
            .unwrap_err();
        assert!(matches!(err, StoreError::Cancelled(_)), "got {err:?}");
        handle.join().unwrap();
        assert!(!dir.path().join("cancel-mid.tmp").exists());
        assert!(!dir.path().join("cancel-mid").exists());
    }

    // -----------------------------------------------------------------------
    // HTTP Range resume for large files (> RESUME_THRESHOLD_BYTES)
    // -----------------------------------------------------------------------

    const LARGE_LEN: usize = 8_000_100;

    fn large_body() -> Vec<u8> {
        (0..LARGE_LEN).map(|i| (i % 251) as u8).collect()
    }

    fn seed_resume_part(
        models_dir: &Path,
        id: &str,
        file_path: &str,
        url: &str,
        bytes: &[u8],
        etag: Option<&str>,
    ) {
        let tmp = models_dir.join(format!("{id}.tmp"));
        let dest = tmp.join(file_path);
        std::fs::create_dir_all(dest.parent().unwrap()).unwrap();
        std::fs::write(tmp.join(RESUME_MARKER), b"").unwrap();
        let (part, meta_path) = part_paths(&dest);
        std::fs::write(&part, bytes).unwrap();
        write_part_meta(
            &meta_path,
            &PartMeta {
                url: url.to_string(),
                etag: etag.map(str::to_string),
                last_modified: None,
                bytes: bytes.len() as u64,
            },
        )
        .unwrap();
    }

    #[tokio::test]
    async fn install_large_file_resumes_with_range_206_and_verifies_sha() {
        let body = large_body();
        let split = 3_000_000usize;
        let mut server = mockito::Server::new_async().await;
        let url = format!("{}/encoder.onnx", server.url());
        let range = format!("bytes={split}-");
        let content_range = format!("bytes {split}-{}-{}", body.len() - 1, body.len());
        let mock = server
            .mock("GET", "/encoder.onnx")
            .match_header("range", range.as_str())
            .match_header("if-range", "\"etag-1\"")
            .with_status(206)
            .with_header("content-range", content_range.as_str())
            .with_header("etag", "\"etag-1\"")
            .with_body(&body[split..])
            .create_async()
            .await;

        let dir = tempfile::tempdir().unwrap();
        let store = ModelStore::new(dir.path());
        let manifest = test_manifest(
            "resume-206",
            vec![file_entry("encoder.onnx", &body, Some(url.clone()))],
        );
        seed_resume_part(
            dir.path(),
            "resume-206",
            "encoder.onnx",
            &url,
            &body[..split],
            Some("\"etag-1\""),
        );

        let events = Mutex::new(Vec::new());
        let cb = |bytes: u64, total: u64| events.lock().unwrap().push((bytes, total));
        let cancel = AtomicBool::new(false);
        store
            .install_manifest(&manifest, &cb, &cancel)
            .await
            .unwrap();
        mock.assert_async().await;

        let target = dir.path().join("resume-206");
        assert_eq!(std::fs::read(target.join("encoder.onnx")).unwrap(), body);
        assert!(target.join("manifest.json").is_file());
        assert!(!dir.path().join("resume-206.tmp").exists());
        assert!(!dir.path().join("resume-206.tmp").join(".resume").exists());

        let events = events.into_inner().unwrap();
        assert_eq!(
            events.last().copied(),
            Some((body.len() as u64, body.len() as u64))
        );
        // Progress jumped to the resumed offset instead of restarting at 0.
        assert!(events.iter().any(|(bytes, _)| *bytes >= split as u64));
    }

    #[tokio::test]
    async fn install_large_file_restarts_when_server_ignores_range_with_200() {
        let body = large_body();
        let split = 3_000_000usize;
        let mut server = mockito::Server::new_async().await;
        let url = format!("{}/encoder.onnx", server.url());
        let range = format!("bytes={split}-");
        let mock = server
            .mock("GET", "/encoder.onnx")
            .match_header("range", range.as_str())
            .with_status(200)
            .with_header("etag", "\"etag-current\"")
            .with_body(&body)
            .create_async()
            .await;

        let dir = tempfile::tempdir().unwrap();
        let store = ModelStore::new(dir.path());
        let manifest = test_manifest(
            "restart-200",
            vec![file_entry("encoder.onnx", &body, Some(url.clone()))],
        );
        // Seed a resumable part from a previous attempt; the server answers
        // the Range request with 200 + the full body, so the part must be
        // truncated and redownloaded from byte 0 (no duplicated prefix).
        seed_resume_part(
            dir.path(),
            "restart-200",
            "encoder.onnx",
            &url,
            &body[..split],
            Some("\"etag-old\""),
        );

        let cancel = AtomicBool::new(false);
        store
            .install_manifest(&manifest, &|_, _| {}, &cancel)
            .await
            .unwrap();
        mock.assert_async().await;

        let target = dir.path().join("restart-200");
        let written = std::fs::read(target.join("encoder.onnx")).unwrap();
        assert_eq!(written.len(), body.len());
        assert_eq!(written, body);
        assert!(!dir.path().join("restart-200.tmp").exists());
    }

    #[tokio::test]
    async fn install_large_file_restarts_on_etag_mismatch_200() {
        let body = large_body();
        let split = 4_000_000usize;
        let mut server = mockito::Server::new_async().await;
        let url = format!("{}/encoder.onnx", server.url());
        let range = format!("bytes={split}-");
        let mock = server
            .mock("GET", "/encoder.onnx")
            .match_header("range", range.as_str())
            .match_header("if-range", "\"etag-old\"")
            .with_status(200)
            .with_header("etag", "\"etag-new\"")
            .with_body(&body)
            .create_async()
            .await;

        let dir = tempfile::tempdir().unwrap();
        let store = ModelStore::new(dir.path());
        let manifest = test_manifest(
            "restart-etag",
            vec![file_entry("encoder.onnx", &body, Some(url.clone()))],
        );
        seed_resume_part(
            dir.path(),
            "restart-etag",
            "encoder.onnx",
            &url,
            &body[..split],
            Some("\"etag-old\""),
        );

        let cancel = AtomicBool::new(false);
        store
            .install_manifest(&manifest, &|_, _| {}, &cancel)
            .await
            .unwrap();
        mock.assert_async().await;
        assert_eq!(
            std::fs::read(dir.path().join("restart-etag/encoder.onnx")).unwrap(),
            body
        );
        assert!(!dir.path().join("restart-etag.tmp").exists());
    }

    #[tokio::test]
    async fn install_large_file_cancel_mid_download_removes_part_and_tmp() {
        let body = large_body();
        let split = 3_000_000usize;
        let mut server = mockito::Server::new_async().await;
        let url = format!("{}/encoder.onnx", server.url());
        let mock = server
            .mock("GET", "/encoder.onnx")
            .with_status(206)
            .with_body(&body[split..])
            .create_async()
            .await;

        let dir = tempfile::tempdir().unwrap();
        let store = ModelStore::new(dir.path());
        let manifest = test_manifest(
            "cancel-large",
            vec![file_entry("encoder.onnx", &body, Some(url.clone()))],
        );
        seed_resume_part(
            dir.path(),
            "cancel-large",
            "encoder.onnx",
            &url,
            &body[..split],
            None,
        );

        let cancel = AtomicBool::new(false);
        let cb = |bytes: u64, _total: u64| {
            if bytes > split as u64 {
                cancel.store(true, Ordering::SeqCst);
            }
        };
        let err = store
            .install_manifest(&manifest, &cb, &cancel)
            .await
            .unwrap_err();
        assert!(matches!(err, StoreError::Cancelled(_)), "got {err:?}");
        mock.assert_async().await;
        assert!(!dir.path().join("cancel-large.tmp").exists());
        assert!(!dir.path().join("cancel-large").exists());
    }

    #[tokio::test]
    async fn install_large_file_resume_overrun_aborts_and_removes_tmp() {
        // Server ignores the declared size on a resumed 206 stream: it sends
        // more bytes than remain in the manifest's declared file size. The
        // resumable path must enforce the same streaming cap as small files,
        // abort with SizeMismatch, and clean the staging dir/part.
        let body = large_body();
        let split = 3_000_000usize;
        let mut server = mockito::Server::new_async().await;
        let url = format!("{}/encoder.onnx", server.url());
        let range = format!("bytes={split}-");
        let mut oversized = body[split..].to_vec();
        oversized.extend_from_slice(b"extra-bytes");
        let mock = server
            .mock("GET", "/encoder.onnx")
            .match_header("range", range.as_str())
            .with_status(206)
            .with_body(&oversized)
            .create_async()
            .await;

        let dir = tempfile::tempdir().unwrap();
        let store = ModelStore::new(dir.path());
        let manifest = test_manifest(
            "overrun-large",
            vec![file_entry("encoder.onnx", &body, Some(url.clone()))],
        );
        seed_resume_part(
            dir.path(),
            "overrun-large",
            "encoder.onnx",
            &url,
            &body[..split],
            Some("\"etag-1\""),
        );

        let cancel = AtomicBool::new(false);
        let err = store
            .install_manifest(&manifest, &|_, _| {}, &cancel)
            .await
            .unwrap_err();
        assert!(
            matches!(
                err,
                StoreError::SizeMismatch {
                    expected,
                    actual,
                    ..
                } if expected == body.len() as u64 && actual > expected
            ),
            "expected streaming SizeMismatch, got {err:?}"
        );
        mock.assert_async().await;
        assert!(!dir.path().join("overrun-large.tmp").exists());
        assert!(!dir.path().join("overrun-large").exists());
    }

    #[tokio::test]
    async fn install_large_file_http_error_keeps_part_for_resume() {
        let body = large_body();
        let split = 3_000_000usize;
        let mut server = mockito::Server::new_async().await;
        let url = format!("{}/encoder.onnx", server.url());
        let _mock = server
            .mock("GET", "/encoder.onnx")
            .with_status(503)
            .with_body("try later")
            .create_async()
            .await;

        let dir = tempfile::tempdir().unwrap();
        let store = ModelStore::new(dir.path());
        let manifest = test_manifest(
            "keep-part",
            vec![file_entry("encoder.onnx", &body, Some(url.clone()))],
        );
        seed_resume_part(
            dir.path(),
            "keep-part",
            "encoder.onnx",
            &url,
            &body[..split],
            Some("\"etag-1\""),
        );

        let cancel = AtomicBool::new(false);
        let err = store
            .install_manifest(&manifest, &|_, _| {}, &cancel)
            .await
            .unwrap_err();
        assert!(matches!(err, StoreError::Http(_)), "got {err:?}");
        let tmp = dir.path().join("keep-part.tmp");
        assert!(tmp.join(RESUME_MARKER).is_file());
        let (part, meta_path) = part_paths(&tmp.join("encoder.onnx"));
        assert_eq!(std::fs::read(&part).unwrap(), body[..split]);
        assert!(meta_path.is_file());
        assert!(!dir.path().join("keep-part").exists());
    }

    #[tokio::test]
    async fn install_large_file_sha_mismatch_removes_part_and_tmp() {
        let body = large_body();
        let split = 3_000_000usize;
        let mut server = mockito::Server::new_async().await;
        let url = format!("{}/encoder.onnx", server.url());
        let mut bad_tail = body[split..].to_vec();
        let last = bad_tail.len() - 1;
        bad_tail[last] ^= 0xff;
        let _mock = server
            .mock("GET", "/encoder.onnx")
            .with_status(206)
            .with_body(&bad_tail)
            .create_async()
            .await;

        let dir = tempfile::tempdir().unwrap();
        let store = ModelStore::new(dir.path());
        let manifest = test_manifest(
            "bad-large-sha",
            vec![file_entry("encoder.onnx", &body, Some(url.clone()))],
        );
        seed_resume_part(
            dir.path(),
            "bad-large-sha",
            "encoder.onnx",
            &url,
            &body[..split],
            None,
        );

        let cancel = AtomicBool::new(false);
        let err = store
            .install_manifest(&manifest, &|_, _| {}, &cancel)
            .await
            .unwrap_err();
        assert!(matches!(err, StoreError::ShaMismatch { .. }), "got {err:?}");
        assert!(!dir.path().join("bad-large-sha.tmp").exists());
        assert!(!dir.path().join("bad-large-sha").exists());
    }

    #[tokio::test]
    async fn install_rejects_concurrent_same_id() {
        let dir = tempfile::tempdir().unwrap();
        let store = ModelStore::new(dir.path());
        // Register an in-flight install flag directly and re-enter
        // install_manifest to assert the store-level duplicate guard.
        let cancel = AtomicBool::new(false);
        let manifest = test_manifest("dup-store", vec![file_entry("encoder.onnx", b"x", None)]);
        {
            let mut map = store.lock_cancels();
            map.insert("dup-store".to_string(), Arc::new(AtomicBool::new(false)));
        }
        let err = store
            .install_manifest(&manifest, &|_, _| {}, &cancel)
            .await
            .unwrap_err();
        assert!(
            matches!(err, StoreError::AlreadyDownloading(ref id) if id == "dup-store"),
            "got {err:?}"
        );
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn install_not_enough_space_fails_before_download() {
        let mut server = mockito::Server::new_async().await;
        let mock = server
            .mock("GET", "/encoder.onnx")
            .with_status(200)
            .with_body("never")
            .expect(0)
            .create_async()
            .await;

        let dir = tempfile::tempdir().unwrap();
        let store = ModelStore::new(dir.path());
        let manifest = test_manifest(
            "huge-model",
            vec![ModelFile {
                path: "encoder.onnx".into(),
                size: u64::MAX / 2,
                sha256: "a".repeat(64),
                url: Some(format!("{}/encoder.onnx", server.url())),
            }],
        );

        let cancel = AtomicBool::new(false);
        let err = store
            .install_manifest(&manifest, &|_, _| {}, &cancel)
            .await
            .unwrap_err();
        assert!(
            matches!(err, StoreError::NotEnoughSpace { .. }),
            "got {err:?}"
        );
        mock.assert_async().await;
        assert!(!dir.path().join("huge-model.tmp").exists());
        assert!(!dir.path().join("huge-model").exists());

        // Direct helper surface.
        let err = ensure_free_space(dir.path(), u64::MAX).unwrap_err();
        assert!(
            matches!(err, StoreError::NotEnoughSpace { .. }),
            "got {err:?}"
        );
        assert!(ensure_free_space(dir.path(), 0).is_ok());
    }

    // -----------------------------------------------------------------------
    // import_folder
    // -----------------------------------------------------------------------

    #[test]
    fn import_folder_autodetects_nemo_layout_and_slugs_id() {
        let src_root = tempfile::tempdir().unwrap();
        let src = src_root.path().join("Модель Голос v2");
        let files = [
            ("encoder.int8.onnx", b"enc".as_slice()),
            ("decoder.onnx", b"dec".as_slice()),
            ("joiner.onnx", b"joi".as_slice()),
            ("tokens.txt", b"tok".as_slice()),
            ("README.md", b"readme".as_slice()),
        ];
        for (name, bytes) in files {
            write_file(&src.join(name), bytes);
        }

        let models = tempfile::tempdir().unwrap();
        let store = ModelStore::new(models.path());
        let manifest = store.import_folder(&src).expect("nemo folder import");
        assert_eq!(manifest.id, "model-golos-v2");
        assert_eq!(manifest.architecture, "nemo_transducer");
        assert_eq!(manifest.engine, "sherpa-onnx");
        assert_eq!(manifest.schema, 1);
        // Feature dim stays automatic (None) so the engine can read it from
        // the encoder ONNX graph at load time.
        assert_eq!(manifest.runtime.feature_dim, None);
        assert!(!manifest.languages.is_empty());
        assert!(!manifest.capabilities.translate);
        assert_eq!(manifest.files.len(), 4);
        assert!(manifest.files.iter().all(|f| f.url.is_none()));

        let config = &manifest.config;
        assert_eq!(
            config.get("encoder").map(String::as_str),
            Some("encoder.int8.onnx")
        );
        assert_eq!(
            config.get("decoder").map(String::as_str),
            Some("decoder.onnx")
        );
        assert_eq!(
            config.get("joiner").map(String::as_str),
            Some("joiner.onnx")
        );
        assert_eq!(config.get("tokens").map(String::as_str), Some("tokens.txt"));

        let target = models.path().join("model-golos-v2");
        assert!(target.join("manifest.json").is_file());
        assert!(target.join("encoder.int8.onnx").is_file());
        assert!(target.join("README.md").is_file());
        let parsed = LocalModelManifest::parse(
            &std::fs::read_to_string(target.join("manifest.json")).unwrap(),
        )
        .unwrap();
        assert_eq!(parsed, manifest);
        // Importing must not modify the user's source folder.
        assert!(
            !src.join("manifest.json").exists(),
            "auto-detect import must not write manifest.json into the source folder"
        );

        let listed = store.list().unwrap();
        let entry = listed
            .iter()
            .find(|i| i.id == "model-golos-v2")
            .expect("imported model listed");
        assert!(!entry.is_builtin);
        assert!(matches!(entry.status, ModelStatus::Installed { .. }));
    }

    #[test]
    fn auto_manifest_detects_nemo_encoder_feature_dim_at_load() {
        use crate::transcription::local::engines::sherpa;
        use crate::transcription::local::onnx_meta::test_support::model_with_input_shape;

        let src_root = tempfile::tempdir().unwrap();
        let src = src_root.path().join("GigaAM style");
        write_file(
            &src.join("encoder.int8.onnx"),
            &model_with_input_shape(&[Some(1), Some(64), None]),
        );
        for (name, bytes) in [
            ("decoder.onnx", b"dec".as_slice()),
            ("joiner.onnx", b"joi".as_slice()),
            ("tokens.txt", b"tok".as_slice()),
        ] {
            write_file(&src.join(name), bytes);
        }

        let models = tempfile::tempdir().unwrap();
        let store = ModelStore::new(models.path());
        let manifest = store.import_folder(&src).expect("nemo folder import");
        assert_eq!(manifest.runtime.feature_dim, None);
        let installed_dir = models.path().join(&manifest.id);
        let config = sherpa::build_config(&manifest, &installed_dir)
            .expect("auto manifest builds without manual feature_dim");
        assert_eq!(config.feat_config.feature_dim, 64);
    }

    #[test]
    fn import_folder_autodetects_whisper_layout_and_prefers_int8() {
        let src_root = tempfile::tempdir().unwrap();
        let src = src_root.path().join("My Whisper Model!");
        for (name, bytes) in [
            ("turbo-encoder.onnx", b"enc-fp".as_slice()),
            ("turbo-encoder.int8.onnx", b"enc-int8".as_slice()),
            ("turbo-decoder.onnx", b"dec-fp".as_slice()),
            ("turbo-decoder.int8.onnx", b"dec-int8".as_slice()),
            ("turbo-tokens.txt", b"tokens".as_slice()),
        ] {
            write_file(&src.join(name), bytes);
        }

        let models = tempfile::tempdir().unwrap();
        let store = ModelStore::new(models.path());
        let manifest = store.import_folder(&src).expect("whisper folder import");
        assert_eq!(manifest.id, "my-whisper-model");
        assert_eq!(manifest.architecture, "whisper");
        assert!(manifest.capabilities.translate);
        assert_eq!(
            manifest.config.get("encoder").map(String::as_str),
            Some("turbo-encoder.int8.onnx")
        );
        assert_eq!(
            manifest.config.get("decoder").map(String::as_str),
            Some("turbo-decoder.int8.onnx")
        );
        assert_eq!(
            manifest.config.get("tokens").map(String::as_str),
            Some("turbo-tokens.txt")
        );
        assert_eq!(manifest.files.len(), 3);
        assert!(
            !src.join("manifest.json").exists(),
            "auto-detect import must not write manifest.json into the source folder"
        );
    }

    #[test]
    fn import_folder_with_valid_manifest_copies_and_verifies() {
        let src_root = tempfile::tempdir().unwrap();
        let src = src_root.path().join("provided");
        let bytes = b"encoder-bytes";
        write_file(&src.join("encoder.onnx"), bytes);
        let manifest = test_manifest(
            "custom-provided",
            vec![file_entry("encoder.onnx", bytes, None)],
        );
        write_file(
            &src.join("manifest.json"),
            serde_json::to_string_pretty(&manifest).unwrap().as_bytes(),
        );

        let models = tempfile::tempdir().unwrap();
        let store = ModelStore::new(models.path());
        let imported = store.import_folder(&src).expect("manifest folder import");
        assert_eq!(imported.id, "custom-provided");
        let target = models.path().join("custom-provided");
        assert_eq!(std::fs::read(target.join("encoder.onnx")).unwrap(), bytes);
        let parsed = LocalModelManifest::parse(
            &std::fs::read_to_string(target.join("manifest.json")).unwrap(),
        )
        .unwrap();
        assert_eq!(parsed, manifest);
    }

    #[test]
    fn import_folder_rejects_id_collisions() {
        let models = tempfile::tempdir().unwrap();
        let store = ModelStore::new(models.path());

        // Collision with catalog id (auto-detected slug).
        let root = tempfile::tempdir().unwrap();
        let src = root.path().join("gigaam-v4-rnnt-int8");
        for (name, bytes) in [
            ("encoder.int8.onnx", b"e".as_slice()),
            ("decoder.onnx", b"d".as_slice()),
            ("joiner.onnx", b"j".as_slice()),
            ("tokens.txt", b"t".as_slice()),
        ] {
            write_file(&src.join(name), bytes);
        }
        let err = store.import_folder(&src).unwrap_err();
        assert!(
            matches!(&err, StoreError::CatalogIdReserved(id) if id == "gigaam-v4-rnnt-int8"),
            "got {err:?}"
        );
        assert_eq!(err.code(), "catalog_id_reserved");
        assert!(err.to_string().contains("catalog"));

        // Collision with catalog id via explicit manifest.
        let root2 = tempfile::tempdir().unwrap();
        let src2 = root2.path().join("anything");
        write_file(&src2.join("encoder.onnx"), b"x");
        let catalog_manifest = test_manifest(
            "whisper-large-v3-turbo-int8",
            vec![file_entry("encoder.onnx", b"x", None)],
        );
        write_file(
            &src2.join("manifest.json"),
            serde_json::to_string_pretty(&catalog_manifest)
                .unwrap()
                .as_bytes(),
        );
        let err = store.import_folder(&src2).unwrap_err();
        assert!(
            matches!(err, StoreError::CatalogIdReserved(_)),
            "got {err:?}"
        );

        // Collision with an already-installed model.
        let root3 = tempfile::tempdir().unwrap();
        let first = root3.path().join("my-model");
        for (name, bytes) in [
            ("encoder.onnx", b"e".as_slice()),
            ("decoder.onnx", b"d".as_slice()),
            ("joiner.onnx", b"j".as_slice()),
            ("tokens.txt", b"t".as_slice()),
        ] {
            write_file(&first.join(name), bytes);
        }
        store.import_folder(&first).unwrap();

        let root4 = tempfile::tempdir().unwrap();
        let second = root4.path().join("my-model");
        for (name, bytes) in [
            ("encoder.onnx", b"e2".as_slice()),
            ("decoder.onnx", b"d2".as_slice()),
            ("joiner.onnx", b"j2".as_slice()),
            ("tokens.txt", b"t2".as_slice()),
        ] {
            write_file(&second.join(name), bytes);
        }
        let err = store.import_folder(&second).unwrap_err();
        assert!(
            matches!(&err, StoreError::IdCollision(id) if id == "my-model"),
            "got {err:?}"
        );
        assert!(!models.path().join("my-model.tmp").exists());
    }

    #[test]
    fn import_folder_reports_missing_and_non_folder_paths_specifically() {
        let models = tempfile::tempdir().unwrap();
        let store = ModelStore::new(models.path());

        let missing = models.path().join("does-not-exist");
        let err = store.import_folder(&missing).unwrap_err();
        assert!(
            matches!(&err, StoreError::PathNotFound(path) if path.ends_with("does-not-exist")),
            "got {err:?}"
        );
        assert_eq!(err.code(), "path_not_found");

        let file = models.path().join("not-a-folder.txt");
        write_file(&file, b"hello");
        let err = store.import_folder(&file).unwrap_err();
        assert!(
            matches!(&err, StoreError::NotADirectory(path) if path.ends_with("not-a-folder.txt")),
            "got {err:?}"
        );
        assert_eq!(err.code(), "not_a_directory");
    }

    #[test]
    fn import_folder_rejects_invalid_manifest_id_escape() {
        let src_root = tempfile::tempdir().unwrap();
        let src = src_root.path().join("evil-folder");
        write_file(&src.join("encoder.onnx"), b"x");
        let bad_manifest = test_manifest("../evil", vec![file_entry("encoder.onnx", b"x", None)]);
        write_file(
            &src.join("manifest.json"),
            serde_json::to_string_pretty(&bad_manifest)
                .unwrap()
                .as_bytes(),
        );

        let models_root = tempfile::tempdir().unwrap();
        let models = models_root.path().join("models");
        let store = ModelStore::new(&models);
        let err = store.import_folder(&src).unwrap_err();
        assert!(
            matches!(err, StoreError::Manifest(ManifestError::InvalidId(_))),
            "got {err:?}"
        );
        assert!(!models.parent().unwrap().join("evil").exists());
    }

    #[tokio::test]
    async fn import_folder_and_install_reject_reserved_id_suffixes() {
        let models = tempfile::tempdir().unwrap();
        let store = ModelStore::new(models.path());
        for (idx, bad_id) in ["x.tmp", "model.old"].iter().enumerate() {
            let src_root = tempfile::tempdir().unwrap();
            let src = src_root.path().join(format!("src-{idx}"));
            write_file(&src.join("encoder.onnx"), b"abc");
            let manifest = test_manifest(bad_id, vec![file_entry("encoder.onnx", b"abc", None)]);
            write_file(
                &src.join("manifest.json"),
                serde_json::to_string_pretty(&manifest).unwrap().as_bytes(),
            );
            let err = store.import_folder(&src).unwrap_err();
            assert!(
                matches!(err, StoreError::Manifest(ManifestError::InvalidId(_))),
                "id {bad_id:?} must be rejected by manifest validation, got {err:?}"
            );
        }
        assert!(!models.path().join("x.tmp").exists());
        assert!(!models.path().join("model.old").exists());

        let cancel = AtomicBool::new(false);
        for bad_id in ["x.tmp", "model.old"] {
            let manifest = test_manifest(bad_id, vec![file_entry("encoder.onnx", b"x", None)]);
            let err = store
                .install_manifest(&manifest, &|_, _| {}, &cancel)
                .await
                .unwrap_err();
            assert!(
                matches!(&err, StoreError::InvalidId(id) if id == bad_id),
                "id {bad_id:?} must be rejected by store validation, got {err:?}"
            );
        }
    }

    #[test]
    fn import_folder_rejects_excessive_nesting() {
        let src_root = tempfile::tempdir().unwrap();
        let src = src_root.path().join("deep-model");
        for (name, bytes) in [
            ("encoder.onnx", b"e".as_slice()),
            ("decoder.onnx", b"d".as_slice()),
            ("joiner.onnx", b"j".as_slice()),
            ("tokens.txt", b"t".as_slice()),
        ] {
            write_file(&src.join(name), bytes);
        }
        // Build a directory tree nested 10 levels deep (exceeds cap of 8).
        let mut nested = src.clone();
        for level in 1..=10 {
            nested = nested.join(format!("level-{level}"));
        }
        write_file(&nested.join("deep.bin"), b"deep");

        let models = tempfile::tempdir().unwrap();
        let store = ModelStore::new(models.path());
        let err = store.import_folder(&src).unwrap_err();
        match &err {
            StoreError::ImportTooDeep { max, .. } => assert_eq!(*max, 8),
            other => panic!("expected ImportTooDeep, got {other:?}"),
        }
        let msg = err.to_string();
        assert!(
            msg.contains("too deep") || msg.contains("depth"),
            "error must mention depth: {msg}"
        );
        // Failed import must not leave a partial published model.
        assert!(!models.path().join("deep-model").exists());
    }

    #[test]
    fn import_folder_allows_nested_dirs_within_depth_limit() {
        let src_root = tempfile::tempdir().unwrap();
        let src = src_root.path().join("shallow-model");
        for (name, bytes) in [
            ("encoder.onnx", b"e".as_slice()),
            ("decoder.onnx", b"d".as_slice()),
            ("joiner.onnx", b"j".as_slice()),
            ("tokens.txt", b"t".as_slice()),
        ] {
            write_file(&src.join(name), bytes);
        }
        write_file(&src.join("a/b/c/nested.bin"), b"nested");

        let models = tempfile::tempdir().unwrap();
        let store = ModelStore::new(models.path());
        let manifest = store.import_folder(&src).expect("shallow nested import");
        assert_eq!(manifest.id, "shallow-model");
        assert!(models
            .path()
            .join("shallow-model/a/b/c/nested.bin")
            .is_file());
    }

    #[test]
    fn import_folder_unknown_layout_lists_expected_files() {
        let src_root = tempfile::tempdir().unwrap();
        let src = src_root.path().join("mystery");
        write_file(&src.join("random.bin"), b"nope");

        let models = tempfile::tempdir().unwrap();
        let store = ModelStore::new(models.path());
        let err = store.import_folder(&src).unwrap_err();
        assert!(
            matches!(&err, StoreError::UnknownLayout { found } if found.contains("random.bin")),
            "got {err:?}"
        );
        let msg = err.to_string();
        for expected in ["encoder", "decoder", "joiner", "tokens"] {
            assert!(
                msg.contains(expected),
                "error must mention {expected}: {msg}"
            );
        }
    }

    #[test]
    fn import_folder_bad_sha_and_missing_file_are_rejected() {
        // Bad sha.
        let src_root = tempfile::tempdir().unwrap();
        let src = src_root.path().join("bad-sha");
        write_file(&src.join("encoder.onnx"), b"actual bytes");
        let mut manifest = test_manifest(
            "bad-sha-id",
            vec![file_entry("encoder.onnx", b"actual bytes", None)],
        );
        manifest.files[0].sha256 = "f".repeat(64);
        write_file(
            &src.join("manifest.json"),
            serde_json::to_string_pretty(&manifest).unwrap().as_bytes(),
        );

        let models = tempfile::tempdir().unwrap();
        let store = ModelStore::new(models.path());
        let err = store.import_folder(&src).unwrap_err();
        assert!(matches!(err, StoreError::ShaMismatch { .. }), "got {err:?}");
        assert!(!models.path().join("bad-sha-id").exists());

        // Missing file.
        let src2_root = tempfile::tempdir().unwrap();
        let src2 = src2_root.path().join("missing-file");
        write_file(&src2.join("manifest.json"), b"{not used}");
        let manifest2 = test_manifest(
            "missing-file-id",
            vec![file_entry("encoder.onnx", b"abc", None)],
        );
        write_file(
            &src2.join("manifest.json"),
            serde_json::to_string_pretty(&manifest2).unwrap().as_bytes(),
        );
        let err = store.import_folder(&src2).unwrap_err();
        assert!(matches!(err, StoreError::MissingFile(_)), "got {err:?}");
        assert!(!models.path().join("missing-file-id").exists());
    }

    // -----------------------------------------------------------------------
    // slug helper
    // -----------------------------------------------------------------------

    #[test]
    fn slug_ids_are_sanitized_transliterated_and_truncated() {
        assert_eq!(slugify_id("My Model v2"), "my-model-v2");
        assert_eq!(slugify_id("Привет Мир"), "privet-mir");
        assert_eq!(slugify_id("Ёлка-Щука"), "elka-shchuka");
        assert_eq!(slugify_id("  --Hello__World!!  "), "hello-world");
        assert_eq!(slugify_id("!!!"), "model");
        let long = "A".repeat(100);
        let slug = slugify_id(&long);
        assert_eq!(slug.len(), 64);
        assert!(slug
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-'));
        let long_with_dash = format!("{}-{}", "a".repeat(63), "b".repeat(10));
        let slug2 = slugify_id(&long_with_dash);
        assert!(slug2.len() <= 64);
        assert!(!slug2.ends_with('-'));
    }

    // -----------------------------------------------------------------------
    // import_url
    // -----------------------------------------------------------------------

    fn empty_manifest_json(id: &str) -> String {
        let manifest = test_manifest(id, vec![]);
        serde_json::to_string(&manifest).unwrap()
    }

    #[tokio::test]
    async fn import_url_rejects_insecure_urls() {
        let dir = tempfile::tempdir().unwrap();
        let store = ModelStore::new(dir.path());
        for bad in [
            "http://example.com/manifest.json",
            "ftp://example.com/manifest.json",
            "file:///etc/passwd",
            "https://",
        ] {
            let err = store.import_url(bad).await.unwrap_err();
            assert!(
                matches!(&err, StoreError::InsecureUrl(u) if u == bad),
                "{bad:?} must be rejected, got {err:?}"
            );
        }
        let err = store
            .import_url("http://127.0.0.1:1/manifest.json")
            .await
            .unwrap_err();
        assert!(matches!(err, StoreError::InsecureUrl(_)), "got {err:?}");
    }

    #[tokio::test]
    async fn import_url_fetches_manifest_and_installs() {
        let mut server = mockito::Server::new_async().await;
        let mock = server
            .mock("GET", "/manifest.json")
            .with_status(200)
            .with_header("content-type", "application/json")
            .with_body(empty_manifest_json("imported-model"))
            .create_async()
            .await;

        let dir = tempfile::tempdir().unwrap();
        let store = ModelStore::new(dir.path());
        let url = format!("{}/manifest.json", server.url());
        let manifest = store.import_url_for_test(&url).await.expect("url import");
        mock.assert_async().await;
        assert_eq!(manifest.id, "imported-model");
        let target = dir.path().join("imported-model");
        assert!(target.join("manifest.json").is_file());
        assert!(!dir.path().join("imported-model.tmp").exists());
        let listed = store.list().unwrap();
        assert!(
            listed
                .iter()
                .any(|i| i.id == "imported-model"
                    && matches!(i.status, ModelStatus::Installed { .. }))
        );
    }

    #[tokio::test]
    async fn import_url_requires_file_urls() {
        let bytes = b"data";
        let manifest = test_manifest(
            "no-url-model",
            vec![file_entry("encoder.onnx", bytes, None)],
        );
        let mut server = mockito::Server::new_async().await;
        let mock = server
            .mock("GET", "/manifest.json")
            .with_status(200)
            .with_body(serde_json::to_string(&manifest).unwrap())
            .create_async()
            .await;

        let dir = tempfile::tempdir().unwrap();
        let store = ModelStore::new(dir.path());
        let url = format!("{}/manifest.json", server.url());
        let err = store.import_url_for_test(&url).await.unwrap_err();
        assert!(
            matches!(&err, StoreError::MissingUrl { path } if path == "encoder.onnx"),
            "got {err:?}"
        );
        mock.assert_async().await;
        assert!(!dir.path().join("no-url-model").exists());
        assert!(!dir.path().join("no-url-model.tmp").exists());
    }

    #[tokio::test]
    async fn import_url_rejects_id_collisions_and_bad_ids() {
        // Collision with catalog id.
        let mut server = mockito::Server::new_async().await;
        let _collision = server
            .mock("GET", "/collision.json")
            .with_status(200)
            .with_body(empty_manifest_json("gigaam-v4-rnnt-int8"))
            .create_async()
            .await;
        // Collision with already-installed id.
        let _installed = server
            .mock("GET", "/installed.json")
            .with_status(200)
            .with_body(empty_manifest_json("existing-model"))
            .create_async()
            .await;
        // Escaped id.
        let _escape = server
            .mock("GET", "/escape.json")
            .with_status(200)
            .with_body(empty_manifest_json("../evil"))
            .create_async()
            .await;
        // Reserved id suffixes.
        let _reserved_tmp = server
            .mock("GET", "/reserved-tmp.json")
            .with_status(200)
            .with_body(empty_manifest_json("x.tmp"))
            .create_async()
            .await;
        let _reserved_old = server
            .mock("GET", "/reserved-old.json")
            .with_status(200)
            .with_body(empty_manifest_json("x.old"))
            .create_async()
            .await;
        // 404.
        let _not_found = server
            .mock("GET", "/missing.json")
            .with_status(404)
            .create_async()
            .await;

        let dir = tempfile::tempdir().unwrap();
        let store = ModelStore::new(dir.path());
        std::fs::create_dir_all(dir.path().join("existing-model")).unwrap();

        let err = store
            .import_url_for_test(&format!("{}/collision.json", server.url()))
            .await
            .unwrap_err();
        assert!(
            matches!(err, StoreError::CatalogIdReserved(_)),
            "got {err:?}"
        );

        let err = store
            .import_url_for_test(&format!("{}/installed.json", server.url()))
            .await
            .unwrap_err();
        assert!(matches!(err, StoreError::IdCollision(_)), "got {err:?}");

        let err = store
            .import_url_for_test(&format!("{}/escape.json", server.url()))
            .await
            .unwrap_err();
        assert!(
            matches!(err, StoreError::Manifest(ManifestError::InvalidId(_))),
            "got {err:?}"
        );
        for path in ["reserved-tmp.json", "reserved-old.json"] {
            let err = store
                .import_url_for_test(&format!("{}/{path}", server.url()))
                .await
                .unwrap_err();
            assert!(
                matches!(err, StoreError::Manifest(ManifestError::InvalidId(_))),
                "{path} must be rejected, got {err:?}"
            );
        }

        let err = store
            .import_url_for_test(&format!("{}/missing.json", server.url()))
            .await
            .unwrap_err();
        assert!(matches!(err, StoreError::Http(_)), "got {err:?}");
        assert!(!dir.path().join("evil").exists());
    }

    #[tokio::test]
    async fn import_url_downloads_files_and_verifies_sha() {
        let body = b"url-import-bytes".to_vec();
        let mut server = mockito::Server::new_async().await;
        let mock = server
            .mock("GET", "/encoder.onnx")
            .with_status(200)
            .with_body(body.clone())
            .create_async()
            .await;

        let dir = tempfile::tempdir().unwrap();
        let store = ModelStore::new(dir.path());
        let manifest = test_manifest(
            "url-files-model",
            vec![file_entry(
                "encoder.onnx",
                &body,
                Some(format!("{}/encoder.onnx", server.url())),
            )],
        );
        store.import_manifest_for_test(&manifest).await.unwrap();
        mock.assert_async().await;
        assert_eq!(
            std::fs::read(dir.path().join("url-files-model/encoder.onnx")).unwrap(),
            body
        );
        assert!(dir.path().join("url-files-model/manifest.json").is_file());

        // Bad sha via URL import path cleans tmp and does not register.
        let mut bad_server = mockito::Server::new_async().await;
        let _bad_mock = bad_server
            .mock("GET", "/encoder.onnx")
            .with_status(200)
            .with_body(body.clone())
            .create_async()
            .await;
        let mut bad = test_manifest(
            "url-bad-sha",
            vec![file_entry(
                "encoder.onnx",
                &body,
                Some(format!("{}/encoder.onnx", bad_server.url())),
            )],
        );
        bad.files[0].sha256 = "9".repeat(64);
        let err = store.import_manifest_for_test(&bad).await.unwrap_err();
        assert!(matches!(err, StoreError::ShaMismatch { .. }), "got {err:?}");
        assert!(!dir.path().join("url-bad-sha").exists());
        assert!(!dir.path().join("url-bad-sha.tmp").exists());
    }

    // -----------------------------------------------------------------------
    // remove
    // -----------------------------------------------------------------------

    #[tokio::test]
    async fn remove_deletes_folder_and_calls_unload() {
        let body = b"model".to_vec();
        let mut server = mockito::Server::new_async().await;
        let _mock = server
            .mock("GET", "/encoder.onnx")
            .with_status(200)
            .with_body(body.clone())
            .create_async()
            .await;
        let dir = tempfile::tempdir().unwrap();
        let (store, unloader) = store_with_unloader(dir.path());
        let manifest = test_manifest(
            "removable-model",
            vec![file_entry(
                "encoder.onnx",
                &body,
                Some(format!("{}/encoder.onnx", server.url())),
            )],
        );
        let cancel = AtomicBool::new(false);
        store
            .install_manifest(&manifest, &|_, _| {}, &cancel)
            .await
            .unwrap();
        assert!(dir.path().join("removable-model").exists());

        store.remove("removable-model").unwrap();
        assert!(!dir.path().join("removable-model").exists());
        assert_eq!(unloader.calls(), vec!["removable-model".to_string()]);

        let err = store.remove("removable-model").unwrap_err();
        assert!(matches!(err, StoreError::NotFound(_)), "got {err:?}");
        let err = store.remove("../evil").unwrap_err();
        assert!(matches!(err, StoreError::InvalidId(_)), "got {err:?}");
    }

    #[tokio::test]
    async fn remove_busy_reports_busy_and_keeps_files() {
        let body = b"model".to_vec();
        let mut server = mockito::Server::new_async().await;
        let _mock = server
            .mock("GET", "/encoder.onnx")
            .with_status(200)
            .with_body(body.clone())
            .create_async()
            .await;
        let dir = tempfile::tempdir().unwrap();
        let (store, unloader) = store_with_unloader(dir.path());
        let manifest = test_manifest(
            "busy-model",
            vec![file_entry(
                "encoder.onnx",
                &body,
                Some(format!("{}/encoder.onnx", server.url())),
            )],
        );
        let cancel = AtomicBool::new(false);
        store
            .install_manifest(&manifest, &|_, _| {}, &cancel)
            .await
            .unwrap();

        unloader.busy.store(true, Ordering::SeqCst);
        let err = store.remove("busy-model").unwrap_err();
        assert!(matches!(err, StoreError::Busy(_)), "got {err:?}");
        assert!(dir.path().join("busy-model").join("encoder.onnx").is_file());
    }

    // -----------------------------------------------------------------------
    // list
    // -----------------------------------------------------------------------

    #[test]
    fn verify_accepts_installed_model_with_matching_files() {
        let dir = tempfile::tempdir().unwrap();
        let store = ModelStore::new(dir.path());
        let manifest = test_manifest("verify-ok", vec![file_entry("encoder.onnx", b"abc", None)]);
        write_file(
            &dir.path().join("verify-ok/manifest.json"),
            serde_json::to_string(&manifest).unwrap().as_bytes(),
        );
        write_file(&dir.path().join("verify-ok/encoder.onnx"), b"abc");

        store.verify("verify-ok").unwrap();
    }

    #[test]
    fn verify_reports_tampered_file_by_name() {
        let dir = tempfile::tempdir().unwrap();
        let store = ModelStore::new(dir.path());
        let manifest = test_manifest("verify-bad", vec![file_entry("encoder.onnx", b"abc", None)]);
        write_file(
            &dir.path().join("verify-bad/manifest.json"),
            serde_json::to_string(&manifest).unwrap().as_bytes(),
        );
        // Same size, different content: caught by sha256 only.
        write_file(&dir.path().join("verify-bad/encoder.onnx"), b"abd");

        let err = store.verify("verify-bad").unwrap_err();
        assert!(
            matches!(&err, StoreError::ShaMismatch { path, .. } if path == "encoder.onnx"),
            "unexpected: {err:?}"
        );
        assert!(
            err.to_string().contains("encoder.onnx"),
            "unexpected: {err}"
        );
    }

    #[test]
    fn verify_reports_size_mismatch_by_name() {
        let dir = tempfile::tempdir().unwrap();
        let store = ModelStore::new(dir.path());
        let manifest = test_manifest(
            "verify-size",
            vec![file_entry("encoder.onnx", b"abc", None)],
        );
        write_file(
            &dir.path().join("verify-size/manifest.json"),
            serde_json::to_string(&manifest).unwrap().as_bytes(),
        );
        write_file(&dir.path().join("verify-size/encoder.onnx"), b"abcd");

        let err = store.verify("verify-size").unwrap_err();
        assert!(
            matches!(&err, StoreError::SizeMismatch { path, .. } if path == "encoder.onnx"),
            "unexpected: {err:?}"
        );
        assert!(
            err.to_string().contains("encoder.onnx"),
            "unexpected: {err}"
        );
    }

    #[test]
    fn verify_reports_missing_manifest_and_unknown_id() {
        let dir = tempfile::tempdir().unwrap();
        let store = ModelStore::new(dir.path());

        let unknown = store.verify("not-installed").unwrap_err();
        assert!(
            matches!(unknown, StoreError::NotFound(_)),
            "unexpected: {unknown:?}"
        );

        // Folder exists but has no manifest.json.
        write_file(&dir.path().join("no-manifest/encoder.onnx"), b"abc");
        let missing = store.verify("no-manifest").unwrap_err();
        assert!(
            matches!(missing, StoreError::NotFound(_)),
            "unexpected: {missing:?}"
        );

        // Invalid path id is rejected before touching disk.
        let invalid = store.verify("../evil").unwrap_err();
        assert!(
            matches!(invalid, StoreError::InvalidId(_)),
            "unexpected: {invalid:?}"
        );
    }

    #[test]
    fn list_empty_store_reports_catalog_entries_not_installed() {
        let dir = tempfile::tempdir().unwrap();
        let store = ModelStore::new(dir.path());
        let listed = store.list().unwrap();
        let catalog = crate::transcription::local::manifest::catalog();
        assert_eq!(listed.len(), catalog.len());
        for entry in &listed {
            assert!(entry.is_builtin);
            assert!(entry.in_catalog);
            assert_eq!(entry.status, ModelStatus::NotInstalled);
            let cat = catalog.iter().find(|m| m.id == entry.id).unwrap();
            assert_eq!(entry.name, cat.name);
            assert_eq!(entry.license, cat.license);
            assert_eq!(entry.languages, cat.languages);
            assert_eq!(entry.capabilities, cat.capabilities);
            let expected_size: u64 = cat.files.iter().map(|f| f.size).sum();
            assert_eq!(entry.size_bytes, expected_size);
        }
    }

    #[test]
    fn list_reports_broken_and_installed_disk_models() {
        let dir = tempfile::tempdir().unwrap();
        let store = ModelStore::new(dir.path());

        // Broken: invalid manifest JSON.
        write_file(&dir.path().join("broken-json/manifest.json"), b"{not json");

        // Broken: valid manifest but missing file.
        let missing_manifest = test_manifest(
            "broken-missing",
            vec![file_entry("encoder.onnx", b"abc", None)],
        );
        write_file(
            &dir.path().join("broken-missing/manifest.json"),
            serde_json::to_string(&missing_manifest).unwrap().as_bytes(),
        );

        // Installed: valid manifest with matching file.
        let ok_manifest =
            test_manifest("user-model", vec![file_entry("encoder.onnx", b"abc", None)]);
        write_file(
            &dir.path().join("user-model/manifest.json"),
            serde_json::to_string(&ok_manifest).unwrap().as_bytes(),
        );
        write_file(&dir.path().join("user-model/encoder.onnx"), b"abc");

        // Folders without manifest.json are ignored (including stale .tmp/.old).
        write_file(&dir.path().join("ignored/encoder.onnx"), b"abc");
        write_file(&dir.path().join("stale.tmp/encoder.onnx"), b"abc");
        write_file(&dir.path().join("stale.old/manifest.json"), b"not valid");

        // Invalid manifest in a folder whose name collides with a catalog id:
        // the catalog entry is reported Broken (no duplicate entry).
        write_file(
            &dir.path().join("gigaam-v4-rnnt-int8/manifest.json"),
            b"not valid",
        );

        let listed = store.list().unwrap();
        let by_id = |id: &str| listed.iter().find(|i| i.id == id);

        let broken = by_id("broken-json").expect("broken-json listed");
        assert!(!broken.is_builtin);
        assert!(!broken.in_catalog);
        assert!(matches!(
            &broken.status,
            ModelStatus::Broken { reason_code, reason }
                if reason_code == "invalid_manifest" && !reason.is_empty()
        ));

        let broken_missing = by_id("broken-missing").expect("broken-missing listed");
        assert!(matches!(
            &broken_missing.status,
            ModelStatus::Broken { reason_code, reason }
                if reason_code == "missing_file" && reason.contains("encoder.onnx")
        ));

        let installed = by_id("user-model").expect("user-model listed");
        assert!(!installed.is_builtin);
        assert!(!installed.in_catalog);
        assert_eq!(
            installed.status,
            ModelStatus::Installed {
                path: dir.path().join("user-model"),
                size: 3,
                verified: false,
            }
        );
        assert_eq!(installed.size_bytes, 3);

        let gigaam_entries: Vec<_> = listed
            .iter()
            .filter(|i| i.id == "gigaam-v4-rnnt-int8")
            .collect();
        assert_eq!(gigaam_entries.len(), 1);
        assert!(gigaam_entries[0].is_builtin);
        assert!(gigaam_entries[0].in_catalog);
        assert!(matches!(
            &gigaam_entries[0].status,
            ModelStatus::Broken { reason_code, .. } if reason_code == "invalid_manifest"
        ));

        assert!(by_id("ignored").is_none());
        assert!(by_id("stale.tmp").is_none());
        assert!(by_id("stale.old").is_none());
    }

    #[test]
    fn list_broken_status_carries_structured_reason_codes() {
        let dir = tempfile::tempdir().unwrap();
        let store = ModelStore::new(dir.path());
        let write_manifest = |folder: &str, manifest: &LocalModelManifest| {
            write_file(
                &dir.path().join(folder).join("manifest.json"),
                serde_json::to_string(manifest).unwrap().as_bytes(),
            );
        };

        // Invalid manifest JSON -> invalid_manifest.
        write_file(&dir.path().join("bad-json/manifest.json"), b"{not json");

        // Unsupported architecture -> unsupported_architecture.
        let mut bad_arch = test_manifest(
            "bad-arch",
            vec![file_entry("encoder.onnx", b"abc", None)],
        );
        bad_arch.architecture = "ctc".to_string();
        write_manifest("bad-arch", &bad_arch);

        // Unsupported runtime.provider -> invalid_manifest (ManifestError::code).
        let mut bad_provider = test_manifest(
            "bad-provider",
            vec![file_entry("encoder.onnx", b"abc", None)],
        );
        bad_provider.runtime.provider = "cuda".to_string();
        write_manifest("bad-provider", &bad_provider);

        // Manifest id does not match its folder -> invalid_model.
        let mismatch = test_manifest(
            "other-id",
            vec![file_entry("encoder.onnx", b"abc", None)],
        );
        write_manifest("mismatch", &mismatch);

        // File size does not match manifest -> size_mismatch.
        let sized = test_manifest(
            "size-mismatch",
            vec![file_entry("encoder.onnx", b"abcde", None)],
        );
        write_manifest("size-mismatch", &sized);
        write_file(&dir.path().join("size-mismatch/encoder.onnx"), b"abc");

        // Non-regular file entry -> missing_file (same class as absent file).
        let not_file = test_manifest(
            "not-file",
            vec![file_entry("encoder.onnx", b"abc", None)],
        );
        write_manifest("not-file", &not_file);
        std::fs::create_dir_all(dir.path().join("not-file/encoder.onnx")).unwrap();

        // Missing file -> missing_file.
        let missing = test_manifest(
            "missing",
            vec![file_entry("encoder.onnx", b"abc", None)],
        );
        write_manifest("missing", &missing);

        let listed = store.list().unwrap();
        let reason_code = |id: &str| match &listed
            .iter()
            .find(|m| m.id == id)
            .unwrap_or_else(|| panic!("{id} not listed"))
            .status
        {
            ModelStatus::Broken { reason_code, .. } => reason_code.clone(),
            other => panic!("{id}: expected Broken, got {other:?}"),
        };

        assert_eq!(reason_code("bad-json"), "invalid_manifest");
        assert_eq!(reason_code("bad-arch"), "unsupported_architecture");
        assert_eq!(reason_code("bad-provider"), "invalid_manifest");
        assert_eq!(reason_code("mismatch"), "invalid_model");
        assert_eq!(reason_code("size-mismatch"), "size_mismatch");
        assert_eq!(reason_code("not-file"), "missing_file");
        assert_eq!(reason_code("missing"), "missing_file");
    }

    #[tokio::test]
    async fn list_reports_installed_catalog_model_after_install() {
        let body = b"catalog-model-bytes".to_vec();
        let mut server = mockito::Server::new_async().await;
        let _mock = server
            .mock("GET", "/encoder.onnx")
            .with_status(200)
            .with_body(body.clone())
            .create_async()
            .await;

        let dir = tempfile::tempdir().unwrap();
        let store = ModelStore::new(dir.path());
        // Uses a catalog id so `list()` merges catalog metadata with disk status.
        let manifest = test_manifest(
            "gigaam-v4-rnnt-int8",
            vec![file_entry(
                "encoder.onnx",
                &body,
                Some(format!("{}/encoder.onnx", server.url())),
            )],
        );
        let cancel = AtomicBool::new(false);
        store
            .install_manifest(&manifest, &|_, _| {}, &cancel)
            .await
            .unwrap();
        strip_urls_in_installed_manifest(dir.path(), "gigaam-v4-rnnt-int8");

        let listed = store.list().unwrap();
        let entry = listed
            .iter()
            .find(|i| i.id == "gigaam-v4-rnnt-int8")
            .unwrap();
        assert!(entry.is_builtin);
        assert_eq!(
            entry.status,
            ModelStatus::Installed {
                path: dir.path().join("gigaam-v4-rnnt-int8"),
                size: body.len() as u64,
                verified: false,
            }
        );
    }

    // -----------------------------------------------------------------------
    // verified marker (R3)
    // -----------------------------------------------------------------------

    fn installed_verified_flag(dir: &Path, id: &str) -> Option<bool> {
        let store = ModelStore::new(dir);
        store.list().unwrap().into_iter().find_map(|info| {
            if info.id != id {
                return None;
            }
            match info.status {
                ModelStatus::Installed { verified, .. } => Some(verified),
                _ => None,
            }
        })
    }

    fn write_marker(dir: &Path, id: &str, manifest_sha: &str, ts: u64) {
        let marker = VerifyMarker {
            manifest_sha256: manifest_sha.to_string(),
            verified_at: ts,
        };
        write_file(
            &dir.join(id).join(VERIFY_MARKER_FILE),
            serde_json::to_string(&marker).unwrap().as_bytes(),
        );
    }

    #[test]
    fn verify_writes_persistent_marker_and_list_reports_verified() {
        let dir = tempfile::tempdir().unwrap();
        let store = ModelStore::new(dir.path());
        let manifest = test_manifest("verify-persist", vec![file_entry("encoder.onnx", b"abc", None)]);
        let manifest_json = serde_json::to_string(&manifest).unwrap();
        write_file(
            &dir.path().join("verify-persist/manifest.json"),
            manifest_json.as_bytes(),
        );
        write_file(&dir.path().join("verify-persist/encoder.onnx"), b"abc");

        // No marker yet -> installed but not verified.
        assert_eq!(installed_verified_flag(dir.path(), "verify-persist"), Some(false));

        store.verify("verify-persist").unwrap();
        let marker_path = dir.path().join("verify-persist/.verified");
        let marker: VerifyMarker =
            serde_json::from_str(&std::fs::read_to_string(&marker_path).unwrap()).unwrap();
        assert_eq!(
            marker.manifest_sha256,
            sha256_hex(manifest_json.as_bytes())
        );
        assert!(marker.verified_at > 0);
        assert_eq!(installed_verified_flag(dir.path(), "verify-persist"), Some(true));
    }

    #[test]
    fn marker_is_stale_when_manifest_changes_and_cleared_on_failed_verify() {
        let dir = tempfile::tempdir().unwrap();
        let store = ModelStore::new(dir.path());
        let manifest = test_manifest("marker-stale", vec![file_entry("encoder.onnx", b"abc", None)]);
        write_file(
            &dir.path().join("marker-stale/manifest.json"),
            serde_json::to_string(&manifest).unwrap().as_bytes(),
        );
        write_file(&dir.path().join("marker-stale/encoder.onnx"), b"abc");
        store.verify("marker-stale").unwrap();
        assert_eq!(installed_verified_flag(dir.path(), "marker-stale"), Some(true));

        // Editing the manifest makes the stored sha stale -> verified false.
        let edited = serde_json::to_string_pretty(&manifest)
            .unwrap()
            .replace("\"version\": \"1\"", "\"version\": \"2\"");
        write_file(
            &dir.path().join("marker-stale/manifest.json"),
            edited.as_bytes(),
        );
        assert_eq!(installed_verified_flag(dir.path(), "marker-stale"), Some(false));

        // Re-verifying restores verified=true for the new manifest.
        store.verify("marker-stale").unwrap();
        assert_eq!(installed_verified_flag(dir.path(), "marker-stale"), Some(true));

        // A corrupted marker (invalid JSON) also reports false.
        write_file(&dir.path().join("marker-stale/.verified"), b"not json");
        assert_eq!(installed_verified_flag(dir.path(), "marker-stale"), Some(false));

        // Re-verify, then tamper the file (same size): failed verify removes
        // the marker so the model is no longer reported as verified.
        store.verify("marker-stale").unwrap();
        assert_eq!(installed_verified_flag(dir.path(), "marker-stale"), Some(true));
        write_file(&dir.path().join("marker-stale/encoder.onnx"), b"abd");
        let err = store.verify("marker-stale").unwrap_err();
        assert!(matches!(err, StoreError::ShaMismatch { .. }), "got {err:?}");
        assert!(!dir.path().join("marker-stale/.verified").exists());
        assert_eq!(installed_verified_flag(dir.path(), "marker-stale"), Some(false));
    }

    #[test]
    fn marker_with_wrong_timestamp_format_or_sha_is_not_trusted() {
        let dir = tempfile::tempdir().unwrap();
        let manifest = test_manifest("marker-check", vec![file_entry("encoder.onnx", b"abc", None)]);
        write_file(
            &dir.path().join("marker-check/manifest.json"),
            serde_json::to_string(&manifest).unwrap().as_bytes(),
        );
        write_file(&dir.path().join("marker-check/encoder.onnx"), b"abc");

        write_marker(dir.path(), "marker-check", &"0".repeat(64), 1);
        assert_eq!(installed_verified_flag(dir.path(), "marker-check"), Some(false));

        // A valid marker for the exact manifest bytes is trusted even with an
        // old timestamp (persistence across restarts).
        write_file(
            &dir.path().join("marker-check/manifest.json"),
            serde_json::to_string(&manifest).unwrap().as_bytes(),
        );
        let sha = sha256_hex(
            serde_json::to_string(&manifest).unwrap().as_bytes(),
        );
        write_marker(dir.path(), "marker-check", &sha, 1);
        assert_eq!(installed_verified_flag(dir.path(), "marker-check"), Some(true));
    }

    #[tokio::test]
    async fn install_and_import_write_verified_marker() {
        let body = b"installed-bytes".to_vec();
        let mut server = mockito::Server::new_async().await;
        let _mock = server
            .mock("GET", "/encoder.onnx")
            .with_status(200)
            .with_body(body.clone())
            .create_async()
            .await;

        let dir = tempfile::tempdir().unwrap();
        let store = ModelStore::new(dir.path());
        let manifest = test_manifest(
            "installed-verified",
            vec![file_entry(
                "encoder.onnx",
                &body,
                Some(format!("{}/encoder.onnx", server.url())),
            )],
        );
        let cancel = AtomicBool::new(false);
        store
            .install_manifest(&manifest, &|_, _| {}, &cancel)
            .await
            .unwrap();
        let marker_path = dir.path().join("installed-verified/.verified");
        assert!(marker_path.is_file());
        let marker: VerifyMarker =
            serde_json::from_str(&std::fs::read_to_string(&marker_path).unwrap()).unwrap();
        let manifest_bytes =
            std::fs::read(dir.path().join("installed-verified/manifest.json")).unwrap();
        assert_eq!(marker.manifest_sha256, sha256_hex(&manifest_bytes));

        // Folder import also writes a marker (auto-detected manifest).
        let src_root = tempfile::tempdir().unwrap();
        let src = src_root.path().join("imported-verified");
        write_file(&src.join("encoder.onnx"), b"e");
        write_file(&src.join("decoder.onnx"), b"d");
        write_file(&src.join("joiner.onnx"), b"j");
        write_file(&src.join("tokens.txt"), b"t");
        store.import_folder(&src).unwrap();
        assert!(dir.path().join("imported-verified/.verified").is_file());
        assert_eq!(
            installed_verified_flag(dir.path(), "imported-verified"),
            Some(true)
        );
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn install_moves_undeletable_stale_old_aside_and_continues() {
        use std::os::unix::fs::PermissionsExt;

        let body = b"fresh-bytes".to_vec();
        let mut server = mockito::Server::new_async().await;
        let _mock = server
            .mock("GET", "/encoder.onnx")
            .with_status(200)
            .with_body(body.clone())
            .create_async()
            .await;

        let dir = tempfile::tempdir().unwrap();
        let store = ModelStore::new(dir.path());
        // Simulate a stale `.old` backup whose contents cannot be deleted:
        // make the directory read-only so remove_dir_all fails.
        let old = dir.path().join("stale-model.old");
        write_file(&old.join("leftover.bin"), b"locked");
        std::fs::set_permissions(&old, std::fs::Permissions::from_mode(0o555)).unwrap();

        let manifest = test_manifest(
            "stale-model",
            vec![file_entry(
                "encoder.onnx",
                &body,
                Some(format!("{}/encoder.onnx", server.url())),
            )],
        );
        let cancel = AtomicBool::new(false);
        store
            .install_manifest(&manifest, &|_, _| {}, &cancel)
            .await
            .unwrap();

        assert!(dir.path().join("stale-model/encoder.onnx").is_file());
        assert!(!old.exists(), "stale .old should have been moved aside");

        let backups: Vec<_> = std::fs::read_dir(dir.path())
            .unwrap()
            .filter_map(|e| e.ok())
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|name| name.starts_with("stale-model.old-"))
            .collect();
        assert_eq!(backups.len(), 1, "expected one moved-aside backup: {backups:?}");
        let backup = dir.path().join(&backups[0]);
        // Backup must not be listed as a model.
        let listed = store.list().unwrap();
        assert!(listed.iter().all(|info| info.id != backups[0]));
        assert!(listed.iter().any(|info| info.id == "stale-model"));

        // Restore permissions so the tempdir can be cleaned up reliably.
        let _ = std::fs::set_permissions(&backup, std::fs::Permissions::from_mode(0o755));
        let _ = std::fs::remove_file(backup.join("leftover.bin"));
        let _ = std::fs::remove_dir_all(&backup);
    }

    #[tokio::test]
    async fn transcribe_during_reinstall_swap_returns_not_installed_then_recovers() {
        use crate::transcription::local::engines::{Builder, EngineRegistry};
        use crate::transcription::local::host::{HostError, LocalModelHost};
        use crate::transcription::{Capabilities, TranscribeOptions, TranscriptionResult};

        let dir = tempfile::tempdir().unwrap();
        let body = b"model-bytes".to_vec();
        let mut server = mockito::Server::new_async().await;
        let _mock = server
            .mock("GET", "/encoder.onnx")
            .with_status(200)
            .with_body(body.clone())
            .create_async()
            .await;
        let store = ModelStore::new(dir.path());
        let manifest = test_manifest(
            "swap-model",
            vec![file_entry(
                "encoder.onnx",
                &body,
                Some(format!("{}/encoder.onnx", server.url())),
            )],
        );
        let cancel = AtomicBool::new(false);
        store
            .install_manifest(&manifest, &|_, _| {}, &cancel)
            .await
            .unwrap();
        // mockito serves http; strip URLs so the installed manifest validates
        // on re-parse (same shape as a real https install).
        strip_urls_in_installed_manifest(dir.path(), "swap-model");

        struct FakeEngine;
        impl crate::transcription::local::engines::LocalAsrEngine for FakeEngine {
            fn transcribe(
                &self,
                _pcm16k: &[f32],
                _opts: &TranscribeOptions,
            ) -> Result<TranscriptionResult, crate::transcription::local::engines::EngineError>
            {
                Ok(TranscriptionResult {
                    text: "ok".to_string(),
                    language: None,
                    duration: None,
                })
            }

            fn capabilities(&self) -> Capabilities {
                Capabilities {
                    languages: vec!["en".to_string()],
                    translate: false,
                }
            }
        }
        let builder: Builder = Arc::new(|_manifest, _dir| Ok(Box::new(FakeEngine)));
        let registry = EngineRegistry::with([("nemo_transducer".to_string(), builder)]);
        let host = Arc::new(LocalModelHost::new(dir.path(), registry));

        // Simulate the F9 swap window: the model directory is moved aside
        // (as install_manifest does) before the new folder is published.
        let target = dir.path().join("swap-model");
        let old = dir.path().join("swap-model.old");
        std::fs::rename(&target, &old).unwrap();

        let err = host
            .transcribe("swap-model", vec![0.0; 8], TranscribeOptions::default())
            .await
            .unwrap_err();
        assert!(
            matches!(err, HostError::ModelNotInstalled(ref id) if id == "swap-model"),
            "expected transient ModelNotInstalled during swap, got {err:?}"
        );

        // Publish the folder (end of swap) and retry: the host recovers.
        std::fs::rename(&old, &target).unwrap();
        let res = host
            .transcribe("swap-model", vec![0.0; 8], TranscribeOptions::default())
            .await
            .unwrap();
        assert_eq!(res.text, "ok");
    }
}
