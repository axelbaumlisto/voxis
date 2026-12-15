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

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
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

/// Payload of the `local-model-progress` event.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct LocalModelProgress {
    pub id: String,
    pub bytes: u64,
    pub total: u64,
}

// =============================================================================
// Per-id cancel flags (managed state)
// =============================================================================

/// Tracks in-flight installs so `local_model_install_cancel` can flip their
/// cancel flag. Registered once via `Builder::manage` in `lib.rs`.
#[derive(Default)]
pub struct LocalModelCancels {
    flags: Mutex<HashMap<String, Arc<AtomicBool>>>,
}

impl LocalModelCancels {
    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<String, Arc<AtomicBool>>> {
        self.flags.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Register a fresh cancel flag for `id`; rejects concurrent installs of
    /// the same model.
    pub fn try_begin(&self, id: &str) -> Result<Arc<AtomicBool>, String> {
        let mut flags = self.lock();
        if flags.contains_key(id) {
            return Err(format!("model '{id}' is already being downloaded"));
        }
        let flag = Arc::new(AtomicBool::new(false));
        flags.insert(id.to_string(), flag.clone());
        Ok(flag)
    }

    /// Request cancellation of an active install; a no-op when `id` is not
    /// installing.
    pub fn cancel(&self, id: &str) -> bool {
        let flags = self.lock();
        match flags.get(id) {
            Some(flag) => {
                flag.store(true, Ordering::SeqCst);
                true
            }
            None => false,
        }
    }

    fn finish(&self, id: &str, flag: &Arc<AtomicBool>) {
        let mut flags = self.lock();
        let is_ours = flags
            .get(id)
            .map(|existing| Arc::ptr_eq(existing, flag))
            .unwrap_or(false);
        if is_ours {
            flags.remove(id);
        }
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

/// List catalog + on-disk models and mark the configured active one.
pub(crate) fn list_models(
    paths: &AppPaths,
    config: &AppConfig,
) -> Result<Vec<LocalModelInfo>, String> {
    let store = ModelStore::new(models_dir(paths));
    let models = store.list().map_err(store_error)?;
    Ok(models
        .into_iter()
        .map(|info| info_to_dto(info, config))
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
pub(crate) async fn run_install(
    models_dir: &Path,
    unloader: Arc<dyn ModelUnloader>,
    id: &str,
    cancels: &LocalModelCancels,
    progress: impl Fn(u64, u64) + Send + Sync,
) -> Result<CoreLocalModelInfo, String> {
    let flag = cancels.try_begin(id)?;
    let store = ModelStore::with_unloader(models_dir.to_path_buf(), unloader);
    let result = store.install(id, progress, flag.as_ref()).await;
    cancels.finish(id, &flag);
    result.map_err(store_error)?;
    store
        .list()
        .map_err(store_error)?
        .into_iter()
        .find(|info| info.id == id)
        .ok_or_else(|| format!("model '{id}' is missing after install"))
}

// =============================================================================
// Commands
// =============================================================================

/// List catalog entries and installed local models.
#[tauri::command]
#[specta::specta]
pub fn local_models_list(paths: State<'_, AppPaths>) -> Result<Vec<LocalModelInfo>, String> {
    let config = load_config(paths.inner());
    list_models(paths.inner(), &config)
}

/// Download and install a catalog model. Emits `local-model-progress`.
#[tauri::command]
#[specta::specta]
pub async fn local_model_install(
    id: String,
    app: AppHandle,
    paths: State<'_, AppPaths>,
    cancels: State<'_, LocalModelCancels>,
    host: State<'_, Arc<LocalModelHost>>,
) -> Result<LocalModelInfo, String> {
    let dir = models_dir(paths.inner());
    let unloader: Arc<dyn ModelUnloader> = host.inner().clone();
    let emit = progress_emitter(app, id.clone());
    let info = run_install(&dir, unloader, &id, cancels.inner(), emit).await?;
    let config = load_config(paths.inner());
    Ok(info_to_dto(info, &config))
}

/// Request cancellation of an in-flight install. No-op when nothing is
/// installing for `id`.
#[tauri::command]
#[specta::specta]
pub fn local_model_install_cancel(
    id: String,
    cancels: State<'_, LocalModelCancels>,
) -> Result<(), String> {
    cancels.cancel(&id);
    Ok(())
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
    let store = ModelStore::with_unloader(models_dir(paths.inner()), unloader);
    store.remove(&id).map_err(store_error)?;

    let config_storage = ConfigSqliteStorage::new(paths.config_db());
    let mut config = config_storage.load().unwrap_or_default();
    if config.active_provider == "local" && config.local_backend == id {
        config.active_provider = "groq".to_string();
        config_storage.save(&config).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Make an installed model the active local backend.
#[tauri::command]
#[specta::specta]
pub fn local_model_set_active(
    id: String,
    paths: State<'_, AppPaths>,
) -> Result<(), String> {
    let store = ModelStore::new(models_dir(paths.inner()));
    let models = store.list().map_err(store_error)?;
    let model = models
        .iter()
        .find(|info| info.id == id)
        .ok_or_else(|| format!("unknown model: {id}"))?;
    if !matches!(model.status, ModelStatus::Installed { .. }) {
        return Err(format!("model '{id}' is not installed"));
    }

    let config_storage = ConfigSqliteStorage::new(paths.config_db());
    let mut config = config_storage.load().unwrap_or_default();
    config.local_backend = id;
    config.active_provider = "local".to_string();
    config_storage.save(&config).map_err(|e| e.to_string())?;
    Ok(())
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

        let models = list_models(&paths, &config).unwrap();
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
        let models = list_models(&paths, &config).unwrap();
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

        let models = list_models(&paths, &AppConfig::default()).unwrap();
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
    fn cancel_state_marks_active_flag_and_releases_after_finish() {
        let cancels = LocalModelCancels::default();
        let flag = cancels.try_begin("demo").unwrap();
        assert!(!flag.load(Ordering::SeqCst));
        // A second concurrent install of the same id is rejected.
        assert!(cancels.try_begin("demo").is_err());

        assert!(cancels.cancel("demo"));
        assert!(flag.load(Ordering::SeqCst));

        cancels.finish("demo", &flag);
        // After finishing the id can be installed again, starting uncancelled.
        let fresh = cancels.try_begin("demo").unwrap();
        assert!(!fresh.load(Ordering::SeqCst));
    }

    #[tokio::test]
    async fn run_install_with_pre_cancelled_flag_aborts_without_network() {
        let (dir, _paths) = temp_paths();
        let models_dir = dir.path().join("models");
        let cancels = LocalModelCancels::default();
        // Request cancellation as soon as the store reports the initial
        // progress tick (before any HTTP request is issued).
        let err = run_install(
            &models_dir,
            Arc::new(NoopUnloader),
            "gigaam-v4-rnnt-int8",
            &cancels,
            |bytes, total| {
                if bytes == 0 {
                    cancels.cancel("gigaam-v4-rnnt-int8");
                }
                let _ = total;
            },
        )
        .await
        .unwrap_err();
        assert_eq!(err, "Download cancelled");
        assert!(!models_dir.join("gigaam-v4-rnnt-int8").exists());
        assert!(!models_dir.join("gigaam-v4-rnnt-int8.tmp").exists());
        // The cancel slot is released after failure.
        assert!(cancels.try_begin("gigaam-v4-rnnt-int8").is_ok());
    }

    #[tokio::test]
    async fn run_install_unknown_id_returns_not_found_error() {
        let (dir, _paths) = temp_paths();
        let cancels = LocalModelCancels::default();
        let err = run_install(
            &dir.path().join("models"),
            Arc::new(NoopUnloader),
            "does-not-exist",
            &cancels,
            |_bytes, _total| {},
        )
        .await
        .unwrap_err();
        assert!(err.contains("not found"), "unexpected: {err}");
    }
}
