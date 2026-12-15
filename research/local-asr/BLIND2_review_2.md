# Blind review 2 — integration & feasibility critic (sherpa-onnx / Tauri / CI / model distribution)

Scope: `/tmp/local-asr-plan-clean.md` against the live `voxis` repo (read-only) and live
external sources (crates.io, HF API, GitHub API/Releases, docs.rs source browser, extracted
`.crate` tarballs for `sherpa-onnx` 2.0.4 / `sherpa-onnx-sys` 2.0.4, `reqwest` 0.12.9).
No review files, ROUNDS.md, or git log were read.

Headline: this plan is unusually well fact-checked. Essentially every citation I could verify
against the repo (file paths, line numbers, struct fields, test names, config defaults, CI job
names, Dockerfile content) and against external sources (crate versions, HF commit hashes, exact
file byte sizes, GitHub PR number/author/body) checked out **exactly**. I found one concrete,
evidence-backed technical bug in the worked example, and several second-order gaps — no
first-order reason to block the overall approach.

---

## 1. Errors (evidence)

### 1.1 The GigaAM-v4 catalog manifest in §4.5 is wrong as written: it omits the required `feature_dim: 64`, and the plan's own stated default (80) is specifically wrong for this model

- The GigaAM-v4 sherpa-onnx export PR (k2-fsa/sherpa-onnx#4344, confirmed live: author `Freaction`,
  merged, title "Export GigaAM-v4 RNNT (e2e head) to sherpa-onnx") states explicitly in its
  description: *"The preprocessor is the same as in v3 (**64 mel bins**, win/n_fft 320, hop 160,
  center=False)"*.
- The model's own reference decode script on HF
  (`csukuangfj/sherpa-onnx-nemo-transducer-punct-giga-am-v4-ru-en-2026-11-28/test-onnx-rnnt.py`,
  fetched live) hard-codes `knf.FbankOptions()` with `mel_opts.num_bins = 64`, and the printed
  ONNX graph metadata embedded in that same script shows the encoder's actual input shape as
  `NodeArg(name='audio_signal', ... shape=[..., 64, ...])` — i.e. the encoder's ONNX graph itself
  is fixed to 64 mel channels.
- The Rust `sherpa-onnx` 2.0.4 crate (extracted from crates.io, `src/offline_asr.rs`) has exactly
  one shared, model-agnostic `feat_config: FeatureConfig { sample_rate, feature_dim }`, and its
  `Default` impl is `feature_dim: 80` (confirmed in source). There is no per-architecture
  auto-detection of mel-bin count in the Rust API — the caller must set it.
- The plan's own §4.5 text says: *"`feature_dim`/`sample_rate`/`decoding_method` — опциональные...
  дефолты 80/16000/default"* and the worked example manifest for `gigaam-v4-rnnt-int8` only sets
  `"runtime": { "num_threads": 4 }` — no `feature_dim` override.
- Net effect: taken literally, the plan's own reference manifest would feed 80-bin features into
  an encoder whose ONNX graph expects a fixed 64-bin input axis. onnxruntime will raise a shape
  validation error (fail-fast, not silent corruption — the PR's "no C++ changes needed" note most
  plausibly means the existing `--feat-dim`-style knob already existed in sherpa-onnx's CLI/config
  surface, not that it's unneeded) — but the manifest as documented is still incorrect.
- **Fix**: the catalog entry must set `"runtime": { "feature_dim": 64, "num_threads": 4 }`. Because
  G0b exists specifically to run this model's actual WER/SNR on CPU, this bug would surface almost
  immediately as a hard inference error, not ship silently — but it should be corrected in the plan
  text now so G0b isn't spent re-discovering it.

### 1.2 Minor: one line-range citation is off (cosmetic, not substantive)
- §1 cites `exceeds_size_limit` at "pipeline.rs:50-67"; the actual call site is line 42 (second
  occurrence at line 195). Everything else I checked in §1/§4.6/§4.7 (line 108 in `profile/mod.rs`,
  `config_sqlite.rs:1384` test, `commands/failed.rs:48`, `tauri.conf.json` bundle targets,
  `Dockerfile.windows-gui`'s DirectML/PathCch workaround) matched exactly, so this looks like a
  simple approximation ("~") rather than a research gap.

---

## 2. Missing pieces

1. **Windows CRT linkage not addressed as its own risk.** `sherpa-onnx-sys`'s `build.rs`
   (extracted and read in full) downloads `sherpa-onnx-v2.0.4-win-x64-static-MT-Release-lib.tar.bz2`
   for the static path — i.e. the prebuilt C/C++ libs are built with MSVC `/MT` (static CRT).
   Rust's `x86_64-pc-windows-msvc` target links the CRT dynamically (`/MD`-equivalent) by default.
   Mixing `/MT`-built static libs into an `/MD` Rust binary is a known source of `LNK4098`-style
   warnings and, in the worst case, cross-CRT heap mismatches if raw allocations cross the FFI
   boundary. In practice the sherpa-onnx C API almost certainly owns its own alloc/free pairs, so
   this is likely benign — but the plan's Windows risk paragraph (§7) only calls out the already-
   known `DirectML.lib`/`PathCch.lib` casing bug, not this CRT-mode mismatch. Worth an explicit
   checkbox in G0's Windows pass (`cargo-xwin` link succeeds *and* a smoke-transcribe does not
   crash/corrupt, not just "linker exits 0").

2. **MSRV floor becomes feature-conditional and the plan doesn't say so.** `voxis-core/Cargo.toml`
   declares `rust-version = "1.77.2"` and elsewhere in that same file goes out of its way to pin
   crypto deps to versions "still compatible with this crate's rust-version = 1.77.2 (verified via
   `cargo add --dry-run`)" — i.e. the team actively maintains this floor today.
   `sherpa-onnx-sys`'s build-dependency `zip = "9"` has a published `rust_version` of **1.88**
   (confirmed via crates.io API for `zip` 9.0.0). CI currently builds with `dtolnay/rust-toolchain@stable`
   (no pinned old toolchain), so this won't break CI today — but it silently invalidates the
   documented 1.77.2 floor for any build that turns on `local-asr` (i.e. the desktop `voice`
   binary). The plan should say explicitly that `local-asr` raises the effective MSRV, and update
   the Cargo.toml comments accordingly rather than leaving the "dry-run-verified 1.77.2" claim
   stale once sherpa-onnx is added.

3. **Re-installing/updating the currently-active local model isn't covered by `unload_if`.**
   §4.9/§4.6 call `host.unload_if(id)` only before `remove`. `local_model_install(id)` (e.g. a
   retry after a corrupted download, or a future "update" action) does an atomic rename of
   `<models>/<id>.tmp/` over `<models>/<id>/` — if `<id>` happens to be the *active, loaded* model,
   the same Windows open-handle problem that `remove` was designed to avoid applies here too
   (replacing a directory whose files are held open by the live ONNX session). The TDD table
   (§5, row 3/6) doesn't list a test for "reinstall of the active model." Worth adding
   `host.unload_if(id)` to the install path as well (reload lazily on next `transcribe` call), and
   a corresponding test.

4. **License provenance for the Whisper catalog entry is weaker than stated.** The HF repo
   `csukuangfj/sherpa-onnx-whisper-turbo` (confirmed live via HF API) ships **no LICENSE and no
   README.md** in its file listing at all — unlike the GigaAM repo, which does include a `LICENSE`
   file (confirmed: MIT, "Copyright (c) 2026 Giga"). The catalog's "MIT" for
   `whisper-large-v3-turbo-int8` is presumably inherited from upstream `openai/whisper`'s MIT
   license, not from anything in this specific rehost repo. That's a reasonable call, but
   `docs/LOCAL_MODELS.md`/the NOTICE section should source it explicitly to the upstream repo
   rather than imply it's attested in the HF repo being downloaded from, since nothing there
   actually says so.

---

## 3. Doubtful assumptions

1. **G0 + G0b in "1 day" is an optimistic combined estimate for a go/no-go gate.** G0 alone means
   validating real linking of `ort` (dynamic, via `vad-rs`) + `sherpa-onnx-sys` (static, embedding
   its own `onnxruntime`) in the same `voice` binary across macOS, Linux, and the `cargo-xwin`
   Windows cross-build (three different toolchains/behaviors) — and §7 itself flags that this
   needs separate verification on Windows. G0b means standing up an actual sherpa-onnx inference
   pipeline, running it over 100 TTS/noise files for *two* models, and scoring WER/RTF/RSS, which
   is also the first time the (buggy-as-written, see §1.1) GigaAM manifest gets exercised for
   real. Budgeting both together as "1 день" risks under-provisioning the one checkpoint the whole
   plan treats as a hard gate.

2. **The dual-ONNX-Runtime risk is correctly identified but its failure mode is harder to detect
   than "does it link."** Confirmed from `sherpa-onnx-sys`'s real `build.rs`: in static mode (the
   default), `onnxruntime` is one of the libraries in `SHERPA_ONNX_STATIC_LIBS`, i.e. statically
   embedded into the executable's own symbol table; `ort` (via `vad-rs`, pinned to the same
   `ort = "=2.0.0-rc.12"` the plan cites) instead downloads and dynamically loads a separate
   prebuilt `onnxruntime` shared library (`download-binaries` + `copy-dylibs`, both default
   features — confirmed via crates.io feature list). On Linux's flat symbol namespace this is a
   real "silent substitution" risk (the dynamic loader may resolve `ort`'s calls into the
   statically-embedded copy baked into the executable instead of the intended shared lib) — a
   failure mode that can **link successfully and run with corrupted/wrong behavior** rather than
   fail cleanly at build time. macOS's two-level namespace and Windows' per-DLL import tables are
   less exposed to this specific mechanism. G0 as described ("реальная линковка... VAD-юнит-тест и
   sherpa-транскрипция работают в одном процессе") does cover this correctly in spirit, but the
   plan should make explicit that "G0 passes" means "VAD output and sherpa output are both
   individually correct when run together," not merely "the binary links and neither call
   crashes" — a subtly wrong VAD or ASR result from symbol interposition wouldn't necessarily
   crash.

3. **"Best-effort" feature_dim/sample_rate defaults for BYO imports.** Beyond the GigaAM case in
   §1.1, any user-imported `nemo_transducer` model with a non-80-bin frontend (not unheard of —
   GigaAM itself is 64-bin while many NeMo/Parakeet exports are 80-bin) will silently get the
   wrong default unless the user (or an auto-detection the plan doesn't describe) manually edits
   `runtime.feature_dim` in the manifest. This is an acceptable scope limit for a v1, but the plan
   doesn't call it out as a known BYO limitation anywhere (§7/§8), and it's exactly the kind of gap
   a user hits after import succeeds with no useful validation error (onnxruntime's shape-mismatch
   message is unlikely to tell them to look at `feature_dim`).

---

## 4. VERDICT

**CONDITIONAL GO** — maturity **8/10**.

The plan's grounding in both the existing codebase and the external ecosystem is exceptionally
accurate (file/line citations, crate versions, HF commit hashes and exact byte sizes, CI job
names, cross-compile toolchain details all verified live and matched). The one concrete bug found
(§1.1, wrong default `feature_dim` for the flagship GigaAM-v4 model) is real but self-correcting —
it sits directly in the path of the plan's own G0b gate and would surface as a hard inference
error on the first real run, not ship silently. The remaining items (§2, §3) are second-order:
worth fixing in the document and adding a test or two, but none of them change the viability of
the overall architecture (feature-gated `voxis-core` module, provider trait, long-lived
`LocalModelHost`, provider-dependent pipeline gates, sha256-verified catalog downloads).

Conditions before/during implementation:
- Fix the GigaAM-v4 catalog manifest to set `runtime.feature_dim = 64` before running G0b.
- Extend G0's Windows pass to smoke-test actual transcription output (not just a successful link),
  given the `/MT` vs `/MD` CRT mismatch risk.
- Add `host.unload_if(id)` to the install/reinstall path, not just `remove`, plus a test.
- Note the `local-asr`-conditional MSRV floor (effectively ≥1.88 once `sherpa-onnx-sys`'s `zip`
  build-dependency is in the graph) somewhere near the existing 1.77.2 pin, so it doesn't go stale.
