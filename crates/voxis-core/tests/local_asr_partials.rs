//! Opt-in end-to-end bench for backend partial results (Task R8).
//!
//! Streams the clean Russian TTS fixture
//! `/Users/ish/work/gigaam-eval/audio/tts/01.wav` (16 kHz mono PCM_16, ~3.2 s,
//! «Привет, это тест диктовки на русском языке.») into a real
//! [`PartialTranscriber`] backed by the real stack (`wav_to_pcm16k` →
//! `LocalModelHost` → `EngineRegistry::builtin` → sherpa-onnx GigaAM-v4 RNN-T
//! int8) in 100 ms chunks with the default 500 ms partial interval, using the
//! real wall clock.
//!
//! Like `local_asr_golden.rs`, the whole file is compiled only with the
//! `local-asr` feature, and the test is `#[ignore]` so it never runs in CI:
//!
//! ```bash
//! VOXIS_LOCAL_MODEL_DIR=/tmp/g0b-models \
//!   cargo test -p voxis-core --features local-asr --test local_asr_partials \
//!   -- --ignored --nocapture
//! ```
//!
//! `VOXIS_LOCAL_MODEL_DIR` follows the same contract as `local_asr_golden.rs`:
//! either the app models layout (`<root>/gigaam-v4-rnnt-int8/manifest.json`)
//! or the raw G0b download layout (`<root>/gigaam/`), in which case a
//! temporary models root with symlinks + the bundled catalog manifest is
//! staged. When unset the test returns early with a skip line.
//! `VOXIS_LOCAL_GOLDEN_WAV` overrides the fixture path.
//!
//! Output: cold (model load + full decode) latency, then one line per partial
//! decode (`buffer` seconds, `decode` ms, `rtf`, emitted text or unchanged),
//! the partial timeline snapshots, and the final `finish()` text/latency.

#![cfg(feature = "local-asr")]

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use voxis_core::transcription::local::{
    find_in_catalog, wav_to_pcm16k, EngineRegistry, LocalModelHost, PartialTranscriber, TARGET_RATE,
};
use voxis_core::transcription::TranscribeOptions;

const GIGAAM_ID: &str = "gigaam-v4-rnnt-int8";
const GIGAAM_RAW_DIR: &str = "gigaam";
const DEFAULT_TTS_WAV: &str = "/Users/ish/work/gigaam-eval/audio/tts/01.wav";

/// Expected GigaAM text after normalization (same as `local_asr_golden.rs`).
const GIGAAM_EXPECTED_NORMALIZED: &str = "привет это тест диктовки на русском языке";

/// Partial interval under test (the default).
const PARTIAL_INTERVAL: Duration = Duration::from_millis(500);
/// Stream chunk size: 100 ms of 16 kHz audio.
const CHUNK_MS: usize = 100;

/// Normalize text for comparison: lowercase, `ё → е`, punctuation → space,
/// collapse whitespace (identical to `local_asr_golden.rs`).
fn normalize(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut prev_space = true;
    for ch in text.chars().flat_map(|c| c.to_lowercase()) {
        let mapped = match ch {
            'ё' => Some('е'),
            c if c.is_alphanumeric() => Some(c),
            _ => None,
        };
        match mapped {
            Some(c) => {
                out.push(c);
                prev_space = false;
            }
            None => {
                if !prev_space {
                    out.push(' ');
                    prev_space = true;
                }
            }
        }
    }
    if out.ends_with(' ') {
        out.pop();
    }
    out
}

struct PreparedModelRoot {
    root: PathBuf,
    _staging: Option<tempfile::TempDir>,
}

impl PreparedModelRoot {
    fn path(&self) -> &Path {
        &self.root
    }
}

#[cfg(unix)]
fn link_file(src: &Path, dst: &Path) -> std::io::Result<()> {
    std::os::unix::fs::symlink(src, dst)
}

#[cfg(not(unix))]
fn link_file(src: &Path, dst: &Path) -> std::io::Result<()> {
    std::fs::hard_link(src, dst).or_else(|_| std::fs::copy(src, dst).map(|_| ()))
}

/// Resolve/stage the model root for `model_id` from `VOXIS_LOCAL_MODEL_DIR`
/// (same contract as `local_asr_golden.rs`).
fn prepare_model_root(env_root: &Path, model_id: &str, raw_dir_name: &str) -> PreparedModelRoot {
    let env_root = std::fs::canonicalize(env_root).unwrap_or_else(|e| {
        panic!(
            "VOXIS_LOCAL_MODEL_DIR points to '{}', which cannot be resolved: {e}",
            env_root.display()
        )
    });

    if env_root.join(model_id).join("manifest.json").is_file() {
        return PreparedModelRoot {
            root: env_root,
            _staging: None,
        };
    }

    let raw_dir = env_root.join(raw_dir_name);
    if raw_dir.is_dir() {
        let manifest = find_in_catalog(model_id).unwrap_or_else(|| {
            panic!("bundled catalog has no entry for '{model_id}' (needed to stage raw layout)")
        });
        let staging = tempfile::tempdir().expect("create staging models root");
        let model_dir = staging.path().join(model_id);
        std::fs::create_dir_all(&model_dir).expect("create staged model directory");

        for file in &manifest.files {
            let src = raw_dir.join(&file.path);
            if !src.is_file() {
                panic!(
                    "raw model dir '{}' is missing '{}' (expected at {})",
                    raw_dir.display(),
                    file.path,
                    src.display()
                );
            }
            let dst = model_dir.join(&file.path);
            link_file(&src, &dst).unwrap_or_else(|e| {
                panic!("failed to link {} -> {}: {e}", src.display(), dst.display())
            });
        }

        let manifest_json =
            serde_json::to_string_pretty(&manifest).expect("serialize catalog manifest");
        std::fs::write(model_dir.join("manifest.json"), manifest_json)
            .expect("write staged manifest.json");

        return PreparedModelRoot {
            root: staging.path().to_path_buf(),
            _staging: Some(staging),
        };
    }

    panic!(
        "model '{model_id}' not found under VOXIS_LOCAL_MODEL_DIR='{}': expected either \
         '{}/{}/manifest.json' (app models layout) or the raw G0b layout '{}/{}' with the \
         catalog files ({}). See local_asr_golden.rs for the env contract.",
        env_root.display(),
        env_root.display(),
        model_id,
        env_root.display(),
        raw_dir_name,
        raw_dir.display(),
    );
}

fn model_root_from_env() -> Option<PathBuf> {
    match std::env::var_os("VOXIS_LOCAL_MODEL_DIR") {
        Some(value) if !value.is_empty() => Some(PathBuf::from(value)),
        _ => {
            eprintln!(
                "[partials] skipping local ASR partials bench: VOXIS_LOCAL_MODEL_DIR is not set \
                 (opt-in with --ignored; see local_asr_partials.rs)"
            );
            None
        }
    }
}

fn fixture_wav_path() -> PathBuf {
    match std::env::var_os("VOXIS_LOCAL_GOLDEN_WAV") {
        Some(value) if !value.is_empty() => PathBuf::from(value),
        _ => PathBuf::from(DEFAULT_TTS_WAV),
    }
}

fn load_fixture_pcm16k() -> Vec<f32> {
    let wav_path = fixture_wav_path();
    let wav = std::fs::read(&wav_path).unwrap_or_else(|e| {
        panic!(
            "failed to read TTS fixture '{}': {e} (set VOXIS_LOCAL_GOLDEN_WAV to override)",
            wav_path.display()
        )
    });
    let pcm = wav_to_pcm16k(&wav)
        .unwrap_or_else(|e| panic!("failed to decode '{}': {e}", wav_path.display()));
    assert!(!pcm.is_empty(), "fixture decoded to empty PCM");
    pcm
}

fn ru_options() -> TranscribeOptions {
    TranscribeOptions {
        language: Some("ru".to_string()),
        translate: false,
    }
}

/// One recorded partial decode event (kept for post-run summary/assertions).
struct DecodeEvent {
    buffer_secs: f64,
    decode: Duration,
    rtf: f64,
    emitted: bool,
}

/// Latency of the last partial decode at a given buffer size (for the report).
fn max_rtf(events: &[DecodeEvent]) -> f64 {
    events.iter().map(|e| e.rtf).fold(0.0, f64::max)
}

/// Decode events whose buffer is within ±0.15 s of `secs`.
fn decode_near(events: &[DecodeEvent], secs: f64) -> Option<&DecodeEvent> {
    events
        .iter()
        .filter(|e| (e.buffer_secs - secs).abs() <= 0.15)
        .min_by(|a, b| {
            (a.buffer_secs - secs)
                .abs()
                .partial_cmp(&(b.buffer_secs - secs).abs())
                .unwrap()
        })
}

#[tokio::test]
#[ignore = "needs local models; set VOXIS_LOCAL_MODEL_DIR"]
async fn gigaam_partials_stream_tts_fixture() {
    let Some(env_root) = model_root_from_env() else {
        return;
    };
    let prepared = prepare_model_root(&env_root, GIGAAM_ID, GIGAAM_RAW_DIR);
    let pcm = load_fixture_pcm16k();
    let audio_secs = pcm.len() as f64 / TARGET_RATE as f64;
    let opts = ru_options();

    let host = Arc::new(LocalModelHost::new(
        prepared.path(),
        EngineRegistry::builtin(),
    ));

    // Cold baseline: one full decode on a fresh host includes the lazy model
    // load. This warms the engine for the streaming loop so the partials show
    // warm inference latency only (reported separately).
    let cold_start = Instant::now();
    let cold = host
        .transcribe(GIGAAM_ID, pcm.clone(), opts.clone())
        .await
        .expect("cold gigaam transcription");
    let cold_elapsed = cold_start.elapsed();
    assert_eq!(
        normalize(&cold.text),
        GIGAAM_EXPECTED_NORMALIZED,
        "cold normalized mismatch; raw: {:?}",
        cold.text
    );
    eprintln!(
        "[partials] cold full decode: audio={:.3}s cold={:.3}ms cold_rtf={:.3} raw={:?}",
        audio_secs,
        cold_elapsed.as_secs_f64() * 1000.0,
        cold_elapsed.as_secs_f64() / audio_secs,
        cold.text
    );

    // Warm probe decodes at exact buffer sizes (1 s / 2 s / 3 s) for the
    // report's latency-vs-buffer-length table. The engine is already loaded.
    let rate = TARGET_RATE as usize;
    for &secs in &[1.0f64, 2.0, 3.0] {
        let n = (rate as f64 * secs) as usize;
        if n > pcm.len() {
            continue;
        }
        let probe_start = Instant::now();
        let probe = host
            .transcribe(GIGAAM_ID, pcm[..n].to_vec(), opts.clone())
            .await
            .expect("warm probe transcription");
        let probe_elapsed = probe_start.elapsed();
        eprintln!(
            "[partials] probe buffer={:.1}s decode={:.1}ms rtf={:.3} raw={:?}",
            secs,
            probe_elapsed.as_secs_f64() * 1000.0,
            probe_elapsed.as_secs_f64() / secs,
            probe.text
        );
    }

    // Stream 100 ms chunks with the real wall clock; the transcriber throttles
    // on real `Instant::now()`.
    let mut partials = PartialTranscriber::new(host.clone(), GIGAAM_ID, opts.clone())
        .with_interval(PARTIAL_INTERVAL);
    let chunk_samples = TARGET_RATE as usize * CHUNK_MS / 1000;
    assert_eq!(chunk_samples, 1600);

    let mut events: Vec<DecodeEvent> = Vec::new();
    let mut snapshots: Vec<(f64, String)> = Vec::new();
    let mut current_text = String::new();
    let mut total_decode = Duration::ZERO;
    let stream_start = Instant::now();

    for chunk in pcm.chunks(chunk_samples) {
        let decodes_before = partials.decode_count();
        let push_start = Instant::now();
        let pushed = partials
            .push(chunk)
            .await
            .expect("partial push should not fail");
        let push_elapsed = push_start.elapsed();

        if partials.decode_count() > decodes_before {
            // This push actually ran a decode; `push_elapsed` is its latency.
            let buffer_secs = partials.buffered_secs();
            let rtf = push_elapsed.as_secs_f64() / buffer_secs.max(f64::EPSILON);
            if let Some(text) = pushed.as_ref() {
                current_text = text.clone();
                snapshots.push((buffer_secs, text.clone()));
            }
            eprintln!(
                "[partials] decode buffer={:.2}s latency={:.1}ms rtf={:.3} {}",
                buffer_secs,
                push_elapsed.as_secs_f64() * 1000.0,
                rtf,
                match pushed.as_ref() {
                    Some(text) => format!("emit={text:?}"),
                    None => "(unchanged)".to_string(),
                }
            );
            total_decode += push_elapsed;
            events.push(DecodeEvent {
                buffer_secs,
                decode: push_elapsed,
                rtf,
                emitted: pushed.is_some(),
            });
        } else {
            assert!(
                pushed.is_none(),
                "no decode means nothing can be emitted, got {pushed:?}"
            );
        }

        // Simulate real-time arrival of the next 100 ms chunk.
        tokio::time::sleep(Duration::from_millis(CHUNK_MS as u64)).await;
    }
    let stream_wall = stream_start.elapsed();

    // Final decode of the whole buffered window.
    let finish_start = Instant::now();
    let final_text = partials.finish().await.expect("final partial finish");
    let finish_elapsed = finish_start.elapsed();

    let normalized_final = normalize(&final_text);
    eprintln!(
        "[partials] summary: audio={:.3}s chunks={} decodes={} emits={} \
         total_decode={:.1}ms avg_decode={:.1}ms stream_wall={:.3}s finish={:.1}ms",
        audio_secs,
        pcm.chunks(chunk_samples).count(),
        events.len(),
        snapshots.len(),
        total_decode.as_secs_f64() * 1000.0,
        if events.is_empty() {
            0.0
        } else {
            total_decode.as_secs_f64() * 1000.0 / events.len() as f64
        },
        stream_wall.as_secs_f64(),
        finish_elapsed.as_secs_f64() * 1000.0,
    );
    eprintln!("[partials] timeline:");
    for (i, (at, text)) in snapshots.iter().enumerate() {
        eprintln!("[partials]   {i}: @{at:.2}s {text:?}");
    }
    // A compact per-buffer-size digest for the R8 report (1 s / 2 s / 3 s).
    for target in [1.0f64, 2.0, 3.0] {
        if let Some(ev) = decode_near(&events, target) {
            eprintln!(
                "[partials] digest buffer~{target:.1}s: at={:.2}s decode={:.1}ms rtf={:.3} emitted={}",
                ev.buffer_secs,
                ev.decode.as_secs_f64() * 1000.0,
                ev.rtf,
                ev.emitted
            );
        }
    }
    eprintln!(
        "[partials] max_warm_rtf={:.3} last_text={:?}",
        max_rtf(&events),
        current_text
    );
    eprintln!(
        "[partials] final: {:?} normalized={:?}",
        final_text, normalized_final
    );

    assert!(
        !snapshots.is_empty(),
        "expected at least one emitted partial snapshot during a {audio_secs:.1}s stream"
    );
    assert_eq!(
        normalized_final, GIGAAM_EXPECTED_NORMALIZED,
        "final normalized transcript mismatch; raw: {:?}",
        final_text
    );
}
