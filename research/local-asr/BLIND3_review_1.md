# BLIND3 Architecture Audit — Local ASR Plan

**Reviewer role:** senior software architect critic (Rust, Tauri v2, SOLID/DRY/KISS)
**Inputs:** `/tmp/local-asr-plan-clean.md` + read-only inspection of `/Users/ish/work/voxis`
**Scope:** correctness of abstractions, config reuse, host lifetime, error model, module boundaries.

This is a first-pass blind review. I verified the plan's factual claims about the current
code directly, then looked for substantive architectural defects. The plan is unusually
well-grounded: nearly every code reference it makes is accurate.

---

## 1. Errors

No blocking architectural errors found. The claims I spot-checked are all correct:

- **Config reuse is real, not aspirational.** `active_provider`, `cloud_provider`,
  `local_backend` exist in `AppConfig`
  (`crates/voxis-core/src/config/mod.rs:338-342`), round-trip through SQLite
  (`storage/config_sqlite.rs:251-253,421-423`), and are covered by the destructuring
  exhaustiveness test (`config_sqlite.rs:1384-1430`). The plan's claim that reusing them =
  **zero schema edits** is correct, and the test will still pass because no field is added.
- **The two `validate_config` functions are genuinely independent.** The plan only mutates
  the orchestrator one (`src-tauri/src/orchestrator/transcription/config.rs:4-8`). I
  verified the other one (`crates/voxis-core/src/config/validation.rs:102`) does **not**
  check `api_key` and does **not** validate `active_provider`/`local_backend` against any
  allow-list — so `commands/config.rs` and `profile` saving in `local` mode will not
  spuriously reject a config lacking an API key. The plan's "don't touch it" decision is
  correct, not a hidden DRY trap. **This is the kind of thing a weaker plan gets wrong; it
  got it right.**
- **Call sites are exactly as stated.** `run_transcription(...)` is invoked at
  `pipeline.rs:81` and `commands/failed.rs:48` only, and `retry_inner` exists with the
  signature the plan says it will extend (`failed.rs:34`). The managed-state threading of
  `Option<&Arc<LocalModelHost>>` is mechanically straightforward.
- **ORT is already present.** `ort 2.0.0-rc.12` is in `Cargo.lock` pulled via
  `vad-rs 0.1.6` (git). The "two onnxruntime in one binary" risk (§4.1) is real and is the
  single most important thing in the plan — correctly gated behind spike **G0** before any
  other work.
- **`MAX_RECORDING_MS_CEILING = 780_000`** (`config/consts.rs:152`). At 16 kHz mono 16-bit
  that is ~23.8 MB, i.e. live recordings stay under the 25 MB gate — consistent with the
  plan's premise that the cloud size gate essentially never fires on the normal path.

---

## 2. Missing pieces

These are gaps, not errors — none blocks a GO, but they should be nailed down.

1. **`Send + Sync` on `LocalAsrEngine` / sherpa recognizer is unverified (most substantive
   item).** The plan declares `pub trait LocalAsrEngine: Send + Sync` (plan §4.3) and relies
   on cloning `Arc<dyn LocalAsrEngine>` out of the mutex and moving it into
   `spawn_blocking`. Moving an `Arc<T>` across threads requires `T: Send + Sync`. Whether
   sherpa-onnx's `OfflineRecognizer` (a wrapper over a raw C pointer) actually satisfies
   `Sync` is **not established anywhere in the plan**. If it is `Send` but not `Sync`, the
   `Arc<dyn ... + Sync>` bound fails to compile and the design must switch to
   `Mutex<Recognizer>` + `Send`-only (which also serializes inference — acceptable given the
   serial queue, but it changes the host's internals). This is the one genuine correctness
   question the plan should name explicitly. It is *covered in practice* by the G0 spike
   (which links and runs a real sherpa transcription), but the plan never states the
   `Send+Sync` requirement as a G0 acceptance criterion — it should.

2. **`CloudProvider::capabilities()` is undefined.** The `TranscriptionProvider` trait
   requires `capabilities()` on both impls, and §4.10 gates Translate/language UI by the
   active model's capabilities. For the local panel this is specified; for cloud the
   capability values (languages = 99? translate = true?) are never stated. Minor, but the
   trait contract is incomplete for one of its two implementors.

3. **`TranscribeOptions` ↔ `TranscriptionClient` impedance mismatch.** `TranscribeOptions`
   carries `language`/`translate` per call, but the existing `TranscriptionClient` binds
   `language` and `translate` at construction (`transcription/mod.rs`
   `with_url`/`with_translate`). `CloudProvider::transcribe(wav, opts)` must therefore
   either rebuild the client per call or ignore `opts` and read from captured config. The
   plan doesn't say which. Mechanics, but worth deciding so the abstraction isn't leaky.

4. **`save_failed_audio` 25 MB refusal vs local audio ceiling.** `save_failed_audio`
   defensively refuses `> MAX_AUDIO_BYTES` (`pipeline.rs`), but local allows
   `LOCAL_MAX_AUDIO_SECS = 1800` (~57 MB WAV). A failed local transcription of an
   imported/retried >25 MB clip would be silently not persisted for retry. In practice the
   13-min recording ceiling keeps live dictation under 25 MB, so this only bites
   import/retry of long external files — but the plan changes the failed-audio *label* to
   `local:<id>` without noting that the *size refusal* is still cloud-tuned. One-line
   clarification needed.

---

## 3. Doubtful assumptions

- **`sherpa-onnx` 2.0.4 covers `nemo_transducer` + `whisper` via prebuilt static archives
  pulled anonymously from GitHub Releases** (§4.1). Plausible and self-flagged, but entirely
  G0-dependent. The static-CRT mismatch on Windows (`/MT` archive vs Rust `/MD`) is the
  sharpest sub-risk and is correctly called out with a smoke-transcription requirement.
- **int8-ONNX retains the bf16/MPS WER/SNR advantage** (§2 caveat / G0b). The honest caveat
  is present; the go/no-go gate on the real int8 artifact is the right mitigation.
- **MSRV bookkeeping.** `src-tauri/Cargo.toml:8` also declares `rust-version = "1.77.2"`.
  With `local-asr` default-on in `voice` and `sherpa-onnx-sys` pulling `zip 9` (rustc ≥
  1.88), the *src-tauri* MSRV field becomes inaccurate too, not just voxis-core's. The plan
  only promises to update the voxis-core comment and add a `cargo +1.77.2 check -p
  voxis-core` CI gate. Tighten: the src-tauri rust-version metadata should move too (or be
  explicitly acknowledged as desktop-only). Cosmetic, but it's a correctness-of-metadata
  nit.
- **`EngineRegistry` + `Builder` closure layer for two architectures that both map to
  `sherpa::load`.** Mild KISS/YAGNI tension (Provider → Host → Registry → Engine is four
  layers). It is *defensible* because the registry is the injection seam that lets host
  tests (#6) run fake engines without linking ONNX — a real TDD payoff. Not an error, but
  it is the one place the abstraction count could be questioned; keep it only if the fake-
  injection tests actually materialize.

---

## 4. VERDICT

**GO (CONDITIONAL on G0).**

The architecture is sound. Config reuse is verified against the real schema and the
exhaustiveness test, the host lifetime design (long-lived singleton, lazy single-slot load,
clone-`Arc`-then-drop-mutex, `spawn_blocking` + timeout, non-cancellable-thread documented
as not-a-leak) is correct and idiomatic, the error model (`#[non_exhaustive]` + `Engine`
boundary conversion + `ModelNotInstalled`) is coherent, module boundaries keep the iOS
build clean under feature-gating, and the provider-dependent gate relocation is precisely
scoped to the orchestrator `validate_config` (the other validator was correctly verified as
harmless). The plan even got the subtle traps right (the dual `validate_config`, the
destructuring round-trip test, the Windows mmap/unload ordering).

The condition is the pre-existing one the plan already owns: **G0 must link `ort` + static
`sherpa-onnx` in a real `voice` binary across all three platforms AND confirm the sherpa
recognizer type satisfies the `Send + Sync` bound the host design assumes.** Add the
`Send+Sync` check to G0's explicit acceptance criteria.

**Architecture maturity: 9 / 10.**
Converged. What remains is implementation mechanics plus two G0-gated verifications
(ORT coexistence, recognizer `Send+Sync`) that the plan already front-loads. The four
"missing pieces" above are clarifications, not redesigns.

**NEW STRATEGIC FINDINGS: none.**
(The ORT-duplication linking risk and int8-quality risk are already first-class in the plan.
The most substantive engineering item I surface — the unstated `Send+Sync` requirement on
the sherpa recognizer — is tactical and falls within the existing G0 spike, not a new
strategic direction.)

```acceptance-report
{
  "criteriaSatisfied": [
    {
      "id": "criterion-1",
      "status": "satisfied",
      "evidence": "Audit written to research/local-asr/BLIND3_review_1.md with Errors, Missing pieces, Doubtful assumptions, and VERDICT (GO/CONDITIONAL, 9/10, NEW STRATEGIC FINDINGS: none). Plan claims verified against config/mod.rs:338-342, config_sqlite.rs:1384-1430, validation.rs:102, pipeline.rs:81, failed.rs:34-48, consts.rs:152/223, Cargo.lock ort 2.0.0-rc.12."
    }
  ],
  "changedFiles": [
    "research/local-asr/BLIND3_review_1.md"
  ],
  "testsAddedOrUpdated": [],
  "commandsRun": [
    {
      "command": "grep/read over voxis-core + src-tauri transcription/config/orchestrator sources and Cargo.lock",
      "result": "passed",
      "summary": "All plan code references confirmed accurate"
    }
  ],
  "validationOutput": [
    "active_provider/cloud_provider/local_backend exist and round-trip (config_sqlite.rs:251-253,421-423); exhaustiveness test present (1384-1430)",
    "crate::config::validate_config does NOT check api_key -> local mode will not be rejected (validation.rs:102)",
    "run_transcription call sites exactly pipeline.rs:81 + failed.rs:48; retry_inner at failed.rs:34",
    "ort 2.0.0-rc.12 present via vad-rs 0.1.6 git in Cargo.lock",
    "MAX_RECORDING_MS_CEILING=780_000 -> ~23.8MB live audio, under 25MB cloud gate"
  ],
  "residualRisks": [
    "sherpa OfflineRecognizer Send+Sync bound (required by Arc clone into spawn_blocking) unverified until G0; if not Sync, host must wrap in Mutex (Send-only)",
    "ORT x2 symbol coexistence and Windows /MT-vs-/MD CRT mismatch unresolved until G0 (plan-owned)",
    "int8-ONNX quality parity with bf16 pending G0b",
    "CloudProvider::capabilities() values unspecified; save_failed_audio 25MB refusal still cloud-tuned for local >25MB import/retry; src-tauri rust-version metadata becomes inaccurate with local-asr default-on"
  ],
  "noStagedFiles": true,
  "diffSummary": "Added one review markdown file; no project source modified.",
  "reviewFindings": [
    "no blockers: GO conditional on G0 linking + Send/Sync verification",
    "nit: add Send+Sync-on-recognizer check to G0 acceptance criteria",
    "nit: CloudProvider::capabilities() undefined",
    "nit: TranscribeOptions vs TranscriptionClient per-call-vs-construction binding unspecified",
    "nit: save_failed_audio 25MB refusal vs LOCAL_MAX_AUDIO_SECS=1800"
  ],
  "manualNotes": "Plan is converged (9/10). Only mechanics + two G0-gated verifications remain. No new strategic findings. The dual validate_config, destructuring round-trip test, and Windows unload ordering were all handled correctly by the plan."
}
```
