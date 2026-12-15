//! Local in-process ASR support, gated behind the `local-asr` feature.
//!
//! PLAN §4.2 module tree. This step provides the manifest schema and the
//! embedded model catalog; store/audio/engines/host are added by later tasks.

pub mod manifest;

pub use manifest::{
    catalog, find_in_catalog, LocalModelManifest, ManifestError, ModelCapabilities, ModelFile,
    RuntimeConfig,
};
