//! R9 CoreML execution-provider probe + benchmark (macOS only, opt-in).
//!
//! Verifies the two claims behind `runtime.provider = "coreml"` on this Mac:
//!
//! 1. **Direct probe.** Create a raw `sherpa_onnx::OfflineRecognizer` with
//!    `provider = "coreml"` for the GigaAM-v4 RNN-T int8 model. This bypasses
//!    the voxis fallback (`sherpa::create_with_provider_fallback`) so we can
//!    see whether the ONNX Runtime CoreML EP is actually present/usable in the
//!    prebuilt static libraries, or whether sherpa-onnx / ORT silently falls
//!    back to CPU (detected by capturing the C/C++ stderr of the create+decode
//!    call, e.g. `CoreML is for Apple only ... Fallback to cpu!`).
//! 2. **Engine path.** Run the real stack (`LocalModelHost` +
//!    `EngineRegistry::builtin`, GigaAM manifest staged from the catalog with
//!    `runtime.provider` overridden) twice: once with `provider = "coreml"`
//!    (which falls back to CPU on create failure) and once with
//!    `provider = "cpu"`. Both must transcribe the clean Russian TTS fixture
//!    to the golden text; cold/warm latency, RTF and RSS are printed for
//!    comparison.
//!
//! ## Running
//!
//! ```bash
//! VOXIS_LOCAL_MODEL_DIR=/tmp/g0b-models \
//!   cargo test -p voxis-core --features local-asr --test local_asr_coreml \
//!   -- --ignored --nocapture
//! ```
//!
//! Environment:
//! - `VOXIS_LOCAL_MODEL_DIR` — required models root, same contract as
//!   `local_asr_golden.rs`: either `<root>/gigaam-v4-rnnt-int8/manifest.json`
//!   or the raw G0b layout `<root>/gigaam/` (staged into a temp dir with
//!   symlinks + manifest from `local::catalog()`). When unset the test prints
//!   a skip line and returns.
//! - `VOXIS_LOCAL_GOLDEN_WAV` — optional WAV override (default
//!   `/Users/ish/work/gigaam-eval/audio/tts/01.wav`).
//! - `VOXIS_R9_PROVIDER` — optional `coreml` or `cpu` to run only that engine
//!   variant in a fresh process (isolates peak RSS per provider; skips the
//!   direct probe). Unset runs the direct probe plus both variants.
//!
//! All model files are symlinked into a temporary models root and the
//! manifest is rewritten there with the requested provider, so the real
//! `/tmp/g0b-models` contents are never modified.
//!
//! The whole file is compiled only with `local-asr` on macOS; the test is
//! `#[ignore]` and never runs in CI.

#![cfg(all(feature = "local-asr", target_os = "macos"))]

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use sherpa_onnx::{OfflineRecognizer, OfflineRecognizerConfig, OfflineTransducerModelConfig};
use voxis_core::transcription::local::{
    find_in_catalog, wav_to_pcm16k, EngineRegistry, LocalModelHost, LocalModelManifest,
    TARGET_RATE,
};
use voxis_core::transcription::TranscribeOptions;

const GIGAAM_ID: &str = "gigaam-v4-rnnt-int8";
const GIGAAM_RAW_DIR: &str = "gigaam";
const DEFAULT_TTS_WAV: &str = "/Users/ish/work/gigaam-eval/audio/tts/01.wav";
const GIGAAM_EXPECTED_NORMALIZED: &str = "привет это тест диктовки на русском языке";

/// Number of warm inference iterations averaged per provider variant.
const WARM_ITERS: usize = 5;

/// Same normalization as `local_asr_golden.rs`: lowercase, `ё → е`,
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

fn model_root_from_env() -> Option<PathBuf> {
    match std::env::var_os("VOXIS_LOCAL_MODEL_DIR") {
        Some(value) if !value.is_empty() => Some(PathBuf::from(value)),
        _ => {
            eprintln!(
                "[coreml] skipping CoreML probe: VOXIS_LOCAL_MODEL_DIR is not set \
                 (opt-in with --ignored; see local_asr_coreml.rs)"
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

/// Models root staged for one provider variant. `_staging` keeps the temp
/// directory (symlinks + rewritten manifest.json) alive while the host uses it.
struct PreparedModelRoot {
    root: PathBuf,
    manifest: LocalModelManifest,
    _staging: tempfile::TempDir,
}

impl PreparedModelRoot {
    fn path(&self) -> &Path {
        &self.root
    }

    fn model_dir(&self) -> PathBuf {
        self.root.join(&self.manifest.id)
    }
}

#[cfg(unix)]
fn link_file(src: &Path, dst: &Path) -> std::io::Result<()> {
    std::os::unix::fs::symlink(src, dst)
}

/// Resolve the source model files from `env_root` (standard models layout or
/// raw G0b layout), symlink them into a fresh temp models root, and write a
/// manifest with `runtime.provider = provider`.
fn prepare_model_root(
    env_root: &Path,
    model_id: &str,
    raw_dir_name: &str,
    provider: &str,
) -> PreparedModelRoot {
    let env_root = std::fs::canonicalize(env_root).unwrap_or_else(|e| {
        panic!(
            "VOXIS_LOCAL_MODEL_DIR points to '{}', which cannot be resolved: {e}",
            env_root.display()
        )
    });

    let (src_dir, mut manifest) = if env_root.join(model_id).join("manifest.json").is_file() {
        let src_dir = env_root.join(model_id);
        let json = std::fs::read_to_string(src_dir.join("manifest.json"))
            .expect("read installed manifest.json");
        let manifest = LocalModelManifest::parse(&json)
            .unwrap_or_else(|e| panic!("invalid manifest at {}: {e}", src_dir.display()));
        (src_dir, manifest)
    } else if env_root.join(raw_dir_name).is_dir() {
        let src_dir = env_root.join(raw_dir_name);
        let manifest = find_in_catalog(model_id).unwrap_or_else(|| {
            panic!("bundled catalog has no entry for '{model_id}' (needed to stage raw layout)")
        });
        (src_dir, manifest)
    } else {
        panic!(
            "model '{model_id}' not found under VOXIS_LOCAL_MODEL_DIR='{}': expected either \
             '{}/{}/manifest.json' (app models layout) or the raw G0b layout '{}/{}'",
            env_root.display(),
            env_root.display(),
            model_id,
            env_root.display(),
            raw_dir_name,
        );
    };

    manifest.runtime.provider = provider.to_string();
    manifest
        .validate()
        .unwrap_or_else(|e| panic!("manifest with provider '{provider}' failed validation: {e}"));

    let staging = tempfile::tempdir().expect("create staging models root");
    let model_dir = staging.path().join(model_id);
    std::fs::create_dir_all(&model_dir).expect("create staged model directory");

    for file in &manifest.files {
        let src = src_dir.join(&file.path);
        if !src.is_file() {
            panic!(
                "source model dir '{}' is missing '{}' (expected at {})",
                src_dir.display(),
                file.path,
                src.display()
            );
        }
        let dst = model_dir.join(&file.path);
        link_file(&src, &dst)
            .unwrap_or_else(|e| panic!("failed to link {} -> {}: {e}", src.display(), dst.display()));
    }

    let manifest_json =
        serde_json::to_string_pretty(&manifest).expect("serialize staged manifest");
    std::fs::write(model_dir.join("manifest.json"), manifest_json)
        .expect("write staged manifest.json");

    PreparedModelRoot {
        root: staging.path().to_path_buf(),
        manifest,
        _staging: staging,
    }
}

/// Captures process stderr (fd 2) into a temp file while alive, restoring the
/// original fd on `finish()` / drop. Used to catch sherpa-onnx / ONNX Runtime
/// C/C++ fallback diagnostics that never reach Rust's `tracing`.
struct StderrCapture {
    saved_fd: Option<i32>,
    tmp: tempfile::NamedTempFile,
}

impl StderrCapture {
    fn start() -> Self {
        use std::os::unix::io::AsRawFd;
        let tmp = tempfile::NamedTempFile::new().expect("create stderr capture file");
        unsafe {
            let saved = libc::dup(libc::STDERR_FILENO);
            assert!(saved >= 0, "dup(STDERR_FILENO) failed");
            let rc = libc::dup2(tmp.as_file().as_raw_fd(), libc::STDERR_FILENO);
            assert!(rc >= 0, "dup2(stderr capture) failed");
            Self {
                saved_fd: Some(saved),
                tmp,
            }
        }
    }

    fn restore(&mut self) {
        if let Some(saved) = self.saved_fd.take() {
            unsafe {
                libc::dup2(saved, libc::STDERR_FILENO);
                libc::close(saved);
            }
        }
    }

    fn finish(mut self) -> String {
        self.restore();
        std::fs::read_to_string(self.tmp.path()).unwrap_or_default()
    }
}

impl Drop for StderrCapture {
    fn drop(&mut self) {
        self.restore();
    }
}

/// True when captured C/C++ stderr contains a CoreML → CPU fallback marker.
fn has_coreml_fallback_marker(captured: &str) -> bool {
    let lower = captured.to_ascii_lowercase();
    lower.contains("fallback to cpu") || lower.contains("coreml is for apple only")
}

/// Build the same presets `/tmp/g0b-models` needs for GigaAM-v4 int8 as
/// `sherpa::build_config_for`, but directly in the test so we can probe
/// `provider = "coreml"` without voxis fallback.
fn build_probe_config(
    m: &LocalModelManifest,
    dir: &Path,
    provider: &str,
) -> OfflineRecognizerConfig {
    let path = |key: &str| -> String {
        let rel = m
            .config
            .get(key)
            .unwrap_or_else(|| panic!("manifest is missing config.{key}"));
        dir.join(rel).to_string_lossy().into_owned()
    };

    let mut config = OfflineRecognizerConfig::default();
    config.model_config.transducer = OfflineTransducerModelConfig {
        encoder: Some(path("encoder")),
        decoder: Some(path("decoder")),
        joiner: Some(path("joiner")),
    };
    config.model_config.model_type = Some("nemo_transducer".to_string());
    config.model_config.tokens = Some(path("tokens"));
    config.model_config.num_threads = m.runtime.num_threads as i32;
    config.model_config.provider = Some(provider.to_string());
    config.model_config.debug = false;
    config.feat_config.sample_rate = m.runtime.sample_rate as i32;
    config.feat_config.feature_dim = m.runtime.feature_dim.unwrap_or(64) as i32;
    config
}

/// Current resident set size of this process in bytes (via `ps -o rss=`).
fn current_rss_bytes() -> Option<u64> {
    let pid = std::process::id().to_string();
    let out = std::process::Command::new("ps")
        .args(["-o", "rss=", "-p", &pid])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let kb: u64 = String::from_utf8_lossy(&out.stdout).trim().parse().ok()?;
    Some(kb * 1024)
}

/// Peak RSS of this process in bytes (`getrusage(RUSAGE_SELF).ru_maxrss`,
/// which is bytes on macOS).
fn max_rss_bytes() -> Option<u64> {
    let mut usage: libc::rusage = unsafe { std::mem::zeroed() };
    let rc = unsafe { libc::getrusage(libc::RUSAGE_SELF, &mut usage) };
    if rc != 0 {
        return None;
    }
    Some(usage.ru_maxrss as u64)
}

fn mib(bytes: Option<u64>) -> String {
    match bytes {
        Some(b) => format!("{:.1}", b as f64 / (1024.0 * 1024.0)),
        None => "n/a".to_string(),
    }
}

/// Direct `OfflineRecognizer::create` probe with provider `"coreml"`.
/// Returns whether creation succeeded and whether C/C++ stderr reported an
/// internal CoreML → CPU fallback.
fn probe_direct_coreml(
    manifest: &LocalModelManifest,
    model_dir: &Path,
    pcm: &[f32],
    audio_secs: f64,
) -> (bool, bool) {
    let config = build_probe_config(manifest, model_dir, "coreml");

    let capture = StderrCapture::start();
    let create_start = Instant::now();
    let recognizer = OfflineRecognizer::create(&config);
    let create_elapsed = create_start.elapsed();

    let create_ok = recognizer.is_some();
    let mut direct_text: Option<String> = None;
    let mut decode_elapsed: Option<std::time::Duration> = None;
    if let Some(recognizer) = &recognizer {
        let decode_start = Instant::now();
        let stream = recognizer.create_stream();
        stream.accept_waveform(TARGET_RATE as i32, pcm);
        recognizer.decode(&stream);
        if let Some(result) = stream.get_result() {
            direct_text = Some(result.text);
        }
        decode_elapsed = Some(decode_start.elapsed());
    }
    drop(recognizer);
    let captured = capture.finish();

    let stderr_fallback = has_coreml_fallback_marker(&captured);

    eprintln!(
        "[coreml] direct_probe provider=coreml create_ok={} create_ms={:.1} \
         decode_ms={} decode_rtf={} stderr_fallback_marker={} raw={:?}",
        create_ok,
        create_elapsed.as_secs_f64() * 1000.0,
        decode_elapsed
            .map(|d| format!("{:.1}", d.as_secs_f64() * 1000.0))
            .unwrap_or_else(|| "n/a".to_string()),
        decode_elapsed
            .map(|d| format!("{:.3}", d.as_secs_f64() / audio_secs))
            .unwrap_or_else(|| "n/a".to_string()),
        stderr_fallback,
        direct_text,
    );
    eprintln!(
        "[coreml] direct_probe captured_c_stderr={:?}",
        captured.trim()
    );

    if let Some(text) = &direct_text {
        let normalized = normalize(text);
        assert_eq!(
            normalized, GIGAAM_EXPECTED_NORMALIZED,
            "direct coreml normalized transcript mismatch; raw text: {text:?}"
        );
    }

    (create_ok, stderr_fallback)
}

struct VariantMetrics {
    cold_rtf: f64,
    warm_avg_rtf: f64,
    warm_min_rtf: f64,
    rss_mb: String,
}

/// Run the full voxis stack for one `runtime.provider` value.
async fn run_voxis_variant(
    env_root: &Path,
    provider: &str,
    pcm: &[f32],
    audio_secs: f64,
    opts: &TranscribeOptions,
) -> VariantMetrics {
    let prepared = prepare_model_root(env_root, GIGAAM_ID, GIGAAM_RAW_DIR, provider);
    assert_eq!(
        prepared.manifest.runtime.provider, provider,
        "staged manifest provider"
    );
    let rss_before = current_rss_bytes();

    let host = Arc::new(LocalModelHost::new(
        prepared.path(),
        EngineRegistry::builtin(),
    ));

    // Capture C/C++ stderr across the first (loading) transcription so an
    // engine-level CoreML fallback inside sherpa-onnx is visible.
    let capture = if provider == "coreml" {
        Some(StderrCapture::start())
    } else {
        None
    };
    let cold_start = Instant::now();
    let cold = host
        .transcribe(GIGAAM_ID, pcm.to_vec(), opts.clone())
        .await
        .unwrap_or_else(|e| panic!("voxis provider '{provider}' cold transcription failed: {e}"));
    let cold_elapsed = cold_start.elapsed();
    let captured = capture.map(StderrCapture::finish).unwrap_or_default();
    let fallback_marker = has_coreml_fallback_marker(&captured);

    let normalized = normalize(&cold.text);
    assert_eq!(
        normalized, GIGAAM_EXPECTED_NORMALIZED,
        "voxis provider '{provider}' normalized transcript mismatch; raw text: {:?}",
        cold.text
    );

    // Warm calls: pure inference on the already-loaded engine.
    let mut warm_elapsed = Vec::with_capacity(WARM_ITERS);
    for iter in 0..WARM_ITERS {
        let warm_start = Instant::now();
        let warm = host
            .transcribe(GIGAAM_ID, pcm.to_vec(), opts.clone())
            .await
            .unwrap_or_else(|e| {
                panic!("voxis provider '{provider}' warm transcription {iter} failed: {e}")
            });
        warm_elapsed.push(warm_start.elapsed());
        assert_eq!(
            normalize(&warm.text),
            GIGAAM_EXPECTED_NORMALIZED,
            "voxis provider '{provider}' warm normalized transcript mismatch; raw text: {:?}",
            warm.text
        );
    }

    let rss_after = current_rss_bytes();
    let peak = max_rss_bytes();
    drop(host);

    let cold_secs = cold_elapsed.as_secs_f64();
    let cold_rtf = cold_secs / audio_secs;
    let warm_avg_secs =
        warm_elapsed.iter().map(|d| d.as_secs_f64()).sum::<f64>() / warm_elapsed.len() as f64;
    let warm_avg_rtf = warm_avg_secs / audio_secs;
    let warm_min_rtf = warm_elapsed
        .iter()
        .map(|d| d.as_secs_f64())
        .fold(f64::INFINITY, f64::min)
        / audio_secs;

    eprintln!(
        "[coreml] voxis_engine provider={} audio={:.3}s cold={:.3}s cold_rtf={:.3} \
         warm_avg={:.3}s warm_avg_rtf={:.3} warm_min_rtf={:.3} rss_before_mb={} \
         rss_after_mb={} peak_rss_mb={} c_stderr_fallback_marker={} raw={:?} normalized={:?}",
        provider,
        audio_secs,
        cold_secs,
        cold_rtf,
        warm_avg_secs,
        warm_avg_rtf,
        warm_min_rtf,
        mib(rss_before),
        mib(rss_after),
        mib(peak),
        fallback_marker,
        cold.text,
        normalized,
    );
    if provider == "coreml" {
        eprintln!(
            "[coreml] voxis_engine provider=coreml captured_c_stderr={:?}",
            captured.trim()
        );
    }

    assert!(
        warm_avg_rtf < 1.0,
        "voxis provider '{provider}' warm RTF {warm_avg_rtf:.3} should be well under real time"
    );

    VariantMetrics {
        cold_rtf,
        warm_avg_rtf,
        warm_min_rtf,
        rss_mb: mib(rss_after),
    }
}

#[tokio::test]
#[ignore = "needs local models; set VOXIS_LOCAL_MODEL_DIR"]
async fn coreml_probe_and_engine_rtf_vs_cpu() {
    let Some(env_root) = model_root_from_env() else {
        return;
    };
    let pcm = load_fixture_pcm16k();
    let audio_secs = pcm.len() as f64 / TARGET_RATE as f64;
    let opts = ru_options();

    let only = match std::env::var("VOXIS_R9_PROVIDER") {
        Ok(v) if v.eq_ignore_ascii_case("coreml") => Some("coreml".to_string()),
        Ok(v) if v.eq_ignore_ascii_case("cpu") => Some("cpu".to_string()),
        Ok(v) if v.is_empty() => None,
        Ok(v) => panic!("VOXIS_R9_PROVIDER must be 'coreml' or 'cpu', got '{v}'"),
        Err(_) => None,
    };

    eprintln!(
        "[coreml] env: os={} arch={} audio={:.3}s warm_iters={} only={:?} models_root={}",
        std::env::consts::OS,
        std::env::consts::ARCH,
        audio_secs,
        WARM_ITERS,
        only,
        env_root.display(),
    );

    let mut direct: Option<(bool, bool)> = None;
    if only.is_none() {
        let prepared = prepare_model_root(&env_root, GIGAAM_ID, GIGAAM_RAW_DIR, "coreml");
        let probe = probe_direct_coreml(
            &prepared.manifest,
            &prepared.model_dir(),
            &pcm,
            audio_secs,
        );
        direct = Some(probe);
    }

    let mut coreml_metrics = None;
    let mut cpu_metrics = None;
    match only.as_deref() {
        Some("coreml") => {
            coreml_metrics = Some(
                run_voxis_variant(&env_root, "coreml", &pcm, audio_secs, &opts).await,
            );
        }
        Some("cpu") => {
            cpu_metrics =
                Some(run_voxis_variant(&env_root, "cpu", &pcm, audio_secs, &opts).await);
        }
        _ => {
            coreml_metrics = Some(
                run_voxis_variant(&env_root, "coreml", &pcm, audio_secs, &opts).await,
            );
            cpu_metrics =
                Some(run_voxis_variant(&env_root, "cpu", &pcm, audio_secs, &opts).await);
        }
    }

    eprintln!(
        "[coreml] summary direct_coreml_create_ok={:?} direct_stderr_fallback={:?} \
         coreml_cold_rtf={:?} coreml_warm_avg_rtf={:?} coreml_warm_min_rtf={:?} \
         cpu_cold_rtf={:?} cpu_warm_avg_rtf={:?} cpu_warm_min_rtf={:?} \
         coreml_engine_rss_mb={} cpu_engine_rss_mb={}",
        direct.map(|d| d.0),
        direct.map(|d| d.1),
        coreml_metrics.as_ref().map(|m| m.cold_rtf),
        coreml_metrics.as_ref().map(|m| m.warm_avg_rtf),
        coreml_metrics.as_ref().map(|m| m.warm_min_rtf),
        cpu_metrics.as_ref().map(|m| m.cold_rtf),
        cpu_metrics.as_ref().map(|m| m.warm_avg_rtf),
        cpu_metrics.as_ref().map(|m| m.warm_min_rtf),
        coreml_metrics
            .as_ref()
            .map(|m| m.rss_mb.clone())
            .unwrap_or_else(|| "n/a".to_string()),
        cpu_metrics
            .as_ref()
            .map(|m| m.rss_mb.clone())
            .unwrap_or_else(|| "n/a".to_string()),
    );
}
