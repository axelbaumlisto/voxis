//! Incremental "partial results" on top of the existing offline engines (Task R8).
//!
//! Stock sherpa-onnx 2.0.4 has no streaming GigaAM recognizer, so partials are
//! produced by re-decoding a growing PCM window with the normal offline
//! [`LocalModelHost`] whenever enough time and audio have accumulated. With a
//! warm GigaAM-v4 int8 engine (RTF ≈ 0.03 on Apple Silicon) a re-decode every
//! ~500 ms costs a few tens of milliseconds, which is well within the idle gap
//! between two partial updates.
//!
//! [`PartialTranscriber`] owns the buffered audio and the throttling state; it
//! borrows the long-lived [`LocalModelHost`], so the model is loaded at most
//! once and shared with the regular final-transcription path. The window is
//! capped at [`PARTIAL_MAX_WINDOW_SECS`] seconds (keep the most recent audio) so
//! decode cost and the 30-minute host audio limit are never reached by long
//! dictations.
//!
//! Errors do not consume buffered audio or reset the throttle: the next
//! [`PartialTranscriber::push_at`] retries once the interval has elapsed.
//!
//! UI / overlay wiring is intentionally not part of this module; see
//! `docs/LOCAL_MODELS.md` ("Streaming / partials (backend)").

use std::sync::Arc;
use std::time::{Duration, Instant};

use thiserror::Error;

use super::audio::TARGET_RATE;
use super::host::{HostError, LocalModelHost};
use crate::transcription::TranscribeOptions;

/// Default minimum gap between two partial decodes (500 ms, ~2 updates/s).
pub const PARTIAL_DEFAULT_INTERVAL: Duration = Duration::from_millis(500);
/// Maximum audio window kept/re-decoded: the most recent 25 seconds.
pub const PARTIAL_MAX_WINDOW_SECS: u32 = 25;
/// Minimum amount of *new* audio required before a partial decode runs (0.3 s).
pub const PARTIAL_MIN_NEW_SECS: f32 = 0.3;

const SAMPLES_PER_SEC: usize = TARGET_RATE as usize;

/// Errors returned by [`PartialTranscriber`].
///
/// Maps the host error taxonomy into a small UI-facing set: a timeout
/// ([`HostError::Timeout`]) becomes [`PartialError::Cancelled`] and every other
/// host failure becomes [`PartialError::Host`] with the host message intact.
#[derive(Debug, Error)]
pub enum PartialError {
    /// The partial decode was abandoned because it exceeded the host timeout
    /// (the blocking task may still finish in the background; its result is
    /// discarded and the next push retries).
    #[error("partial transcription cancelled (timed out)")]
    Cancelled,
    /// Any other host/engine failure (not installed, invalid model, inference
    /// error, join error, busy, audio too long).
    #[error("partial transcription failed: {0}")]
    Host(String),
}

impl PartialError {
    /// Stable, language-independent error code for the UI/i18n table.
    pub fn code(&self) -> &'static str {
        match self {
            PartialError::Cancelled => "timeout",
            PartialError::Host(_) => "engine",
        }
    }
}

impl From<HostError> for PartialError {
    fn from(err: HostError) -> Self {
        match err {
            HostError::Timeout => PartialError::Cancelled,
            other => PartialError::Host(other.to_string()),
        }
    }
}

/// Buffers 16 kHz mono PCM and emits throttled partial transcripts by
/// re-decoding the current (capped) window through [`LocalModelHost`].
pub struct PartialTranscriber {
    host: Arc<LocalModelHost>,
    model_id: String,
    options: TranscribeOptions,
    min_interval: Duration,
    max_window_secs: u32,
    buffer: Vec<f32>,
    /// Samples appended since the last successful partial decode.
    untranscribed: usize,
    /// Time of the last successful partial decode (`None` = decode on next push
    /// once enough new audio is available).
    last_decode_at: Option<Instant>,
    /// Last text handed to the caller via `push`/`push_at`.
    last_emitted: Option<String>,
    /// Number of completed partial decodes (including ones whose text did not
    /// change); reset by [`PartialTranscriber::reset`].
    decodes: usize,
}

impl PartialTranscriber {
    /// Create a transcriber for `model_id` using the default interval
    /// ([`PARTIAL_DEFAULT_INTERVAL`]) and window cap
    /// ([`PARTIAL_MAX_WINDOW_SECS`]).
    pub fn new(
        host: Arc<LocalModelHost>,
        model_id: impl Into<String>,
        options: TranscribeOptions,
    ) -> Self {
        Self {
            host,
            model_id: model_id.into(),
            options,
            min_interval: PARTIAL_DEFAULT_INTERVAL,
            max_window_secs: PARTIAL_MAX_WINDOW_SECS,
            buffer: Vec::new(),
            untranscribed: 0,
            last_decode_at: None,
            last_emitted: None,
            decodes: 0,
        }
    }

    /// Override the minimum gap between partial decodes.
    pub fn with_interval(mut self, interval: Duration) -> Self {
        self.min_interval = interval;
        self
    }

    /// Override the retained audio window in seconds (clamped to at least 1 s).
    pub fn with_max_window_secs(mut self, secs: u32) -> Self {
        self.max_window_secs = secs.max(1);
        self
    }

    /// Append `samples` using the current wall clock (`Instant::now()`).
    pub async fn push(&mut self, samples: &[f32]) -> Result<Option<String>, PartialError> {
        self.push_at(samples, Instant::now()).await
    }

    /// Append `samples` and, if the throttle allows, run one partial decode.
    ///
    /// Returns `Some(text)` only when the decode produced non-empty text that
    /// differs from the last emitted text. `None` means "nothing new to show":
    /// either the throttle skipped the decode, the decode returned empty text,
    /// or the text is unchanged. `now` is injected so callers/tests can drive
    /// the throttle deterministically.
    ///
    /// On error the buffer and throttle state are left untouched (no decode is
    /// recorded), so the next push retries.
    pub async fn push_at(
        &mut self,
        samples: &[f32],
        now: Instant,
    ) -> Result<Option<String>, PartialError> {
        self.buffer.extend_from_slice(samples);
        self.untranscribed = self.untranscribed.saturating_add(samples.len());
        self.trim_window();

        let min_new_samples = (SAMPLES_PER_SEC as f32 * PARTIAL_MIN_NEW_SECS) as usize;
        let interval_elapsed = self.last_decode_at.map_or(true, |last| {
            now.saturating_duration_since(last) >= self.min_interval
        });
        if self.untranscribed < min_new_samples || !interval_elapsed {
            return Ok(None);
        }

        let window = self.buffer.clone();
        let host = self.host.clone();
        let model_id = self.model_id.clone();
        let options = self.options.clone();
        let result = host.transcribe(&model_id, window, options).await?;

        // Only successful decodes advance the throttle; errors leave state for retry.
        self.last_decode_at = Some(now);
        self.untranscribed = 0;
        self.decodes += 1;

        let text = result.text.trim().to_string();
        if text.is_empty() || self.last_emitted.as_deref() == Some(text.as_str()) {
            return Ok(None);
        }
        self.last_emitted = Some(text.clone());
        Ok(Some(text))
    }

    /// Final transcription of the buffered audio (the current window; at most
    /// [`PARTIAL_MAX_WINDOW_SECS`] seconds). Returns an empty string without
    /// touching the engine when nothing was buffered.
    pub async fn finish(mut self) -> Result<String, PartialError> {
        if self.buffer.is_empty() {
            return Ok(String::new());
        }
        let window = std::mem::take(&mut self.buffer);
        let result = self
            .host
            .transcribe(&self.model_id, window, self.options.clone())
            .await?;
        Ok(result.text.trim().to_string())
    }

    /// Drop buffered audio, throttling state, emitted-text memory and the
    /// decode counter (e.g. when recording is cancelled and the same
    /// transcriber is reused for a new take).
    pub fn reset(&mut self) {
        self.buffer.clear();
        self.untranscribed = 0;
        self.last_decode_at = None;
        self.last_emitted = None;
        self.decodes = 0;
    }

    /// Duration of buffered audio in seconds.
    pub fn buffered_secs(&self) -> f64 {
        self.buffer.len() as f64 / TARGET_RATE as f64
    }

    /// Number of completed partial decodes since construction / last reset.
    pub fn decode_count(&self) -> usize {
        self.decodes
    }

    /// Keep only the most recent `max_window_secs` seconds of audio.
    fn trim_window(&mut self) {
        let max_samples = self.max_window_secs as usize * SAMPLES_PER_SEC;
        if self.buffer.len() > max_samples {
            let excess = self.buffer.len() - max_samples;
            self.buffer.drain(..excess);
            self.untranscribed = self.untranscribed.min(self.buffer.len());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transcription::local::engines::{
        Builder, EngineError, EngineRegistry, LocalAsrEngine,
    };
    use crate::transcription::local::manifest::LocalModelManifest;
    use crate::transcription::{Capabilities, TranscriptionResult};
    use std::path::Path;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Mutex;

    const SHA: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    const MODEL_ID: &str = "model-a";

    type Behavior = dyn Fn(&[f32]) -> Result<String, EngineError> + Send + Sync;

    struct FakeEngine {
        behavior: Arc<Behavior>,
    }

    impl LocalAsrEngine for FakeEngine {
        fn transcribe(
            &self,
            pcm16k: &[f32],
            _opts: &TranscribeOptions,
        ) -> Result<TranscriptionResult, EngineError> {
            let text = (self.behavior)(pcm16k)?;
            Ok(TranscriptionResult {
                text,
                language: None,
                duration: None,
            })
        }

        fn capabilities(&self) -> Capabilities {
            Capabilities {
                languages: vec!["ru".to_string()],
                translate: false,
            }
        }
    }

    /// Test harness: temp models dir + host with a fake engine that records
    /// the length of every decoded PCM buffer.
    struct Harness {
        _dir: tempfile::TempDir,
        host: Arc<LocalModelHost>,
        decoded_lens: Arc<Mutex<Vec<usize>>>,
        loads: Arc<AtomicUsize>,
    }

    fn manifest_json(id: &str) -> String {
        serde_json::json!({
            "schema": 1,
            "id": id,
            "name": "Test Model",
            "version": "1",
            "license": "MIT",
            "engine": "sherpa-onnx",
            "architecture": "whisper",
            "languages": ["ru"],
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

    fn harness_with<F>(behavior: F, timeout: Duration) -> Harness
    where
        F: Fn(&[f32]) -> Result<String, EngineError> + Send + Sync + 'static,
    {
        let dir = tempfile::tempdir().unwrap();
        let model_dir = dir.path().join(MODEL_ID);
        std::fs::create_dir_all(&model_dir).unwrap();
        std::fs::write(model_dir.join("manifest.json"), manifest_json(MODEL_ID)).unwrap();

        let decoded_lens: Arc<Mutex<Vec<usize>>> = Arc::default();
        let loads = Arc::new(AtomicUsize::new(0));
        let behavior: Arc<Behavior> = Arc::new(behavior);

        let loads_for_builder = loads.clone();
        let decoded_for_engine = decoded_lens.clone();
        let behavior_for_engine = behavior.clone();
        let builder: Builder = Arc::new(move |manifest: &LocalModelManifest, _dir: &Path| {
            loads_for_builder.fetch_add(1, Ordering::SeqCst);
            let decoded = decoded_for_engine.clone();
            let behavior = behavior_for_engine.clone();
            let _ = manifest;
            Ok(Box::new(FakeEngine {
                behavior: Arc::new(move |pcm: &[f32]| {
                    decoded.lock().unwrap().push(pcm.len());
                    behavior(pcm)
                }),
            }))
        });
        let registry = EngineRegistry::with([("whisper".to_string(), builder)]);
        let host = Arc::new(LocalModelHost::with_timeout(dir.path(), registry, timeout));
        Harness {
            _dir: dir,
            host,
            decoded_lens,
            loads,
        }
    }

    fn harness<F>(behavior: F) -> Harness
    where
        F: Fn(&[f32]) -> Result<String, EngineError> + Send + Sync + 'static,
    {
        harness_with(behavior, Duration::from_secs(5))
    }

    fn samples(secs: f32) -> Vec<f32> {
        vec![0.1; (TARGET_RATE as f32 * secs) as usize]
    }

    fn ru_options() -> TranscribeOptions {
        TranscribeOptions {
            language: Some("ru".to_string()),
            translate: false,
        }
    }

    fn lengths(h: &Harness) -> Vec<usize> {
        h.decoded_lens.lock().unwrap().clone()
    }

    #[test]
    fn error_codes_and_mapping_are_stable() {
        assert_eq!(PartialError::Cancelled.code(), "timeout");
        assert_eq!(PartialError::Host("x".into()).code(), "engine");

        assert!(matches!(
            PartialError::from(HostError::Timeout),
            PartialError::Cancelled
        ));
        match PartialError::from(HostError::Engine("boom".into())) {
            PartialError::Host(msg) => assert!(msg.contains("boom"), "message: {msg}"),
            other => panic!("expected Host, got {other:?}"),
        }
        match PartialError::from(HostError::ModelNotInstalled(MODEL_ID.into())) {
            PartialError::Host(msg) => assert!(msg.contains(MODEL_ID), "message: {msg}"),
            other => panic!("expected Host, got {other:?}"),
        }
    }

    #[test]
    fn defaults_match_contract() {
        let h = harness(|pcm| Ok(format!("n={}", pcm.len())));
        let p = PartialTranscriber::new(h.host.clone(), MODEL_ID, ru_options());
        assert_eq!(p.min_interval, PARTIAL_DEFAULT_INTERVAL);
        assert_eq!(p.min_interval, Duration::from_millis(500));
        assert_eq!(p.max_window_secs, PARTIAL_MAX_WINDOW_SECS);
        assert_eq!(p.max_window_secs, 25);
        assert_eq!(p.buffered_secs(), 0.0);
        assert_eq!(p.decode_count(), 0);
    }

    #[test]
    fn partial_transcriber_is_send() {
        fn assert_send<T: Send>() {}
        assert_send::<PartialTranscriber>();
    }

    #[tokio::test]
    async fn throttles_decodes_below_interval_and_min_new_audio() {
        let h = harness(|pcm| Ok(format!("n={}", pcm.len())));
        let mut p = PartialTranscriber::new(h.host.clone(), MODEL_ID, ru_options());
        let t0 = Instant::now();

        // 0.1 s: below the 0.3 s new-audio threshold, no decode.
        assert_eq!(p.push_at(&samples(0.1), t0).await.unwrap(), None);
        assert_eq!(p.decode_count(), 0);
        assert!(lengths(&h).is_empty());

        // +0.1 s at +100 ms: still 0.2 s new audio (< 0.3 s), no decode even
        // though the interval would allow it.
        assert_eq!(
            p.push_at(&samples(0.1), t0 + Duration::from_millis(100))
                .await
                .unwrap(),
            None
        );
        assert_eq!(p.decode_count(), 0);
        assert!(lengths(&h).is_empty());

        // +0.1 s crosses both thresholds (0.3 s new audio, no prior decode) → decode.
        let first = p
            .push_at(&samples(0.1), t0 + Duration::from_millis(200))
            .await
            .unwrap();
        assert_eq!(first.as_deref(), Some("n=4800"));
        assert_eq!(p.decode_count(), 1);
        assert_eq!(lengths(&h), vec![4800]);
        assert_eq!(h.loads.load(Ordering::SeqCst), 1);

        // +100 ms: interval not elapsed (new audio 0.1 s), no decode.
        assert_eq!(
            p.push_at(&samples(0.1), t0 + Duration::from_millis(300))
                .await
                .unwrap(),
            None
        );
        assert_eq!(p.decode_count(), 1);

        // interval elapsed but only 0.2 s of new audio since the last decode.
        assert_eq!(
            p.push_at(&samples(0.1), t0 + Duration::from_millis(900))
                .await
                .unwrap(),
            None
        );
        assert_eq!(p.decode_count(), 1);

        // +0.1 s more: 0.3 s new audio and interval elapsed → decode.
        let second = p
            .push_at(&samples(0.1), t0 + Duration::from_millis(1000))
            .await
            .unwrap();
        assert_eq!(second.as_deref(), Some("n=9600"));
        assert_eq!(p.decode_count(), 2);
        assert_eq!(lengths(&h), vec![4800, 9600]);
        // Model was loaded once and reused across partial decodes.
        assert_eq!(h.loads.load(Ordering::SeqCst), 1);
        assert!((p.buffered_secs() - 0.6).abs() < 1e-6);
    }

    #[tokio::test]
    async fn emits_only_when_text_changes() {
        let calls = Arc::new(AtomicUsize::new(0));
        let calls_for_fake = calls.clone();
        let h = harness(move |_pcm| {
            calls_for_fake.fetch_add(1, Ordering::SeqCst);
            Ok("привет".to_string())
        });
        let mut p = PartialTranscriber::new(h.host.clone(), MODEL_ID, ru_options());
        let t0 = Instant::now();

        // First decode emits the text.
        assert_eq!(
            p.push_at(&samples(0.5), t0).await.unwrap().as_deref(),
            Some("привет")
        );
        // Interval elapsed and enough new audio → decode still runs, but the
        // unchanged text is not emitted again.
        assert_eq!(
            p.push_at(&samples(0.5), t0 + Duration::from_millis(500))
                .await
                .unwrap(),
            None
        );
        assert_eq!(p.decode_count(), 2);
        assert_eq!(calls.load(Ordering::SeqCst), 2);
        assert_eq!(lengths(&h), vec![8000, 16000]);
        assert_eq!(h.loads.load(Ordering::SeqCst), 1);

        // finish returns the final text and re-decodes the buffered window.
        let final_text = p.finish().await.unwrap();
        assert_eq!(final_text, "привет");
        assert_eq!(calls.load(Ordering::SeqCst), 3);
        assert_eq!(*lengths(&h).last().unwrap(), 16000);
    }

    #[tokio::test]
    async fn empty_transcript_is_not_emitted() {
        let h = harness(|_pcm| Ok("   ".to_string()));
        let mut p = PartialTranscriber::new(h.host.clone(), MODEL_ID, ru_options());
        let t0 = Instant::now();
        assert_eq!(p.push_at(&samples(0.5), t0).await.unwrap(), None);
        assert_eq!(p.decode_count(), 1);
        assert_eq!(p.finish().await.unwrap(), "");
    }

    #[tokio::test]
    async fn window_cap_keeps_last_25_seconds() {
        let h = harness(|pcm| Ok(format!("n={}", pcm.len())));
        let mut p = PartialTranscriber::new(h.host.clone(), MODEL_ID, ru_options());
        let t0 = Instant::now();

        // 30 s of audio: first 5 s are 1.0, last 25 s are 2.0.
        let mut stream = vec![1.0f32; 5 * TARGET_RATE as usize];
        stream.extend(std::iter::repeat(2.0f32).take(25 * TARGET_RATE as usize));
        assert_eq!(stream.len(), 30 * TARGET_RATE as usize);

        let emitted = p.push_at(&stream, t0).await.unwrap();
        assert_eq!(emitted.as_deref(), Some("n=400000"));
        assert!((p.buffered_secs() - 25.0).abs() < 1e-9);
        assert_eq!(lengths(&h), vec![400_000]);
        assert_eq!(h.loads.load(Ordering::SeqCst), 1);

        // finish decodes the retained window (last 25 s), not the full 30 s.
        let final_text = p.finish().await.unwrap();
        assert_eq!(final_text, "n=400000");
        assert_eq!(lengths(&h), vec![400_000, 400_000]);

        // Further pushes keep the cap: 25 s max.
        let h2 = harness(|pcm| {
            // Verify the window starts at the newest audio: oldest kept sample is 2.0,
            // never the trimmed 1.0 prefix.
            assert_eq!(pcm[0], 2.0, "trimmed prefix leaked into window");
            Ok(format!("n={}", pcm.len()))
        });
        let mut p2 = PartialTranscriber::new(h2.host.clone(), MODEL_ID, ru_options());
        let mut stream2 = vec![1.0f32; 5 * TARGET_RATE as usize];
        stream2.extend(std::iter::repeat(2.0f32).take(25 * TARGET_RATE as usize));
        p2.push_at(&stream2, t0).await.unwrap();
        p2.push_at(&samples(1.0), t0 + Duration::from_secs(1))
            .await
            .unwrap();
        assert!((p2.buffered_secs() - 25.0).abs() < 1e-9);
        assert_eq!(lengths(&h2), vec![400_000, 400_000]);
    }

    #[tokio::test]
    async fn custom_window_cap() {
        let h = harness(|pcm| Ok(format!("n={}", pcm.len())));
        let mut p =
            PartialTranscriber::new(h.host.clone(), MODEL_ID, ru_options()).with_max_window_secs(2);
        let t0 = Instant::now();
        p.push_at(&samples(3.0), t0).await.unwrap();
        assert!((p.buffered_secs() - 2.0).abs() < 1e-6);
        assert_eq!(lengths(&h), vec![32_000]);
    }

    #[tokio::test]
    async fn finish_transcribes_whole_buffer_even_below_threshold() {
        let h = harness(|pcm| Ok(format!("n={}", pcm.len())));
        let mut p = PartialTranscriber::new(h.host.clone(), MODEL_ID, ru_options());
        let t0 = Instant::now();

        // Two small pushes never trigger a partial decode.
        assert_eq!(p.push_at(&samples(0.1), t0).await.unwrap(), None);
        assert_eq!(p.push_at(&samples(0.1), t0).await.unwrap(), None);
        assert_eq!(p.decode_count(), 0);
        assert!(lengths(&h).is_empty());

        // finish decodes everything buffered so far.
        let final_text = p.finish().await.unwrap();
        assert_eq!(final_text, "n=3200");
        assert_eq!(lengths(&h), vec![3200]);
        assert_eq!(h.loads.load(Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn finish_on_empty_buffer_returns_empty_without_decoding() {
        let h = harness(|_pcm| Ok("should not run".to_string()));
        let p = PartialTranscriber::new(h.host.clone(), MODEL_ID, ru_options());
        assert_eq!(p.finish().await.unwrap(), "");
        assert!(lengths(&h).is_empty());
        assert_eq!(h.loads.load(Ordering::SeqCst), 0);
    }

    #[tokio::test]
    async fn error_keeps_state_and_allows_retry() {
        let calls = Arc::new(AtomicUsize::new(0));
        let calls_for_fake = calls.clone();
        let h = harness(move |pcm| {
            if calls_for_fake.fetch_add(1, Ordering::SeqCst) == 0 {
                Err(EngineError::Infer("boom".to_string()))
            } else {
                Ok(format!("n={}", pcm.len()))
            }
        });
        let mut p = PartialTranscriber::new(h.host.clone(), MODEL_ID, ru_options());
        let t0 = Instant::now();

        let err = p.push_at(&samples(0.5), t0).await.unwrap_err();
        match err {
            PartialError::Host(msg) => assert!(msg.contains("boom"), "message: {msg}"),
            other => panic!("expected PartialError::Host, got {other:?}"),
        }
        // State preserved: audio still buffered, throttle not advanced.
        assert!((p.buffered_secs() - 0.5).abs() < 1e-6);
        assert_eq!(p.decode_count(), 0);
        assert_eq!(h.loads.load(Ordering::SeqCst), 1);

        // Retry on the very next push (no need to wait a full interval) works
        // and decodes the full buffered audio.
        let emitted = p
            .push_at(&samples(0.1), t0 + Duration::from_millis(1))
            .await
            .unwrap();
        assert_eq!(emitted.as_deref(), Some("n=9600"));
        assert_eq!(p.decode_count(), 1);
        assert_eq!(lengths(&h), vec![8000, 9600]);

        // finish still works after a recovered error.
        assert_eq!(p.finish().await.unwrap(), "n=9600");
    }

    #[tokio::test]
    async fn timeout_maps_to_cancelled_and_allows_retry() {
        let calls = Arc::new(AtomicUsize::new(0));
        let calls_for_fake = calls.clone();
        // First decode is slow (exceeds 20 ms host timeout), retry is fast.
        let h = harness_with(
            move |pcm| {
                if calls_for_fake.fetch_add(1, Ordering::SeqCst) == 0 {
                    std::thread::sleep(Duration::from_millis(80));
                }
                Ok(format!("n={}", pcm.len()))
            },
            Duration::from_millis(20),
        );
        let mut p = PartialTranscriber::new(h.host.clone(), MODEL_ID, ru_options());
        let t0 = Instant::now();

        let err = p.push_at(&samples(0.5), t0).await.unwrap_err();
        assert!(matches!(err, PartialError::Cancelled), "got {err:?}");
        assert_eq!(p.decode_count(), 0);
        assert!((p.buffered_secs() - 0.5).abs() < 1e-6);

        // Let the abandoned blocking task finish, then retry.
        tokio::time::sleep(Duration::from_millis(120)).await;
        let emitted = p
            .push_at(&samples(0.1), t0 + Duration::from_millis(200))
            .await
            .unwrap();
        assert_eq!(emitted.as_deref(), Some("n=9600"));
        assert_eq!(p.decode_count(), 1);
        assert_eq!(h.loads.load(Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn reset_clears_buffer_throttle_and_emitted_text() {
        let h = harness(|_pcm| Ok("const".to_string()));
        let mut p = PartialTranscriber::new(h.host.clone(), MODEL_ID, ru_options());
        let t0 = Instant::now();

        assert_eq!(
            p.push_at(&samples(0.5), t0).await.unwrap().as_deref(),
            Some("const")
        );
        assert_eq!(p.decode_count(), 1);
        assert!((p.buffered_secs() - 0.5).abs() < 1e-6);

        p.reset();
        assert_eq!(p.buffered_secs(), 0.0);
        assert_eq!(p.decode_count(), 0);

        // After reset the old text is forgotten and the throttle is cleared:
        // 0.3 s of audio at a time virtually equal to the old decode start
        // decodes immediately and emits again.
        let emitted = p
            .push_at(&samples(0.3), t0 + Duration::from_millis(1))
            .await
            .unwrap();
        assert_eq!(emitted.as_deref(), Some("const"));
        assert_eq!(p.decode_count(), 1);
        // Only the post-reset audio was decoded.
        assert_eq!(*lengths(&h).last().unwrap(), 4800);
    }
}
