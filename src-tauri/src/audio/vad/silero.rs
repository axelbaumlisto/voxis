//! Silero ONNX-based voice activity detection.
//!
//! Wraps `sherpa-onnx`'s `VoiceActivityDetector` (Silero VAD model) and
//! exposes it through our `VoiceActivityDetector` trait so it can be swapped
//! in for `ThresholdVad` or wrapped by `SmoothedVad` without changes to
//! consumers.
//!
//! Uses `sherpa-onnx` rather than `vad-rs`: `voxis-core` already links
//! `sherpa-onnx` (via `local-asr`), so this removes the second ONNX Runtime
//! (`ort` 1.24 vs sherpa's 1.28) that caused duplicate-symbol link failures
//! on Linux and `/MD` vs `/MT` CRT mismatches on Windows.
//!
//! Architecture:
//! - **OCP:** New backend implementing existing trait, no consumers modified.
//! - **DIP:** Depends on the trait abstraction (re-exported by callers).
//! - **KISS:** Thin adapter — model/config setup and per-frame decision only.
//! - **TDD:** Tests load the bundled `silero_vad_v4.onnx` model and exercise
//!   the trait contract end-to-end, including a real speech recording.

use anyhow::{anyhow, bail, Result};
use std::path::Path;

use sherpa_onnx::{SileroVadModelConfig, VadModelConfig, VoiceActivityDetector as SherpaVad};

use super::{VadFrame, VoiceActivityDetector};
use crate::audio::TRANSCRIPTION_SAMPLE_RATE;

/// Silero processes audio in 30 ms frames.
const SILERO_FRAME_MS: u32 = 30;

/// Number of f32 samples per Silero frame at 16 kHz (= 480).
pub const SILERO_FRAME_SAMPLES: usize =
    (TRANSCRIPTION_SAMPLE_RATE * SILERO_FRAME_MS / 1000) as usize;

/// sherpa-onnx Silero VAD window size (32 ms at 16 kHz; required by v4 model).
const SHERPA_WINDOW_SIZE: i32 = 512;
/// Seconds of speech kept in sherpa-onnx's internal segment buffer. We drain
/// completed segments every frame (we only need the frame-level decision), so
/// this is just the scratch capacity for a single segment.
const SHERPA_BUFFER_SECONDS: f32 = 30.0;

/// Minimal sherpa-onnx debounce durations (seconds).
///
/// `SmoothedVad` is the single owner of temporal smoothing (onset/hangover/
/// prefill), so the inner detector must classify frame-by-frame without its
/// own debounce. sherpa's default 0.25 s min-speech/min-silence would add
/// ~150-250 ms of onset clipping on top of `SmoothedVad`. Tiny non-zero
/// values are used instead of exactly 0.0: empirically 0.0 changes sherpa's
/// state-machine behavior (slower onset/offset), while 0.01 s keeps onset
/// latency at the bare model/window delay and ends speech within ~2 frames.
const SHERPA_MIN_SPEECH_DURATION: f32 = 0.01;
/// See [`SHERPA_MIN_SPEECH_DURATION`].
const SHERPA_MIN_SILENCE_DURATION: f32 = 0.01;
/// Effectively-unbounded max speech duration. sherpa raises its internal
/// threshold to 0.9 once an ongoing segment exceeds this value, which would
/// create forced/fragile boundaries during long dictations; a large value
/// means dictation is never split by sherpa (the adapter drains completed
/// segments every frame anyway).
const SHERPA_MAX_SPEECH_DURATION: f32 = 3600.0;

/// ONNX-based voice activity detector using the Silero VAD model.
///
/// Caller is responsible for resampling to 16 kHz mono before feeding frames.
pub struct SileroVad {
    engine: SherpaVad,
}

impl SileroVad {
    /// Load the Silero ONNX model at `model_path`.
    ///
    /// `threshold` is the speech probability cut-off in `[0.0, 1.0]`. Frames
    /// whose model output exceeds it are classified as speech.
    pub fn new<P: AsRef<Path>>(model_path: P, threshold: f32) -> Result<Self> {
        if !(0.0..=1.0).contains(&threshold) {
            bail!("threshold must be between 0.0 and 1.0, got {}", threshold);
        }

        // sherpa-onnx's config validation rejects threshold == 1.0 (it
        // requires a value strictly below 1). Our public contract accepts
        // the closed interval [0.0, 1.0]; clamp at the top so threshold=1.0
        // behaves as "essentially nothing is speech" instead of failing.
        let sherpa_threshold = threshold.min(0.9999);

        let model_path = model_path.as_ref().to_string_lossy().into_owned();
        let config = VadModelConfig {
            silero_vad: SileroVadModelConfig {
                model: Some(model_path),
                threshold: sherpa_threshold,
                min_silence_duration: SHERPA_MIN_SILENCE_DURATION,
                min_speech_duration: SHERPA_MIN_SPEECH_DURATION,
                window_size: SHERPA_WINDOW_SIZE,
                max_speech_duration: SHERPA_MAX_SPEECH_DURATION,
            },
            ten_vad: Default::default(),
            sample_rate: TRANSCRIPTION_SAMPLE_RATE as i32,
            num_threads: 1,
            provider: Some("cpu".into()),
            debug: false,
        };

        let engine = SherpaVad::create(&config, SHERPA_BUFFER_SECONDS)
            .ok_or_else(|| anyhow!("Failed to load Silero VAD model"))?;

        Ok(Self { engine })
    }

    /// Drain completed speech segments from sherpa-onnx's queue.
    ///
    /// `accept_waveform` appends finished speech segments to an internal
    /// queue. This adapter only needs the per-frame `detected()` decision, so
    /// leaving segments queued would grow memory unboundedly during a long
    /// recording. Call this after reading `detected()`.
    fn drain_segments(&self) {
        while !self.engine.is_empty() {
            self.engine.pop();
        }
    }

    #[cfg(test)]
    fn has_queued_segments(&self) -> bool {
        !self.engine.is_empty()
    }
}

impl VoiceActivityDetector for SileroVad {
    fn push_frame<'a>(&'a mut self, frame: &'a [f32]) -> Result<VadFrame<'a>> {
        if frame.len() != SILERO_FRAME_SAMPLES {
            bail!(
                "Silero VAD expects {} samples per frame, got {}",
                SILERO_FRAME_SAMPLES,
                frame.len()
            );
        }

        self.engine.accept_waveform(frame);
        let is_speech = self.engine.detected();
        self.drain_segments();

        if is_speech {
            Ok(VadFrame::Speech(frame))
        } else {
            Ok(VadFrame::Noise)
        }
    }

    fn reset(&mut self) {
        self.engine.reset();
        self.drain_segments();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::vad::{build_vad, filter_with_vad};
    use std::path::PathBuf;

    /// Path to the bundled Silero ONNX model.
    fn model_path() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("resources")
            .join("silero_vad_v4.onnx")
    }

    fn make_vad(threshold: f32) -> SileroVad {
        SileroVad::new(model_path(), threshold)
            .expect("Silero VAD model must load from resources/silero_vad_v4.onnx")
    }

    /// Minimal PCM16 WAV decoder for the 16 kHz mono fixtures under
    /// `fixtures/audio/`. Asserts the fixture format we depend on.
    fn read_pcm16_wav(path: &Path) -> Vec<f32> {
        let bytes = std::fs::read(path)
            .unwrap_or_else(|e| panic!("failed to read {}: {e}", path.display()));
        assert_eq!(&bytes[0..4], b"RIFF", "not a RIFF file");
        assert_eq!(&bytes[8..12], b"WAVE", "not a WAVE file");

        let mut offset = 12;
        let mut sample_rate = None;
        let mut channels = None;
        let mut bits_per_sample = None;
        let mut data: Option<&[u8]> = None;

        while offset + 8 <= bytes.len() {
            let id = &bytes[offset..offset + 4];
            let size = u32::from_le_bytes([
                bytes[offset + 4],
                bytes[offset + 5],
                bytes[offset + 6],
                bytes[offset + 7],
            ]) as usize;
            let body = offset + 8;
            match id {
                b"fmt " => {
                    assert!(size >= 16, "fmt chunk too short");
                    channels = Some(u16::from_le_bytes([bytes[body + 2], bytes[body + 3]]));
                    sample_rate = Some(u32::from_le_bytes([
                        bytes[body + 4],
                        bytes[body + 5],
                        bytes[body + 6],
                        bytes[body + 7],
                    ]));
                    bits_per_sample =
                        Some(u16::from_le_bytes([bytes[body + 14], bytes[body + 15]]));
                }
                b"data" => {
                    data = Some(&bytes[body..body + size]);
                    break;
                }
                _ => {}
            }
            offset = body + size + (size & 1);
        }

        assert_eq!(channels, Some(1), "speech fixture must be mono");
        assert_eq!(sample_rate, Some(16_000), "speech fixture must be 16 kHz");
        assert_eq!(bits_per_sample, Some(16), "speech fixture must be PCM16");
        let data = data.expect("missing data chunk");

        data.chunks_exact(2)
            .map(|c| i16::from_le_bytes([c[0], c[1]]) as f32 / 32768.0)
            .collect()
    }

    #[test]
    fn test_silero_vad_loads_model() {
        // Model file is bundled; constructor must succeed.
        let path = model_path();
        assert!(
            path.exists(),
            "missing model: {} — run `curl -L -o {} https://github.com/snakers4/silero-vad/raw/v4.0/files/silero_vad.onnx`",
            path.display(),
            path.display()
        );
        let _vad = SileroVad::new(&path, 0.5).expect("model load succeeded");
    }

    #[test]
    fn test_silero_frame_samples_constant() {
        // 30 ms × 16 kHz = 480 samples — required by the Silero ONNX model.
        assert_eq!(SILERO_FRAME_SAMPLES, 480);
    }

    #[test]
    fn test_silero_vad_silence_detected_as_noise() {
        let mut vad = make_vad(0.5);
        let silence = vec![0.0_f32; SILERO_FRAME_SAMPLES];

        let frame = vad
            .push_frame(&silence)
            .expect("silence frame is processed without error");

        // The Silero model should classify pure silence as non-speech.
        assert!(
            !frame.is_speech(),
            "pure silence should NOT be classified as speech"
        );
    }

    #[test]
    fn test_silero_vad_rejects_wrong_frame_size() {
        let mut vad = make_vad(0.5);

        // Smaller than expected.
        let too_short = vec![0.0_f32; SILERO_FRAME_SAMPLES - 1];
        assert!(vad.push_frame(&too_short).is_err());

        // Larger than expected.
        let too_long = vec![0.0_f32; SILERO_FRAME_SAMPLES + 1];
        assert!(vad.push_frame(&too_long).is_err());

        // Empty frame.
        let empty: Vec<f32> = Vec::new();
        assert!(vad.push_frame(&empty).is_err());
    }

    #[test]
    fn test_silero_vad_invalid_threshold_rejected() {
        let path = model_path();
        assert!(SileroVad::new(&path, -0.1).is_err(), "negative threshold");
        assert!(SileroVad::new(&path, 1.1).is_err(), "threshold > 1.0");
        // Boundaries are valid.
        assert!(SileroVad::new(&path, 0.0).is_ok());
        assert!(SileroVad::new(&path, 1.0).is_ok());
    }

    #[test]
    fn test_silero_vad_is_voice_convenience() {
        let mut vad = make_vad(0.5);
        let silence = vec![0.0_f32; SILERO_FRAME_SAMPLES];

        let is_voice = vad
            .is_voice(&silence)
            .expect("is_voice succeeds on silence frame");
        assert!(!is_voice, "silence is not voice");
    }

    #[test]
    fn test_silero_vad_reset_succeeds() {
        let mut vad = make_vad(0.5);
        let silence = vec![0.0_f32; SILERO_FRAME_SAMPLES];

        // Feed a few frames so the LSTM state is non-zero, then reset.
        for _ in 0..3 {
            let _ = vad.push_frame(&silence);
        }
        vad.reset();

        // After reset, processing must still work.
        let frame = vad
            .push_frame(&silence)
            .expect("frame processed after reset");
        assert!(!frame.is_speech());
    }

    #[test]
    fn test_silero_vad_high_threshold_rejects_low_signal() {
        // With a near-maximum threshold, even mild noise should not pass.
        let mut vad = make_vad(0.99);
        let low_noise: Vec<f32> = (0..SILERO_FRAME_SAMPLES)
            .map(|i| ((i as f32) * 0.001).sin() * 0.01)
            .collect();

        let frame = vad
            .push_frame(&low_noise)
            .expect("low-noise frame processed");
        assert!(
            !frame.is_speech(),
            "low-amplitude noise should not pass threshold=0.99"
        );
    }

    #[test]
    fn test_silero_vad_speech_fixture_mostly_speech() {
        // Real 16 kHz speech fixture: the majority of its 480-sample frames
        // must be classified as speech (catches "always noise" regressions).
        let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("fixtures")
            .join("audio")
            .join("speech.wav");
        let samples = read_pcm16_wav(&fixture);
        assert!(
            samples.len() >= SILERO_FRAME_SAMPLES * 10,
            "speech fixture unexpectedly short: {} samples",
            samples.len()
        );

        let mut vad = make_vad(0.5);
        let mut speech_frames = 0usize;
        let mut total_frames = 0usize;
        for frame in samples.chunks_exact(SILERO_FRAME_SAMPLES) {
            total_frames += 1;
            if vad
                .push_frame(frame)
                .expect("speech frame processed")
                .is_speech()
            {
                speech_frames += 1;
            }
        }

        assert!(
            speech_frames * 2 > total_frames,
            "expected majority of speech fixture frames to be speech, got {speech_frames}/{total_frames}"
        );
    }

    #[test]
    fn test_silero_vad_drains_internal_segment_queue() {
        // sherpa-onnx queues completed speech segments internally; the
        // adapter must drain them each frame so memory does not grow over a
        // long recording.
        let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("fixtures")
            .join("audio")
            .join("speech.wav");
        let samples = read_pcm16_wav(&fixture);

        let mut vad = make_vad(0.5);
        for frame in samples.chunks_exact(SILERO_FRAME_SAMPLES).take(100) {
            let _ = vad.push_frame(frame).expect("frame processed");
            assert!(
                !vad.has_queued_segments(),
                "internal segment queue must be empty after each frame"
            );
        }
    }

    /// Loud, speech-rich region of the fixture used to build deterministic
    /// onset/long-dictation inputs. (Frames are 30 ms each.)
    fn loud_speech_clip(samples: &[f32], start_frame: usize, frames: usize) -> &[f32] {
        let start = start_frame * SILERO_FRAME_SAMPLES;
        let end = (start + frames * SILERO_FRAME_SAMPLES).min(samples.len());
        &samples[start..end]
    }

    fn fixture_samples() -> Vec<f32> {
        let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("fixtures")
            .join("audio")
            .join("speech.wav");
        read_pcm16_wav(&fixture)
    }

    #[test]
    fn test_silero_vad_onset_latency_through_pipeline() {
        // Deterministic input: 1 s silence + speech + 1 s silence + a second
        // speech period + trailing silence. Run through the real factory
        // (`build_vad` with default VadConfig smoothing prefill=6/onset=3/
        // hangover=5) and `filter_with_vad`.
        let samples = fixture_samples();
        let clip_a = loud_speech_clip(&samples, 250, 25);
        let clip_b = loud_speech_clip(&samples, 280, 25);
        assert_eq!(clip_a.len(), 25 * SILERO_FRAME_SAMPLES);
        assert_eq!(clip_b.len(), 25 * SILERO_FRAME_SAMPLES);

        let leading_silence_frames = 33; // 990 ms
        let gap_frames = 33; // 990 ms
        let mut input: Vec<f32> = vec![0.0; leading_silence_frames * SILERO_FRAME_SAMPLES];
        input.extend_from_slice(clip_a);
        input.extend(std::iter::repeat(0.0).take(gap_frames * SILERO_FRAME_SAMPLES));
        let clip_b_start_frame = leading_silence_frames + 25 + gap_frames;
        input.extend_from_slice(clip_b);
        input.extend(std::iter::repeat(0.0).take(15 * SILERO_FRAME_SAMPLES));

        let config = crate::config::VadConfig {
            backend: "silero".into(),
            ..crate::config::VadConfig::default()
        };
        let mut vad = build_vad(&config, Some(&model_path()))
            .expect("Silero VAD pipeline builds from bundled model");

        let filtered = filter_with_vad(&input, vad.as_mut(), SILERO_FRAME_SAMPLES);
        assert!(
            !filtered.is_empty(),
            "pipeline must retain speech frames from the fixture"
        );

        let in_frames: Vec<&[f32]> = input.chunks_exact(SILERO_FRAME_SAMPLES).collect();
        let out_frames: Vec<&[f32]> = filtered.chunks_exact(SILERO_FRAME_SAMPLES).collect();

        // First output frame with non-zero audio marks where the retained
        // speech starts. Match it back to its exact input frame.
        let first_nonzero_out = out_frames
            .iter()
            .position(|f| f.iter().any(|&x| x != 0.0))
            .expect("filtered output has a non-silent frame");
        let first_nonzero_frame = out_frames[first_nonzero_out];
        let matched_input_idx = (leading_silence_frames..in_frames.len())
            .find(|&i| in_frames[i] == first_nonzero_frame)
            .expect("retained speech frame must come from the input speech");

        // Output begins `first_nonzero_out` frames before this matched frame
        // (prefill / preceding retained frames).
        let output_start_frame = matched_input_idx - first_nonzero_out;
        let lost_leading_frames = output_start_frame.saturating_sub(leading_silence_frames);
        // Silero's first-window detection lags onset by ~4 frames; default
        // prefill=6 recovers them (measured 0 lost frames). Keep a tight
        // budget of <= 2 frames (60 ms) so a regression in prefill or window
        // handling fails this test.
        assert!(
            lost_leading_frames <= 2,
            "leading speech onset lost {} frames (~{} ms); expected <= 2 frames (~60 ms)",
            lost_leading_frames,
            lost_leading_frames * 30
        );

        // The later speech period must also be classified as speech.
        let clip_b_start = clip_b_start_frame;
        let clip_b_end = clip_b_start + 25;
        let retained_from_b = out_frames
            .iter()
            .filter(|f| (clip_b_start..clip_b_end).any(|i| in_frames[i] == **f))
            .count();
        assert!(
            retained_from_b >= 10,
            "expected the later speech period to be retained, got {} frames",
            retained_from_b
        );
    }

    #[test]
    fn test_silero_vad_long_speech_stays_continuously_detected() {
        // Concatenate a loud speech clip to 12 s of continuous speech (well
        // past the old 5 s max_speech_duration). After onset, `detected()`
        // must never drop out: dictation must not get forced boundaries.
        let samples = fixture_samples();
        let clip = loud_speech_clip(&samples, 250, 55);
        let mut input: Vec<f32> = Vec::new();
        while input.len() < 12 * 16_000 {
            input.extend_from_slice(clip);
        }
        input.truncate(12 * 16_000);
        let total_frames = input.len() / SILERO_FRAME_SAMPLES;
        assert_eq!(total_frames, 400, "expected 12 s = 400 frames");

        let mut vad = make_vad(0.5);
        let mut flags = Vec::with_capacity(total_frames);
        for frame in input.chunks_exact(SILERO_FRAME_SAMPLES) {
            flags.push(
                vad.push_frame(frame)
                    .expect("long speech frame processed")
                    .is_speech(),
            );
            assert!(
                !vad.has_queued_segments(),
                "segment queue must stay drained during long speech"
            );
        }

        let first_speech = flags
            .iter()
            .position(|&f| f)
            .expect("speech must be detected in the 12 s input");
        assert!(
            first_speech <= 6,
            "speech onset took {} frames; expected <= 6",
            first_speech
        );
        assert!(
            flags[first_speech..].iter().all(|&f| f),
            "detected() dropped out during 12 s continuous speech at frames {:?}",
            flags[first_speech..]
                .iter()
                .enumerate()
                .filter_map(|(i, &f)| (!f).then_some(first_speech + i))
                .collect::<Vec<_>>()
        );
    }
}
