//! Transcription module — thin re-export shim over `voxis_core::transcription`.
//!
//! Task 1b moved the HTTP client, error types and size-limit predicate into
//! `voxis_core::transcription`; local ASR (feature `local-asr`, always enabled
//! for the desktop app) lives in `voxis_core::transcription::local`. This
//! module re-exports the provider-agnostic contract plus both providers under
//! the crate's original paths.

pub(crate) use voxis_core::transcription::{exceeds_size_limit, MAX_AUDIO_BYTES};
pub use voxis_core::transcription::local::{
    Builder, EngineError, EngineRegistry, HostError, LocalAsrEngine, LocalModelHost,
    LocalModelInfo, LocalModelManifest, LocalProvider, ModelStatus, ModelStore, ModelUnloader,
    NoopUnloader, StoreError,
};
pub use voxis_core::transcription::{
    resolve_provider, Capabilities, TranscribeOptions, TranscriptionClient, TranscriptionError,
    TranscriptionProvider, TranscriptionResult,
};
