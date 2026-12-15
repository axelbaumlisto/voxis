//! Golden end-to-end tests for local ASR (PLAN §5 row 10 / Task 10).
//!
//! These tests exercise the *real* stack — WAV decode/resample
//! (`local::audio`) → long-lived `LocalModelHost` → `EngineRegistry::builtin`
//! → sherpa-onnx static engine — against the clean Russian TTS fixture
//! `/Users/ish/work/gigaam-eval/audio/tts/01.wav` (16 kHz mono PCM_16, ~3.2 s):
//!
//! > «Привет, это тест диктовки на русском языке.»
//!
//! They are **opt-in** and never run in CI:
//! - the whole file is compiled only with the `local-asr` feature
//!   (`#![cfg(feature = "local-asr")]`), so `cargo check -p voxis-core`
//!   without the feature still compiles (as an empty integration-test crate);
//! - both tests are `#[ignore]`; run them with `--ignored --nocapture`.
//!
//! ## Environment contract
//!
//! - `VOXIS_LOCAL_MODEL_DIR` — **required** to actually run. When unset the
//!   tests return early and print a skip line (`eprintln!`), so
//!   `cargo test -p voxis-core --features local-asr --test local_asr_golden`
//!   (without `--ignored`) reports them ignored and exits successfully.
//!   When set, the directory must point to a **models root** laid out like
//!   the app's `<app data>/models/` directory:
//!
//!   ```text
//!   <VOXIS_LOCAL_MODEL_DIR>/
//!     gigaam-v4-rnnt-int8/       manifest.json + encoder.int8.onnx etc.
//!     whisper-large-v3-turbo-int8/  manifest.json + turbo-*.onnx etc.
//!   ```
//!
//!   (`gigaam-v4-rnnt-int8` is tested by the GigaAM test and
//!   `whisper-large-v3-turbo-int8` by the Whisper test; each test only needs
//!   its own model directory to exist.)
//!
//!   **Convenience for the G0b / dev model download** (`/tmp/g0b-models`,
//!   which has raw `gigaam/` and `whisper/` subdirectories from Hugging Face
//!   with *no* `manifest.json`): if the standard `<id>/manifest.json` is not
//!   present but the raw `gigaam/` or `whisper/` subdirectory is, the test
//!   stages a temporary models root with symlinks to the raw model files and
//!   writes `manifest.json` from the bundled catalog (`local::catalog()`).
//!   This keeps the env var usable directly with the G0b download dir while
//!   still exercising the same manifest validation and engine code path as
//!   an installed model.
//!
//! - `VOXIS_LOCAL_GOLDEN_WAV` — optional override for the TTS fixture path
//!   (defaults to `/Users/ish/work/gigaam-eval/audio/tts/01.wav`).
//!
//! When `VOXIS_LOCAL_MODEL_DIR` is set but neither layout contains the needed
//! model (or the WAV is missing), the test fails loudly with the checked
//! paths rather than silently skipping.
//!
//! ## Measurements
//!
//! Each test prints the raw model output, the normalized text and RTF:
//! - `cold_rtf` includes the one-time lazy model load (first `transcribe`
//!   call on a fresh host), useful as the first-dictation latency;
//! - `warm_rtf` is pure inference (second call on the same loaded host),
//!   computed as `inference_time / audio_duration` and comparable to the
//!   G0b report numbers (~0.032 GigaAM, ~0.55 Whisper on CPU).

#![cfg(feature = "local-asr")]

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use voxis_core::transcription::local::{
    find_in_catalog, wav_to_pcm16k, EngineRegistry, LocalModelHost, TARGET_RATE,
};
use voxis_core::transcription::TranscribeOptions;

const GIGAAM_ID: &str = "gigaam-v4-rnnt-int8";
const WHISPER_ID: &str = "whisper-large-v3-turbo-int8";

/// Raw directory names in the G0b download dir (`/tmp/g0b-models/{gigaam,whisper}`).
const GIGAAM_RAW_DIR: &str = "gigaam";
const WHISPER_RAW_DIR: &str = "whisper";

const DEFAULT_TTS_WAV: &str = "/Users/ish/work/gigaam-eval/audio/tts/01.wav";

/// Expected GigaAM text after normalization: lowercase, `ё → е`, punctuation
/// replaced by spaces, whitespace collapsed (matches the G0b WER
/// normalization).
const GIGAAM_EXPECTED_NORMALIZED: &str = "привет это тест диктовки на русском языке";

/// Looser word-level check for Whisper: it must contain all key words of the
/// reference sentence. Any punctuation or an extra filler word is tolerated.
const WHISPER_REQUIRED_WORDS: &[&str] = &["привет", "тест", "диктовки", "русском", "языке"];

/// Normalize model/hypothesis text for comparison: lowercase, `ё → е`,
/// punctuation → space, collapse whitespace.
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

/// Models root staged for one test. `_staging` keeps the temporary directory
/// alive for the duration of the host's use.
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

/// Resolve the model root for `model_id` from `VOXIS_LOCAL_MODEL_DIR`.
///
/// Standard layout `<root>/<id>/manifest.json` is used in place. If instead
/// the raw G0b layout `<root>/<raw_dir>/` exists (no manifests), stage a temp
/// models root with symlinks to the raw files and the manifest from the
/// bundled catalog.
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
         catalog files ({}). See the local_asr_golden.rs header for the env contract.",
        env_root.display(),
        env_root.display(),
        model_id,
        env_root.display(),
        raw_dir_name,
        raw_dir.display(),
    );
}

/// Read `VOXIS_LOCAL_MODEL_DIR`; print a skip line and return `None` when unset.
fn model_root_from_env() -> Option<PathBuf> {
    match std::env::var_os("VOXIS_LOCAL_MODEL_DIR") {
        Some(value) if !value.is_empty() => Some(PathBuf::from(value)),
        _ => {
            eprintln!(
                "[golden] skipping local ASR golden test: VOXIS_LOCAL_MODEL_DIR is not set \
                 (opt-in with --ignored; see local_asr_golden.rs)"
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

#[tokio::test]
#[ignore = "needs local models; set VOXIS_LOCAL_MODEL_DIR"]
async fn gigaam_golden_transcribes_tts_fixture() {
    let Some(env_root) = model_root_from_env() else {
        return;
    };
    let prepared = prepare_model_root(&env_root, GIGAAM_ID, GIGAAM_RAW_DIR);
    let pcm = load_fixture_pcm16k();
    let audio_secs = pcm.len() as f64 / TARGET_RATE as f64;

    let host = Arc::new(LocalModelHost::new(
        prepared.path(),
        EngineRegistry::builtin(),
    ));
    let opts = ru_options();

    // Cold call: includes the one-time lazy model load (first dictation latency).
    let cold_start = Instant::now();
    let cold = host
        .transcribe(GIGAAM_ID, pcm.clone(), opts.clone())
        .await
        .expect("gigaam golden transcription");
    let cold_elapsed = cold_start.elapsed();
    let cold_rtf = cold_elapsed.as_secs_f64() / audio_secs;

    // Warm call: pure inference on the already-loaded engine (comparable to G0b RTF).
    let warm_start = Instant::now();
    let warm = host
        .transcribe(GIGAAM_ID, pcm.clone(), opts)
        .await
        .expect("gigaam golden transcription (warm)");
    let warm_elapsed = warm_start.elapsed();
    let warm_rtf = warm_elapsed.as_secs_f64() / audio_secs;

    let normalized = normalize(&cold.text);
    let warm_normalized = normalize(&warm.text);

    eprintln!(
        "[golden] {}: audio={:.3}s cold={:.3}s cold_rtf={:.3} warm={:.3}s warm_rtf={:.3} \
         raw={:?} normalized={:?}",
        GIGAAM_ID,
        audio_secs,
        cold_elapsed.as_secs_f64(),
        cold_rtf,
        warm_elapsed.as_secs_f64(),
        warm_rtf,
        cold.text,
        normalized
    );

    assert_eq!(
        normalized, GIGAAM_EXPECTED_NORMALIZED,
        "gigaam normalized transcript mismatch; raw text: {:?}",
        cold.text
    );
    assert_eq!(
        warm_normalized, GIGAAM_EXPECTED_NORMALIZED,
        "gigaam warm normalized transcript mismatch; raw text: {:?}",
        warm.text
    );
    assert!(
        warm_rtf < 1.0,
        "gigaam warm RTF {warm_rtf:.3} should be well under real time on CPU"
    );
}

#[tokio::test]
#[ignore = "needs local models; set VOXIS_LOCAL_MODEL_DIR"]
async fn whisper_golden_transcribes_tts_fixture() {
    let Some(env_root) = model_root_from_env() else {
        return;
    };
    let prepared = prepare_model_root(&env_root, WHISPER_ID, WHISPER_RAW_DIR);
    let pcm = load_fixture_pcm16k();
    let audio_secs = pcm.len() as f64 / TARGET_RATE as f64;

    let host = Arc::new(LocalModelHost::new(
        prepared.path(),
        EngineRegistry::builtin(),
    ));
    let opts = ru_options();

    // Cold call: includes the one-time lazy model load.
    let cold_start = Instant::now();
    let cold = host
        .transcribe(WHISPER_ID, pcm.clone(), opts.clone())
        .await
        .expect("whisper golden transcription");
    let cold_elapsed = cold_start.elapsed();
    let cold_rtf = cold_elapsed.as_secs_f64() / audio_secs;

    // Warm call: pure inference on the already-loaded engine.
    let warm_start = Instant::now();
    let warm = host
        .transcribe(WHISPER_ID, pcm.clone(), opts)
        .await
        .expect("whisper golden transcription (warm)");
    let warm_elapsed = warm_start.elapsed();
    let warm_rtf = warm_elapsed.as_secs_f64() / audio_secs;

    let normalized = normalize(&cold.text);
    let warm_normalized = normalize(&warm.text);

    eprintln!(
        "[golden] {}: audio={:.3}s cold={:.3}s cold_rtf={:.3} warm={:.3}s warm_rtf={:.3} \
         raw={:?} normalized={:?}",
        WHISPER_ID,
        audio_secs,
        cold_elapsed.as_secs_f64(),
        cold_rtf,
        warm_elapsed.as_secs_f64(),
        warm_rtf,
        cold.text,
        normalized
    );

    for &word in WHISPER_REQUIRED_WORDS {
        assert!(
            normalized.contains(word),
            "whisper normalized transcript missing key word '{word}': {:?} (raw: {:?})",
            normalized,
            cold.text
        );
        assert!(
            warm_normalized.contains(word),
            "whisper warm normalized transcript missing key word '{word}': {:?} (raw: {:?})",
            warm_normalized,
            warm.text
        );
    }
    assert!(
        warm_rtf < 1.0,
        "whisper warm RTF {warm_rtf:.3} should still be faster than real time (G0b ~0.55)"
    );
}
