//! Long-lived local model host (PLAN §4.6, Task 6).
//!
//! One [`LocalModelHost`] lives for the lifetime of the app. It lazily loads
//! the engine for the requested model id into a single-slot cache and keeps
//! that engine loaded across transcriptions. Inference always runs on a
//! blocking thread (`tokio::task::spawn_blocking`) so async runtimes are not
//! stalled by multi-second ONNX inference, and the in-flight request holds its
//! own `Arc<dyn LocalAsrEngine>` after the cache mutex is released. Switching
//! the active model therefore never breaks an in-flight transcription (PLAN
//! §4.6).
//!
//! Busy semantics (PLAN §4.6): the cache slot owns one `Arc` to its engine and
//! each in-flight transcription holds another clone. [`LocalModelHost::unload_if`]
//! and [`LocalModelHost::unload`] refuse to clear a slot whose engine is still
//! referenced elsewhere (`Arc::strong_count > 1`) with [`HostError::Busy`], so
//! a store removal/reinstall sees the busy error instead of deleting files
//! that a running inference still reads. A timed-out blocking task also keeps
//! its `Arc` until it actually finishes (`spawn_blocking` is not cancelled), so
//! the slot stays busy until then. [`LocalModelHost`] implements
//! [`ModelUnloader`] so [`super::store::ModelStore::with_unloader`] can use it
//! directly.

use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use thiserror::Error;

use super::audio::TARGET_RATE;
use super::engines::{EngineError, EngineRegistry, LocalAsrEngine};
use super::manifest::LocalModelManifest;
use super::store::{ModelUnloader, StoreError};
use crate::transcription::{Capabilities, TranscribeOptions, TranscriptionResult};

const MANIFEST_FILE: &str = "manifest.json";

/// Default timeout around one local inference (PLAN §4.6: 5 minutes).
pub const LOCAL_INFER_TIMEOUT: Duration = Duration::from_secs(300);
/// Maximum accepted audio length (30 minutes at 16 kHz) before loading a model.
pub const LOCAL_MAX_AUDIO_SECS: u32 = 1800;

/// Errors returned by [`LocalModelHost`].
///
/// Provider mapping (Task 7): [`HostError::ModelNotInstalled`] becomes
/// `TranscriptionError::ModelNotInstalled`; every other variant maps to
/// `TranscriptionError::Engine`.
#[derive(Debug, Error)]
pub enum HostError {
    #[error("local model not installed: {0}")]
    ModelNotInstalled(String),
    #[error("invalid local model: {0}")]
    InvalidModel(String),
    #[error("local engine error: {0}")]
    Engine(String),
    #[error("audio too long: exceeds the local limit of 1800 seconds")]
    AudioTooLong,
    #[error("local transcription timed out")]
    Timeout,
    #[error("local inference task failed: {0}")]
    Join(String),
    #[error("model '{0}' is in use; try again after the current recording finishes")]
    Busy(String),
}

impl HostError {
    /// Stable, language-independent error code for the UI/i18n table.
    pub fn code(&self) -> &'static str {
        match self {
            HostError::ModelNotInstalled(_) => "not_installed",
            HostError::InvalidModel(_) => "invalid_model",
            HostError::Engine(_) | HostError::Join(_) => "engine",
            HostError::AudioTooLong => "audio_too_long",
            HostError::Timeout => "timeout",
            HostError::Busy(_) => "busy",
        }
    }
}

struct Loaded {
    id: String,
    engine: Arc<dyn LocalAsrEngine>,
}

/// Long-lived owner of the loaded local ASR engine session.
pub struct LocalModelHost {
    models_dir: PathBuf,
    registry: EngineRegistry,
    loaded: Mutex<Option<Loaded>>,
    timeout: Duration,
}

impl LocalModelHost {
    /// Create a host rooted at `<models_dir>` using `registry` and the default
    /// [`LOCAL_INFER_TIMEOUT`]. Production callers pass
    /// [`EngineRegistry::builtin`].
    pub fn new(models_dir: impl Into<PathBuf>, registry: EngineRegistry) -> Self {
        Self::with_timeout(models_dir, registry, LOCAL_INFER_TIMEOUT)
    }

    /// Same as [`LocalModelHost::new`] with an explicit inference timeout
    /// (used by tests to exercise the timeout path without waiting 5 minutes).
    pub fn with_timeout(
        models_dir: impl Into<PathBuf>,
        registry: EngineRegistry,
        timeout: Duration,
    ) -> Self {
        Self {
            models_dir: models_dir.into(),
            registry,
            loaded: Mutex::new(None),
            timeout,
        }
    }

    /// Root directory holding `<id>/manifest.json` model folders.
    pub fn models_dir(&self) -> &Path {
        &self.models_dir
    }

    /// Id of the engine currently held in the cache slot, if any.
    ///
    /// Note that an in-flight transcription may still hold an `Arc` to a
    /// different engine after this id changes (see module docs).
    pub fn active_id(&self) -> Option<String> {
        let guard = self.loaded.lock().unwrap_or_else(|e| e.into_inner());
        guard.as_ref().map(|loaded| loaded.id.clone())
    }

    /// Clear the cache slot when it holds `id`; a no-op (and `Ok`) when the
    /// model is not loaded or the slot holds a different id.
    ///
    /// If an in-flight transcription still holds an `Arc` to the engine
    /// (`Arc::strong_count > 1`), returns [`HostError::Busy`] and leaves the
    /// slot intact. Otherwise the slot is cleared; an engine clone already
    /// handed to a task keeps running independently, but that is exactly the
    /// case rejected above.
    pub fn unload_if(&self, id: &str) -> Result<(), HostError> {
        let mut guard = self.loaded.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(loaded) = guard.as_ref() {
            if loaded.id == id {
                if Arc::strong_count(&loaded.engine) > 1 {
                    return Err(HostError::Busy(id.to_string()));
                }
                *guard = None;
            }
        }
        Ok(())
    }

    /// Clear the cache slot unconditionally, unless its engine is still held
    /// by an in-flight transcription (returns [`HostError::Busy`] with the
    /// loaded model id and leaves the slot intact).
    pub fn unload(&self) -> Result<(), HostError> {
        let mut guard = self.loaded.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(loaded) = guard.as_ref() {
            if Arc::strong_count(&loaded.engine) > 1 {
                return Err(HostError::Busy(loaded.id.clone()));
            }
            *guard = None;
        }
        Ok(())
    }

    /// Languages and features advertised by the installed manifest for
    /// `model_id`, without loading the engine. Missing model directories
    /// surface as [`HostError::ModelNotInstalled`]; invalid ids/manifests as
    /// [`HostError::InvalidModel`].
    pub fn model_capabilities(&self, model_id: &str) -> Result<Capabilities, HostError> {
        let manifest = self.read_manifest(model_id)?;
        Ok(Capabilities {
            languages: manifest.languages.clone(),
            translate: manifest.capabilities.translate,
        })
    }

    /// Transcribe 16 kHz mono PCM with `model_id`, lazily loading (and
    /// caching) its engine.
    ///
    /// The audio duration cap ([`LOCAL_MAX_AUDIO_SECS`]) is checked before
    /// any model lookup or load. The mutex is released before inference, and
    /// the engine runs on a blocking thread. A timeout returns
    /// [`HostError::Timeout`] without cancelling the blocking task (its result
    /// is discarded); the loaded slot is left unchanged so the next call
    /// reuses the same engine.
    pub async fn transcribe(
        self: &Arc<Self>,
        model_id: &str,
        pcm16k: Vec<f32>,
        opts: TranscribeOptions,
    ) -> Result<TranscriptionResult, HostError> {
        let max_samples_per_sec = TARGET_RATE as usize;
        if pcm16k.len() / max_samples_per_sec > LOCAL_MAX_AUDIO_SECS as usize {
            return Err(HostError::AudioTooLong);
        }

        let engine = self.engine_for(model_id)?;

        // `spawn_blocking` cannot be cancelled: on timeout the closure keeps
        // running and holds its `Arc` until inference finishes (PLAN §4.6).
        let join_handle = tokio::task::spawn_blocking(move || engine.transcribe(&pcm16k, &opts));
        match tokio::time::timeout(self.timeout, join_handle).await {
            Err(_elapsed) => Err(HostError::Timeout),
            Ok(Err(join_err)) => Err(HostError::Join(join_err.to_string())),
            Ok(Ok(Err(engine_err))) => Err(HostError::Engine(engine_err.to_string())),
            Ok(Ok(Ok(result))) => Ok(result),
        }
    }

    /// Return the cached engine for `model_id`, loading it under the mutex so
    /// concurrent first calls load at most once. The mutex is never held
    /// across an `.await`.
    fn engine_for(&self, model_id: &str) -> Result<Arc<dyn LocalAsrEngine>, HostError> {
        let mut guard = self.loaded.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(loaded) = guard.as_ref() {
            if loaded.id == model_id {
                return Ok(loaded.engine.clone());
            }
        }

        let engine = self.load_engine(model_id)?;
        *guard = Some(Loaded {
            id: model_id.to_string(),
            engine: engine.clone(),
        });
        Ok(engine)
    }

    /// Validate and parse `<models_dir>/<model_id>/manifest.json`.
    fn read_manifest(&self, model_id: &str) -> Result<LocalModelManifest, HostError> {
        if !is_valid_model_id(model_id) {
            return Err(HostError::InvalidModel(format!(
                "invalid model id '{model_id}': must match ^[a-z0-9][a-z0-9._-]{{0,63}}$ and not end in '.tmp' or '.old'"
            )));
        }

        let dir = self.models_dir.join(model_id);
        let manifest_path = dir.join(MANIFEST_FILE);
        let raw = match std::fs::read_to_string(&manifest_path) {
            Ok(raw) => raw,
            Err(e) if e.kind() == ErrorKind::NotFound => {
                return Err(HostError::ModelNotInstalled(model_id.to_string()));
            }
            Err(e) => {
                return Err(HostError::InvalidModel(format!(
                    "failed to read manifest for '{model_id}': {e}"
                )));
            }
        };

        let manifest = LocalModelManifest::parse(&raw)
            .map_err(|e| HostError::InvalidModel(e.to_string()))?;
        if manifest.id != model_id {
            return Err(HostError::InvalidModel(format!(
                "manifest id '{}' does not match model directory '{model_id}'",
                manifest.id
            )));
        }
        Ok(manifest)
    }

    /// Validate `<models_dir>/<model_id>/manifest.json`, resolve it through
    /// the registry, and return the engine as an `Arc`.
    fn load_engine(&self, model_id: &str) -> Result<Arc<dyn LocalAsrEngine>, HostError> {
        let manifest = self.read_manifest(model_id)?;
        let dir = self.models_dir.join(model_id);

        let engine = self
            .registry
            .load(&manifest, &dir)
            .map_err(|e| match e {
                EngineError::InvalidManifest(reason) => HostError::InvalidModel(reason),
                EngineError::UnsupportedArchitecture(arch) => {
                    HostError::InvalidModel(format!("unsupported architecture '{arch}'"))
                }
                other => HostError::Engine(other.to_string()),
            })?;
        Ok(Arc::from(engine))
    }
}

impl ModelUnloader for LocalModelHost {
    /// Hook used by [`super::store::ModelStore`] before removing or replacing a
    /// model directory. Maps [`HostError::Busy`] to [`StoreError::Busy`]; any
    /// other host error becomes a [`StoreError::Io`] with the host message.
    fn unload_if(&self, id: &str) -> Result<(), StoreError> {
        LocalModelHost::unload_if(self, id).map_err(|err| match err {
            HostError::Busy(id) => StoreError::Busy(id),
            other => StoreError::Io(std::io::Error::other(format!(
                "failed to unload local model '{id}': {other}"
            ))),
        })
    }
}

/// Same rules as `manifest.rs`'s model id validation (kept local because that
/// helper is private and the model id is used as a directory name here).
fn is_valid_model_id(id: &str) -> bool {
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transcription::local::engines::{Builder, EngineError};
    use crate::transcription::local::store::{ModelStore, ModelUnloader, StoreError};
    use crate::transcription::{Capabilities, TranscribeOptions};
    use std::collections::HashMap;
    use std::path::Path;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::mpsc;
    use std::thread::ThreadId;
    use std::time::Instant;

    const SHA: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";

    #[derive(Clone, Default)]
    struct LoadCounter(Arc<Mutex<HashMap<String, usize>>>);

    impl LoadCounter {
        fn record(&self, id: &str) {
            *self.0.lock().unwrap().entry(id.to_string()).or_insert(0) += 1;
        }

        fn count(&self, id: &str) -> usize {
            self.0.lock().unwrap().get(id).copied().unwrap_or(0)
        }

        fn total(&self) -> usize {
            self.0.lock().unwrap().values().sum()
        }
    }

    fn manifest_json(id: &str, architecture: &str) -> String {
        serde_json::json!({
            "schema": 1,
            "id": id,
            "name": "Test Model",
            "version": "1",
            "license": "MIT",
            "engine": "sherpa-onnx",
            "architecture": architecture,
            "languages": ["ru", "en"],
            "capabilities": { "translate": false },
            "files": [
                {
                    "path": "encoder.onnx",
                    "size": 1,
                    "sha256": SHA,
                    "url": "https://example.com/encoder.onnx"
                }
            ],
            "config": { "encoder": "encoder.onnx" }
        })
        .to_string()
    }

    fn write_model_with_manifest(models_dir: &Path, id: &str, manifest: &str) {
        let dir = models_dir.join(id);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("manifest.json"), manifest).unwrap();
    }

    fn install_model(models_dir: &Path, id: &str) {
        write_model_with_manifest(models_dir, id, &manifest_json(id, "whisper"));
    }

    type FakeBehavior = dyn Fn(&str, &[f32], &TranscribeOptions) -> Result<TranscriptionResult, EngineError>
        + Send
        + Sync;

    struct FakeEngine {
        model_id: String,
        behavior: Arc<FakeBehavior>,
    }

    impl LocalAsrEngine for FakeEngine {
        fn transcribe(
            &self,
            pcm16k: &[f32],
            opts: &TranscribeOptions,
        ) -> Result<TranscriptionResult, EngineError> {
            (self.behavior)(&self.model_id, pcm16k, opts)
        }

        fn capabilities(&self) -> Capabilities {
            Capabilities {
                languages: vec!["ru".to_string(), "en".to_string()],
                translate: false,
            }
        }
    }

    fn ok_result(id: &str) -> Result<TranscriptionResult, EngineError> {
        Ok(TranscriptionResult {
            text: format!("text:{id}"),
            language: None,
            duration: None,
        })
    }

    fn fake_registry<F>(loads: LoadCounter, behavior: F) -> EngineRegistry
    where
        F: Fn(&str, &[f32], &TranscribeOptions) -> Result<TranscriptionResult, EngineError>
            + Send
            + Sync
            + 'static,
    {
        let behavior: Arc<FakeBehavior> = Arc::new(behavior);
        let builder: Builder = Arc::new(move |manifest, _dir| {
            loads.record(&manifest.id);
            Ok(Box::new(FakeEngine {
                model_id: manifest.id.clone(),
                behavior: behavior.clone(),
            }))
        });
        EngineRegistry::with([
            ("whisper".to_string(), builder.clone()),
            ("nemo_transducer".to_string(), builder),
        ])
    }

    fn host_with(models_dir: &Path, registry: EngineRegistry) -> Arc<LocalModelHost> {
        Arc::new(LocalModelHost::new(models_dir, registry))
    }

    #[test]
    fn host_error_codes_are_stable() {
        assert_eq!(
            HostError::ModelNotInstalled("m".into()).code(),
            "not_installed"
        );
        assert_eq!(HostError::InvalidModel("x".into()).code(), "invalid_model");
        assert_eq!(HostError::Engine("x".into()).code(), "engine");
        assert_eq!(HostError::Join("x".into()).code(), "engine");
        assert_eq!(HostError::AudioTooLong.code(), "audio_too_long");
        assert_eq!(HostError::Timeout.code(), "timeout");
        assert_eq!(HostError::Busy("m".into()).code(), "busy");
    }

    #[test]
    fn host_is_send_sync() {
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<LocalModelHost>();
    }

    #[test]
    fn limit_constants_match_plan() {
        assert_eq!(LOCAL_INFER_TIMEOUT, Duration::from_secs(300));
        assert_eq!(LOCAL_MAX_AUDIO_SECS, 1800);
    }

    #[tokio::test]
    async fn lazy_loads_once_and_passes_audio_and_options() {
        let dir = tempfile::tempdir().unwrap();
        install_model(dir.path(), "model-a");
        let loads = LoadCounter::default();
        let calls: Arc<Mutex<Vec<(String, usize, TranscribeOptions)>>> = Arc::default();
        let calls_for_fake = calls.clone();
        let registry = fake_registry(loads.clone(), move |id, pcm, opts| {
            calls_for_fake
                .lock()
                .unwrap()
                .push((id.to_string(), pcm.len(), opts.clone()));
            ok_result(id)
        });
        let host = host_with(dir.path(), registry);
        assert_eq!(host.active_id(), None);

        let opts = TranscribeOptions {
            language: Some("ru".to_string()),
            translate: true,
        };
        for n in [16usize, 32, 48] {
            let res = host
                .transcribe("model-a", vec![0.25; n], opts.clone())
                .await
                .unwrap();
            assert_eq!(res.text, "text:model-a");
        }
        assert_eq!(loads.count("model-a"), 1);
        assert_eq!(loads.total(), 1);
        assert_eq!(host.active_id().as_deref(), Some("model-a"));

        let calls = calls.lock().unwrap();
        assert_eq!(calls.len(), 3);
        assert_eq!(calls[0], ("model-a".to_string(), 16, opts.clone()));
        assert_eq!(calls[2], ("model-a".to_string(), 48, opts));
    }

    #[tokio::test]
    async fn switching_model_id_reloads() {
        let dir = tempfile::tempdir().unwrap();
        install_model(dir.path(), "model-a");
        install_model(dir.path(), "model-b");
        let loads = LoadCounter::default();
        let registry = fake_registry(loads.clone(), |id, _, _| ok_result(id));
        let host = host_with(dir.path(), registry);
        let opts = TranscribeOptions::default();

        let res = host
            .transcribe("model-a", vec![0.0; 8], opts.clone())
            .await
            .unwrap();
        assert_eq!(res.text, "text:model-a");
        let res = host
            .transcribe("model-a", vec![0.0; 8], opts.clone())
            .await
            .unwrap();
        assert_eq!(res.text, "text:model-a");
        assert_eq!(loads.count("model-a"), 1);

        let res = host
            .transcribe("model-b", vec![0.0; 8], opts.clone())
            .await
            .unwrap();
        assert_eq!(res.text, "text:model-b");
        let res = host
            .transcribe("model-b", vec![0.0; 8], opts.clone())
            .await
            .unwrap();
        assert_eq!(res.text, "text:model-b");
        assert_eq!(loads.count("model-a"), 1);
        assert_eq!(loads.count("model-b"), 1);
        assert_eq!(host.active_id().as_deref(), Some("model-b"));

        let res = host
            .transcribe("model-a", vec![0.0; 8], opts)
            .await
            .unwrap();
        assert_eq!(res.text, "text:model-a");
        assert_eq!(loads.count("model-a"), 2);
        assert_eq!(loads.count("model-b"), 1);
        assert_eq!(host.active_id().as_deref(), Some("model-a"));
    }

    #[tokio::test]
    async fn switch_during_flight_old_result_survives_and_new_model_loads() {
        let dir = tempfile::tempdir().unwrap();
        install_model(dir.path(), "model-a");
        install_model(dir.path(), "model-b");
        let loads = LoadCounter::default();

        let (started_tx, started_rx) = tokio::sync::oneshot::channel::<()>();
        let started_tx = Arc::new(Mutex::new(Some(started_tx)));
        let (release_tx, release_rx) = mpsc::channel::<()>();
        let release_rx = Arc::new(Mutex::new(release_rx));
        let first_a_call = Arc::new(AtomicBool::new(true));

        let registry = fake_registry(loads.clone(), move |id, _pcm, _opts| {
            if id == "model-a" {
                if first_a_call.swap(false, Ordering::SeqCst) {
                    if let Some(tx) = started_tx.lock().unwrap().take() {
                        let _ = tx.send(());
                    }
                    release_rx
                        .lock()
                        .unwrap()
                        .recv_timeout(Duration::from_secs(5))
                        .expect("release signal");
                }
                Ok(TranscriptionResult {
                    text: "a-done".to_string(),
                    language: None,
                    duration: None,
                })
            } else {
                Ok(TranscriptionResult {
                    text: "b-done".to_string(),
                    language: None,
                    duration: None,
                })
            }
        });
        let host = host_with(dir.path(), registry);
        let opts = TranscribeOptions::default();

        let host_a = host.clone();
        let opts_a = opts.clone();
        let task_a = tokio::spawn(async move {
            host_a.transcribe("model-a", vec![0.0; 16], opts_a).await
        });
        tokio::time::timeout(Duration::from_secs(5), started_rx)
            .await
            .expect("timed out waiting for model-a to enter transcribe")
            .expect("model-a entered transcribe");
        assert_eq!(loads.count("model-a"), 1);
        assert_eq!(host.active_id().as_deref(), Some("model-a"));

        // Switch to model-b while model-a is still inside the blocking call.
        let res_b = host
            .transcribe("model-b", vec![0.0; 16], opts.clone())
            .await
            .unwrap();
        assert_eq!(res_b.text, "b-done");
        assert_eq!(loads.count("model-b"), 1);
        assert_eq!(host.active_id().as_deref(), Some("model-b"));

        release_tx.send(()).unwrap();
        let res_a = task_a
            .await
            .unwrap()
            .expect("model-a completes despite switch");
        assert_eq!(res_a.text, "a-done");
        assert_eq!(host.active_id().as_deref(), Some("model-b"));

        // model-b stays loaded; model-a reloads on its next call.
        let res_b = host
            .transcribe("model-b", vec![0.0; 16], opts.clone())
            .await
            .unwrap();
        assert_eq!(res_b.text, "b-done");
        assert_eq!(loads.count("model-b"), 1);
        let res_a = host
            .transcribe("model-a", vec![0.0; 16], opts)
            .await
            .unwrap();
        assert_eq!(res_a.text, "a-done");
        assert_eq!(loads.count("model-a"), 2);
        assert_eq!(host.active_id().as_deref(), Some("model-a"));
    }

    #[tokio::test]
    async fn load_error_maps_to_engine_and_keeps_host_usable() {
        let dir = tempfile::tempdir().unwrap();
        install_model(dir.path(), "bad");
        install_model(dir.path(), "good");
        let loads = LoadCounter::default();
        let loads_for_builder = loads.clone();
        let builder: Builder = Arc::new(move |manifest, _dir| {
            loads_for_builder.record(&manifest.id);
            if manifest.id == "bad" {
                return Err(EngineError::Load("boom".to_string()));
            }
            let behavior: Arc<FakeBehavior> = Arc::new(|id, _, _| ok_result(id));
            Ok(Box::new(FakeEngine {
                model_id: manifest.id.clone(),
                behavior,
            }))
        });
        let registry = EngineRegistry::with([("whisper".to_string(), builder)]);
        let host = host_with(dir.path(), registry);
        let opts = TranscribeOptions::default();

        let err = host
            .transcribe("bad", vec![0.0; 8], opts.clone())
            .await
            .unwrap_err();
        match err {
            HostError::Engine(msg) => assert!(msg.contains("boom"), "unexpected message: {msg}"),
            other => panic!("expected HostError::Engine, got {other:?}"),
        }
        assert_eq!(host.active_id(), None);
        assert_eq!(loads.count("bad"), 1);

        // A failed load does not poison the host.
        let ok = host
            .transcribe("good", vec![0.0; 8], opts)
            .await
            .unwrap();
        assert_eq!(ok.text, "text:good");
        assert_eq!(loads.count("good"), 1);
        assert_eq!(host.active_id().as_deref(), Some("good"));
    }

    #[tokio::test]
    async fn engine_inference_error_maps_to_engine() {
        let dir = tempfile::tempdir().unwrap();
        install_model(dir.path(), "model-a");
        let loads = LoadCounter::default();
        let registry = fake_registry(loads.clone(), |_id, _pcm, _opts| {
            Err(EngineError::Infer("infer boom".to_string()))
        });
        let host = host_with(dir.path(), registry);

        let err = host
            .transcribe("model-a", vec![0.0; 8], TranscribeOptions::default())
            .await
            .unwrap_err();
        match err {
            HostError::Engine(msg) => assert!(msg.contains("infer boom"), "unexpected message: {msg}"),
            other => panic!("expected HostError::Engine, got {other:?}"),
        }
        assert_eq!(host.active_id().as_deref(), Some("model-a"));
    }

    #[tokio::test]
    async fn engine_panic_maps_to_join_error() {
        let dir = tempfile::tempdir().unwrap();
        install_model(dir.path(), "model-a");
        let loads = LoadCounter::default();
        let registry = fake_registry(loads.clone(), |_id, _pcm, _opts| {
            panic!("engine panic");
        });
        let host = host_with(dir.path(), registry);

        let err = host
            .transcribe("model-a", vec![0.0; 8], TranscribeOptions::default())
            .await
            .unwrap_err();
        match err {
            HostError::Join(msg) => assert!(msg.contains("engine panic"), "unexpected message: {msg}"),
            other => panic!("expected HostError::Join, got {other:?}"),
        }
    }

    #[tokio::test]
    async fn missing_model_or_manifest_reports_not_installed() {
        let dir = tempfile::tempdir().unwrap();
        // Directory exists but has no manifest.json.
        std::fs::create_dir_all(dir.path().join("no-manifest")).unwrap();
        let loads = LoadCounter::default();
        let registry = fake_registry(loads.clone(), |id, _, _| ok_result(id));
        let host = host_with(dir.path(), registry);
        let opts = TranscribeOptions::default();

        for id in ["ghost", "no-manifest"] {
            let err = host
                .transcribe(id, vec![0.0; 8], opts.clone())
                .await
                .unwrap_err();
            match err {
                HostError::ModelNotInstalled(got) => assert_eq!(got, id),
                other => panic!("{id}: expected ModelNotInstalled, got {other:?}"),
            }
        }
        assert_eq!(loads.total(), 0);
        assert_eq!(host.active_id(), None);
    }

    #[tokio::test]
    async fn invalid_id_is_rejected_as_invalid_model() {
        let dir = tempfile::tempdir().unwrap();
        // A traversal target exists on disk, but the id is refused before lookup.
        std::fs::create_dir_all(dir.path().join("evil")).unwrap();
        let loads = LoadCounter::default();
        let registry = fake_registry(loads.clone(), |id, _, _| ok_result(id));
        let host = host_with(dir.path(), registry);
        let opts = TranscribeOptions::default();

        for id in ["../evil", "a/b", "..", "", "UPPER", ".hidden"] {
            let err = host
                .transcribe(id, vec![0.0; 8], opts.clone())
                .await
                .unwrap_err();
            match err {
                HostError::InvalidModel(_) => {}
                other => panic!("{id:?}: expected InvalidModel, got {other:?}"),
            }
        }
        assert_eq!(loads.total(), 0);
        assert_eq!(host.active_id(), None);
    }

    #[tokio::test]
    async fn invalid_manifest_reports_invalid_model() {
        let dir = tempfile::tempdir().unwrap();
        write_model_with_manifest(dir.path(), "broken-json", "{not json");
        let bad_schema = manifest_json("bad-schema", "whisper")
            .replace("\"schema\":1", "\"schema\":2");
        write_model_with_manifest(dir.path(), "bad-schema", &bad_schema);
        write_model_with_manifest(
            dir.path(),
            "wrong-id",
            &manifest_json("other-id", "whisper"),
        );
        let loads = LoadCounter::default();
        let registry = fake_registry(loads.clone(), |id, _, _| ok_result(id));
        let host = host_with(dir.path(), registry);
        let opts = TranscribeOptions::default();

        for id in ["broken-json", "bad-schema", "wrong-id"] {
            let err = host
                .transcribe(id, vec![0.0; 8], opts.clone())
                .await
                .unwrap_err();
            match err {
                HostError::InvalidModel(reason) => {
                    assert!(!reason.is_empty(), "{id}: empty reason")
                }
                other => panic!("{id}: expected InvalidModel, got {other:?}"),
            }
        }
        assert_eq!(loads.total(), 0);
        assert_eq!(host.active_id(), None);
    }

    #[tokio::test]
    async fn unload_if_clears_matching_slot_and_next_call_reloads() {
        let dir = tempfile::tempdir().unwrap();
        install_model(dir.path(), "model-a");
        let loads = LoadCounter::default();
        let registry = fake_registry(loads.clone(), |id, _, _| ok_result(id));
        let host = host_with(dir.path(), registry);
        let opts = TranscribeOptions::default();

        // Not loaded: still Ok.
        assert!(host.unload_if("model-a").is_ok());
        assert_eq!(host.active_id(), None);

        let _ = host
            .transcribe("model-a", vec![0.0; 8], opts.clone())
            .await
            .unwrap();
        assert_eq!(loads.count("model-a"), 1);
        assert_eq!(host.active_id().as_deref(), Some("model-a"));

        // Non-matching id leaves the loaded engine untouched.
        assert!(host.unload_if("other").is_ok());
        assert_eq!(host.active_id().as_deref(), Some("model-a"));
        let _ = host
            .transcribe("model-a", vec![0.0; 8], opts.clone())
            .await
            .unwrap();
        assert_eq!(loads.count("model-a"), 1);

        // Matching id clears the slot; next transcribe reloads.
        assert!(host.unload_if("model-a").is_ok());
        assert_eq!(host.active_id(), None);
        assert!(host.unload_if("model-a").is_ok());
        let _ = host
            .transcribe("model-a", vec![0.0; 8], opts.clone())
            .await
            .unwrap();
        assert_eq!(loads.count("model-a"), 2);

        // unload() clears when no inference holds the engine.
        assert!(host.unload().is_ok());
        assert_eq!(host.active_id(), None);
        let _ = host
            .transcribe("model-a", vec![0.0; 8], opts)
            .await
            .unwrap();
        assert_eq!(loads.count("model-a"), 3);
        assert!(host.unload().is_ok());
        assert_eq!(host.active_id(), None);
    }

    #[tokio::test]
    async fn unload_if_during_flight_returns_busy_then_clears_after_completion() {
        let dir = tempfile::tempdir().unwrap();
        install_model(dir.path(), "model-a");
        let loads = LoadCounter::default();
        let (started_tx, started_rx) = tokio::sync::oneshot::channel::<()>();
        let started_tx = Arc::new(Mutex::new(Some(started_tx)));
        let (release_tx, release_rx) = mpsc::channel::<()>();
        let release_rx = Arc::new(Mutex::new(release_rx));
        let first_call = Arc::new(AtomicBool::new(true));

        let registry = fake_registry(loads.clone(), move |id, _pcm, _opts| {
            if first_call.swap(false, Ordering::SeqCst) {
                if let Some(tx) = started_tx.lock().unwrap().take() {
                    let _ = tx.send(());
                }
                release_rx
                    .lock()
                    .unwrap()
                    .recv_timeout(Duration::from_secs(5))
                    .expect("release signal");
            }
            ok_result(id)
        });
        let host = host_with(dir.path(), registry);
        let opts = TranscribeOptions::default();

        let host_task = host.clone();
        let opts_task = opts.clone();
        let task = tokio::spawn(async move {
            host_task.transcribe("model-a", vec![0.0; 8], opts_task).await
        });
        tokio::time::timeout(Duration::from_secs(5), started_rx)
            .await
            .expect("timed out waiting for model-a to enter transcribe")
            .expect("entered transcribe");
        assert_eq!(host.active_id().as_deref(), Some("model-a"));

        // The in-flight task holds a second `Arc`: unload must refuse and keep the slot.
        match host.unload_if("model-a") {
            Err(HostError::Busy(id)) => assert_eq!(id, "model-a"),
            other => panic!("expected HostError::Busy, got {other:?}"),
        }
        assert_eq!(host.active_id().as_deref(), Some("model-a"));
        match host.unload() {
            Err(HostError::Busy(id)) => assert_eq!(id, "model-a"),
            other => panic!("expected HostError::Busy from unload(), got {other:?}"),
        }
        assert_eq!(host.active_id().as_deref(), Some("model-a"));

        release_tx.send(()).unwrap();
        let res = task.await.unwrap().expect("in-flight still succeeds");
        assert_eq!(res.text, "text:model-a");
        assert_eq!(loads.count("model-a"), 1);

        // Once the blocking task is done, the slot is no longer busy and clears.
        assert!(host.unload_if("model-a").is_ok());
        assert_eq!(host.active_id(), None);
        assert!(host.unload_if("model-a").is_ok());

        // The next transcription reloads the engine.
        let res2 = host
            .transcribe("model-a", vec![0.0; 8], opts)
            .await
            .unwrap();
        assert_eq!(res2.text, "text:model-a");
        assert_eq!(loads.count("model-a"), 2);
    }

    #[tokio::test]
    async fn model_unloader_trait_maps_busy_and_clears_slot() {
        let dir = tempfile::tempdir().unwrap();
        install_model(dir.path(), "model-a");
        let loads = LoadCounter::default();
        let (started_tx, started_rx) = tokio::sync::oneshot::channel::<()>();
        let started_tx = Arc::new(Mutex::new(Some(started_tx)));
        let (release_tx, release_rx) = mpsc::channel::<()>();
        let release_rx = Arc::new(Mutex::new(release_rx));

        // The initial idle call (pcm 0.0) completes immediately; the in-flight
        // call (pcm 1.0) signals `started` and blocks until released.
        let registry = fake_registry(loads.clone(), move |id, pcm, _opts| {
            if pcm.first().copied() == Some(1.0) {
                if let Some(tx) = started_tx.lock().unwrap().take() {
                    let _ = tx.send(());
                }
                release_rx
                    .lock()
                    .unwrap()
                    .recv_timeout(Duration::from_secs(5))
                    .expect("release signal");
            }
            ok_result(id)
        });
        let host = host_with(dir.path(), registry);
        let unloader: Arc<dyn ModelUnloader> = host.clone();
        let opts = TranscribeOptions::default();

        // Nothing loaded: Ok and slot stays empty.
        assert!(unloader.unload_if("model-a").is_ok());
        assert_eq!(host.active_id(), None);

        // Loaded but idle: clears and Ok.
        let _ = host
            .transcribe("model-a", vec![0.0; 8], opts.clone())
            .await
            .unwrap();
        assert!(unloader.unload_if("other").is_ok());
        assert_eq!(host.active_id().as_deref(), Some("model-a"));
        assert!(unloader.unload_if("model-a").is_ok());
        assert_eq!(host.active_id(), None);

        // In-flight: maps HostError::Busy to StoreError::Busy and keeps the slot.
        let host_task = host.clone();
        let opts_task = opts.clone();
        let task = tokio::spawn(async move {
            host_task.transcribe("model-a", vec![1.0; 8], opts_task).await
        });
        tokio::time::timeout(Duration::from_secs(5), started_rx)
            .await
            .expect("timed out waiting for model-a to enter transcribe")
            .expect("entered transcribe");
        match unloader.unload_if("model-a") {
            Err(StoreError::Busy(id)) => assert_eq!(id, "model-a"),
            other => panic!("expected StoreError::Busy, got {other:?}"),
        }
        assert_eq!(host.active_id().as_deref(), Some("model-a"));

        release_tx.send(()).unwrap();
        let res = task.await.unwrap().expect("in-flight still succeeds");
        assert_eq!(res.text, "text:model-a");
        assert_eq!(loads.count("model-a"), 2);

        // Idle again: the same unloader hook now clears the slot.
        assert!(unloader.unload_if("model-a").is_ok());
        assert_eq!(host.active_id(), None);
    }

    #[tokio::test]
    async fn model_store_remove_returns_busy_while_engine_in_flight() {
        let dir = tempfile::tempdir().unwrap();
        install_model(dir.path(), "model-a");
        let loads = LoadCounter::default();
        let (started_tx, started_rx) = tokio::sync::oneshot::channel::<()>();
        let started_tx = Arc::new(Mutex::new(Some(started_tx)));
        let (release_tx, release_rx) = mpsc::channel::<()>();
        let release_rx = Arc::new(Mutex::new(release_rx));
        let first_call = Arc::new(AtomicBool::new(true));

        let registry = fake_registry(loads.clone(), move |id, _pcm, _opts| {
            if first_call.swap(false, Ordering::SeqCst) {
                if let Some(tx) = started_tx.lock().unwrap().take() {
                    let _ = tx.send(());
                }
                release_rx
                    .lock()
                    .unwrap()
                    .recv_timeout(Duration::from_secs(5))
                    .expect("release signal");
            }
            ok_result(id)
        });
        let host = host_with(dir.path(), registry);
        let unloader: Arc<dyn ModelUnloader> = host.clone();
        let store = ModelStore::with_unloader(dir.path(), unloader);
        let opts = TranscribeOptions::default();

        let host_task = host.clone();
        let opts_task = opts.clone();
        let task = tokio::spawn(async move {
            host_task.transcribe("model-a", vec![0.0; 8], opts_task).await
        });
        tokio::time::timeout(Duration::from_secs(5), started_rx)
            .await
            .expect("timed out waiting for model-a to enter transcribe")
            .expect("entered transcribe");

        match store.remove("model-a") {
            Err(StoreError::Busy(id)) => assert_eq!(id, "model-a"),
            other => panic!("expected StoreError::Busy, got {other:?}"),
        }
        assert!(dir.path().join("model-a").join("manifest.json").is_file());
        assert_eq!(host.active_id().as_deref(), Some("model-a"));

        release_tx.send(()).unwrap();
        let res = task.await.unwrap().expect("in-flight still succeeds");
        assert_eq!(res.text, "text:model-a");

        store.remove("model-a").expect("remove succeeds once idle");
        assert!(!dir.path().join("model-a").exists());
        assert_eq!(host.active_id(), None);
    }

    #[tokio::test]
    async fn audio_too_long_is_rejected_before_loading() {
        let dir = tempfile::tempdir().unwrap();
        let loads = LoadCounter::default();
        let registry = fake_registry(loads.clone(), |id, _, _| ok_result(id));
        let host = host_with(dir.path(), registry);
        let opts = TranscribeOptions::default();

        let too_long = (LOCAL_MAX_AUDIO_SECS as usize + 1) * 16_000;
        let err = host
            .transcribe("ghost-model", vec![0.0; too_long], opts.clone())
            .await
            .unwrap_err();
        assert!(matches!(err, HostError::AudioTooLong), "got {err:?}");
        assert_eq!(loads.total(), 0);
        assert_eq!(host.active_id(), None);

        // At exactly the limit the cap does not fire; the missing model does.
        let at_limit = LOCAL_MAX_AUDIO_SECS as usize * 16_000;
        let err = host
            .transcribe("ghost-model", vec![0.0; at_limit], opts)
            .await
            .unwrap_err();
        assert!(matches!(err, HostError::ModelNotInstalled(_)), "got {err:?}");
        assert_eq!(loads.total(), 0);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn transcribe_runs_on_blocking_thread_not_tokio_worker() {
        let dir = tempfile::tempdir().unwrap();
        install_model(dir.path(), "model-a");
        let loads = LoadCounter::default();
        let engine_thread: Arc<Mutex<Option<ThreadId>>> = Arc::new(Mutex::new(None));
        let engine_thread_for_fake = engine_thread.clone();
        let registry = fake_registry(loads.clone(), move |id, _pcm, _opts| {
            *engine_thread_for_fake.lock().unwrap() = Some(std::thread::current().id());
            ok_result(id)
        });
        let host = host_with(dir.path(), registry);
        let caller_thread = std::thread::current().id();
        let worker_thread = tokio::spawn(async { std::thread::current().id() })
            .await
            .unwrap();

        let res = host
            .transcribe("model-a", vec![0.0; 8], TranscribeOptions::default())
            .await
            .unwrap();
        assert_eq!(res.text, "text:model-a");

        let engine_thread = engine_thread.lock().unwrap().expect("engine ran");
        assert_ne!(
            engine_thread, worker_thread,
            "engine transcribe must not run on a tokio worker thread"
        );
        assert_ne!(
            engine_thread, caller_thread,
            "engine transcribe must not run inline on the async caller thread"
        );
    }

    #[tokio::test]
    async fn timeout_returns_timeout_error_and_keeps_loaded_model() {
        let dir = tempfile::tempdir().unwrap();
        install_model(dir.path(), "slow-model");
        install_model(dir.path(), "fast-model");
        let loads = LoadCounter::default();
        let registry = fake_registry(loads.clone(), |id, pcm, _opts| match (id, pcm.first()) {
            ("slow-model", Some(1.0)) => {
                std::thread::sleep(Duration::from_millis(200));
                Ok(TranscriptionResult {
                    text: "slow".to_string(),
                    language: None,
                    duration: None,
                })
            }
            ("slow-model", _) => Ok(TranscriptionResult {
                text: "slow-fast".to_string(),
                language: None,
                duration: None,
            }),
            _ => ok_result(id),
        });
        let host = Arc::new(LocalModelHost::with_timeout(
            dir.path(),
            registry,
            Duration::from_millis(20),
        ));
        let opts = TranscribeOptions::default();

        let start = Instant::now();
        let err = host
            .transcribe("slow-model", vec![1.0; 8], opts.clone())
            .await
            .unwrap_err();
        assert!(matches!(err, HostError::Timeout), "got {err:?}");
        assert!(
            start.elapsed() < Duration::from_millis(150),
            "timeout waited too long: {:?}",
            start.elapsed()
        );

        // The slot stays loaded; the blocking task keeps its own Arc and is not cancelled.
        assert_eq!(host.active_id().as_deref(), Some("slow-model"));
        assert_eq!(loads.count("slow-model"), 1);

        // The host remains usable after a timeout.
        let ok = host
            .transcribe("slow-model", vec![0.0; 8], opts.clone())
            .await
            .unwrap();
        assert_eq!(ok.text, "slow-fast");
        assert_eq!(loads.count("slow-model"), 1);

        let ok = host
            .transcribe("fast-model", vec![0.0; 8], opts)
            .await
            .unwrap();
        assert_eq!(ok.text, "text:fast-model");
        assert_eq!(loads.count("fast-model"), 1);
    }
}
