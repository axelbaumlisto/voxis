//! Audio recording module using cpal.
//!
//! Provides low-latency audio capture for voice dictation.
//! KISS: `mod.rs` is a facade with focused submodules.

mod devices;
mod encoder;
mod error;
#[cfg(target_os = "macos")]
mod hotplug;
mod level;
mod recorder;
mod signals;
mod stream;
mod sync;
pub mod vad;

pub use devices::{get_device, list_devices, AudioDevice};
pub use encoder::{downsample, samples_to_wav, wav_duration_ms, TRANSCRIPTION_SAMPLE_RATE};
pub use error::AudioError;
pub use level::{SpectrumAnalyzer, SPECTRUM_BARS};
pub use recorder::AudioRecorder;
#[cfg(test)]
pub(crate) use recorder::test_support;
