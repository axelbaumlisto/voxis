# Blind Review 3 — Local ASR Models Plan (`/tmp/local-asr-plan-clean.md`)

Reviewer role: TDD / quality / security / edge-case critic. First look at the plan; repo inspected read-only.

---

## 1. Errors (evidence)

### E1. Internal contradiction: `size: 0` in the plan's own manifest example vs the plan's own validation rule
The manifest example in §4.4 contains `"size": 0` for `decoder.onnx` and `joiner.onnx`, while §4.4's validation rules require `size > 0`, and TDD test 2 explicitly rejects `size 0`. The plan's own catalog fixtures would fail the plan's own tests. This also breaks the `local-model-progress {bytes, total}` event: the total for GigaAM would be understated by the decoder+joiner sizes, so a progress bar could never reach 100%. Either the fixtures need real sizes or the validation rule needs to allow size-omission for catalog-internal entries (worse — it weakens the download integrity check).

### E2. `validate_config` gate will block local mode before the provider is ever resolved
Plan §4.3 says "В local `api_key` не требуется" and test 7 asserts `resolve_provider` works "local без `api_key`". But `run_transcription` is not the first gate: `src-tauri/src/orchestrator/transcription/config.rs:4-8` — `validate_config` returns `Err("API key not configured")` whenever `config.api_key.is_empty()`, and `pipeline.rs:64` calls `validate_config(&config)` **before** `run_transcription`. A user who switches to a local model and has no cloud key will get "API key not configured" on every hotkey press; the local provider is never reached. The plan has no test and no task for making `validate_config` provider-aware (it's a `&'static str`-returning function that must now know about `provider`). Test 7 tests the wrong layer.

### E3. Plan contradicts the existing pipeline's 25 MB oversize gate
§4.3: "лимит 25 МБ и таймаут 30 с не применяются" for local. But `pipeline.rs:50-67` rejects `exceeds_size_limit(audio_size)` **before** provider selection, with a user-facing message hard-coding "exceeds 25MB limit" — a Groq-API limit that is meaningless for in-process inference. Either the gate stays (then §4.3 is wrong and the message is misleading for local users recording long segments — exactly the use case where local models matter most) or it becomes provider-conditional (then the plan needs tests for both branches and a decision about `save_failed_audio` for oversize local audio). Neither is in the plan.

### E4. `LocalModelHost` lifetime is unspecified — risk of reloading the model on every transcription
`resolve_provider(&AppConfig) -> Result<Arc<dyn TranscriptionProvider>, String>` is called from `run_transcription(config, audio_data)`, which is constructed per call. If `LocalProvider` (and its `Arc<LocalModelHost>`) is created inside `resolve_provider` per invocation, the "кэш по model_id, ленивая загрузка" in `host.rs` is dead weight: every hotkey press reloads the ONNX model (1.3 s for GigaAM; far worse for the 675 MB whisper encoder). The host must be long-lived Tauri managed state (or a once-cell in voxis-core) wired into `run_transcription` — but `run_transcription`'s current signature takes only `(&AppConfig, Vec<u8>)` and `AppConfig` contains no paths. The plan never says where the host lives, how it gets the models dir, or how `resolve_provider` accesses it. This is the single most consequential wiring gap; none of tests 6–7 can be written correctly until it is decided.

### E5. Test 6's "load вызван 1 раз" is unimplementable with the plan's own `Loader` type
§4.3 defines `pub type Loader = fn(&LocalModelManifest, &Path) -> Result<Box<dyn LocalAsrEngine>, EngineError>`. A plain `fn` pointer cannot carry state, so a load-counting fake ("lazy load: load вызван 1 раз на серию вызовов") cannot be registered. The same applies to "фиктивный engine через реестр (тестовый loader)". The seam needs `Arc<dyn Fn(...) -> ...>` or a registry parameter / `#[cfg(test)]` injection point. As specified, the plan's flagship host tests cannot be written against the plan's own trait.

### E6. Test 6's "spawn_blocking не блокирует tokio-рантайм (тест на время ответа)" is a flaky-by-design assertion
A wall-clock test that inference "doesn't block the runtime" is timing-sensitive and will be flaky on loaded CI runners. The repo's existing tests (e.g. `crates/voxis-core/src/transcription/mod.rs` integration_tests) avoid wall-clock assertions entirely. A deterministic alternative exists: assert the host's blocking call is dispatched via `spawn_blocking` (e.g. instrument a fake engine that records `std::thread::current().name()` / asserts it is not a tokio worker thread, or use `tokio::time::pause()`).

### E7. Two ONNX Runtimes in one process is not in the risk list
The plan states "Свой `ort` остаётся для VAD" (§1, §4.1). The repo pins `ort = "=2.0.0-rc.12"` via `vad-rs` (src-tauri/Cargo.toml:104) with download-binaries (dynamic lib), while `sherpa-onnx-sys` statically links its own libonnxruntime. Shipping a statically-linked ONNX Runtime and a dynamically-loaded one into the same binary risks duplicate-symbol link failures or, worse, silent interposition between the two runtimes (different versions, same exported symbol names). This needs a step-1 spike test ("VAD still works with sherpa linked"), not just a binary-size measurement. The plan's step-1 test list contains nothing that would detect this.

### E8. Whisper `translate` capability is asserted but never tested at the sherpa mapping layer
Test 5 only verifies sherpa.rs "строят конфиг с путями из `config`" — path plumbing. Test 7's "`translate_to_english` на whisper → task=translate" can be satisfied entirely with fake engines at the `resolve_provider` layer, so the actual `--whisper-task translate` mapping into `OfflineRecognizerConfig` (the only place a real bug could hide) is untested. sherpa-onnx's whisper task option is version-sensitive (2.0.4); if the API differs, no test fails until manual step 11.

---

## 2. Missing pieces

### M1. BYO-model story is effectively broken for the target user (explicit focus area of this review)
sherpa-onnx model archives (HF repos and GitHub release zips from csukuangfj) **do not ship a `manifest.json`**, and they never contain sha256 sums. Import as designed requires the user to hand-author a manifest with 64-hex sha256 of every file (one of which is 675 MB) — nobody will do this. Missing: a manifest-generator path — e.g. "Import folder…" that scans for `encoder*.onnx`/`decoder*.onnx`/`tokens.txt` per known architecture layouts, computes sha256 itself, and writes/registers the manifest; or a `bun run`/CLI helper. Test 3's import tests all presuppose a valid manifest that the user has no way to produce.

### M2. Unsupported-architecture and malformed-import UX is untested at the UI layer
Test 2 rejects unknown `architecture` at manifest validation, but test 9 has no case for it. The user-visible difference between "not a supported architecture" / "missing decoder file" / "sha mismatch" is exactly what determines whether BYO import is usable. Add UI-level tests: import failure surfaces a specific reason, not a generic error.

### M3. Wrong sample rate / non-PCM WAV handling in `audio.rs`
Test 4 covers 16k mono, stereo→mono, 44.1k→16k. Missing: 24-bit or IEEE-float WAV (hound parses both; the f32 conversion path differs), 8 kHz (upsampling), and WAV with extra chunks. Also **no resampler dependency is named anywhere** (rubato? hand-rolled linear?). The repo has no resample crate in any Cargo.toml; the plan's module tree lists `audio.rs` with "ресемпл" but the dependency and its quality (linear vs polyphase, pre-filter for decimation aliasing) are unspecified — this is a real correctness hole for a dictation app.

### M4. Language/`capabilities` mismatch handling
§4.7 dims Translate by capabilities, but nothing handles `config.language = "fr"` with GigaAM (ru/en only) active, or the user whose config language is unsupported by the active local model. sherpa behavior differs per architecture (ignored vs error vs garbage output). Needs either a capabilities.languages-driven warning in the UI or a documented "hint is best-effort" decision plus a test.

### M5. Remove-active-model and remove-while-transcribing
Commands `local_model_remove`/`local_model_set_active` exist, but: (a) removing the *active* model — does config reset to cloud/first entry, or does the next transcribe just fail? Test 7 covers fail-at-resolve, but no command-level test asserts the config transition; (b) on **Windows**, deleting files that a loaded ONNX session has open (sherpa may mmap) fails with an OS error — remove of the currently loaded model needs an "unload first" step or an explicit error path. Neither is specified or tested.

### M6. Interrupted / partial download cleanup and no-cancel UX
Test 3 covers sha-mismatch and 404, but not a mid-download connection drop (mockito can simulate). Partial multi-hundred-MB leftovers in `<app data>/models/<id>/` must be cleaned or the status logic must classify them `Broken`. And a 1 GB download with no cancel command and unspecified progress-event throttling is a UX/robustness gap (also no disk-space precheck).

### M7. Imported-model persistence and trust model
"import … регистрирует папку" — registered *where*? The module tree has no storage for the imported-model registry (new table? rescan of `<app data>/models/*`?). If the answer is directory rescan, then disk manifests are user-controlled input that `Store::list()` trusts as much as the compiled catalog — the plan never distinguishes trusted-catalog vs untrusted-disk manifests (relevant for URL fetching at install time: an untrusted manifest's `url` gets fetched — enforce `https` scheme; currently untested/unspecified).

### M8. Inference watchdog
Cloud has a 30 s timeout; local has "no timeout" by design — but a corrupt-but-loadable model or a pathological input can hang ONNX inference forever, blocking the pipeline worker and filling `TranscriptionQueue` (cap 100). No watchdog/cancel/timeout concept for local inference is even mentioned.

### M9. Local inference and the no-API-key path in `run_transcription`'s error text
Related to E2 but distinct: `handle_transcription_error` overlays/notifications are written in cloud terms ("API key not configured"). Local error paths (missing model, load failure) need their own copy surfaced through the same `error` event machinery — plan mentions "понятная ошибка" in test 6 but no test for the pipeline-level surfacing of local errors.

### M10. Catalog URL pinning is asserted nowhere
§3 correctly notes downloads are pinned by commit-rev + sha256, but test 3 ("catalog.json парсится и все записи валидны") doesn't assert that each `url` contains a concrete 40-hex commit rev (the plan's example leaves `<commit-rev>` as a placeholder — a placeholder that accidentally ships would still validate). One-line assertion, real supply-chain value. Also: no redirect-handling test (HF `resolve` is 302→CDN→200; mockito default covers only the 200 case as written).

### M11. `config.*` fields vs `files[]` cross-validation
Nothing requires every `config.{encoder,decoder,joiner,tokens}` path to appear in `files[]` (and vice versa for required files). A manifest whose config points at a file not covered by sha verification silently escapes integrity checking. Add a validation rule + test 2 case.

---

## 3. Doubtful assumptions

### D1. "Golden tests are gated, so engine correctness is CI-safe"
With `#[ignore]` / `VOXIS_LOCAL_MODEL_DIR` gating (note: the repo's established convention is `VOXIS_DESKTOP_CONFIG_DIR`-style overrides, see `crates/voxis-core/src/storage/paths.rs:30` — the plan invents a new var without saying who reads it), **no CI job ever runs real inference**. Everything in `sherpa.rs` (config field names, token file handling, task mapping) is only exercised in manual step 11. Given sherpa-onnx API drift risk (rc-versioned crate), the entire engine layer is essentially untested code in CI. Doubtful that "TDD" covers it; consider a tiny (~10–40 MB) public sherpa model as an optional-but-runnable CI job on one platform.

### D2. "in-flight запросы завершаются на старой (Arc держит engine)" — only if implemented carefully
With `Mutex<Option<Loaded>>` and reload-on-id-mismatch, the naive implementation transcribes while holding the host lock, meaning: (a) `set_active` blocks behind in-flight inference (acceptable), but (b) if the async side acquires the lock across the `spawn_blocking` join, the runtime stalls. The stated semantics require cloning `Arc<dyn LocalAsrEngine>` out of the lock before blocking. There is no test for switch-during-in-flight; given the queue (`dispatch.rs` processes one item at a time) the race window is real but narrow — a deterministic test (fake engine that signals "in transcribe", then switch, then assert old engine finished and next call uses new) is cheap and should be in test 6.

### D3. "default = первая запись каталога" for `transcription.local.model_id`
Implicitly couples user behavior to catalog ordering; a re-order or catalog edit silently switches the user's model. Prefer an explicit default id constant.

### D4. "Параллельная регистрация тестовых loader'ов безопасна"
If the architecture→loader registry is a global static, tests injecting fake loaders race with parallel `cargo test` threads (repo runs multi-threaded tokio tests already). Prefer passing the registry (or a `#[cfg(test)]` override) explicitly through `load`.

### D5. "sha-verified import = safe"
For imports, the manifest itself is attacker/user-supplied, so sha verification proves only "files match the manifest", not authenticity. The plan's wording ("валидрует манифест и sha") could be read as a security boundary; docs should state it is integrity-only, matching §8's exclusion of signing.

### D6. Estimate of 6–7 days
Given E2 (pipeline gate rework), E4 (host wiring/state), E7 (linkage spike), and M1 (import wizard or generator), steps 3 and 5 are underestimated; 8–10 days is realistic. Not a blocker, but the plan should not be treated as fixed-scope.

---

## 4. VERDICT: **CONDITIONAL GO**

The architecture direction is sound and genuinely TDD-flavored: the `LocalAsrEngine` seam, mockito-based store tests, manifest validation table, and config round-trip tests match the repo's existing conventions (`mockito`/`tempfile`/`tokio` dev-deps in `crates/voxis-core/Cargo.toml`, `mockInvoke` in `src/test/mocks/tauri`, co-located `__tests__`). The catalog-with-pinned-sha design is a good security posture.

Maturity: **6.5/10**

Blocking conditions (must be resolved before implementation starts):
1. Fix E1 (`size: 0` vs validation rule) — internal contradiction.
2. Add pipeline-level work for E2 (`validate_config` provider-awareness) + test — without it the headline feature fails for the no-key user.
3. Resolve E3 (25 MB gate / 30 s timeout contradiction) with an explicit decision and tests.
4. Specify E4 (host lifetime/wiring) — model-reload-per-press must be impossible by construction.
5. Fix E5 (`Loader` statefulness) so tests 5–6 are actually writable.
6. Add E7 to the step-1 spike (ort + sherpa-onnx coexistence), with a VAD-still-works check.
7. Address M1 (manifest generation for BYO models) — the import feature as specified is unusable for the audience it targets.

Non-blocking but recommended: M3 (resampler choice), M5 (Windows remove-of-loaded), M6 (partial download), M8 (inference watchdog), M10 (rev-pinned URL assertion), D2 (switch-during-flight test).

```acceptance-report
{
  "criteriaSatisfied": [
    {
      "id": "criterion-1",
      "status": "satisfied",
      "evidence": "Audit written to research/local-asr/BLIND_review_3.md with 8 evidenced errors (file:line citations into src-tauri/src/orchestrator/transcription/{config.rs,pipeline.rs}, crates/voxis-core/src/...), 11 missing pieces, 6 doubtful assumptions, and a CONDITIONAL verdict with maturity 6.5/10"
    }
  ],
  "changedFiles": [
    "research/local-asr/BLIND_review_3.md"
  ],
  "testsAddedOrUpdated": [],
  "commandsRun": [
    {
      "command": "grep/reads of voxis-core transcription mod.rs, orchestrator transcription pipeline/config/client, settings __tests__, Cargo.tomls, storage/paths.rs",
      "result": "passed",
      "summary": "Verified plan claims against actual code: validate_config api_key gate, pipeline oversize gate, existing mockito/vitest conventions, no resampler crate, no sherpa dependency yet"
    }
  ],
  "validationOutput": [
    "Plan-internal contradiction found: manifest example size:0 vs validation rule size>0",
    "validate_config (config.rs:4-8) runs before run_transcription (pipeline.rs:64) and rejects empty api_key unconditionally, contradicting plan §4.3",
    "Loader = fn(...) type cannot support the plan's stateful fake-engine tests (test 6)"
  ],
  "residualRisks": [
    "ort + sherpa-onnx double ONNX Runtime linkage risk unverified (flagged as E7, needs step-1 spike)",
    "sherpa-onnx 2.0.4 whisper translate task API not verified against actual crate API"
  ],
  "noStagedFiles": true,
  "diffSummary": "Single new review file; no project source files modified",
  "reviewFindings": [
    "blocker: plan §4.3 vs src-tauri/src/orchestrator/transcription/config.rs:4 — local provider unreachable without api_key",
    "blocker: plan §4.4 manifest example violates its own size>0 validation rule",
    "no other blockers; 5 more errors and 11 missing pieces documented as conditional items"
  ],
  "manualNotes": "Blind review; plan read for the first time; no review files, ROUNDS.md, or git log consulted per instructions."
}
```