//! Tauri commands for local (in-process) ASR models (PLAN §4.9, §4.10).
//!
//! Thin orchestration layer over [`crate::transcription::ModelStore`] and the
//! long-lived [`LocalModelHost`]. The store owns download/verification/import
//! logic; these commands adapt it to the frontend:
//!
//! - `local_models_list` — catalog + installed models with status/active flag
//! - `local_model_install` — download a catalog model, emitting throttled
//!   `local-model-progress { id, bytes, total }` events
//! - `local_model_install_cancel` — flip the per-id cancel flag
//! - `local_model_import` — import from a folder path or an https manifest URL
//! - `local_model_remove` — remove a model (resetting config to cloud if active)
//! - `local_model_set_active` — mark an installed model as the active backend
//! - `local_model_verify` — re-check manifest + every file's size/sha256 on disk

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use specta::Type;
use tauri::{AppHandle, Emitter, State};
use voxis_core::transcription::local::{
    refresh_catalog_from, CatalogError, DownloadKind, DownloadsRegistry, ManifestError,
};

use crate::config::{AppConfig, REMOTE_CATALOG_SHA256, REMOTE_CATALOG_URL};
use crate::storage::{AppPaths, ConfigSqliteStorage};
use crate::transcription::{
    HostError, LocalModelHost, LocalModelInfo as CoreLocalModelInfo, LocalModelManifest,
    ModelStatus, ModelStore, ModelUnloader, StoreError,
};

/// Event emitted while a catalog model is being downloaded.
pub const LOCAL_MODEL_PROGRESS_EVENT: &str = "local-model-progress";

/// Subdirectory of `<config_dir>` holding `<id>/manifest.json` model folders.
pub const MODELS_DIR_NAME: &str = "models";

// =============================================================================
// Frontend-facing types (specta-exported)
// =============================================================================

/// Capabilities advertised by a local model (subset relevant to the UI).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct LocalModelCapabilities {
    /// Whisper models can translate to English; nemo_transducer cannot.
    pub translate: bool,
}

/// On-disk status of a local model.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum LocalModelStatus {
    NotInstalled,
    Installed {
        path: String,
        size: u64,
        /// True when the model carries a fresh `.verified` marker (written by
        /// install/import/verify); persists across restarts until the manifest
        /// changes or verification fails.
        verified: bool,
    },
    Broken {
        /// Stable reason code matching `settings.localModels.errors.*`.
        reason_code: String,
        /// Sanitized human-readable detail for tooltip/fallback display.
        reason: String,
    },
    Downloading { bytes: u64, total: u64 },
}

/// One row in the Settings → Provider local model list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct LocalModelInfo {
    pub id: String,
    pub name: String,
    pub size_bytes: u64,
    pub license: String,
    pub languages: Vec<String>,
    pub capabilities: LocalModelCapabilities,
    pub status: LocalModelStatus,
    pub is_active: bool,
    pub is_builtin: bool,
    /// True when this id exists in the merged catalog (builtin or cached
    /// remote); optional in TS for compatibility with older fixtures.
    #[specta(optional)]
    #[serde(default)]
    pub in_catalog: bool,
    /// True when the merged catalog has a newer remote manifest for this id
    /// than the installed version (or the builtin catalog when not installed).
    pub update_available: bool,
}

/// Result of `local_catalog_refresh`: the refreshed list plus how many
/// entries now have an update available.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct CatalogRefreshResult {
    pub models: Vec<LocalModelInfo>,
    pub updates_available: u32,
}

/// Result of `local_model_install`: success with the installed model, or a
/// neutral cancellation result (not an error).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub enum LocalModelInstallOutcome {
    Installed { model: LocalModelInfo },
    Cancelled { id: String },
}

/// Payload of the `local-model-progress` event.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct LocalModelProgress {
    pub id: String,
    pub bytes: u64,
    pub total: u64,
}

/// Structured error returned by all `local_model_*` Tauri commands.
///
/// `code` is a stable, language-independent identifier (mirrored by
/// `LOCAL_MODEL_ERROR_CODES` in the frontend, which maps it to a localized
/// message under `settings.localModels.errors.<code>`); `message` is the
/// human-readable English fallback for logs and unknown codes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct LocalModelError {
    pub code: String,
    pub message: String,
}

impl LocalModelError {
    /// Build an error from a stable code and human-readable fallback message.
    /// The fallback is sanitized so OS paths/secrets never leak if an unknown
    /// code reaches the UI's fallback text path.
    pub fn new(code: impl Into<String>, message: impl Into<String>) -> Self {
        let message = message.into();
        Self {
            code: code.into(),
            message: crate::error::sanitize_detail(&message),
        }
    }
}

impl From<StoreError> for LocalModelError {
    fn from(err: StoreError) -> Self {
        let code = err.code();
        let message = match err {
            StoreError::Busy(id) => {
                format!("model '{id}' is in use; try again after the current recording finishes")
            }
            StoreError::Cancelled(_) => "Download cancelled".to_string(),
            other => other.to_string(),
        };
        Self::new(code, message)
    }
}

impl From<ManifestError> for LocalModelError {
    fn from(err: ManifestError) -> Self {
        Self::new(err.code(), err.to_string())
    }
}

impl From<HostError> for LocalModelError {
    fn from(err: HostError) -> Self {
        Self::new(err.code(), err.to_string())
    }
}

impl From<CatalogError> for LocalModelError {
    fn from(err: CatalogError) -> Self {
        Self::new(err.code(), err.to_string())
    }
}

// =============================================================================
// Per-id download state (managed state)
// =============================================================================

/// The download registry now lives in `voxis-core` (SRP/DRY: shared by catalog
/// installs and URL imports, unit-testable without Tauri). The Tauri managed
/// state keeps the original type name as a thin alias.
pub type LocalModelDownloads = DownloadsRegistry;

/// Placeholder registry key used while a URL import fetches its manifest (the
/// model id is only known after parsing it). Re-keyed to the real id before
/// any file download starts so progress attaches to the model card.
pub const URL_IMPORT_SLOT_ID: &str = "url-import";

// =============================================================================
// Helpers
// =============================================================================

fn models_dir(paths: &AppPaths) -> PathBuf {
    paths.config_dir().join(MODELS_DIR_NAME)
}

fn load_config(paths: &AppPaths) -> AppConfig {
    ConfigSqliteStorage::new(paths.config_db())
        .load()
        .unwrap_or_default()
}

fn status_to_dto(status: ModelStatus) -> LocalModelStatus {
    match status {
        ModelStatus::NotInstalled => LocalModelStatus::NotInstalled,
        ModelStatus::Installed {
            path,
            size,
            verified,
        } => LocalModelStatus::Installed {
            path: path.to_string_lossy().into_owned(),
            size,
            verified,
        },
        ModelStatus::Broken {
            reason_code,
            reason,
        } => LocalModelStatus::Broken {
            reason_code,
            reason: crate::error::sanitize_detail(&reason),
        },
    }
}

fn info_to_dto(info: CoreLocalModelInfo, config: &AppConfig) -> LocalModelInfo {
    let is_active = config.active_provider == "local" && config.local_backend == info.id;
    LocalModelInfo {
        id: info.id,
        name: info.name,
        size_bytes: info.size_bytes,
        license: info.license,
        languages: info.languages,
        capabilities: LocalModelCapabilities {
            translate: info.capabilities.translate,
        },
        status: status_to_dto(info.status),
        is_active,
        is_builtin: info.is_builtin,
        in_catalog: info.in_catalog,
        update_available: info.update_available,
    }
}

/// List catalog + on-disk models, mark the configured active one, and overlay
/// `Downloading { bytes, total }` for every in-flight install (takes precedence
/// over the on-disk status).
pub(crate) fn list_models(
    paths: &AppPaths,
    config: &AppConfig,
    downloads: &LocalModelDownloads,
    unloader: &dyn ModelUnloader,
) -> Result<Vec<LocalModelInfo>, LocalModelError> {
    let store = ModelStore::new(models_dir(paths));
    let models = store.list().map_err(LocalModelError::from)?;
    let in_progress: HashMap<String, (u64, u64)> = downloads
        .snapshot()
        .into_iter()
        .map(|p| (p.id, (p.bytes, p.total)))
        .collect();
    let models: Vec<LocalModelInfo> = models
        .into_iter()
        .map(|info| {
            let mut dto = info_to_dto(info, config);
            if let Some((bytes, total)) = in_progress.get(&dto.id) {
                dto.status = LocalModelStatus::Downloading {
                    bytes: *bytes,
                    total: *total,
                };
            }
            dto
        })
        .collect();

    // A warm engine must not survive its model becoming broken or being
    // removed: unload any cached engine whose model is not installed.
    for model in &models {
        if !matches!(model.status, LocalModelStatus::Installed { .. }) {
            let _ = unloader.unload_if(&model.id);
        }
    }
    // A deleted user model no longer appears in the list at all, so the
    // per-row check above cannot see it; ask the host which engine is warm.
    if let Some(loaded) = unloader.active_id() {
        let still_installed = models.iter().any(|model| {
            model.id == loaded
                && matches!(model.status, LocalModelStatus::Installed { .. })
        });
        if !still_installed {
            let _ = unloader.unload_if(&loaded);
        }
    }
    Ok(models)
}

/// Where an import source string points.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImportSource {
    Url(String),
    Folder(PathBuf),
}

/// Classify `local_model_import` input: `https://` is a manifest URL, `http://`
/// is rejected (https required), anything else is a local folder path.
pub fn classify_import_source(source: &str) -> Result<ImportSource, LocalModelError> {
    let trimmed = source.trim();
    if trimmed.is_empty() {
        return Err(LocalModelError::new(
            "invalid_input",
            "enter a model folder path or an https:// manifest URL",
        ));
    }
    if trimmed.starts_with("https://") {
        return Ok(ImportSource::Url(trimmed.to_string()));
    }
    if trimmed.starts_with("http://") {
        return Err(LocalModelError::new(
            "insecure_url",
            format!("insecure URL (https required): {trimmed}"),
        ));
    }
    Ok(ImportSource::Folder(PathBuf::from(trimmed)))
}

/// Build a throttled (~10 Hz / 1% step) progress callback that emits
/// `local-model-progress` events to the frontend.
fn progress_emitter(app: AppHandle, id: String) -> impl Fn(u64, u64) + Send + Sync {
    let last: Mutex<Option<(u64, Instant)>> = Mutex::new(None);
    move |bytes, total| {
        let mut guard = last.lock().unwrap_or_else(|e| e.into_inner());
        let now = Instant::now();
        let step = (total / 100).max(1);
        let should_emit = match *guard {
            None => true,
            Some((last_bytes, last_at)) => {
                bytes == 0
                    || bytes >= total
                    || bytes.saturating_sub(last_bytes) >= step
                    || now.duration_since(last_at) >= Duration::from_millis(500)
            }
        };
        if !should_emit {
            return;
        }
        *guard = Some((bytes, now));
        drop(guard);
        let _ = app.emit(
            LOCAL_MODEL_PROGRESS_EVENT,
            LocalModelProgress {
                id: id.clone(),
                bytes,
                total,
            },
        );
    }
}

/// Throttled progress emitter whose id may change mid-flight (URL import
/// starts under a placeholder id and re-keys once the manifest is parsed).
fn dynamic_progress_emitter(app: AppHandle) -> impl Fn(&str, u64, u64) + Send + Sync {
    let last: Mutex<Option<(String, u64, Instant)>> = Mutex::new(None);
    move |id: &str, bytes: u64, total: u64| {
        let mut guard = last.lock().unwrap_or_else(|e| e.into_inner());
        let now = Instant::now();
        let step = (total / 100).max(1);
        let should_emit = match &*guard {
            None => true,
            Some((last_id, last_bytes, last_at)) => {
                last_id != id
                    || bytes == 0
                    || bytes >= total
                    || bytes.saturating_sub(*last_bytes) >= step
                    || now.duration_since(*last_at) >= Duration::from_millis(500)
            }
        };
        if !should_emit {
            return;
        }
        *guard = Some((id.to_string(), bytes, now));
        drop(guard);
        let _ = app.emit(
            LOCAL_MODEL_PROGRESS_EVENT,
            LocalModelProgress {
                id: id.to_string(),
                bytes,
                total,
            },
        );
    }
}

/// Core install routine, decoupled from Tauri state so it can be unit-tested.
///
/// Tracks progress in `downloads` *before* invoking the event/progress
/// callback, so `list_models` already reports the latest bytes/total. A store
/// cancellation is returned as the neutral
/// [`LocalModelInstallOutcome::Cancelled`] result, not an error.
pub(crate) async fn run_install(
    models_dir: &Path,
    unloader: Arc<dyn ModelUnloader>,
    id: &str,
    config: &AppConfig,
    downloads: &LocalModelDownloads,
    progress: impl Fn(u64, u64) + Send + Sync,
) -> Result<LocalModelInstallOutcome, LocalModelError> {
    let entry = downloads
        .try_begin(id, DownloadKind::Install, 0)
        .map_err(|e| LocalModelError::from(StoreError::AlreadyDownloading(e.id)))?;
    let store = ModelStore::with_unloader(models_dir.to_path_buf(), unloader);
    let tracked = |bytes: u64, total: u64| {
        entry.update_progress(bytes, total);
        progress(bytes, total);
    };
    let result = store.install(id, tracked, entry.flag()).await;
    downloads.finish(id, &entry);
    match result {
        Ok(_) => {
            let info = store
                .list()
                .map_err(LocalModelError::from)?
                .into_iter()
                .find(|info| info.id == id)
                .ok_or_else(|| {
                    LocalModelError::new(
                        "not_found",
                        format!("model '{id}' is missing after install"),
                    )
                })?;
            Ok(LocalModelInstallOutcome::Installed {
                model: info_to_dto(info, config),
            })
        }
        Err(StoreError::Cancelled(cancelled_id)) => {
            Ok(LocalModelInstallOutcome::Cancelled { id: cancelled_id })
        }
        Err(err) => Err(LocalModelError::from(err)),
    }
}

/// Core URL-import routine, decoupled from Tauri state so it can be unit-tested.
///
/// Uses the shared [`DownloadsRegistry`]: starts under the
/// [`URL_IMPORT_SLOT_ID`] placeholder (rejects concurrent URL imports), then
/// re-keys to the manifest's model id as soon as it is known (rejecting a
/// concurrent install/import of that id — F2) so progress events and
/// `local_models_list` attach to the model row. `progress(id, bytes, total)`
/// receives the current id.
pub(crate) async fn run_import_url(
    url: &str,
    models_dir: &Path,
    unloader: Arc<dyn ModelUnloader>,
    downloads: &LocalModelDownloads,
    progress: impl Fn(&str, u64, u64) + Send + Sync,
) -> Result<LocalModelManifest, LocalModelError> {
    run_import_url_impl(url, true, models_dir, unloader, downloads, progress).await
}

async fn run_import_url_impl(
    url: &str,
    enforce_https: bool,
    models_dir: &Path,
    unloader: Arc<dyn ModelUnloader>,
    downloads: &LocalModelDownloads,
    progress: impl Fn(&str, u64, u64) + Send + Sync,
) -> Result<LocalModelManifest, LocalModelError> {
    let entry = downloads
        .try_begin(URL_IMPORT_SLOT_ID, DownloadKind::UrlImport, 0)
        .map_err(|e| LocalModelError::from(StoreError::AlreadyDownloading(e.id)))?;
    let current_id = Mutex::new(URL_IMPORT_SLOT_ID.to_string());
    let tracked = |bytes: u64, total: u64| {
        entry.update_progress(bytes, total);
        let id = current_id.lock().unwrap_or_else(|e| e.into_inner()).clone();
        progress(&id, bytes, total);
    };
    let on_manifest = |manifest: &LocalModelManifest| -> Result<(), StoreError> {
        downloads
            .rekey(URL_IMPORT_SLOT_ID, &manifest.id)
            .map_err(|e| StoreError::AlreadyDownloading(e.id))?;
        *current_id.lock().unwrap_or_else(|e| e.into_inner()) = manifest.id.clone();
        Ok(())
    };
    let store = ModelStore::with_unloader(models_dir.to_path_buf(), unloader);
    let result = store
        .import_url_with_https(url, enforce_https, &tracked, entry.flag(), &on_manifest)
        .await;
    let final_id = current_id.lock().unwrap_or_else(|e| e.into_inner()).clone();
    downloads.finish(&final_id, &entry);
    result.map_err(LocalModelError::from)
}

/// Verify an installed model off the async runtime: validates the id,
/// manifest, and every file's size + sha256 on disk. A failed verification
/// unloads any warm engine through `unloader` (broken/deleted model).
pub(crate) async fn run_verify(
    models_dir: PathBuf,
    id: String,
    unloader: Arc<dyn ModelUnloader>,
) -> Result<(), LocalModelError> {
    let store = ModelStore::with_unloader(models_dir, unloader);
    tokio::task::spawn_blocking(move || store.verify(&id).map_err(LocalModelError::from))
        .await
        .map_err(|e| LocalModelError::new("internal", format!("verify task failed: {e}")))?
}

// =============================================================================
// Commands
// =============================================================================

/// List catalog entries and installed local models, including in-flight
/// downloads (`Downloading { bytes, total }`).
#[tauri::command]
#[specta::specta]
pub fn local_models_list(
    paths: State<'_, AppPaths>,
    downloads: State<'_, LocalModelDownloads>,
    host: State<'_, Arc<LocalModelHost>>,
) -> Result<Vec<LocalModelInfo>, LocalModelError> {
    let config = load_config(paths.inner());
    let unloader: Arc<dyn ModelUnloader> = host.inner().clone();
    list_models(paths.inner(), &config, downloads.inner(), unloader.as_ref())
}

/// Download and install a catalog model. Emits `local-model-progress`.
/// Cancellation is returned as `cancelled`, not as an error.
#[tauri::command]
#[specta::specta]
pub async fn local_model_install(
    id: String,
    app: AppHandle,
    paths: State<'_, AppPaths>,
    downloads: State<'_, LocalModelDownloads>,
    host: State<'_, Arc<LocalModelHost>>,
) -> Result<LocalModelInstallOutcome, LocalModelError> {
    let dir = models_dir(paths.inner());
    let unloader: Arc<dyn ModelUnloader> = host.inner().clone();
    let config = load_config(paths.inner());
    let emit = progress_emitter(app, id.clone());
    run_install(&dir, unloader, &id, &config, downloads.inner(), emit).await
}

/// Request cancellation of an in-flight install. No-op when nothing is
/// installing for `id`.
#[tauri::command]
#[specta::specta]
pub fn local_model_install_cancel(
    id: String,
    downloads: State<'_, LocalModelDownloads>,
) -> Result<(), LocalModelError> {
    downloads.cancel(&id);
    Ok(())
}

/// Core catalog refresh routine, decoupled from Tauri state so it can be
/// unit-tested with a mock HTTP server.
///
/// Fetches the remote catalog, verifies the pinned SHA-256, validates it and
/// writes `<config_dir>/catalog.remote.json` atomically, then returns the
/// refreshed model list. `enforce_https` is always `true` for the command.
pub(crate) async fn run_catalog_refresh(
    paths: &AppPaths,
    downloads: &LocalModelDownloads,
    unloader: &dyn ModelUnloader,
    url: &str,
    sha256_pin: &str,
    enforce_https: bool,
) -> Result<CatalogRefreshResult, LocalModelError> {
    refresh_catalog_from(url, sha256_pin, paths.config_dir(), enforce_https)
        .await
        .map_err(LocalModelError::from)?;
    let config = load_config(paths);
    let models = list_models(paths, &config, downloads, unloader)?;
    let updates_available = models.iter().filter(|m| m.update_available).count() as u32;
    Ok(CatalogRefreshResult {
        models,
        updates_available,
    })
}

/// Fetch, verify and cache the pinned remote model catalog, then return the
/// refreshed local-model list (including `update_available` flags).
#[tauri::command]
#[specta::specta]
pub async fn local_catalog_refresh(
    paths: State<'_, AppPaths>,
    downloads: State<'_, LocalModelDownloads>,
    host: State<'_, Arc<LocalModelHost>>,
) -> Result<CatalogRefreshResult, LocalModelError> {
    let unloader: Arc<dyn ModelUnloader> = host.inner().clone();
    run_catalog_refresh(
        paths.inner(),
        downloads.inner(),
        unloader.as_ref(),
        REMOTE_CATALOG_URL,
        REMOTE_CATALOG_SHA256,
        true,
    )
    .await
}

/// Verify an installed model's manifest and files (size + sha256) on disk.
#[tauri::command]
#[specta::specta]
pub async fn local_model_verify(
    id: String,
    paths: State<'_, AppPaths>,
    host: State<'_, Arc<LocalModelHost>>,
) -> Result<(), LocalModelError> {
    let unloader: Arc<dyn ModelUnloader> = host.inner().clone();
    run_verify(models_dir(paths.inner()), id, unloader).await
}

/// Import a model from a local folder or an https manifest URL.
#[tauri::command]
#[specta::specta]
pub async fn local_model_import(
    source: String,
    app: AppHandle,
    paths: State<'_, AppPaths>,
    host: State<'_, Arc<LocalModelHost>>,
    downloads: State<'_, LocalModelDownloads>,
) -> Result<LocalModelInfo, LocalModelError> {
    let dir = models_dir(paths.inner());
    let unloader: Arc<dyn ModelUnloader> = host.inner().clone();
    let manifest = match classify_import_source(&source)? {
        ImportSource::Url(url) => {
            let emit = dynamic_progress_emitter(app);
            run_import_url(
                &url,
                &dir,
                unloader,
                downloads.inner(),
                |id, bytes, total| {
                    emit(id, bytes, total);
                },
            )
            .await?
        }
        ImportSource::Folder(path) => {
            let dir_for_task = dir.clone();
            tokio::task::spawn_blocking(move || {
                let store = ModelStore::with_unloader(dir_for_task, unloader);
                store.import_folder(&path)
            })
            .await
            .map_err(|e| LocalModelError::new("internal", format!("import task failed: {e}")))?
            .map_err(LocalModelError::from)?
        }
    };
    let config = load_config(paths.inner());
    let store = ModelStore::new(dir);
    let info = store
        .list()
        .map_err(LocalModelError::from)?
        .into_iter()
        .find(|info| info.id == manifest.id)
        .ok_or_else(|| {
            LocalModelError::new(
                "not_found",
                format!("model '{}' is missing after import", manifest.id),
            )
        })?;
    Ok(info_to_dto(info, &config))
}

/// Core remove routine, decoupled from Tauri state so it can be unit-tested.
///
/// Loads config first and propagates any load error instead of falling back to
/// defaults (F5): a transient db failure must never wipe `api_key`/settings by
/// saving a default config over the user's stored one. Loading before removal
/// also means a config load failure aborts before deleting the model.
pub(crate) fn run_remove(
    paths: &AppPaths,
    id: &str,
    unloader: Arc<dyn ModelUnloader>,
) -> Result<(), LocalModelError> {
    let config_storage = ConfigSqliteStorage::new(paths.config_db());
    let mut config = config_storage.load().map_err(|e| {
        LocalModelError::new("config_error", format!("failed to load config: {e}"))
    })?;

    let store = ModelStore::with_unloader(models_dir(paths), unloader);
    store.remove(id).map_err(LocalModelError::from)?;

    if config.active_provider == "local" && config.local_backend == id {
        config.active_provider = "groq".to_string();
        config_storage.save(&config).map_err(|e| {
            LocalModelError::new("config_error", format!("failed to save config: {e}"))
        })?;
    }
    Ok(())
}

/// Remove a model directory. If the removed model was the active local
/// backend, config is reset to the cloud (`groq`) provider.
#[tauri::command]
#[specta::specta]
pub fn local_model_remove(
    id: String,
    app: AppHandle,
    paths: State<'_, AppPaths>,
    host: State<'_, Arc<LocalModelHost>>,
) -> Result<(), LocalModelError> {
    let unloader: Arc<dyn ModelUnloader> = host.inner().clone();
    let result = run_remove(paths.inner(), &id, unloader);
    if result.is_ok() {
        let _ = app.emit("config-changed", ());
    }
    result
}

/// Core set-active routine, decoupled from Tauri state so it can be
/// unit-tested. Propagates config load errors instead of defaulting (F5).
///
/// Integrity is re-verified (manifest + every file's size/sha256 on a blocking
/// thread) *before* touching config: activating a tampered/broken model is
/// refused with a readable error and the stored config stays unchanged (F8).
pub(crate) async fn run_set_active(
    paths: &AppPaths,
    id: &str,
    unloader: Arc<dyn ModelUnloader>,
) -> Result<(), LocalModelError> {
    let store = ModelStore::new(models_dir(paths));
    let models = store.list().map_err(LocalModelError::from)?;
    let model = models
        .iter()
        .find(|info| info.id == id)
        .ok_or_else(|| LocalModelError::new("not_found", format!("unknown model: {id}")))?;
    if !matches!(model.status, ModelStatus::Installed { .. }) {
        return Err(LocalModelError::new(
            "not_installed",
            format!("model '{id}' is not installed"),
        ));
    }

    // A 1 GB model takes a couple of seconds to hash: keep it off the async
    // runtime with spawn_blocking. A failed verify aborts before any config
    // read/save, so the previously active backend is left untouched.
    run_verify(models_dir(paths), id.to_string(), unloader.clone())
        .await
        .map_err(|err| {
            LocalModelError::new(
                err.code,
                format!(
                    "cannot activate model '{id}': verification failed: {}",
                    err.message
                ),
            )
        })?;

    let config_storage = ConfigSqliteStorage::new(paths.config_db());
    let mut config = config_storage.load().map_err(|e| {
        LocalModelError::new("config_error", format!("failed to load config: {e}"))
    })?;

    // Drop the previously warmed engine before switching so its memory and
    // files are released; best-effort (an in-flight transcription keeps its
    // own clone and the host slot is replaced by the new model).
    if let Some(loaded) = unloader.active_id() {
        if loaded != id {
            let _ = unloader.unload_if(&loaded);
        }
    }

    config.local_backend = id.to_string();
    config.active_provider = "local".to_string();
    config_storage.save(&config).map_err(|e| {
        LocalModelError::new("config_error", format!("failed to save config: {e}"))
    })?;
    Ok(())
}

/// Make an installed model the active local backend (verifies integrity first).
#[tauri::command]
#[specta::specta]
pub async fn local_model_set_active(
    id: String,
    app: AppHandle,
    paths: State<'_, AppPaths>,
    host: State<'_, Arc<LocalModelHost>>,
) -> Result<(), LocalModelError> {
    let unloader: Arc<dyn ModelUnloader> = host.inner().clone();
    let result = run_set_active(paths.inner(), &id, unloader).await;
    if result.is_ok() {
        let _ = app.emit("config-changed", ());
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transcription::NoopUnloader;

    fn temp_paths() -> (tempfile::TempDir, AppPaths) {
        let dir = tempfile::TempDir::new().unwrap();
        let paths = AppPaths::from_config_dir(dir.path().to_path_buf());
        (dir, paths)
    }

    #[test]
    fn list_models_reports_catalog_entries_and_marks_active() {
        let (_dir, paths) = temp_paths();
        let config = AppConfig {
            active_provider: "local".to_string(),
            local_backend: "gigaam-v4-rnnt-int8".to_string(),
            ..Default::default()
        };

        let models = list_models(&paths, &config, &LocalModelDownloads::default(), &NoopUnloader).unwrap();
        let gigaam = models
            .iter()
            .find(|m| m.id == "gigaam-v4-rnnt-int8")
            .expect("catalog entry present even when not installed");
        assert_eq!(gigaam.status, LocalModelStatus::NotInstalled);
        assert!(gigaam.is_active);
        assert!(gigaam.is_builtin);
        assert!(!gigaam.languages.is_empty());
        assert!(!gigaam.capabilities.translate);

        let whisper = models
            .iter()
            .find(|m| m.id == "whisper-large-v3-turbo-int8")
            .expect("whisper catalog entry present");
        assert!(!whisper.is_active);
        assert!(whisper.capabilities.translate);
    }

    #[test]
    fn list_models_ignores_active_flag_when_provider_is_cloud() {
        let (_dir, paths) = temp_paths();
        let config = AppConfig::default();
        assert_ne!(config.active_provider, "local");
        let models = list_models(&paths, &config, &LocalModelDownloads::default(), &NoopUnloader).unwrap();
        assert!(models.iter().all(|m| !m.is_active));
    }

    #[test]
    fn list_models_includes_imported_folder_as_installed() {
        let (dir, paths) = temp_paths();
        let src = dir.path().join("my-whisper");
        std::fs::create_dir_all(&src).unwrap();
        std::fs::write(src.join("tiny-encoder.onnx"), b"encoder-bytes").unwrap();
        std::fs::write(src.join("tiny-decoder.onnx"), b"decoder-bytes").unwrap();
        std::fs::write(src.join("tiny-tokens.txt"), b"a\nb\n").unwrap();
        ModelStore::new(models_dir(&paths))
            .import_folder(&src)
            .unwrap();

        let models = list_models(
            &paths,
            &AppConfig::default(),
            &LocalModelDownloads::default(),
            &NoopUnloader,
        )
        .unwrap();
        let imported = models
            .iter()
            .find(|m| m.id == "my-whisper")
            .expect("imported model listed");
        assert!(!imported.is_builtin);
        assert!(!imported.in_catalog);
        assert!(matches!(
            imported.status,
            LocalModelStatus::Installed { verified: true, .. }
        ));
        assert!(imported.capabilities.translate);
    }

    #[test]
    fn test_local_models_import_errors_use_specific_codes() {
        let (dir, paths) = temp_paths();
        let store = ModelStore::new(models_dir(&paths));

        let missing = dir.path().join("does-not-exist");
        let err = LocalModelError::from(store.import_folder(&missing).unwrap_err());
        assert_eq!(err.code, "path_not_found");
        assert!(!err.message.contains("/does-not-exist"), "path leaked: {}", err.message);

        let not_dir = dir.path().join("plain.txt");
        std::fs::write(&not_dir, b"x").unwrap();
        let err = LocalModelError::from(store.import_folder(&not_dir).unwrap_err());
        assert_eq!(err.code, "not_a_directory");

        // A folder whose auto-detected id matches a built-in catalog id is
        // rejected with a dedicated code (not a generic disk/id collision).
        let src = dir.path().join("gigaam-v4-rnnt-int8");
        std::fs::create_dir_all(&src).unwrap();
        for (name, bytes) in [
            ("encoder.int8.onnx", b"e".as_slice()),
            ("decoder.onnx", b"d".as_slice()),
            ("joiner.onnx", b"j".as_slice()),
            ("tokens.txt", b"t".as_slice()),
        ] {
            std::fs::write(src.join(name), bytes).unwrap();
        }
        let err = LocalModelError::from(store.import_folder(&src).unwrap_err());
        assert_eq!(err.code, "catalog_id_reserved");

        let err = LocalModelError::from(CatalogError::NotConfigured);
        assert_eq!(err.code, "catalog_not_configured");
    }

    #[test]
    fn test_error_local_model_message_sanitizes_absolute_paths() {
        let err = LocalModelError::new(
            "io",
            "failed to read /Users/alice/.config/voxis/models/foo/manifest.json",
        );
        assert_eq!(err.code, "io");
        assert!(!err.message.contains("/Users/alice"));
        assert!(err.message.contains("[path]"));
    }

    #[test]
    fn classify_import_source_accepts_https_and_paths_but_rejects_http() {
        assert_eq!(
            classify_import_source("  https://example.com/manifest.json ").unwrap(),
            ImportSource::Url("https://example.com/manifest.json".to_string())
        );
        assert_eq!(
            classify_import_source("/tmp/my-model").unwrap(),
            ImportSource::Folder(PathBuf::from("/tmp/my-model"))
        );
        let err = classify_import_source("http://example.com/manifest.json").unwrap_err();
        assert_eq!(err.code, "insecure_url");
        assert!(err.message.contains("https required"), "unexpected: {}", err.message);
        let err = classify_import_source("   ").unwrap_err();
        assert_eq!(err.code, "invalid_input");
    }

    #[test]
    fn download_state_marks_active_flag_tracks_progress_and_releases_after_finish() {
        let downloads = LocalModelDownloads::default();
        let entry = downloads
            .try_begin("demo", DownloadKind::Install, 0)
            .unwrap();
        assert!(!entry.is_cancelled());
        assert_eq!(entry.bytes(), 0);
        assert_eq!(entry.total(), 0);
        // A second concurrent install of the same id is rejected.
        assert!(downloads
            .try_begin("demo", DownloadKind::Install, 0)
            .is_err());

        entry.update_progress(42, 100);
        assert_eq!(
            downloads.snapshot(),
            vec![voxis_core::transcription::local::DownloadInfo {
                id: "demo".to_string(),
                bytes: 42,
                total: 100,
                kind: DownloadKind::Install,
            }]
        );

        assert!(downloads.cancel("demo"));
        assert!(entry.is_cancelled());

        downloads.finish("demo", &entry);
        assert!(downloads.snapshot().is_empty());
        // After finishing the id can be installed again, starting uncancelled.
        let fresh = downloads
            .try_begin("demo", DownloadKind::Install, 0)
            .unwrap();
        assert!(!fresh.is_cancelled());
        downloads.finish("demo", &fresh);
    }

    #[tokio::test]
    async fn run_install_with_pre_cancelled_flag_returns_cancelled_outcome() {
        let (dir, _paths) = temp_paths();
        let models_dir = dir.path().join("models");
        let downloads = LocalModelDownloads::default();
        // Request cancellation as soon as the store reports the initial
        // progress tick (before any HTTP request is issued).
        let outcome = run_install(
            &models_dir,
            Arc::new(NoopUnloader),
            "gigaam-v4-rnnt-int8",
            &AppConfig::default(),
            &downloads,
            |bytes, total| {
                if bytes == 0 {
                    downloads.cancel("gigaam-v4-rnnt-int8");
                }
                let _ = total;
            },
        )
        .await
        .unwrap();
        assert_eq!(
            outcome,
            LocalModelInstallOutcome::Cancelled {
                id: "gigaam-v4-rnnt-int8".to_string(),
            }
        );
        assert!(!models_dir.join("gigaam-v4-rnnt-int8").exists());
        assert!(!models_dir.join("gigaam-v4-rnnt-int8.tmp").exists());
        // The download slot is released after cancellation.
        assert!(downloads.snapshot().is_empty());
        let fresh = downloads
            .try_begin("gigaam-v4-rnnt-int8", DownloadKind::Install, 0)
            .unwrap();
        downloads.finish("gigaam-v4-rnnt-int8", &fresh);
    }

    #[tokio::test]
    async fn list_models_reports_downloading_while_install_in_progress() {
        let (_dir, paths) = temp_paths();
        let config = AppConfig::default();
        let downloads = LocalModelDownloads::default();
        let observed: Mutex<Option<Vec<LocalModelInfo>>> = Mutex::new(None);
        let outcome = run_install(
            &models_dir(&paths),
            Arc::new(NoopUnloader),
            "gigaam-v4-rnnt-int8",
            &config,
            &downloads,
            |bytes, total| {
                if bytes == 0 {
                    assert!(total > 0, "catalog total should be reported");
                    *observed.lock().unwrap() =
                        Some(list_models(&paths, &config, &downloads, &NoopUnloader).unwrap());
                    // Stop before any HTTP request is issued.
                    downloads.cancel("gigaam-v4-rnnt-int8");
                }
            },
        )
        .await
        .unwrap();
        assert_eq!(
            outcome,
            LocalModelInstallOutcome::Cancelled {
                id: "gigaam-v4-rnnt-int8".to_string(),
            }
        );

        let models = observed.lock().unwrap().take().unwrap();
        let gigaam = models
            .iter()
            .find(|m| m.id == "gigaam-v4-rnnt-int8")
            .unwrap();
        assert!(
            matches!(
                gigaam.status,
                LocalModelStatus::Downloading { bytes: 0, total } if total > 0
            ),
            "unexpected status: {:?}",
            gigaam.status
        );

        // After cancellation the overlay is gone.
        let after = list_models(&paths, &config, &downloads, &NoopUnloader).unwrap();
        let gigaam_after = after
            .iter()
            .find(|m| m.id == "gigaam-v4-rnnt-int8")
            .unwrap();
        assert_eq!(gigaam_after.status, LocalModelStatus::NotInstalled);
    }

    #[tokio::test]
    async fn run_install_unknown_id_returns_not_found_error() {
        let (dir, _paths) = temp_paths();
        let downloads = LocalModelDownloads::default();
        let err = run_install(
            &dir.path().join("models"),
            Arc::new(NoopUnloader),
            "does-not-exist",
            &AppConfig::default(),
            &downloads,
            |_bytes, _total| {},
        )
        .await
        .unwrap_err();
        assert_eq!(err.code, "not_found");
        assert!(err.message.contains("not found"), "unexpected: {}", err.message);
    }

    #[tokio::test]
    async fn run_verify_accepts_installed_model_and_reports_tampered_file() {
        let (dir, paths) = temp_paths();
        let models_dir = models_dir(&paths);
        let src = dir.path().join("my-verify");
        std::fs::create_dir_all(&src).unwrap();
        std::fs::write(src.join("tiny-encoder.onnx"), b"encoder-bytes").unwrap();
        std::fs::write(src.join("tiny-decoder.onnx"), b"decoder-bytes").unwrap();
        std::fs::write(src.join("tiny-tokens.txt"), b"a\nb\n").unwrap();
        ModelStore::new(models_dir.clone())
            .import_folder(&src)
            .unwrap();

        run_verify(models_dir.clone(), "my-verify".to_string(), Arc::new(NoopUnloader))
            .await
            .unwrap();

        // Same size, different content: sha256 mismatch reported with file name.
        std::fs::write(
            models_dir.join("my-verify/tiny-encoder.onnx"),
            b"tampered-byte",
        )
        .unwrap();
        let err = run_verify(models_dir.clone(), "my-verify".to_string(), Arc::new(NoopUnloader))
            .await
            .unwrap_err();
        assert_eq!(err.code, "sha_mismatch");
        assert!(
            err.message.contains("tiny-encoder.onnx"),
            "unexpected: {}",
            err.message
        );

        let missing = run_verify(models_dir, "no-such-model".to_string(), Arc::new(NoopUnloader))
            .await
            .unwrap_err();
        assert_eq!(missing.code, "not_found");
        assert!(
            missing.message.contains("not found"),
            "unexpected: {}",
            missing.message
        );
    }

    fn install_importable_model(paths: &AppPaths, name: &str) {
        let src_root = tempfile::TempDir::new().unwrap();
        let src = src_root.path().join(name);
        std::fs::create_dir_all(&src).unwrap();
        std::fs::write(src.join("tiny-encoder.onnx"), b"encoder-bytes").unwrap();
        std::fs::write(src.join("tiny-decoder.onnx"), b"decoder-bytes").unwrap();
        std::fs::write(src.join("tiny-tokens.txt"), b"a\nb\n").unwrap();
        ModelStore::new(models_dir(paths))
            .import_folder(&src)
            .unwrap();
    }

    fn cloud_config_with_secret_fields() -> AppConfig {
        AppConfig {
            api_key: "secret-groq-key".to_string(),
            cloud_provider: "openai".to_string(),
            model: "whisper-large-v3".to_string(),
            api_url_override: Some(
                "https://self-hosted.example/v1/audio/transcriptions".to_string(),
            ),
            active_provider: "groq".to_string(),
            ..AppConfig::default()
        }
    }

    fn assert_cloud_fields_preserved(loaded: &AppConfig, expected: &AppConfig) {
        assert_eq!(loaded.api_key, expected.api_key);
        assert_eq!(loaded.cloud_provider, expected.cloud_provider);
        assert_eq!(loaded.model, expected.model);
        assert_eq!(loaded.api_url_override, expected.api_url_override);
    }

    #[tokio::test]
    async fn set_active_preserves_cloud_config_fields() {
        let (_dir, paths) = temp_paths();
        install_importable_model(&paths, "preserve-model");
        let storage = ConfigSqliteStorage::new(paths.config_db());
        let original = cloud_config_with_secret_fields();
        storage.save(&original).unwrap();

        run_set_active(&paths, "preserve-model", Arc::new(NoopUnloader)).await.unwrap();

        let loaded = storage.load().unwrap();
        assert_eq!(loaded.active_provider, "local");
        assert_eq!(loaded.local_backend, "preserve-model");
        assert_cloud_fields_preserved(&loaded, &original);
    }

    #[tokio::test]
    async fn remove_active_model_preserves_cloud_config_fields() {
        let (_dir, paths) = temp_paths();
        install_importable_model(&paths, "remove-model");
        let storage = ConfigSqliteStorage::new(paths.config_db());
        let original = cloud_config_with_secret_fields();
        storage.save(&original).unwrap();
        run_set_active(&paths, "remove-model", Arc::new(NoopUnloader)).await.unwrap();
        assert_eq!(storage.load().unwrap().active_provider, "local");

        run_remove(&paths, "remove-model", Arc::new(NoopUnloader)).unwrap();

        assert!(!models_dir(&paths).join("remove-model").exists());
        let loaded = storage.load().unwrap();
        assert_eq!(loaded.active_provider, "groq");
        assert_cloud_fields_preserved(&loaded, &original);
    }

    #[tokio::test]
    async fn set_active_propagates_config_load_error() {
        let (_dir, paths) = temp_paths();
        install_importable_model(&paths, "load-error-model");
        // Corrupt config.db so load() errors instead of defaulting + saving.
        std::fs::write(paths.config_db(), b"not a sqlite database").unwrap();

        let err = run_set_active(&paths, "load-error-model", Arc::new(NoopUnloader)).await.unwrap_err();
        assert_eq!(err.code, "config_error");
        assert!(
            err.message.contains("failed to load config"),
            "unexpected: {}",
            err.message
        );
        assert!(models_dir(&paths).join("load-error-model").exists());
    }

    #[tokio::test]
    async fn set_active_verifies_and_rejects_tampered_model_without_changing_config() {
        let (_dir, paths) = temp_paths();
        install_importable_model(&paths, "tampered-model");
        let storage = ConfigSqliteStorage::new(paths.config_db());
        let original = cloud_config_with_secret_fields();
        storage.save(&original).unwrap();

        // Same-size tamper: list() status stays Installed, but the full
        // verify (sha256) in set_active must reject it.
        let encoder = models_dir(&paths).join("tampered-model/tiny-encoder.onnx");
        assert_eq!(std::fs::metadata(&encoder).unwrap().len(), b"encoder-bytes".len() as u64);
        std::fs::write(&encoder, b"tampered-byte").unwrap();

        let err = run_set_active(&paths, "tampered-model", Arc::new(NoopUnloader)).await.unwrap_err();
        assert_eq!(err.code, "sha_mismatch");
        assert!(
            err.message.contains("verification failed"),
            "unexpected: {}",
            err.message
        );
        assert!(
            err.message.contains("tiny-encoder.onnx"),
            "unexpected: {}",
            err.message
        );

        let loaded = storage.load().unwrap();
        assert_eq!(loaded.active_provider, original.active_provider);
        assert_eq!(loaded.local_backend, original.local_backend);
        assert_eq!(loaded.api_key, original.api_key);
    }

    #[tokio::test]
    async fn set_active_rejects_missing_and_unknown_models() {
        let (_dir, paths) = temp_paths();
        let storage = ConfigSqliteStorage::new(paths.config_db());
        let original = cloud_config_with_secret_fields();
        storage.save(&original).unwrap();

        // Catalog model that is not installed.
        let err = run_set_active(&paths, "gigaam-v4-rnnt-int8", Arc::new(NoopUnloader))
            .await
            .unwrap_err();
        assert_eq!(err.code, "not_installed");
        assert!(
            err.message.contains("not installed"),
            "unexpected: {}",
            err.message
        );

        // Unknown id.
        let err = run_set_active(&paths, "no-such-model", Arc::new(NoopUnloader)).await.unwrap_err();
        assert_eq!(err.code, "not_found");
        assert!(
            err.message.contains("unknown model"),
            "unexpected: {}",
            err.message
        );

        let loaded = storage.load().unwrap();
        assert_eq!(loaded.active_provider, original.active_provider);
        assert_eq!(loaded.local_backend, original.local_backend);
    }

    fn url_import_manifest_json(id: &str, body: &[u8], file_url: &str) -> String {
        use sha2::{Digest, Sha256};
        use std::collections::BTreeMap;
        use voxis_core::transcription::local::{ModelCapabilities, ModelFile, RuntimeConfig};
        let mut hasher = Sha256::new();
        hasher.update(body);
        let sha = hasher
            .finalize()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>();
        let manifest = LocalModelManifest {
            schema: 1,
            id: id.to_string(),
            name: format!("Import {id}"),
            version: "1".to_string(),
            license: "MIT".to_string(),
            engine: "sherpa-onnx".to_string(),
            architecture: "nemo_transducer".to_string(),
            languages: vec!["en".to_string()],
            capabilities: ModelCapabilities { translate: false },
            files: vec![ModelFile {
                path: "encoder.onnx".to_string(),
                size: body.len() as u64,
                sha256: sha,
                url: Some(file_url.to_string()),
            }],
            config: BTreeMap::from([("encoder".to_string(), "encoder.onnx".to_string())]),
            runtime: RuntimeConfig::default(),
        };
        serde_json::to_string(&manifest).unwrap()
    }

    fn empty_url_import_manifest_json(id: &str) -> String {
        use std::collections::BTreeMap;
        use voxis_core::transcription::local::{ModelCapabilities, RuntimeConfig};
        let manifest = LocalModelManifest {
            schema: 1,
            id: id.to_string(),
            name: format!("Import {id}"),
            version: "1".to_string(),
            license: "MIT".to_string(),
            engine: "sherpa-onnx".to_string(),
            architecture: "nemo_transducer".to_string(),
            languages: vec!["en".to_string()],
            capabilities: ModelCapabilities { translate: false },
            files: Vec::new(),
            config: BTreeMap::new(),
            runtime: RuntimeConfig::default(),
        };
        serde_json::to_string(&manifest).unwrap()
    }

    #[tokio::test]
    async fn run_import_url_reports_progress_under_manifest_id_and_releases_slot() {
        let mut server = mockito::Server::new_async().await;
        let manifest_json = empty_url_import_manifest_json("import-by-url");
        let _manifest_mock = server
            .mock("GET", "/manifest.json")
            .with_status(200)
            .with_body(manifest_json)
            .create_async()
            .await;
        let url = format!("{}/manifest.json", server.url());

        let dir = tempfile::tempdir().unwrap();
        let models_dir = dir.path().join("models");
        let downloads = LocalModelDownloads::default();
        let seen = Mutex::new(Vec::new());
        let manifest = run_import_url_impl(
            &url,
            false,
            &models_dir,
            Arc::new(NoopUnloader),
            &downloads,
            |id, bytes, total| {
                seen.lock().unwrap().push((id.to_string(), bytes, total));
            },
        )
        .await
        .unwrap();
        assert_eq!(manifest.id, "import-by-url");
        assert!(models_dir
            .join("import-by-url")
            .join("manifest.json")
            .is_file());
        let events = seen.into_inner().unwrap();
        assert!(
            events.iter().any(|(id, _, _)| id == "import-by-url"),
            "expected progress under the manifest id, got {events:?}"
        );
        assert!(!events.iter().any(|(id, _, _)| id == "url-import"));
        assert!(downloads.snapshot().is_empty());
    }

    #[tokio::test]
    async fn run_import_url_cancel_by_manifest_id_returns_cancelled_and_releases_slot() {
        let body = b"cancel-url-import".to_vec();
        let mut server = mockito::Server::new_async().await;
        // The manifest is valid (https file URL) but cancellation fires on
        // the initial progress tick, before any file request is issued.
        let manifest_json =
            url_import_manifest_json("cancel-by-url", &body, "https://example.com/encoder.onnx");
        let _manifest_mock = server
            .mock("GET", "/manifest.json")
            .with_status(200)
            .with_body(manifest_json)
            .create_async()
            .await;
        let url = format!("{}/manifest.json", server.url());

        let dir = tempfile::tempdir().unwrap();
        let models_dir = dir.path().join("models");
        let downloads = LocalModelDownloads::default();
        let cancel = |id: &str, bytes: u64, total: u64| {
            if id == "cancel-by-url" && bytes == 0 && total > 0 {
                assert!(downloads.cancel(id), "slot must be re-keyed to the id");
            }
        };
        let err = run_import_url_impl(
            &url,
            false,
            &models_dir,
            Arc::new(NoopUnloader),
            &downloads,
            cancel,
        )
        .await
        .unwrap_err();
        assert_eq!(err.code, "cancelled");
        assert!(err.message.contains("cancelled"), "unexpected: {}", err.message);
        assert!(!models_dir.join("cancel-by-url").exists());
        assert!(!models_dir.join("cancel-by-url.tmp").exists());
        assert!(downloads.snapshot().is_empty());
    }

    #[tokio::test]
    async fn run_import_url_rejects_duplicate_id_and_concurrent_url_import() {
        let body = b"dup-url-import".to_vec();
        let mut server = mockito::Server::new_async().await;
        let manifest_json =
            url_import_manifest_json("dup-url-model", &body, "https://example.com/encoder.onnx");
        let _manifest_mock = server
            .mock("GET", "/manifest.json")
            .with_status(200)
            .with_body(manifest_json)
            .create_async()
            .await;
        let url = format!("{}/manifest.json", server.url());

        // (a) A model id already downloading (e.g. catalog install) blocks the
        // URL import once the manifest id is known (F2), leaving the existing
        // slot untouched and releasing the placeholder.
        let dir = tempfile::tempdir().unwrap();
        let models_dir = dir.path().join("models");
        let downloads = LocalModelDownloads::default();
        let existing = downloads
            .try_begin("dup-url-model", DownloadKind::Install, 1)
            .unwrap();
        let err = run_import_url_impl(
            &url,
            false,
            &models_dir,
            Arc::new(NoopUnloader),
            &downloads,
            |_, _, _| {},
        )
        .await
        .unwrap_err();
        assert_eq!(err.code, "already_downloading");
        assert!(
            err.message.contains("already being downloaded"),
            "unexpected: {}",
            err.message
        );
        assert!(!models_dir.join("dup-url-model").exists());
        assert!(downloads.is_active("dup-url-model"));
        assert!(!downloads.is_active(URL_IMPORT_SLOT_ID));
        downloads.finish("dup-url-model", &existing);

        // (b) A second URL import is rejected while the placeholder is held.
        let placeholder = downloads
            .try_begin(URL_IMPORT_SLOT_ID, DownloadKind::UrlImport, 0)
            .unwrap();
        let err = run_import_url_impl(
            &url,
            false,
            &models_dir,
            Arc::new(NoopUnloader),
            &downloads,
            |_, _, _| {},
        )
        .await
        .unwrap_err();
        assert_eq!(err.code, "already_downloading");
        assert!(
            err.message.contains("already being downloaded"),
            "unexpected: {}",
            err.message
        );
        downloads.finish(URL_IMPORT_SLOT_ID, &placeholder);
        assert!(downloads.snapshot().is_empty());
    }

    #[tokio::test]
    async fn run_install_rejects_duplicate_in_flight_id() {
        let dir = tempfile::tempdir().unwrap();
        let models_dir = dir.path().join("models");
        let downloads = LocalModelDownloads::default();
        let existing = downloads
            .try_begin("gigaam-v4-rnnt-int8", DownloadKind::Install, 0)
            .unwrap();
        let err = run_install(
            &models_dir,
            Arc::new(NoopUnloader),
            "gigaam-v4-rnnt-int8",
            &AppConfig::default(),
            &downloads,
            |_, _| {},
        )
        .await
        .unwrap_err();
        assert_eq!(err.code, "already_downloading");
        assert!(
            err.message.contains("already being downloaded"),
            "unexpected: {}",
            err.message
        );
        downloads.finish("gigaam-v4-rnnt-int8", &existing);
    }

    #[test]
    fn local_model_error_converts_store_manifest_and_host_errors_with_stable_codes() {
        let err = LocalModelError::from(StoreError::NotFound("m".into()));
        assert_eq!(err.code, "not_found");
        assert!(err.message.contains("not found"), "{}", err.message);

        let err = LocalModelError::from(StoreError::ShaMismatch {
            path: "encoder.onnx".into(),
            expected: "a".into(),
            actual: "b".into(),
        });
        assert_eq!(err.code, "sha_mismatch");
        assert_eq!(err.message, StoreError::ShaMismatch {
            path: "encoder.onnx".into(),
            expected: "a".into(),
            actual: "b".into(),
        }.to_string());

        let err = LocalModelError::from(StoreError::Busy("m".into()));
        assert_eq!(err.code, "busy");
        assert!(
            err.message.contains("in use"),
            "unexpected: {}",
            err.message
        );

        let err = LocalModelError::from(StoreError::Cancelled("m".into()));
        assert_eq!(err.code, "cancelled");
        assert_eq!(err.message, "Download cancelled");

        let err = LocalModelError::from(ManifestError::UnsupportedArchitecture("ctc".into()));
        assert_eq!(err.code, "unsupported_architecture");
        assert!(err.message.contains("ctc"), "{}", err.message);

        let err = LocalModelError::from(ManifestError::InvalidId("Bad".into()));
        assert_eq!(err.code, "invalid_model_id");

        let err = LocalModelError::from(HostError::ModelNotInstalled("m".into()));
        assert_eq!(err.code, "not_installed");
        assert!(err.message.contains("not installed"), "{}", err.message);

        let err = LocalModelError::from(HostError::Busy("m".into()));
        assert_eq!(err.code, "busy");

        // Wire shape is exactly { code, message } for the frontend.
        let json = serde_json::to_value(&err).unwrap();
        assert_eq!(json["code"], "busy");
        assert!(json["message"].is_string());
    }

    #[test]
    fn remove_propagates_config_load_error_without_deleting_model() {
        let (_dir, paths) = temp_paths();
        install_importable_model(&paths, "load-error-remove");
        std::fs::write(paths.config_db(), b"not a sqlite database").unwrap();

        let err = run_remove(&paths, "load-error-remove", Arc::new(NoopUnloader)).unwrap_err();
        assert_eq!(err.code, "config_error");
        assert!(
            err.message.contains("failed to load config"),
            "unexpected: {}",
            err.message
        );
        assert!(models_dir(&paths).join("load-error-remove").exists());
    }

    #[derive(Default)]
    struct RecordingUnloader {
        unloaded: Mutex<Vec<String>>,
        active: Mutex<Option<String>>,
    }

    impl RecordingUnloader {
        fn with_active(id: &str) -> Arc<Self> {
            Arc::new(Self {
                unloaded: Mutex::new(Vec::new()),
                active: Mutex::new(Some(id.to_string())),
            })
        }

        fn take_unloaded(&self) -> Vec<String> {
            std::mem::take(&mut *self.unloaded.lock().unwrap())
        }
    }

    impl ModelUnloader for RecordingUnloader {
        fn unload_if(&self, id: &str) -> Result<(), StoreError> {
            let mut active = self.active.lock().unwrap();
            if active.as_deref() == Some(id) {
                *active = None;
            }
            drop(active);
            self.unloaded.lock().unwrap().push(id.to_string());
            Ok(())
        }

        fn active_id(&self) -> Option<String> {
            self.active.lock().unwrap().clone()
        }
    }

    #[tokio::test]
    async fn test_local_models_verify_unloads_warm_engine_on_broken_or_deleted() {
        let (_dir, paths) = temp_paths();
        install_importable_model(&paths, "warm-verify");
        let unloader = RecordingUnloader::with_active("warm-verify");

        // Healthy verify keeps the warm engine loaded.
        run_verify(
            models_dir(&paths),
            "warm-verify".to_string(),
            unloader.clone(),
        )
        .await
        .unwrap();
        assert!(unloader.take_unloaded().is_empty());

        // Broken model: a file disappears, verify fails, warm engine is dropped.
        std::fs::remove_file(models_dir(&paths).join("warm-verify/tiny-decoder.onnx")).unwrap();
        let err = run_verify(
            models_dir(&paths),
            "warm-verify".to_string(),
            unloader.clone(),
        )
        .await
        .unwrap_err();
        assert_eq!(err.code, "missing_file");
        assert!(unloader.take_unloaded().contains(&"warm-verify".to_string()));

        // Deleted model folder: verify reports not_found and drops the engine.
        std::fs::remove_dir_all(models_dir(&paths).join("warm-verify")).unwrap();
        let unloader = RecordingUnloader::with_active("warm-verify");
        let err = run_verify(
            models_dir(&paths),
            "warm-verify".to_string(),
            unloader.clone(),
        )
        .await
        .unwrap_err();
        assert_eq!(err.code, "not_found");
        assert!(unloader.take_unloaded().contains(&"warm-verify".to_string()));
    }

    #[test]
    fn test_local_models_list_unloads_warm_engine_when_model_broken_or_deleted() {
        let (_dir, paths) = temp_paths();
        install_importable_model(&paths, "healthy-list");
        install_importable_model(&paths, "broken-list");

        // A warm engine for an installed model survives listing.
        let unloader = RecordingUnloader::with_active("healthy-list");
        let models = list_models(
            &paths,
            &AppConfig::default(),
            &LocalModelDownloads::default(),
            unloader.as_ref(),
        )
        .unwrap();
        assert!(models.iter().any(|m| {
            m.id == "healthy-list" && matches!(m.status, LocalModelStatus::Installed { .. })
        }));
        assert!(!unloader.take_unloaded().contains(&"healthy-list".to_string()));

        // Broken on disk: list reports Broken and unloads the warm engine.
        std::fs::remove_file(models_dir(&paths).join("broken-list/tiny-decoder.onnx")).unwrap();
        let unloader = RecordingUnloader::with_active("broken-list");
        let models = list_models(
            &paths,
            &AppConfig::default(),
            &LocalModelDownloads::default(),
            unloader.as_ref(),
        )
        .unwrap();
        assert!(models
            .iter()
            .any(|m| m.id == "broken-list" && matches!(m.status, LocalModelStatus::Broken { .. })));
        assert!(unloader.take_unloaded().contains(&"broken-list".to_string()));

        // Deleted user model folder (no longer in the list at all): the
        // loaded engine is still invalidated through active_id().
        std::fs::remove_dir_all(models_dir(&paths).join("healthy-list")).unwrap();
        let unloader = RecordingUnloader::with_active("healthy-list");
        let _ = list_models(
            &paths,
            &AppConfig::default(),
            &LocalModelDownloads::default(),
            unloader.as_ref(),
        )
        .unwrap();
        assert!(unloader.take_unloaded().contains(&"healthy-list".to_string()));
    }

    #[tokio::test]
    async fn test_local_models_set_active_unloads_previously_warm_engine() {
        let (_dir, paths) = temp_paths();
        install_importable_model(&paths, "switch-target");

        let unloader = RecordingUnloader::with_active("previous-warm");
        run_set_active(&paths, "switch-target", unloader.clone())
            .await
            .unwrap();
        assert_eq!(unloader.take_unloaded(), vec!["previous-warm".to_string()]);
        let loaded = ConfigSqliteStorage::new(paths.config_db()).load().unwrap();
        assert_eq!(loaded.active_provider, "local");
        assert_eq!(loaded.local_backend, "switch-target");

        // Re-selecting the same warm model keeps it loaded.
        let unloader = RecordingUnloader::with_active("switch-target");
        run_set_active(&paths, "switch-target", unloader.clone())
            .await
            .unwrap();
        assert!(unloader.take_unloaded().is_empty());
    }

    fn catalog_manifest_json(id: &str, version: &str, name: &str) -> String {
        use serde_json::json;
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
                "path": "encoder.onnx",
                "size": 10u64,
                "sha256": "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
                "url": "https://example.com/encoder.onnx"
            }],
            "config": { "encoder": "encoder.onnx" }
        })
        .to_string()
    }

    fn sha256_hex(bytes: &[u8]) -> String {
        use sha2::{Digest, Sha256};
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

    #[test]
    fn list_models_merges_remote_catalog_updates_and_new_entries() {
        let (_dir, paths) = temp_paths();
        let remote = format!(
            "[{}, {}]",
            catalog_manifest_json(
                "gigaam-v4-rnnt-int8",
                "2099-01-01",
                "GigaAM remote newer"
            ),
            catalog_manifest_json("remote-only-model", "1.0", "Remote Only")
        );
        std::fs::write(
            voxis_core::transcription::local::remote_catalog_path(paths.config_dir()),
            remote,
        )
        .unwrap();

        let models = list_models(
            &paths,
            &AppConfig::default(),
            &LocalModelDownloads::default(),
            &NoopUnloader,
        )
        .unwrap();
        let gigaam = models
            .iter()
            .find(|m| m.id == "gigaam-v4-rnnt-int8")
            .unwrap();
        assert!(gigaam.is_builtin);
        assert!(gigaam.update_available);
        assert_eq!(gigaam.name, "GigaAM remote newer");

        let remote_only = models
            .iter()
            .find(|m| m.id == "remote-only-model")
            .expect("remote-only entry is listed");
        assert!(!remote_only.is_builtin);
        assert!(remote_only.in_catalog);
        assert!(!remote_only.update_available);
        assert_eq!(remote_only.status, LocalModelStatus::NotInstalled);

        let whisper = models
            .iter()
            .find(|m| m.id == "whisper-large-v3-turbo-int8")
            .unwrap();
        assert!(!whisper.update_available);
    }

    #[tokio::test]
    async fn run_catalog_refresh_fetches_verifies_and_saves_catalog() {
        let (_dir, paths) = temp_paths();
        let downloads = LocalModelDownloads::default();
        let body = format!(
            "[{}, {}]",
            catalog_manifest_json(
                "gigaam-v4-rnnt-int8",
                "2099-01-01",
                "GigaAM remote newer"
            ),
            catalog_manifest_json("remote-only-model", "1.0", "Remote Only")
        );
        let pin = sha256_hex(body.as_bytes());
        let mut server = mockito::Server::new_async().await;
        let mock = server
            .mock("GET", "/catalog.json")
            .with_status(200)
            .with_body(&body)
            .create_async()
            .await;
        let url = format!("{}/catalog.json", server.url());

        let result = run_catalog_refresh(&paths, &downloads, &NoopUnloader, &url, &pin, false)
            .await
            .unwrap();
        mock.assert_async().await;
        assert_eq!(result.updates_available, 1);
        assert!(result
            .models
            .iter()
            .any(|m| m.id == "remote-only-model" && !m.is_builtin));
        let cache = voxis_core::transcription::local::remote_catalog_path(paths.config_dir());
        assert_eq!(std::fs::read_to_string(&cache).unwrap(), body);
        assert!(!paths
            .config_dir()
            .join("catalog.remote.json.tmp")
            .exists());
    }

    #[tokio::test]
    async fn run_catalog_refresh_rejects_sha_mismatch_without_writing() {
        let (_dir, paths) = temp_paths();
        let downloads = LocalModelDownloads::default();
        let body = format!("[{}]", catalog_manifest_json("remote-only-model", "1.0", "Remote"));
        let wrong_pin = "b".repeat(64);
        let mut server = mockito::Server::new_async().await;
        let mock = server
            .mock("GET", "/catalog.json")
            .with_status(200)
            .with_body(&body)
            .create_async()
            .await;
        let url = format!("{}/catalog.json", server.url());

        let err = run_catalog_refresh(&paths, &downloads, &NoopUnloader, &url, &wrong_pin, false)
            .await
            .unwrap_err();
        mock.assert_async().await;
        assert_eq!(err.code, "catalog_sha_mismatch");
        let cache = voxis_core::transcription::local::remote_catalog_path(paths.config_dir());
        assert!(!cache.exists());
    }

    #[tokio::test]
    async fn run_catalog_refresh_reports_unavailable_when_unconfigured_or_offline() {
        let (_dir, paths) = temp_paths();
        let downloads = LocalModelDownloads::default();
        let err = run_catalog_refresh(&paths, &downloads, &NoopUnloader, "", "", true)
            .await
            .unwrap_err();
        assert_eq!(err.code, "catalog_not_configured");

        let mut server = mockito::Server::new_async().await;
        let mock = server
            .mock("GET", "/offline.json")
            .with_status(503)
            .create_async()
            .await;
        let err = run_catalog_refresh(
            &paths,
            &downloads,
            &NoopUnloader,
            &format!("{}/offline.json", server.url()),
            &"a".repeat(64),
            false,
        )
        .await
        .unwrap_err();
        mock.assert_async().await;
        assert_eq!(err.code, "catalog_unavailable");
    }
}
