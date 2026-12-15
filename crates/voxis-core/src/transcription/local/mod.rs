//! Local in-process ASR support, gated behind the `local-asr` feature.
//!
//! PLAN §4.2 module tree: manifest schema + embedded catalog (`manifest`),
//! model store (`store`), WAV → 16 kHz mono PCM conversion (`audio`);
//! engines/host are added by later tasks.

pub mod audio;
pub mod manifest;
pub mod store;

pub use audio::{wav_to_pcm16k, AudioError, TARGET_RATE};
pub use manifest::{
    catalog, find_in_catalog, LocalModelManifest, ManifestError, ModelCapabilities, ModelFile,
    RuntimeConfig,
};
pub use store::{
    sha256_file, LocalModelInfo, ModelStatus, ModelStore, ModelUnloader, NoopUnloader, StoreError,
};
