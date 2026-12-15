# BLIND Review 1 — Local ASR plan (`/tmp/local-asr-plan-clean.md`)

Role: senior software architect critic (Rust / Tauri v2 / SOLID-DRY-KISS).
Scope: first-pass, independent read. Angle: is the abstraction right — trait
seams, module boundaries, error model, config/back-compat, over/under-engineering.
Inspection limited to the files listed in the task. No review/history files read.

---

## 1. Errors (with evidence)

### E1 — The config design ignores the three provider fields that ALREADY exist (DRY + back-compat) — **blocker**
The plan (§4.5) introduces **new** keys:
```
transcription.provider        = "cloud" | "local"
transcription.local.model_id  = "..."
```
and asserts *"Старые ключи cloud не меняются … при provider == 'cloud' поведение идентично текущему."*

But `AppConfig` **already has a cloud-vs-local provider axis**:
- `crates/voxis-core/src/config/mod.rs:338-342`
  ```rust
  pub active_provider: String,   // default "groq"
  pub cloud_provider: String,    // default "groq"
  pub local_backend: String,     // default "mlx"  (DEFAULT_LOCAL_BACKEND)
  ```
- `crates/voxis-core/src/storage/config_ini.rs:453-460` round-trips
  `active_provider=local`, `cloud_provider=openai`, `local_backend=faster-whisper`.
- `crates/voxis-core/src/profile/mod.rs:108-110` documents `active_provider` /
  `local_backend` **explicitly as "desktop's cloud-vs-local-whisper toggle."**
- Frontend already ships it: `src/lib/commands.ts:46`, `src/bindings.ts:1012`,
  and every E2E mock sets `active_provider: "cloud" | "groq"`.

So the plan proposes a **fourth** provider concept (`transcription.provider`)
that collides semantically with `active_provider` (cloud/local) and
`local_backend` (which local engine). This is a direct DRY violation and a
back-compat hazard: a user who already has `active_provider=local` /
`local_backend=mlx` persisted will now be silently routed by a *different*
key. The plan never mentions these fields — it appears written without
knowing they exist. **This must be reconciled**: either reuse
`active_provider` (= cloud|local) + repurpose `local_backend` as the model
id, or deliberately deprecate them with a migration. As written it is neither.

### E2 — The new `TranscriptionProvider` error type is HTTP-shaped and cannot carry local failures — **design error**
§4.3 declares:
```rust
async fn transcribe(...) -> Result<TranscriptionResult, TranscriptionError>;
```
`TranscriptionError` today (`crates/voxis-core/src/transcription/mod.rs:45-56`)
is a closed, cloud-specific enum: `NoApiKey`, `HttpError`, `ApiError`,
`ParseError`, `AudioTooLarge`. None of these fit "model not installed",
"engine load failed", "ONNX runtime error". The plan adds a *separate*
`EngineError` at the engine layer but still funnels the provider trait
through `TranscriptionError`. That forces `LocalProvider` to either:
- shoehorn local failures into `ApiError(String)` — semantically wrong ("API
  error" for an in-process model) and a leaky abstraction, or
- extend the enum — which breaks the exhaustive match in
  `test_error_display` (`transcription/mod.rs` test module) and any future
  cloud-only matcher.

An HTTP-oriented enum is the wrong contract for a trait that is supposed to
abstract *over* cloud and local. The error model needs its own
provider-neutral type (e.g. a top-level `TranscriptionError` with
`#[non_exhaustive]` plus `Local(...)` / `ModelNotInstalled` variants, or a
boxed source). This is the clearest SOLID-ISP/abstraction miss in the plan.

### E3 — The manifest example violates the plan's own validation rule — **internal inconsistency**
§4.4 validation rules state `size > 0` is required. The same section's example
manifest has:
```json
{ "path": "decoder.onnx", "size": 0, ... },
{ "path": "joiner.onnx", "size": 0, ... }
```
As written the bundled `catalog.json` for `gigaam-v4-rnnt-int8` would fail its
own validator (and TDD step 3's "catalog.json … все записи валидны"). These
are obviously placeholders, but the spec and the data contradict. Either the
rule is `size >= 0`/optional, or the example must carry real sizes. Pick one.

### E4 — `run_transcription`'s signature cannot host a cached model; the lazy-load cache is defeated as specified — **blocker**
§4.3: *"`resolve_provider(&AppConfig) -> Result<Arc<dyn TranscriptionProvider>, String>` — единственная точка ветвления; `run_transcription` вызывает её."*
But `run_transcription` is **stateless and called once per utterance**:
- `src-tauri/src/orchestrator/transcription/client.rs:7` —
  `run_transcription(config: &AppConfig, audio_data: Vec<u8>)`, builds a fresh
  client each call.
- Driven per-recording from `orchestrator/transcription/pipeline.rs:81`
  (`transcribe_and_output`), and again from `commands/failed.rs:48`.

If `resolve_provider` constructs a fresh `LocalProvider` → fresh
`LocalModelHost` on every call, the 247 MB–1.04 GB model reloads (~1.3 s,
1.8 GB RSS) **on every single dictation** — the `Mutex<Option<Loaded>>`
cache in §4.3 caches nothing across utterances. For the cache to work the
`LocalModelHost` must be a long-lived singleton owned in Tauri managed state
(`app.manage(...)`, the "Key Patterns" convention in CLAUDE.md) and threaded
into the pipeline — which **changes `run_transcription`'s signature and all
its call sites**. The plan never states where the host lives or that these
signatures change. TDD step 6 tests the host in isolation (`load вызван 1
раз`) but step 7 wires it via a per-call `resolve_provider`; the two are
contradictory. This ownership/lifetime gap is the single biggest
architectural hole.

---

## 2. Missing pieces

### M1 — Config wiring cost and the compile-time exhaustiveness guard
`crates/voxis-core/src/storage/config_sqlite.rs:1382-1430` contains
`every_app_config_field_round_trips_through_sqlite`, which destructures
`AppConfig { ... }` **with no `..` rest pattern** — a deliberate compile-time
trap. Any new field forces edits in **five** places: the struct, both
`config_sqlite` `save` *and* `load` (nested structs are flattened key-by-key,
e.g. `vad_enabled`, `vad_backend` at :261-267), `config_ini.rs`,
`fully_non_default_app_config`, and the destructure pattern — plus
`profile/mod.rs` sync decisions. The plan's dotted `transcription.provider`
notation (§4.5) hides all of this and TDD step 8 ("new keys have defaults")
under-scopes it. A reviewer approving the plan should know new config is a
~6-file change with a hard compile gate, not a one-liner.

### M2 — Double ONNX Runtime in one binary (not addressed)
The project already links ONNX Runtime via `vad-rs` → `ort 2.0.0-rc.12`
(prebuilt, download-binaries) for Silero VAD. §4.1 keeps `ort` for VAD **and**
adds `sherpa-onnx` which *statically bundles its own* ONNX Runtime. Two
onnxruntime C++ libraries in a single executable is a well-known
duplicate-symbol / version-skew hazard (and inflates binary size on top of
the §7 "measure static size" risk). The plan's risk list mentions binary
size and CI downloads but **never the coexistence of two ONNX runtimes**.
This needs an explicit linking strategy (shared `ort`-backed sherpa, or
dynamic onnxruntime shared by both) before step 1, not after.

### M3 — `TranscribeOptions` is referenced but never defined
§4.3 / §4.2 use `opts: &TranscribeOptions` and list it in `mod.rs`, but its
shape is never given. What does it carry beyond `language` and `translate`
(which already live on `AppConfig`)? If it's just those two, it duplicates
config; if more, it needs definition. Under-specified contract.

### M4 — Strategic reversal of the documented "no bundled engine" stance is unjustified
`docs/SELF_HOSTED_TRANSCRIPTION.md` is an explicit architecture decision:
> "We deliberately do **not** … add a platform-native transcription backend …
> as a bundled alternative engine … The supported extension point instead is
> `api_url_override`."
It even documents a **verified** fully-offline Russian-capable path
(`speaches` + `faster-whisper-large-v3`, 99 languages incl. `ru`) with *zero*
Rust code. The plan embeds a full in-process engine — the exact thing that
doc argues against — and only nods to the doc ("почему проект не добавляет
адаптеров") without rebutting it. There IS a real case (no Docker, GigaAM-v4's
much better noisy-Russian WER per §2), but the plan must explicitly own that
it is *reversing* a standing decision and re-accepting per-platform native
linking + build.rs network dependency + model lifecycle — the maintenance
cost the project previously rejected. Right now that trade-off is invisible.

### M5 — `sha2` / download plumbing in `voxis-core`
`store.rs` (sha256 verify + HTTP download with progress) is placed in
`voxis-core`. `reqwest` is already there (transcription), but `sha2` is a
`src-tauri`-only dep today (`src-tauri/Cargo.toml`); it must be added to
`voxis-core`. Minor, but the plan's "каркас" estimate omits it.

---

## 3. Doubtful assumptions

- **D1 — Crate name/version `sherpa-onnx 2.0.4`.** I could not verify
  crates.io from this sandbox (no network). The widely-used Rust binding is
  commonly published as `sherpa-rs`; a crate literally named `sherpa-onnx` at
  `2.0.4` with a `shared` feature and anonymous GitHub-Releases prebuilt
  linking in `sherpa-onnx-sys` is **asserted, not verified**. Step 1 must
  confirm the exact crate name, that it exposes both `nemo_transducer` and
  `whisper` `OfflineRecognizer` configs, and that prebuilt archives exist for
  macOS (arm64+x64), Windows, and Linux. If the real crate is `sherpa-rs`,
  the API in §4.3/engines is notional.
- **D2 — CI build.rs network for prebuilt archives.** §7 assumes "интернет в
  CI есть". Downloading native archives in `build.rs` makes the build
  non-hermetic and flaky; hashes/mirrors are explicitly out of scope (§8).
  For a shipping desktop app this is a supply-chain and reproducibility
  regression versus the current pure-Rust+reqwest setup.
- **D3 — Anonymous HF `resolve/<commit>` is a stable download contract.**
  Pinned-commit + sha256 is good, but HF anonymous rate limits / CDN 302
  behaviour are not a documented SLA; §7 lists it as a risk yet the catalog
  depends on it at install time. At minimum the error path ("download
  failed, retry / import manually") must be first-class, which it is in the
  command set — acceptable, but the assumption of reliability is optimistic.
- **D4 — Over-abstraction in `engines/` registry (YAGNI, mild).** A
  `Loader = fn(...)` registry keyed by `architecture` is introduced for a
  single engine (`sherpa.rs`) that already handles *both* architectures
  internally. For two arch strings routing to one engine, a `match arch`
  inside `sherpa.rs` is simpler (KISS). The registry only pays off if a
  *second engine backend* (e.g. a native `ort` whisper) is actually coming —
  which §4.1 explicitly rejects. The `LocalAsrEngine` trait itself is
  justified (test fakes, SRP); the function-pointer registry on top is
  speculative. Not a blocker, but trim it unless a second backend is real.
- **D5 — `Capabilities.streaming` is dead metadata.** §8 puts streaming out
  of scope, yet `Capabilities { ..., streaming: bool }` is threaded through
  trait + manifest. Harmless, but it's a field no code consumes — classic
  spec-creep; mark it reserved or drop it.
- **D6 — "in-flight uses old engine, Arc holds it" (§7).** True only if the
  host swaps the `Arc<engine>` out of the `Mutex` and existing callers cloned
  the `Arc` *before* the swap. With the §4.3 shape
  (`Mutex<Option<Loaded{id,engine}>>`), a `spawn_blocking` task that locks,
  reads, and runs inference *while holding the lock* would serialize all
  transcriptions and block the swap. The concurrency story (clone-Arc-then-
  release-lock vs. hold-lock-during-inference) is unstated and affects
  whether concurrent/buffered recordings — which the orchestrator explicitly
  supports (CLAUDE.md: "queue for buffered concurrent recordings") — work.

---

## 4. What the plan gets right (so the verdict is fair)

- The top-level `TranscriptionProvider` seam (cloud vs local behind one
  trait, `resolve_provider` as the one branch point) is the correct
  Dependency-Inversion move and matches the existing `CloudProvider`-as-
  wrapper-over-`TranscriptionClient` idea without rewriting the HTTP client.
- Reusing existing `language` ("auto"→None) and `translate_to_english`
  semantics instead of inventing new ones is good DRY, and gating translate
  by `capabilities` is correct.
- Manifest + catalog separation, sha256+size+pinned-commit integrity,
  path-traversal validation (`..`/absolute rejected), and the
  `NotInstalled/Installed/Broken` status model are solid and testable.
- The TDD table is genuinely thorough (red→green per module, mockito for
  downloads, gated golden e2e, fake engine for host) — above-average rigor.
- `spawn_blocking` for CPU-bound inference and "local needs no api_key / no
  25 MB / no 30 s timeout" are the right calls.
- Module boundaries (`manifest / store / audio / host / engines`) are clean
  SRP; nothing is grossly over- or under-engineered except D4.

---

## 5. VERDICT

**CONDITIONAL GO.**

The abstraction's *backbone* is right (provider trait + engine trait + store/
manifest), and the TDD discipline is strong. But three issues are
load-bearing and must be resolved **before** coding, not during:

1. **E1 (config collision with existing `active_provider`/`local_backend`)** —
   the plan is demonstrably unaware of shipped config/back-compat state.
2. **E4 (model-host lifetime / `run_transcription` signature)** — as written
   the cache is a no-op and the hot path reloads a 0.25–1 GB model per
   utterance; where the singleton lives must be specified.
3. **E2 (error model)** — the trait cannot carry local errors without
   corrupting the cloud enum.

Plus **M2 (double ONNX runtime)** as a build-feasibility gate and **M4**
(explicit justification for reversing the documented "no bundled engine"
stance). D1 (crate identity) should be verified in step 1 as planned.

Fix E1/E2/E4 in the spec, add a linking strategy for M2, and this is a GO.
Approve the direction; do not approve the current config and lifetime
details.

**Architecture maturity: 6.5 / 10.**
Strong seams and test strategy; loses points for an error contract that
doesn't fit its own trait, a provider/config model that duplicates existing
shipped fields, an unspecified singleton lifetime that defeats the plan's own
caching goal, and an unaddressed two-ONNX-runtime linking risk.

```acceptance-report
{
  "criteriaSatisfied": [
    {
      "id": "criterion-1",
      "status": "satisfied",
      "evidence": "Blind audit written to research/local-asr/BLIND_review_1.md with Errors (file/line evidence), Missing pieces, Doubtful assumptions, and VERDICT + maturity score; findings cross-checked against config/mod.rs, config_sqlite.rs, transcription/mod.rs, client.rs, pipeline.rs, profile/mod.rs, and SELF_HOSTED_TRANSCRIPTION.md."
    }
  ],
  "changedFiles": [
    "research/local-asr/BLIND_review_1.md"
  ],
  "testsAddedOrUpdated": [],
  "commandsRun": [
    {
      "command": "curl crates.io (sherpa-onnx / sherpa-onnx-sys)",
      "result": "failed",
      "summary": "No network in sandbox; crate name/version D1 left as unverified assumption"
    }
  ],
  "validationOutput": [
    "E1: active_provider/cloud_provider/local_backend already exist (config/mod.rs:338-342; config_ini.rs:453-460; profile/mod.rs:108-110; bindings.ts:1012) and collide with proposed transcription.provider",
    "E4: run_transcription(&AppConfig, Vec<u8>) is per-utterance (client.rs:7; pipeline.rs:81; failed.rs:48) so a host built in resolve_provider reloads the model each call",
    "M1: every_app_config_field_round_trips_through_sqlite destructures AppConfig with no `..` (config_sqlite.rs ~1382-1430) -> new field = 5+ edit sites",
    "E2: TranscriptionError enum is HTTP-only (transcription/mod.rs:45-56); no variant fits local failures"
  ],
  "residualRisks": [
    "D1 crate identity/version for sherpa-onnx could not be verified (no network); if the real crate is sherpa-rs the §4.3 engine API is notional",
    "M2 double-ONNX-runtime linking (ort via vad-rs + sherpa-onnx static) feasibility unverified — could block step 1",
    "Review is read-only and plan-level; actual implementation correctness not exercised"
  ],
  "noStagedFiles": true,
  "diffSummary": "Added one new report file; no project files modified",
  "reviewFindings": [
    "blocker: §4.5 config - duplicates existing active_provider/local_backend, back-compat break",
    "blocker: §4.3 - model-host singleton lifetime unspecified; run_transcription per-utterance defeats cache",
    "blocker: §4.3 - TranscriptionError (HTTP-shaped) cannot carry local engine errors",
    "major: §4.1 - two ONNX runtimes (ort + sherpa-onnx static) in one binary, linking risk unaddressed",
    "major: §1 vs §4 - reverses documented no-bundled-engine stance (SELF_HOSTED_TRANSCRIPTION.md) without justification",
    "minor: §4.4 - example manifest size:0 violates stated size>0 rule"
  ],
  "manualNotes": "Verdict CONDITIONAL GO, maturity 6.5/10. Backbone abstraction and TDD plan are sound; the three blockers are spec-level and fixable before coding. D1 (crate name/version) needs online verification I could not perform."
}
```
