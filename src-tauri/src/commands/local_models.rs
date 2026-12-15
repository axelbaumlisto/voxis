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
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use specta::Type;
use tauri::{AppHandle, Emitter, State};

use crate::config::AppConfig;
use crate::storage::{AppPaths, ConfigSqliteStorage};
use crate::transcription::{
    LocalModelHost, LocalModelInfo as CoreLocalModelInfo, ModelStatus, ModelStore, ModelUnloader,
    StoreError,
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
    Installed { path: String, size: u64 },
    Broken { reason: String },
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

// =============================================================================
// Per-id download state (managed state)
// =============================================================================

/// Live state of one in-flight install: cancel flag plus latest progress.
#[derive(Debug)]
pub struct LocalModelDownload {
    flag: Arc<AtomicBool>,
    bytes: AtomicU64,
    total: AtomicU64,
}

impl LocalModelDownload {
    /// Cancel flag passed to [`ModelStore::install`].
    pub fn flag(&self) -> &AtomicBool {
        self.flag.as_ref()
    }

    pub fn is_cancelled(&self) -> bool {
        self.flag.load(Ordering::SeqCst)
    }

    pub fn bytes(&self) -> u64 {
        self.bytes.load(Ordering::SeqCst)
    }

    pub fn total(&self) -> u64 {
        self.total.load(Ordering::SeqCst)
    }

    fn update_progress(&self, bytes: u64, total: u64) {
        self.bytes.store(bytes, Ordering::SeqCst);
        self.total.store(total, Ordering::SeqCst);
    }
}

/// Tracks in-flight installs so `local_model_install_cancel` can flip their
/// cancel flag and `local_models_list` can report `Downloading` progress.
/// Registered once via `Builder::manage` in `lib.rs`.
#[derive(Default)]
pub struct LocalModelDownloads {
    entries: Mutex<HashMap<String, Arc<LocalModelDownload>>>,
}

impl LocalModelDownloads {
    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<String, Arc<LocalModelDownload>>> {
        self.entries.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Register a fresh download entry for `id`; rejects concurrent installs
    /// of the same model.
    pub fn try_begin(&self, id: &str) -> Result<Arc<LocalModelDownload>, String> {
        let mut entries = self.lock();
        if entries.contains_key(id) {
            return Err(format!("model '{id}' is already being downloaded"));
        }
        let entry = Arc::new(LocalModelDownload {
            flag: Arc::new(AtomicBool::new(false)),
            bytes: AtomicU64::new(0),
            total: AtomicU64::new(0),
        });
        entries.insert(id.to_string(), entry.clone());
        Ok(entry)
    }

    /// Request cancellation of an active install; a no-op when `id` is not
    /// installing.
    pub fn cancel(&self, id: &str) -> bool {
        let entries = self.lock();
        match entries.get(id) {
            Some(entry) => {
                entry.flag.store(true, Ordering::SeqCst);
                true
            }
            None => false,
        }
    }

    fn finish(&self, id: &str, entry: &Arc<LocalModelDownload>) {
        let mut entries = self.lock();
        let is_ours = entries
            .get(id)
            .map(|existing| Arc::ptr_eq(existing, entry))
            .unwrap_or(false);
        if is_ours {
            entries.remove(id);
        }
    }

    /// Snapshot of all in-flight downloads (sorted by id for stable output).
    pub fn list_in_progress(&self) -> Vec<LocalModelProgress> {
        let entries = self.lock();
        let mut out: Vec<LocalModelProgress> = entries
            .iter()
            .map(|(id, entry)| LocalModelProgress {
                id: id.clone(),
                bytes: entry.bytes(),
                total: entry.total(),
            })
            .collect();
        out.sort_by(|a, b| a.id.cmp(&b.id));
        out
    }
}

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

fn store_error(err: StoreError) -> String {
    match err {
        StoreError::Busy(id) => format!(
            "model '{id}' is in use; try again after the current recording finishes"
        ),
        StoreError::Cancelled(_) => "Download cancelled".to_string(),
        other => other.to_string(),
    }
}

fn status_to_dto(status: ModelStatus) -> LocalModelStatus {
    match status {
        ModelStatus::NotInstalled => LocalModelStatus::NotInstalled,
        ModelStatus::Installed { path, size } => LocalModelStatus::Installed {
            path: path.to_string_lossy().into_owned(),
            size,
        },
        ModelStatus::Broken { reason } => LocalModelStatus::Broken { reason },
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
    }
}

/// List catalog + on-disk models, mark the configured active one, and overlay
/// `Downloading { bytes, total }` for every in-flight install (takes precedence
/// over the on-disk status).
pub(crate) fn list_models(
    paths: &AppPaths,
    config: &AppConfig,
    downloads: &LocalModelDownloads,
) -> Result<Vec<LocalModelInfo>, String> {
    let store = ModelStore::new(models_dir(paths));
    let models = store.list().map_err(store_error)?;
    let in_progress: HashMap<String, (u64, u64)> = downloads
        .list_in_progress()
        .into_iter()
        .map(|p| (p.id, (p.bytes, p.total)))
        .collect();
    Ok(models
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
        .collect())
}

/// Where an import source string points.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImportSource {
    Url(String),
    Folder(PathBuf),
}

/// Classify `local_model_import` input: `https://` is a manifest URL, `http://`
/// is rejected (https required), anything else is a local folder path.
pub fn classify_import_source(source: &str) -> Result<ImportSource, String> {
    let trimmed = source.trim();
    if trimmed.is_empty() {
        return Err("enter a model folder path or an https:// manifest URL".to_string());
    }
    if trimmed.starts_with("https://") {
        return Ok(ImportSource::Url(trimmed.to_string()));
    }
    if trimmed.starts_with("http://") {
        return Err(format!("insecure URL (https required): {trimmed}"));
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
) -> Result<LocalModelInstallOutcome, String> {
    let entry = downloads.try_begin(id)?;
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
                .map_err(store_error)?
                .into_iter()
                .find(|info| info.id == id)
                .ok_or_else(|| format!("model '{id}' is missing after install"))?;
            Ok(LocalModelInstallOutcome::Installed {
                model: info_to_dto(info, config),
            })
        }
        Err(StoreError::Cancelled(cancelled_id)) => {
            Ok(LocalModelInstallOutcome::Cancelled { id: cancelled_id })
        }
        Err(err) => Err(store_error(err)),
    }
}

/// Verify an installed model off the async runtime: validates the id,
/// manifest, and every file's size + sha256 on disk.
pub(crate) async fn run_verify(models_dir: PathBuf, id: String) -> Result<(), String> {
    tokio::task::spawn_blocking(move || {
        ModelStore::new(models_dir)
            .verify(&id)
            .map_err(store_error)
    })
    .await
    .map_err(|e| format!("verify task failed: {e}"))?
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
) -> Result<Vec<LocalModelInfo>, String> {
    let config = load_config(paths.inner());
    list_models(paths.inner(), &config, downloads.inner())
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
) -> Result<LocalModelInstallOutcome, String> {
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
) -> Result<(), String> {
    downloads.cancel(&id);
    Ok(())
}

/// Verify an installed model's manifest and files (size + sha256) on disk.
#[tauri::command]
#[specta::specta]
pub async fn local_model_verify(
    id: String,
    paths: State<'_, AppPaths>,
) -> Result<(), String> {
    run_verify(models_dir(paths.inner()), id).await
}

/// Import a model from a local folder or an https manifest URL.
#[tauri::command]
#[specta::specta]
pub async fn local_model_import(
    source: String,
    paths: State<'_, AppPaths>,
    host: State<'_, Arc<LocalModelHost>>,
) -> Result<LocalModelInfo, String> {
    let dir = models_dir(paths.inner());
    let unloader: Arc<dyn ModelUnloader> = host.inner().clone();
    let manifest = match classify_import_source(&source)? {
        ImportSource::Url(url) => {
            let store = ModelStore::with_unloader(dir.clone(), unloader);
            store.import_url(&url).await.map_err(store_error)?
        }
        ImportSource::Folder(path) => {
            let dir_for_task = dir.clone();
            tokio::task::spawn_blocking(move || {
                let store = ModelStore::with_unloader(dir_for_task, unloader);
                store.import_folder(&path)
            })
            .await
            .map_err(|e| format!("import task failed: {e}"))?
            .map_err(store_error)?
        }
    };
    let config = load_config(paths.inner());
    let store = ModelStore::new(dir);
    let info = store
        .list()
        .map_err(store_error)?
        .into_iter()
        .find(|info| info.id == manifest.id)
        .ok_or_else(|| format!("model '{}' is missing after import", manifest.id))?;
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
) -> Result<(), String> {
    let config_storage = ConfigSqliteStorage::new(paths.config_db());
    let mut config = config_storage
        .load()
        .map_err(|e| format!("failed to load config: {e}"))?;

    let store = ModelStore::with_unloader(models_dir(paths), unloader);
    store.remove(id).map_err(store_error)?;

    if config.active_provider == "local" && config.local_backend == id {
        config.active_provider = "groq".to_string();
        config_storage.save(&config).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Remove a model directory. If the removed model was the active local
/// backend, config is reset to the cloud (`groq`) provider.
#[tauri::command]
#[specta::specta]
pub fn local_model_remove(
    id: String,
    paths: State<'_, AppPaths>,
    host: State<'_, Arc<LocalModelHost>>,
) -> Result<(), String> {
    let unloader: Arc<dyn ModelUnloader> = host.inner().clone();
    run_remove(paths.inner(), &id, unloader)
}

/// Core set-active routine, decoupled from Tauri state so it can be
/// unit-tested. Propagates config load errors instead of defaulting (F5).
pub(crate) fn run_set_active(paths: &AppPaths, id: &str) -> Result<(), String> {
    let store = ModelStore::new(models_dir(paths));
    let models = store.list().map_err(store_error)?;
    let model = models
        .iter()
        .find(|info| info.id == id)
        .ok_or_else(|| format!("unknown model: {id}"))?;
    if !matches!(model.status, ModelStatus::Installed { .. }) {
        return Err(format!("model '{id}' is not installed"));
    }

    let config_storage = ConfigSqliteStorage::new(paths.config_db());
    let mut config = config_storage
        .load()
        .map_err(|e| format!("failed to load config: {e}"))?;
    config.local_backend = id.to_string();
    config.active_provider = "local".to_string();
    config_storage.save(&config).map_err(|e| e.to_string())?;
    Ok(())
}

/// Make an installed model the active local backend.
#[tauri::command]
#[specta::specta]
pub fn local_model_set_active(
    id: String,
    paths: State<'_, AppPaths>,
) -> Result<(), String> {
    run_set_active(paths.inner(), &id)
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
        let mut config = AppConfig::default();
        config.active_provider = "local".to_string();
        config.local_backend = "gigaam-v4-rnnt-int8".to_string();

        let models = list_models(&paths, &config, &LocalModelDownloads::default()).unwrap();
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
        let models = list_models(&paths, &config, &LocalModelDownloads::default()).unwrap();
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

        let models = list_models(&paths, &AppConfig::default(), &LocalModelDownloads::default()).unwrap();
        let imported = models
            .iter()
            .find(|m| m.id == "my-whisper")
            .expect("imported model listed");
        assert!(!imported.is_builtin);
        assert!(matches!(
            imported.status,
            LocalModelStatus::Installed { .. }
        ));
        assert!(imported.capabilities.translate);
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
        assert!(err.contains("https required"), "unexpected: {err}");
        assert!(classify_import_source("   ").is_err());
    }

    #[test]
    fn download_state_marks_active_flag_tracks_progress_and_releases_after_finish() {
        let downloads = LocalModelDownloads::default();
        let entry = downloads.try_begin("demo").unwrap();
        assert!(!entry.is_cancelled());
        assert_eq!(entry.bytes(), 0);
        assert_eq!(entry.total(), 0);
        // A second concurrent install of the same id is rejected.
        assert!(downloads.try_begin("demo").is_err());

        entry.update_progress(42, 100);
        assert_eq!(
            downloads.list_in_progress(),
            vec![LocalModelProgress {
                id: "demo".to_string(),
                bytes: 42,
                total: 100,
            }]
        );

        assert!(downloads.cancel("demo"));
        assert!(entry.is_cancelled());

        downloads.finish("demo", &entry);
        assert!(downloads.list_in_progress().is_empty());
        // After finishing the id can be installed again, starting uncancelled.
        let fresh = downloads.try_begin("demo").unwrap();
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
        assert!(downloads.list_in_progress().is_empty());
        let fresh = downloads.try_begin("gigaam-v4-rnnt-int8").unwrap();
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
                        Some(list_models(&paths, &config, &downloads).unwrap());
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
        let after = list_models(&paths, &config, &downloads).unwrap();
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
        assert!(err.contains("not found"), "unexpected: {err}");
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

        run_verify(models_dir.clone(), "my-verify".to_string())
            .await
            .unwrap();

        // Same size, different content: sha256 mismatch reported with file name.
        std::fs::write(
            models_dir.join("my-verify/tiny-encoder.onnx"),
            b"tampered-byte",
        )
        .unwrap();
        let err = run_verify(models_dir.clone(), "my-verify".to_string())
            .await
            .unwrap_err();
        assert!(err.contains("tiny-encoder.onnx"), "unexpected: {err}");

        let missing = run_verify(models_dir, "no-such-model".to_string())
            .await
            .unwrap_err();
        assert!(missing.contains("not found"), "unexpected: {missing}");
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

    #[test]
    fn set_active_preserves_cloud_config_fields() {
        let (_dir, paths) = temp_paths();
        install_importable_model(&paths, "preserve-model");
        let storage = ConfigSqliteStorage::new(paths.config_db());
        let original = cloud_config_with_secret_fields();
        storage.save(&original).unwrap();

        run_set_active(&paths, "preserve-model").unwrap();

        let loaded = storage.load().unwrap();
        assert_eq!(loaded.active_provider, "local");
        assert_eq!(loaded.local_backend, "preserve-model");
        assert_cloud_fields_preserved(&loaded, &original);
    }

    #[test]
    fn remove_active_model_preserves_cloud_config_fields() {
        let (_dir, paths) = temp_paths();
        install_importable_model(&paths, "remove-model");
        let storage = ConfigSqliteStorage::new(paths.config_db());
        let original = cloud_config_with_secret_fields();
        storage.save(&original).unwrap();
        run_set_active(&paths, "remove-model").unwrap();
        assert_eq!(storage.load().unwrap().active_provider, "local");

        run_remove(&paths, "remove-model", Arc::new(NoopUnloader)).unwrap();

        assert!(!models_dir(&paths).join("remove-model").exists());
        let loaded = storage.load().unwrap();
        assert_eq!(loaded.active_provider, "groq");
        assert_cloud_fields_preserved(&loaded, &original);
    }

    #[test]
    fn set_active_propagates_config_load_error() {
        let (_dir, paths) = temp_paths();
        install_importable_model(&paths, "load-error-model");
        // Corrupt config.db so load() errors instead of defaulting + saving.
        std::fs::write(paths.config_db(), b"not a sqlite database").unwrap();

        let err = run_set_active(&paths, "load-error-model").unwrap_err();
        assert!(
            err.contains("failed to load config"),
            "unexpected: {err}"
        );
        assert!(models_dir(&paths).join("load-error-model").exists());
    }

    #[test]
    fn remove_propagates_config_load_error_without_deleting_model() {
        let (_dir, paths) = temp_paths();
        install_importable_model(&paths, "load-error-remove");
        std::fs::write(paths.config_db(), b"not a sqlite database").unwrap();

        let err = run_remove(&paths, "load-error-remove", Arc::new(NoopUnloader)).unwrap_err();
        assert!(
            err.contains("failed to load config"),
            "unexpected: {err}"
        );
        assert!(models_dir(&paths).join("load-error-remove").exists());
    }
}
