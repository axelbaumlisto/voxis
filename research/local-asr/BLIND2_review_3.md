# BLIND2 Review 3 — Local ASR plan (TDD / quality / security / edge-case critic)

Scope reviewed: `/tmp/local-asr-plan-clean.md` against the read-only `voxis` tree.
Focus: testability-first, failure paths, security (sha/path/url), concurrency,
pipeline gates, UI edge cases, BYO import. I verified the plan's claims about
today's code directly; most are accurate. Findings below are the substantive
residue, not a restatement of the plan.

---

## 1. Errors (evidence)

### E1 — Security: model `id` is used as a raw filesystem path component, but `id` is never validated. (substantive)
§4.9 builds `<models>/<id>.tmp/` → rename → `<models>/<id>/`, and §4.6 keys
`Loaded { id }` and the on-disk layout `<app data>/models/<id>/manifest.json`
on `id`. §4.5's validation rules enumerate checks for `schema`, `engine`,
`architecture`, every `path`/`config.*`/`runtime.*` (relative, no `..`, no
absolute root), `sha256` (64 hex), `size > 0`, `url` (https), `config.*`
coverage, non-empty `languages`, `runtime.num_threads > 0` — **but nothing
constrains the `id` string itself** (charset, length, no `/`, no `..`, no
absolute path). For catalog entries `id` is trusted (compiled in via
`include_str!`), but for **BYO URL import** (§4.9 `local_model_import(url)`
downloads an arbitrary `manifest.json`) and **BYO folder import** the `id`
originates from untrusted input and is then concatenated into a path. A
manifest with `"id": "../../something"` (or containing path separators) escapes
the models directory on install/import/remove. The plan is careful about
`files[].path` traversal yet leaves the directory-naming key unguarded. This
must be an explicit §4.5 rule (e.g. `^[a-z0-9._-]{1,64}$`, reject `.`/`..`) and
a red test in step 2/3.

### E2 — BYO folder import: the `id` source is undefined. (substantive gap that compounds E1)
§4.9 folder-without-manifest path says it "auto-detects layout → writes
`manifest.json` → copies/registers in `<app data>/models/<id>/`" but never
states where `<id>` comes from when the folder has no manifest. If it is the
folder's basename, a folder named `../evil` or one colliding with a catalog id
is possible (see E6). This is both a correctness hole (undetermined behavior)
and the input vector for E1. Test matrix step 3 lists "import папки (авто-детект
двух раскладок)" but no case pins down id derivation or id collision.

### E3 — `sha2` is listed as a dependency "to add" but is already present. (minor factual)
§4.2 lists `sha2` among deps to pull in under `local-asr`. It is already a
direct dependency of `voxis-core` (`crates/voxis-core/Cargo.toml:62`, added for
the `profile` crypto work). Harmless, but shows the dep list wasn't reconciled
against the current manifest; worth a pass so the feature's `dep:` set is right
(e.g. whether `reqwest`/`hound`/`sha2` should be `dep:`-gated under `local-asr`
or stay unconditional — they're currently unconditional and used by cloud).

No correctness-breaking errors were found in the plan's claims about existing
code. Spot checks that passed:
- `active_provider` / `cloud_provider` / `local_backend` exist with the stated
  defaults and `#[serde(default=...)]` wiring (`config/mod.rs:338-342, 464-466`).
- `DEFAULT_LOCAL_BACKEND = "mlx"` today (`config/consts.rs:223`); no test asserts
  the default equals `"mlx"`, and the round-trip test
  `every_app_config_field_round_trips_through_sqlite`
  (`config_sqlite.rs:1384`) uses non-default values, so flipping the default to
  `"gigaam-v4-rnnt-int8"` is safe. Frontend mocks use the legacy
  `"faster-whisper"` literal, not the default (`src/test/mocks/tauri.ts:24`,
  `config.test.ts:22`) — covered by the plan's legacy→`ModelNotInstalled` path.
- The 25 MB gate and `validate_config` ordering in `pipeline.rs:42-53` are as
  described, and both gates (`exceeds_size_limit`, orchestrator `validate_config`
  at `orchestrator/transcription/config.rs`) are the correct seams to make
  provider-dependent. Note there is a *second*, unrelated
  `crate::config::validate_config` (Vec-of-errors validator) used by
  `commands/config.rs` and `profile`; the plan's §4.8 edit must not touch it.
- `run_transcription` has exactly the two call sites claimed
  (`pipeline.rs:81`, `commands/failed.rs:48`); `vad-rs 0.1.6 → ort 2.0.0-rc.12`
  confirmed (`Cargo.lock`), `reqwest`/`hound` already in `voxis-core`.

---

## 2. Missing pieces

### M1 — Download resume for 247 MB–1.04 GB artifacts.
§4.9 install only does abort+`.tmp` cleanup on disconnect (test 3: "обрыв
соединения → `.tmp` удалён"). For a 1 GB Whisper-turbo download on a flaky
connection, every blip restarts from zero. Not a correctness bug, but a real
UX failure path for exactly the models this feature ships. At minimum,
acknowledge "no resume" as a known limitation, or add HTTP Range resume.

### M2 — MSRV compatibility of the new native deps.
`voxis-core` pins `rust-version = 1.77.2` and its deps are deliberately chosen
to honor it (see the `hkdf`/`argon2` comment in `Cargo.toml` rejecting newer
lines). Adding `sherpa-onnx 2.0.4` + `rubato` under the `local-asr` feature
still compiles them *as part of voxis-core*; if either requires a newer rustc,
the 1.77.2 guarantee breaks for anyone enabling the feature (and the
"buildable for iOS with no desktop deps / MSRV" invariant quietly erodes). The
plan never checks this. Add a `cargo +1.77.2 check --features local-asr` gate,
or state the desktop MSRV bump explicitly.

### M3 — Threading the host into the failed-retry call site.
§4.6 changes `run_transcription(..., local: Option<&Arc<LocalModelHost>>)`.
`commands/failed.rs:48` sits inside `retry_inner(paths, id, config)` which the
codebase deliberately keeps "testable without Tauri state injection". Passing a
`LocalModelHost` through it (or the `retry_transcription` command) is a signature
change the plan lists as a "call site" but does not design. Retrying a *failed
local* transcription is also not exercised by any named test (step 7 covers the
pipeline path, not the retry path).

### M4 — No concurrent-vs-serial statement, and failed-audio provider mislabel.
Good news first: the queue worker is a **single serial loop**
(`orchestrator/dispatch.rs`: one `spawn_worker`, `await`s each
`transcribe_and_output`), so two transcriptions never run concurrently — the
plan's "switch-during-flight" (UI `set_active` racing one in-flight inference)
is the only real concurrency case, and §4.6 handles it correctly (clone `Arc`,
drop mutex). This should be stated as the design premise; it also strengthens
the plan. Separately: `save_failed_audio` passes `&config.cloud_provider` as the
provider label (`pipeline.rs:216`); a *local* failure would be mislabeled with a
cloud provider name in failed-audio metadata. Cosmetic, but note it.

### M5 — `is_builtin` / id-collision (shadowing) semantics for BYO vs catalog.
§4.10 exposes `is_builtin` and §4.5 builds the list from `<app data>/models/*`
plus the `include_str!` catalog. What happens when an imported model's `id`
equals a catalog `id`? The project has a precedent (theme shadowing: a user
folder with a builtin id shadows the builtin), but the plan never says whether
import rejects, shadows, or silently overwrites — and this is the same input
that feeds E1/E2.

### M6 — No byte ceiling on local PCM; only a wall-clock timeout.
§4.8 removes the 25 MB gate for local and relies on `max_recording_ms` +
`LOCAL_INFER_TIMEOUT = 5 min`. A WAV imported via BYO or a long recording
decodes to an unbounded `Vec<f32>` held in memory before/while inferring;
nothing caps bytes. The timeout bounds runtime, not peak RSS (already noted as
~1.8 GB for the model alone). Consider a sanity cap for the import path.

---

## 3. Doubtful assumptions

- **D1 — "Two static onnxruntime libs ... тихая подмена" (silent substitution).**
  Two *static* `onnxruntime` archives (ort's prebuilt + sherpa-onnx-sys) in one
  binary are far more likely to hard-error at link time on duplicate symbols
  than to silently pick one. The G0 spike will surface this either way, so the
  risk is correctly gated — but the "silent" framing is optimistic, and Plan B
  (`shared`/dylib) then needs the runtime libs bundled *and* code-sign/notarize
  handling on macOS, which §4.1 Plan B mentions only as "bundle extra files."

- **D2 — Anonymous prebuilt/CDN availability.** The feature now depends on
  *three* anonymous network fetches on clean builds: ort's `download-binaries`,
  sherpa-onnx-sys's GitHub-Release prebuilt, and HF `resolve/<commit>` at
  runtime. The HF content is pinned by commit+sha (good); the two build-time
  archive fetches are pinned by crate version only and are a CI/offline-build
  liability the plan waves at ("sборки CI уже требуют сеть").

- **D3 — sherpa-onnx 2.0.4 covers `nemo_transducer` + `whisper` offline as
  configured.** Unverifiable from the tree; rests on upstream PR #4344 and the
  crate's offline-recognizer config surface (`feature_dim`/`sample_rate`/
  `decoding_method` passthrough for BYO). If the crate's config struct differs
  from the assumed field set, §4.5's "прокидываются в конфиг sherpa для чужих
  моделей" and step 5's pure `build_config` test are at risk.

- **D4 — Catalog facts are future-dated and unfillable now.** Rev
  `963201ca…`/`2ca6ff69…`, exact byte sizes, and dated repo names
  (`…2026-11-28`) plus `"sha256": "<64 hex>"` placeholders cannot be validated
  here. The plan's own "test проверяет url содержит 40-hex commit" is good, but
  the actual sha256/size values are a pre-implementation blocker, not a design
  item — call that out so it isn't skipped.

- **D5 — Windows remove-during-inflight.** §4.6 relies on `unload_if(id)` before
  delete because ONNX holds files open. But §4.6 also says an in-flight request
  *keeps its own `Arc<dyn LocalAsrEngine>`* until it finishes. `unload_if` only
  clears the `Loaded` slot; it cannot drop an `Arc` another task still holds, so
  on Windows a `remove` issued during an active local dictation can still fail to
  delete the mmap'd files. Narrow (user deletes the model they're mid-dictating
  with) but real; the plan presents `unload_if` as sufficient. Also:
  `spawn_blocking` is non-cancellable, so a timed-out 5 min inference keeps its
  thread + `Arc` alive past the timeout error.

- **D6 — int8 quality.** Correctly flagged and gated by G0b before any UI work;
  this is the right call and not a criticism.

---

## 4. VERDICT

**CONDITIONAL GO — maturity 8/10.**

This is a strong, unusually self-aware plan. Its best properties are real and
verified: the FFI boundary is isolated behind `LocalAsrEngine` + `EngineRegistry`
so almost everything (manifest validation, `build_config`, resampling, store with
mockito, host with a fake engine incl. switch-during-flight / timeout via
`tokio::time::pause`) is unit-testable without touching sherpa; the two hardest
risks (onnxruntime ×2 linking, int8 quality) are front-loaded behind explicit
go/no-go spikes (G0, G0b) before any UI investment; the "reuse existing config
fields → zero schema edits" claim holds against the real round-trip guard; and
the provider-dependent gate seams (`validate_config`, 25 MB check,
`resolve_provider`) are the correct ones. The single serial queue worker also
makes the concurrency surface much smaller than the plan assumes.

It is not an unconditional GO because of three must-fix items before coding and
one before merge:

1. **(blocker) E1+E2+M5** — validate/sanitize `id` as a path component and define
   BYO-folder id derivation and catalog-id-collision behavior, with red tests.
   This is the one genuine security hole.
2. **(blocker) M3** — design how `LocalModelHost` reaches the failed-retry call
   site, and add a failed-local-retry test.
3. **(should-fix) M2** — pin down MSRV impact of `sherpa-onnx`/`rubato` under the
   feature, or document the desktop MSRV bump.
4. **(before merge) D4/M1** — fill real sha256/size/rev values and decide the
   "no download resume for ~1 GB" stance.

Everything else (M4 mislabel, M6 cap, D5 Windows edge) is note-and-proceed.

---

```acceptance-report
{
  "criteriaSatisfied": [
    {
      "id": "criterion-1",
      "status": "satisfied",
      "evidence": "Audit written to research/local-asr/BLIND2_review_3.md with Errors/Missing/Doubtful/Verdict sections; claims cross-checked against config/mod.rs, config_sqlite.rs, consts.rs, pipeline.rs, config.rs, dispatch.rs, Cargo.toml/Cargo.lock. Verdict CONDITIONAL GO, maturity 8/10, residual risks enumerated."
    }
  ],
  "changedFiles": [
    "research/local-asr/BLIND2_review_3.md"
  ],
  "testsAddedOrUpdated": [],
  "commandsRun": [
    {
      "command": "grep/read across voxis-core + src-tauri transcription/config/orchestrator",
      "result": "passed",
      "summary": "Verified config fields, defaults, gates, call sites, queue serialization, dep versions"
    }
  ],
  "validationOutput": [
    "active_provider/cloud_provider/local_backend confirmed in config/mod.rs:338-342,464-466",
    "DEFAULT_LOCAL_BACKEND = \"mlx\" at config/consts.rs:223; no test asserts default",
    "round-trip exhaustiveness test at config_sqlite.rs:1384 uses non-default values",
    "run_transcription call sites: pipeline.rs:81, commands/failed.rs:48 only",
    "queue worker is a single serial loop (orchestrator/dispatch.rs) -> no concurrent inference",
    "vad-rs 0.1.6 -> ort 2.0.0-rc.12 confirmed in Cargo.lock; sha2 already in voxis-core Cargo.toml:62"
  ],
  "residualRisks": [
    "id not validated as path component (E1) + undefined BYO folder id source (E2) = path-escape vector for URL/folder import",
    "LocalModelHost threading into failed-retry (retry_inner) undesigned; failed-local-retry untested",
    "MSRV 1.77.2 impact of sherpa-onnx/rubato under local-asr feature unchecked",
    "No download resume for 247MB-1GB artifacts; Windows remove-during-inflight cannot drop an Arc held by in-flight task",
    "Catalog sha256/size/rev values are placeholders/future-dated and unverifiable here"
  ],
  "noStagedFiles": true,
  "diffSummary": "Added one new review file; no project source modified.",
  "reviewFindings": [
    "blocker: §4.5/§4.9 - model id used as filesystem path without charset/.. validation (BYO URL+folder import)",
    "blocker: §4.6/§4.9 - BYO folder import id derivation undefined; catalog-id collision/shadowing unspecified",
    "blocker: §4.6 - run_transcription host param not threaded into retry_inner/failed.rs; failed-local-retry untested",
    "should-fix: §4.2 - MSRV 1.77.2 vs sherpa-onnx/rubato unverified; sha2 already a dep (dep list not reconciled)",
    "note: §4.8 - local path removes 25MB gate with no byte cap; failed-audio mislabels local failures as cloud_provider",
    "strength: G0/G0b go-no-go spikes, trait-isolated FFI for testability, verified zero-schema config reuse, serial queue worker"
  ],
  "manualNotes": "Plan is mature; main gap is BYO-import id/path security and the undesigned retry-path host threading. Catalog numeric facts (sizes/sha/rev, dated 2026-11-28) could not be verified in this read-only environment."
}
```
