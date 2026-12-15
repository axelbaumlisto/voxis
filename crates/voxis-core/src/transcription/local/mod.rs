//! Local in-process ASR support, gated behind the `local-asr` feature.
//!
//! PLAN §4.2 module tree: manifest schema + embedded catalog (`manifest`),
//! model store (`store`), WAV → 16 kHz mono PCM conversion (`audio`),
//! local ASR engines (`engines`), and the long-lived engine host (`host`).

pub mod audio;
pub mod catalog;
pub mod downloads;
pub mod engines;
pub mod host;
pub mod manifest;
pub(crate) mod onnx_meta;
pub mod partials;
pub mod provider;
pub mod store;

pub use engines::{Builder, EngineError, EngineRegistry, LocalAsrEngine};
pub use host::{HostError, LocalModelHost, LOCAL_INFER_TIMEOUT, LOCAL_MAX_AUDIO_SECS};
pub use partials::{
    PartialError, PartialTranscriber, PARTIAL_DEFAULT_INTERVAL, PARTIAL_MAX_WINDOW_SECS,
    PARTIAL_MIN_NEW_SECS,
};
pub use provider::LocalProvider;

pub use audio::{wav_to_pcm16k, AudioError, TARGET_RATE};
pub use downloads::{
    AlreadyDownloading, DownloadInfo, DownloadKind, DownloadSlot, DownloadsRegistry,
};
pub use catalog::{
    builtin_catalog, load_remote_catalog, merge_catalog, refresh_catalog_from,
    remote_catalog, remote_catalog_for_models_dir, remote_catalog_path, save_remote_catalog,
    version_is_newer, CatalogEntry, CatalogError, CatalogSource,
};
pub use manifest::{
    catalog, catalog_from_str, find_in_catalog, LocalModelManifest, ManifestError,
    ModelCapabilities, ModelFile, RuntimeConfig,
};
pub use store::{
    sha256_file, LocalModelInfo, ModelStatus, ModelStore, ModelUnloader, NoopUnloader, StoreError,
};
