# Blind audit #2 — integration & feasibility critic (sherpa-onnx / ONNX ASR / Tauri packaging / CI / model distribution)

Scope: verified against `/tmp/local-asr-plan-clean.md`, the live repo
(`src-tauri/Cargo.toml`, `src-tauri/tauri.conf.json`, `Cargo.lock`,
`crates/voxis-core/Cargo.toml`, `Dockerfile.*`), crates.io, the published
`sherpa-onnx`/`sherpa-onnx-sys` 2.0.4 source, `ort`/`ort-sys` 2.0.0-rc.12
source, HuggingFace Hub API, and the k2-fsa/sherpa-onnx GitHub release
assets. All network checks were run live during this review (requests shown
inline where useful); exact commands/outputs available on request.

---

## 1. Errors

### 1.1 (headline, severity: likely blocking) Undisclosed `onnxruntime` static-link collision between `ort` (existing, via `vad-rs`) and `sherpa-onnx-sys` (new)

- The repo already depends on `ort = "=2.0.0-rc.12"` transitively through
  `vad-rs` (`src-tauri/Cargo.toml`, confirmed in `Cargo.lock` line 3602-3605,
  and in vad-rs's own `Cargo.toml` at the pinned rev — `ort = "=2.0.0-rc.12"`
  with no `default-features = false`, so `ort`'s default `download-binaries`
  feature is active).
- I downloaded `ort-sys-2.0.0-rc.12.crate` and `sherpa-onnx-sys-2.0.4.crate`
  from crates.io and read both build scripts directly:
  - `ort-sys`'s `build/main.rs` (default `download-binaries` path) downloads
    a prebuilt ONNX Runtime (pyke.io distribution, `ms@1.24.2`, confirmed via
    `build/download/dist.txt`, target `aarch64-apple-darwin` present) and
    emits `cargo:rustc-link-lib=static=onnxruntime`.
  - `sherpa-onnx-sys`'s `build.rs` (default `static` feature) downloads
    `sherpa-onnx-v2.0.4-osx-arm64-static-lib.tar.bz2` /
    `...-linux-x64-static-lib.tar.bz2` /
    `...-win-x64-static-MT-Release-lib.tar.bz2` from k2-fsa's GitHub
    Releases (all three confirmed to exist and download anonymously — see
    §Missing pieces for how I checked) and **also** emits
    `cargo:rustc-link-lib=static=onnxruntime` (it is in
    `SHERPA_ONNX_STATIC_LIBS`).
  - I actually downloaded the macOS arm64 static archive and confirmed it
    contains `lib/libonnxruntime.a` (72 MB, independent build from a
    completely different pipeline/version than pyke's `ms@1.24.2`).
- Net effect: two different sys-crates in the same dependency graph each
  try to statically link a native archive named `onnxruntime` into the one
  `voice` binary, from two unrelated builds of ONNX Runtime. This is a
  classic "duplicate static library name" situation: depending on linker and
  `-L` search-path ordering (which Cargo does not guarantee is deterministic
  across the two build scripts), you get either a hard link failure
  (duplicate/conflicting symbol definitions such as `OrtGetApiBase`) or a
  *silent* pick of whichever `libonnxruntime.a` the linker finds first —
  meaning `sherpa-onnx-core` could end up linked against the wrong ONNX
  Runtime build it wasn't compiled/tested against (ABI risk), while the
  Silero VAD path keeps running against yet another one, or vice versa.
- The plan **does not mention this at all**. §4.1 states "Свой `ort`
  остаётся для VAD" as if the two coexist for free, and §7 ("Риски") only
  discusses *binary size* of the static `sherpa-onnx` artifact and switching
  to `shared` linking as a size mitigation — never symbol/link collision.
  Switching `sherpa-onnx-sys` to `shared` (dylib) would reduce — not
  necessarily eliminate — the risk (a dynamically-loaded `libsherpa-onnx-c-api.dylib`
  still needs a `libonnxruntime.dylib`/`.so` next to it per
  `copy_unix_runtime_libs`, and the executable itself still statically
  carries `ort`'s own `onnxruntime` — two independent ORT instances in one
  process is plausible but still untested and not what the plan currently
  proposes).
- I could not actually run `cargo build` in this sandbox (no `cargo`/`rustc`
  installed) to produce a concrete link-time error log, so I cannot claim
  "confirmed build failure" — but the evidence from both build scripts is
  concrete and strong enough that this should be the **first** thing
  resolved with a throwaway spike (`cargo new`, add both deps, `cargo build`),
  not discovered at step 11 ("ручная приёмка... сборки dmg/deb/rpm/win") as
  the plan's current ordering would have it. The plan's own step-1 test
  (`cargo check -p voxis-core`) will likely *not* catch this either:
  `voxis-core` has no binary target, and `cargo check` does not perform the
  final link step that would surface it — the conflict only manifests when
  linking the actual `voice` binary in `src-tauri`, which the TDD plan
  defers to golden-e2e/manual-acceptance, i.e. the very end.

### 1.2 Minor attribution inaccuracy: GigaAM-v4 export PR author

- Plan: "экспорт GigaAM-v4 от **csukuangfj**, PR #4344".
- Verified via GitHub API: PR #4344 ("Export GigaAM-v4 RNNT (e2e head) to
  sherpa-onnx", merged 2026-11-29) was authored by GitHub user **Freaction**,
  not `csukuangfj`. `csukuangfj` is the maintainer who mirrors/hosts the
  exported ONNX files on HuggingFace (`csukuangfj/sherpa-onnx-nemo-transducer-...`),
  and is the long-time maintainer of sherpa-onnx's model zoo in general, but
  did not personally author this specific export PR. Cosmetic, but worth
  fixing since the plan cites the PR number as evidence of upstream support.

### 1.3 The plan's own "open question" about Windows bundle targets is mis-framed — it isn't even the right question

- §7 says: "проверить, что `bundle.targets` включает .msi/.exe". Checking
  `src-tauri/tauri.conf.json` directly: `"bundle": {"targets": ["app", "dmg",
  "deb", "rpm"]}` — **there is no Windows target at all** in Tauri's own
  bundle config today.
- That's because Windows packaging in this repo does **not** go through
  Tauri's `bundle.targets` pipeline in the first place: `Dockerfile.windows-gui`
  cross-compiles via `cargo-xwin` (MSVC via `lld-link` on Linux) and produces
  an NSIS installer through a bespoke script, with a pre-baked workaround for
  a real, previously-hit case-sensitivity bug in `cargo-xwin`'s splatting of
  Windows SDK import libs (`DirectML.lib`/`PathCch.lib`, needed because `ort`
  pulls in the DirectML execution provider on Windows). The plan's risk item
  reads as if the author hadn't actually looked at how Windows builds happen
  in this project, and is asking the wrong verification question — the real
  one is "does `sherpa-onnx-sys`'s downloaded win-x64 static archive link
  cleanly under `cargo-xwin`/`lld-link` the same way `ort`'s Windows static
  libs needed a manual fix for," which is unaddressed anywhere in the plan.

---

## 2. Missing pieces

- **No Cargo feature gating for `voxis-core`'s iOS purity.** The plan places
  the new engine inside `crates/voxis-core/src/transcription/local/`
  (§4.2), but `voxis-core/Cargo.toml`'s own description states: "Pure-Rust
  core ... **buildable for iOS with no Tauri/desktop deps**", and the
  existing precedent for a desktop-only dependency (`rdev`) is an `optional`
  feature (`features.rdev = ["dep:rdev"]`). `sherpa-onnx-sys`'s build script
  requires OS-specific prebuilt native archives for every target, uses
  **shared**-only linking for iOS, and even searches up from `OUT_DIR` for a
  `tauri.conf.json` to decide where to copy the resulting `.xcframework`
  (`find_tauri_project_dir`) — i.e. it has Tauri-app-shaped assumptions
  baked in. The plan defines no feature flag to exclude this dependency from
  `cargo build -p voxis-core --target aarch64-apple-ios`, and doesn't
  mention this tension anywhere (§7 only notes the iOS *plugin* won't get
  local models this iteration — it doesn't address what happens to
  `voxis-core`'s own iOS buildability once the dependency is unconditionally
  added to its `Cargo.toml`).
- **Apache-2.0 engine license is not discussed, only model licenses are.**
  `sherpa-onnx` and `sherpa-onnx-sys` are Apache License 2.0 (confirmed by
  reading the `LICENSE` file in both the published crate and the upstream
  repo). Apache-2.0 is permissive and fine to statically link into a
  closed-source/commercial app, but it does carry binary-distribution
  attribution/NOTICE obligations that the plan's licensing discussion (§3,
  only about the two *model* licenses) never raises, and §8 ("Вне рамок")
  doesn't mention it either. Worth one line in `docs/LOCAL_MODELS.md` (or
  wherever Voxis keeps third-party notices).
- **Manifest schema has no feature/runtime-config override fields**,
  despite the plan's own framing in §1 ("generic, **пользовательские**
  модели" / user-supplied models). `sherpa-onnx`'s `OfflineRecognizerConfig`
  carries `feat_config.{sample_rate, feature_dim}` (default 16000/80),
  `model_config.{num_threads, provider, model_type}`, `decoding_method`, etc.
  None of these are represented in the manifest schema (§4.4), which only
  has `encoder`/`decoder`/`joiner`/`tokens` paths. For the two catalog
  entries this is fine (both happen to use sane sherpa-onnx defaults), but
  the plan explicitly advertises letting users "подключает свою" model —
  any third-party sherpa-onnx-compatible export that needs a non-default
  `feature_dim` (common across NeMo/Whisper/Paraformer variants) or
  `decoding_method` cannot be represented by this manifest at all, silently
  narrowing "bring your own model" to "bring your own model that happens to
  match two hardcoded defaults."
- **`num_threads`/`provider` defaults are unspecified** in the plan's
  design; sherpa-onnx's own Rust example (`whisper.rs`) defaults
  `num_threads = 2`. If `engines/sherpa.rs` relies on `OfflineModelConfig::default()`
  (`num_threads: i32` default `0` via `#[derive(Default)]`), that is worth an
  explicit decision/test rather than leaving it to whatever the
  implementation happens to default to — not calling this an error since
  it's an implementation detail, but it's absent from the TDD table (item 5
  only checks path wiring, not thread count / CPU affinity, which matters
  for the RTF numbers quoted in §2).
- **No reproduction/spike step for the link conflict in §1.1** anywhere in
  the TDD plan (table in §5) or the ordering in §6. Given this is plausibly
  the single highest-risk unknown in the whole plan, it should be step 0,
  not something that surfaces only once CI tries to produce installers.

---

## 3. Doubtful assumptions

- **The accuracy numbers justifying the whole catalog choice (§2) were
  measured on a different artifact than what ships.** §2's WER/SNR table
  (the core selling point: GigaAM-v4 crushing Whisper at low SNR, 10.3% vs
  35.3% at 0 dB) comes from the **PyTorch bf16 checkpoint** (469 MB weights)
  running on **MPS** (Apple GPU). What actually ships per §3/§4 is the
  **sherpa-onnx int8-quantized ONNX export** (`encoder.int8.onnx`, 240 MB)
  running on **CPU** via sherpa-onnx's own transducer greedy-search decoder.
  int8 post-training quantization and the GPU→CPU/bf16→int8 switch commonly
  shift WER, and the effect is typically *most* pronounced exactly in the
  noisy/low-SNR regime that is the headline argument here. The plan's TDD
  step 10 re-measures RTF/RSS on the real artifact but **not** WER-at-SNR —
  so the central empirical claim behind picking GigaAM over Whisper is never
  actually re-validated against the thing that ships. This should be
  flagged as a go/no-go gate before investing the full 6-7 days, not an
  afterthought.
- **`cargo check` (step 1) as the sole pre-flight signal for "the crate
  builds".** As discussed in §1.1, `cargo check` on a library-only crate
  (`voxis-core`) does not exercise the final link step where the real risk
  (duplicate `onnxruntime` static libs) lives. The plan's confidence that
  step 1 de-risks the dependency addition is optimistic.
- **"CI-джобы Linux/Windows собирают тот же крейт" (§5, item 1) treated as
  routine.** As shown in §1.3, Windows builds in this repo are a
  non-standard cross-compile (`cargo-xwin`/`lld-link` from Linux) that has
  already needed a manual, documented workaround for a case-sensitivity bug
  triggered by `ort`'s own Windows link requirements. Assuming a second
  native-static-lib dependency (`sherpa-onnx-sys`) will "just work" under
  the same toolchain without a dedicated verification step is optimistic
  given the project's own history with this exact class of problem.
- **Anonymous HF/GitHub download reliability in CI assumed without rate-limit
  discussion.** The plan does note "Анонимные лимиты HF: ... ретраи с
  backoff; без токена" — correctly identified as a risk — but doesn't
  extend the same caution to the **GitHub Releases** downloads that
  `sherpa-onnx-sys`'s build script performs on every *cold* cargo build
  cache (no `Cargo.lock`-pinned vendoring equivalent — it's keyed by a
  hash in the cargo target dir, so CI cache misses will re-download ~20-100MB
  per platform on every clean build). Not fatal, just unaddressed.

---

## 4. What I verified as actually correct (no issues found)

For balance, the following plan claims checked out exactly as stated:

- `sherpa-onnx` 2.0.4 / `sherpa-onnx-sys` 2.0.4 exist on crates.io and are
  current.
- The Rust crate genuinely exposes `OfflineRecognizerConfig` /
  `OfflineModelConfig` with both `transducer` (used for `model_type =
  "nemo_transducer"`, exactly matching the doc example in
  `offline_asr.rs`) and dedicated `whisper` config structs, matching the
  plan's architecture claims precisely (including `task: "translate"` for
  translate-to-English, matching §4.3's capability gating).
- Both HF repos exist with the exact file names and byte-for-byte exact
  sizes claimed: `csukuangfj/sherpa-onnx-nemo-transducer-punct-giga-am-v4-ru-en-2026-11-28`
  (`encoder.int8.onnx` = 240077125 B exactly, `tokens.txt` = 9982 B exactly)
  and `csukuangfj/sherpa-onnx-whisper-turbo` (`turbo-encoder.int8.onnx` =
  674716297 B exactly, `turbo-decoder.int8.onnx` = 361080764 B,
  `turbo-tokens.txt` present). Aggregate sizes (≈247 MB / ≈1.04 GB) check out.
  The GigaAM model's actual upstream LICENSE (salute-developers/GigaAM) is
  genuinely MIT, confirming the catalog's license field.
- Anonymous `resolve/<commit>/...` → 302 → CDN → 200 download flow verified
  live for both a small file (`tokens.txt`) and confirmed via `HEAD`
  redirect chain for the large encoder — no auth required, matches plan.
- `sherpa-onnx-sys`'s build script genuinely downloads prebuilt static-lib
  archives anonymously from GitHub Releases for exactly the three platforms
  claimed (macOS arm64, Linux x86_64, Windows x86_64/MT-Release) — all three
  archive names confirmed present in the `v2.0.4` GitHub release and
  downloadable without authentication.

---

## 5. VERDICT

**CONDITIONAL** — technically grounded in most particulars (model files,
crate API shape, download mechanics all check out), but the plan has one
undisclosed, plausibly-blocking integration risk (duplicate static
`onnxruntime` linking against the existing `ort`/`vad-rs` dependency) that
must be resolved with a dedicated spike *before* committing to the 6-7 day
estimate, plus a credibility gap in the core performance justification
(accuracy numbers measured on a different artifact than what ships). Neither
issue is fatal — both are addressable (symbol conflict: `shared` linking
for one or both ORT consumers, or isolating sherpa-onnx's onnxruntime via a
separate process/plugin if static coexistence proves impossible; benchmark
gap: re-run the existing WER/SNR harness against the real int8 sherpa-onnx
pipeline before finalizing the catalog) — but as written, the plan
understates both by relegating them to a late-stage "risk" bullet instead of
a go/no-go gate at the very start.

**Maturity: 6/10.** Strong research on model/file/API facts (verifiably
accurate down to exact byte counts), reasonable module decomposition and
TDD structure; held back by a real, checkable build-graph conflict that
wasn't checked, an iOS/architecture-purity tension in the module placement
that wasn't addressed, and a core empirical claim resting on a benchmark of
a different artifact than the one being shipped.
