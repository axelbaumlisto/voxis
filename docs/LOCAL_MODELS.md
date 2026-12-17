# Local ASR Models (in-process, sherpa-onnx)

> **TL;DR — Voxis can transcribe entirely on-device with a model running
> inside the app process (no separate server, no Python). Pick a model in
> Settings → Transcription → Local, or import your own (folder or HTTPS
> manifest). The cloud transcription path (Groq / OpenAI-compatible
> `api_url_override`, see [SELF_HOSTED_TRANSCRIPTION.md](SELF_HOSTED_TRANSCRIPTION.md))
> is unchanged.**

> **Picking a model (plain English).** For everyday dictation use the default
> **GigaAM-v4** (`gigaam-v4-rnnt-int8`): about **247 MB**, Russian + English,
> and fast enough for real-time dictation on any modern laptop CPU. The
> optional **Whisper large-v3-turbo** (`whisper-large-v3-turbo-int8`) is about
> **1.04 GB**, covers 99 languages and can translate to English, but is much
> slower on CPU. Models live in the app's config directory under
> `models/<id>/` (for example `~/.config/voxis/models/<id>/` on Linux), and
> you manage them in **Settings → Transcription → Local (on-device)**.

This document is the reference for the local transcription feature: how it
is wired into the configuration, the bundled model catalog, the
`manifest.json` schema, bringing your own model, on-disk layout and
lifecycle, security caveats, third-party licenses, and build/development
notes. The design plan and measurements live in `research/local-asr/`.

---

## Overview

- Local ASR is implemented in `crates/voxis-core/src/transcription/local/`
  behind the optional Cargo feature **`local-asr`** of `voxis-core`, which
  `src-tauri` (`voice`) enables for desktop builds. The iOS / no-feature
  build of `voxis-core` never pulls the native stack.
- Inference uses the embeddable [`sherpa-onnx`](https://github.com/k2-fsa/sherpa-onnx)
  runtime (crate `sherpa-onnx` 2.0.4, default `static` linkage), an
  in-process ONNX-based recognizer that covers the `nemo_transducer` and
  `whisper` architectures.
- The cloud path is the existing HTTP client (`CloudProvider`); it is not
  modified by this feature. `resolve_provider()` in
  `transcription/mod.rs` is the single branch point: `active_provider ==
  "local"` → `LocalProvider`, anything else → cloud.
- One long-lived `LocalModelHost` (Tauri-managed state) owns a single-slot
  engine cache: the active model is loaded lazily on first use, inference
  runs on a blocking thread (`spawn_blocking`, 5-minute timeout), and an
  in-flight transcription keeps its own engine handle so switching the
  active model mid-recording does not break it. Local audio is capped at
  1800 seconds (30 min) before decode/inference.
- Desktop-only. True streaming ASR is not supported; incremental
  "partial results" are available as a backend capability
  (`PartialTranscriber`, see
  [Streaming / partials (backend)](#streaming--partials-backend)) but are
  not yet wired to the overlay/UI.

---

## Configuration

No new `AppConfig` fields were added; the existing three fields are reused:

| Field | Values | Meaning |
|---|---|---|
| `active_provider` | `"groq"`, `"openai"` = cloud; `"local"` = local | Selects the transcription provider. Default `"groq"`. |
| `cloud_provider` | `"groq"` / `"openai"` | Informational cloud label, as before. |
| `local_backend` | local model id, e.g. `"gigaam-v4-rnnt-int8"` | Which installed local model to use when `active_provider == "local"`. Default `"gigaam-v4-rnnt-int8"` (`DEFAULT_LOCAL_BACKEND`). |

Notes:

- **Legacy values.** Existing configs may contain `local_backend` values
  from older builds (`"mlx"`, `"faster-whisper"`, `"whisper_cpp"`). With
  `active_provider == "local"` they resolve to
  `TranscriptionError::ModelNotInstalled(<id>)` until the user selects or
  installs a real model; the UI shows a "choose a model" banner.
- **Profile transfer (R10).** `VoxisProfile`/`ProfileConfig` now also carries
  `active_provider` and `local_backend` (optional, camelCase
  `activeProvider` / `localBackend`) so exporting/importing a profile moves
  the cloud-vs-local selection and the selected local model id. Only the
  **id** travels — model files are never included in a profile. Importing a
  profile on a machine that does not have that model installed leaves
  `active_provider = "local"` + `local_backend` pointing at the missing id,
  and the existing "choose/install a model" banner prompts the user to
  install or pick one. Profiles exported before R10 omit both fields; they
  still deserialize (`None`) and `apply_to` leaves the target machine's
  current `active_provider`/`local_backend` untouched.
- **Provider-aware gates.** When the local provider is active,
  `api_key` is not required and the 25 MB cloud upload limit does not
  apply (the 1800-second local cap replaces it). The cloud path keeps its
  existing API-key and size checks.
- **Capabilities.** Language and "translate to English" options follow the
  active model's manifest: `translate_to_english` is honoured only for
  models with `capabilities.translate == true` (Whisper); for
  `nemo_transducer` it is ignored and the Settings UI greys it out.
  Unsupported `language` values are ignored best-effort.
- Failed local transcriptions are saved with the provider label
  `local:<model-id>` in failed-audio metadata (instead of
  `cloud_provider`).
- Selecting a model (`local_model_set_active`) re-verifies the installed
  model's manifest and every file's size + sha256 first (on a blocking
  thread, since hashing a 1 GB model takes a couple of seconds); if
  verification fails, activation is refused with a readable error and the
  config is left unchanged. On success it sets both `local_backend` and
  `active_provider = "local"`. Removing the active model resets
  `active_provider` to `"groq"`.

---

## Settings UI (Settings → Transcription → Local)

The panel (`src/components/settings/LocalModelsPanel.tsx`) is the primary UI
for local models:

- **Cloud / Local toggle.** Switches `active_provider` between `"groq"`
  (Cloud) and `"local"` (Local, on-device); it does not change
  `local_backend`. If Local is active but the configured `local_backend` is
  not an installed model (e.g. a legacy value like `"mlx"`,
  `"faster-whisper"`, `"whisper_cpp"`, or nothing installed), a warning
  banner asks the user to choose or download a model.
- **Model list with statuses.** Each model card (catalog or imported) shows
  `Not installed` / `Installed` / `Broken` (with the reason inline) /
  `Downloading`. `Downloading` comes from the backend's in-progress download
  registry (`list_models` reports `Downloading { bytes, total }` while a
  download runs), so reopening the panel restores the progress bar from the
  latest snapshot; live updates arrive via `local-model-progress` events.
- **Download and cancel.** Builtin models that are not installed get a
  **Download** button with a progress bar (percent + MB done/total).
  **Cancel** calls `local_model_install_cancel(id)` and shows
  `Cancelling…` on a disabled button until the install settles; the command
  returns outcome `cancelled` (not an error), which the UI shows as a
  neutral status notice ("Download cancelled.") and refreshes the list.
  While any download is in flight, Select / Delete / Verify / Download for
  other actions are disabled.
- **Verify.** Installed cards have a **Verify** button (`local_model_verify`)
  that re-checks the manifest's declared file sizes and sha256 on demand
  (spawn-blocking backend) and writes the persistent `.verified` marker
  described below. The list response carries `installed { verified }`, so
  the `Verified ✓` badge is driven by backend state and survives panel
  remounts and app restarts: a successful install/import writes the marker
  immediately, a manual **Verify** refreshes the list, and a failed verify
  clears the marker and reports the reason in that card.
- **Per-card errors.** Install/verify/select/delete failures are shown in
  red inside the affected card (a shared load error and a separate import
  error line cover list loading and import).
- **Inline delete confirmation.** **Delete** is destructive-styled and
  expands an inline confirm ("Yes, delete" / "No") instead of a native
  `window.confirm`; confirming removes the model and, if it was the active
  local model, resets `active_provider` back to `"groq"` (cloud).
- **Disk usage.** A line above the list shows total installed size
  (`On disk: X MB`, decimal MB summed over installed models).
- **Import.** The import field accepts a folder path or an `https://`
  manifest URL. On desktop, **Choose folder…** opens the native directory
  picker via `tauri-plugin-dialog` (`@tauri-apps/plugin-dialog` `open({ directory: true })`)
  and only fills the field (it does not start the import); cancelling
  leaves the field unchanged, and picker errors surface in the import
  error line.
- **Folder picker caveat (Linux/GTK).** The directory picker is the OS-native
  GTK dialog, so it keeps the system theme (it does not follow Voxis' dark
  theme). On some minimal GTK setups (observed in the audit container), using
  the location bar (`Ctrl+L`) and typing a path can leave the listing empty and
  the **Open** button disabled. This is a known native-dialog limitation; Voxis
  does not replace it with a custom picker. **Workaround:** paste the absolute
  folder path directly into the import field (it accepts a folder path or an
  `https://` manifest URL) and press **Import**, or click **Home** in the
  picker sidebar and navigate to the folder.
- **Native controls caveat.** Settings uses native `<select>` elements (for
  example provider, model, language, position and retention dropdowns). Their
  popup menus are rendered by the OS/webview and stay OS-themed; they are not
  custom-styled comboboxes. This is intentional (keyboard/accessibility
  behaviour and platform integration come for free).
- **Capability display and gating.** Each card lists the model's languages
  and whether `translate_to_english` is supported; the Settings page uses
  the refreshed model list to gate the language and translate controls to
  the active installed model's capabilities (unsupported translate is
  greyed out; `nemo_transducer` models do not support translate).

---


### Linux standalone binary note

The bare `voxis-linux-x64-gui` release asset is a single executable: it looks
for its bundled resources (`resources/silero_vad_v4.onnx`,
`resources/THIRD_PARTY_NOTICES.md`) next to itself or in the installed
`/usr/lib/Voxis/resources/` layout. Run standalone without a `resources/`
folder, the app still works (local transcription via GigaAM/Whisper is
unaffected) but Silero VAD logs a warning and falls back to no VAD. The
`.deb` and `.rpm` packages (and the macOS/Windows installers) ship the
resources directory automatically.

## Bundled model catalog

The catalog is embedded in `voxis-core` (`transcription/local/catalog.json`,
compiled in via `include_str!` and validated at load time). Parsing is
fault-tolerant (`catalog_from_str`): a malformed document or an invalid
entry is logged via `tracing::error` and skipped instead of panicking, so
one bad record cannot hide the rest of the catalog. It contains two
entries:

| id | architecture | languages | size | license | runtime | notes |
|---|---|---|---|---:|---|---|---|
| `gigaam-v4-rnnt-int8` | `nemo_transducer` | ru, en | 247 MB (247,400,177 B) | MIT | `feature_dim: 64`, `num_threads: 4` | **Default.** Best Russian accuracy/speed on CPU; no translate. |
| `whisper-large-v3-turbo-int8` | `whisper` | 99 (incl. ru, en) | 1.04 GB (1,036,613,791 B) | MIT (upstream `openai/whisper`) | `num_threads: 4` (feature_dim default 80) | Multilingual + translate (`task=translate`). **Slow on CPU.** |

Details:

- **GigaAM-v4** is the sherpa-onnx export of `ai-sage/GigaAM-v4` (RNN-T,
  int8): `encoder.int8.onnx` 240,077,125 B + `decoder.onnx` 4,600,143 B +
  `joiner.onnx` 2,712,927 B + `tokens.txt` 9,982 B. Hosted at
  `csukuangfj/sherpa-onnx-nemo-transducer-punct-giga-am-v4-ru-en-2026-11-28`,
  pinned to commit `963201ca6ea635f0c37efa8b1d1ab62f9b47cdb1`. It requires
  `runtime.feature_dim = 64` (the encoder's mel-bin frontend is fixed at
  64; see the manifest note below).
- **Whisper large-v3-turbo** is the int8 sherpa-onnx export of
  `openai/whisper` large-v3-turbo: `turbo-encoder.int8.onnx` 674,716,297 B
  + `turbo-decoder.int8.onnx` 361,080,764 B + `turbo-tokens.txt` 816,730 B,
  hosted at `csukuangfj/sherpa-onnx-whisper-turbo`, pinned to commit
  `2ca6ff69fc878651b770880507669577ac41c2ff`. Its license is the upstream
  `openai/whisper` MIT license — the Hugging Face re-host repository ships
  no `LICENSE` or `README`, so provenance is from upstream.
- All catalog entries carry real `size` and lowercase-hex `sha256` for
  every file, and every URL points at a Hugging Face
  `resolve/<40-hex-commit>/<file>` path (tested). No token is needed to
  download: HF answers anonymously with a redirect to its CDN.
- **G0b quality and speed** (int8 ONNX via sherpa-onnx, CPU 4 threads,
  100 Russian TTS/noise clips — 25 per condition; WER %):

  | Model | clean | SNR 10 dB | SNR 5 dB | SNR 0 dB | RTF (CPU) | Peak RSS |
  |---|---:|---:|---:|---:|---:|---:|
  | GigaAM-v4 RNN-T int8 | 4.9 | 5.3 | 6.1 | 12.6 | ~0.032 | 438 MiB |
  | Whisper large-v3-turbo int8 | 5.2 | 9.9 | 23.0 | 47.9 | ~0.55 | 2.2 GiB |

  GigaAM beats Whisper on every noise condition while being ~17× faster, so
  it is the default. Whisper remains in the catalog for its 99 languages
  and translate support, with a slow-on-CPU penalty (`RTF ≈ 0.55`, ~2 s
  per short phrase, ~1.04 GB on disk).
- **Whisper fix in the engine.** sherpa-onnx's default
  `max_tokens_per_second` (6) truncates Russian speech mid-sentence and
  the Rust `OfflineWhisperModelConfig` default `tail_paddings = 0` clips
  tails. The sherpa engine sets the per-stream option
  `max_tokens_per_second = 12` and `tail_paddings = -1` (the C++ default)
  for `whisper` models.

---

## Remote catalog (update models without an app release)

In addition to the bundled `catalog.json`, the app can consume a **remote
catalog** pinned at build time in `crates/voxis-core/src/config/consts.rs`:

| constant | meaning |
|---|---|
| `REMOTE_CATALOG_URL` | `https://` URL of the catalog JSON. **Empty default = feature off** until a real catalog is hosted. |
| `REMOTE_CATALOG_SHA256` | Pinned SHA-256 (64 lowercase hex chars) of the exact catalog response bytes. Required; the URL is refused when empty. |

- **Format.** A JSON array of manifests using the exact same schema as the
  bundled `catalog.json` (see the next section). The body is fetched, its
  SHA-256 is verified against `REMOTE_CATALOG_SHA256` before anything is
  parsed or written, then each entry is validated; invalid entries are
  skipped with `tracing::error` (same F6 fault-tolerance as the bundled
  catalog). A non-array top-level document is rejected.
- **Cache file.** The verified bytes are written atomically (write
  `<config_dir>/catalog.remote.json.tmp`, fsync, rename) to
  **`<config_dir>/catalog.remote.json`**, next to `models/`, `config.db`, etc.
  The file is read by `local_models_list` / `ModelStore::list()` on every
  call. A missing or unreadable cache file yields an empty remote catalog and
  the builtin catalog keeps working unchanged (offline behavior: no network
  access is ever needed to list/install builtin models using the builtin
  catalog).
- **Refresh command.** `local_catalog_refresh` (button **"Check catalog
  updates"** in Settings → Transcription → Local) enforces `https://`, downloads,
  verifies the SHA-256 pin, validates and saves the catalog, then returns
  `{ models, updates_available }` with the refreshed list. Errors use the
  standard structured error shape: `catalog_unavailable` (feature not
  configured, offline/network failure, non-2xx response), `catalog_sha_mismatch`
  (integrity check failed), `insecure_url` (non-https), `invalid_manifest`
  (not a valid JSON array / invalid body), `io` (cache write failure). On any
  error the previously cached `catalog.remote.json` is left untouched (no
  file is written on SHA mismatch).
- **Merge semantics** (`catalog::merge_catalog`):
  - Builtin entry with the same `id` as a remote entry: the remote entry is
    used as the effective manifest (name, files, urls, version) and
    `update_available = true` **only when the remote `version` is strictly
    newer** than the builtin version. Equal, older, or empty remote versions
    never replace the builtin entry (`update_available = false`).
  - Versions are compared segment-by-segment on `.`: numeric segments compare
    numerically (`1.10 > 1.2`), non-numeric segments lexicographically (so
    date versions like `2026-11-28` compare correctly); missing trailing
    segments count as `0`.
  - Remote entries whose `id` is not in the builtin catalog are appended as
    catalog entries with `is_builtin = false`; they can be downloaded like
    bundled entries (`local_model_install <id>`).
  - Builtin entries with no remote counterpart remain untouched
    (`update_available = false`).
  - `update_available` in `local_models_list` is reported only while the
    installed manifest is not already at (or ahead of) the effective remote
    version, so updating a model clears the badge after reinstall.
- **Install/Update.** `local_model_install <id>` resolves the effective
  merged catalog entry, so clicking **Update** (or Download on a not-installed
  entry) downloads the remote manifest's files and swaps them in atomically
  like any other install. Local imported folders on disk are unaffected and
  continue to be listed as before.

---

## Manifest schema (`manifest.json`)

Every installed model directory contains a `manifest.json` describing its
files and runtime settings. Catalog entries use the same schema.

```json
{
  "schema": 1,
  "id": "gigaam-v4-rnnt-int8",
  "name": "GigaAM-v4 RNN-T (RU/EN, int8)",
  "version": "2026-11-28",
  "license": "MIT",
  "engine": "sherpa-onnx",
  "architecture": "nemo_transducer",
  "languages": ["ru", "en"],
  "capabilities": { "translate": false },
  "files": [
    {
      "path": "encoder.int8.onnx",
      "size": 240077125,
      "sha256": "<64 lowercase hex>",
      "url": "https://huggingface.co/.../resolve/<40-hex-commit>/encoder.int8.onnx"
    }
  ],
  "config": {
    "encoder": "encoder.int8.onnx",
    "decoder": "decoder.onnx",
    "joiner": "joiner.onnx",
    "tokens": "tokens.txt"
  },
  "runtime": { "num_threads": 4, "feature_dim": 64 }
}
```

Top-level fields: `schema`, `id`, `name`, `version`, `license`, `engine`,
`architecture`, `languages`, `capabilities`, `files`, `config`, `runtime`
(optional; defaults apply when absent). Each `files[]` entry has `path`,
`size`, `sha256` and an optional `url`. `config` is a map of role names
(`encoder`, `decoder`, `joiner` for transducer, `tokens`; Whisper has no
`joiner`) to relative file paths. `runtime` accepts `num_threads`,
`provider`, `feature_dim`, `sample_rate`, `decoding_method`.

Validation rules (`LocalModelManifest::validate`):

- `schema == 1`.
- `engine == "sherpa-onnx"`.
- `architecture` is one of `nemo_transducer`, `whisper`.
- `id` matches `^[a-z0-9][a-z0-9._-]{0,63}$` (1–64 chars), is not `.` or
  `..`, and **does not end in `.tmp` or `.old`** — those suffixes (and
  leading-dot folder names) are reserved for the store's scratch folders.
  Interior occurrences (e.g. `my.tmp.model`) are allowed.
- Every `files[].path` and every `config.*` value is a relative path: no
  `..` component, no leading `/`, no drive/root prefix, no backslash.
- Every `files[].sha256` is exactly 64 lowercase hex characters;
  `files[].size > 0`.
- `files[].url`, when present, must start with `https://` and be
  non-empty. It may be omitted for folder imports (files are already on
  disk and verified locally); it is required for URL imports/installs.
- **Every** `config.*` path must appear in `files[]` (the reverse is not
  required — `files[]` may list extra files).
- `languages` is a non-empty list.
- `runtime`: `num_threads > 0` (default `4`); `provider` must be `"cpu"`
  (default) or `"coreml"` (macOS-only opt-in; see
  [Execution provider](#execution-provider-r9-coreml-opt-in)); `feature_dim` is
  optional — when omitted, a `nemo_transducer` model's encoder feature
  dimension is auto-detected from the encoder ONNX graph at load time
  (see the note below), with `80` as the fallback; `sample_rate` defaults
  to `16000`; `decoding_method` is optional and passed through to sherpa.
- `capabilities.translate` defaults to `false`; when true on a Whisper
  model, the engine switches sherpa's task to `translate`.

> **Feature dimension note.** `runtime.feature_dim` is an optional override.
> If present, it always wins. If omitted, the engine reads the encoder ONNX
> graph metadata (`ModelProto.graph → GraphProto.input → tensor shape`) for a
> 3-D input `[batch, features, time]` and uses its second dimension when it
> is a concrete value in `1..=1024` — e.g. **64 for GigaAM-v4**, 80 for
> Parakeet-like/Whisper encoders. Whisper always uses the 80-bin default
> (no auto-detection). If the graph cannot be parsed or has a symbolic /
> unexpected shape, the engine falls back to `80`. The bundled GigaAM
> catalog entry still sets `runtime.feature_dim = 64` explicitly; BYO
> GigaAM-like folders do not need to set it.

---

## Execution provider (R9: CoreML opt-in)

The default execution provider is **`cpu`** on every platform. On macOS a
model can opt into Apple's CoreML execution provider by setting
`"provider": "coreml"` in its `runtime` block of `manifest.json` (bundled
catalog entries stay `cpu`; edit an imported model's manifest or bring a
manifest with `coreml`).

- **Manifest values.** `runtime.provider` accepts `"cpu"` (default) or
  `"coreml"`; anything else is rejected with
  `ManifestError::UnsupportedProvider` (`invalid_manifest`).
- **macOS only.** On macOS builds `build_config` passes `"coreml"` to
  sherpa-onnx. On Linux/Windows the manifest still validates, but the engine
  logs a warning and uses `"cpu"` — manifests stay portable.
- **Runtime fallback (two layers).** sherpa-onnx's C++ session code first
  downgrades `"coreml"` to `"cpu"` internally when it was built without
  CoreML support and logs `CoreML is for Apple only since
  onnxruntime>=1.15. Fallback to cpu!` on stderr; creation then succeeds.
  Independently, if recognizer creation with CoreML does fail (e.g. unsupported
  ops once CoreML is actually compiled in), `sherpa::load` logs a `tracing`
  warning and retries creation with `"cpu"`. Inference still succeeds; only
  performance changes.
- **No Cargo feature, but the prebuilt runtime is CPU-only.** Crate
  `sherpa-onnx` 2.0.4 exposes no `coreml` feature (only `static`/`shared`).
  The prebuilt macOS static archive this crate downloads
  (`sherpa-onnx-v2.0.4-osx-arm64-static-lib`) does **not** contain the ONNX
  Runtime CoreML execution provider: `libonnxruntime.a` has
  `OrtSessionOptionsAppendExecutionProvider_CPU` but no CoreML append symbol,
  and `libsherpa-onnx-core.a` carries the fallback message above. Opt-in is
  therefore only a runtime config choice, and on this build it is a no-op
  that runs on CPU. Linux/Windows builds are untouched.
- **Measured on this Mac (R9, 2026-12-15; opt-in test
  `tests/local_asr_coreml.rs`, details in
  `research/local-asr/R9-coreml-report.md`).** Loading the GigaAM-v4 RNN-T
  int8 model with `provider: "coreml"` succeeds and transcribes the speech
  fixture correctly, but sherpa-onnx logs the CoreML→CPU fallback above and
  warm RTF is identical to `cpu` (~0.033 vs ~0.033) at the same ~428 MB RSS,
  i.e. CoreML acceleration is **inactive** with the shipped prebuilt
  libraries. Default stays `cpu`; real CoreML acceleration requires a
  `sherpa-onnx` build with `SHERPA_ONNX_ENABLE_COREML` / a CoreML-enabled ONNX
  Runtime, after which the existing `runtime.provider = "coreml"` opt-in and
  CPU fallback become effective.

---

## Streaming / partials (backend)

Stock `sherpa-onnx` 2.0.4 has **no streaming GigaAM recognizer** (streaming
GigaAM lives in a preview fork), so partial results are built on top of the
existing **offline** engine: `PartialTranscriber` buffers the recording and
periodically re-decodes a growing PCM window through the same long-lived
`LocalModelHost` that produces the final transcript. A warm GigaAM-v4 int8
engine has RTF ≈ 0.03 on Apple Silicon, so ~2 re-decodes per second cost only
tens of milliseconds each.

- **Module:** `crates/voxis-core/src/transcription/local/partials.rs`
  (re-exported from `transcription::local` behind `local-asr`).
- **API:** `PartialTranscriber::new(host, model_id, options)` borrows the
  shared `Arc<LocalModelHost>` (model loaded at most once, reused by final
  transcription).
  - `async fn push(&mut self, samples: &[f32]) -> Result<Option<String>, PartialError>` —
    appends 16 kHz mono PCM and, when the throttle allows, re-decodes the
    current window. Returns `Some(text)` only when the decoded text is
    non-empty **and** differs from the last emitted partial; `None` means no
    decode ran, the text was empty, or it is unchanged.
  - `async fn finish(self) -> Result<String, PartialError>` — final decode of
    the buffered window (empty string without touching the engine when the
    buffer is empty).
  - `reset()`, `buffered_secs()`, `decode_count()`.
  - Deterministic clock injection for tests: `push_at(samples, now)` and the
    builder-style `with_interval(Duration)` / `with_max_window_secs(u32)`.
- **Throttle:** defaults are `PARTIAL_DEFAULT_INTERVAL = 500 ms` between
  decodes, at least `PARTIAL_MIN_NEW_SECS = 0.3 s` of *new* audio since the
  last decode, and a window capped to the most recent
  `PARTIAL_MAX_WINDOW_SECS = 25 s` (older samples are dropped so decode cost
  stays bounded and the 30-minute host audio limit is never reached).
- **Errors:** typed `PartialError::{Cancelled, Host(String)}`
  (`code()` → `"timeout"` / `"engine"`); a host timeout maps to `Cancelled`.
  Errors never panic and leave the buffer + throttle state untouched, so the
  next `push` retries (no lost audio).
- **Not wired to the UI/overlay yet.** This is a backend capability with unit
  tests and an opt-in bench only; the overlay streaming UI is a separate
  product decision. Wiring is ready: create one `PartialTranscriber` per
  recording with the active local model id, feed recorded PCM chunks to
  `push`, emit `Some(text)` to the overlay via a Tauri event, and call
  `finish()` on release to get the final text.
- **Measured** (macOS arm64, CPU, GigaAM-v4 RNN-T int8, clean TTS fixture
  3.101 s, 100 ms chunks / 500 ms interval, release test profile; debug is
  within ~1–2 ms because inference runs in prebuilt sherpa-onnx C++):

  | Warm buffer | Decode | RTF |
  |---:|---:|---:|
  | 1.0 s | 37.4 ms | 0.037 |
  | 2.0 s | 66.2 ms | 0.033 |
  | 3.0 s | 97.3 ms | 0.032 |

  Cold first decode (lazy model load + full 3.1 s decode): ~0.50 s. During
  the 3.1 s stream: 7 partial decodes, 6 text updates
  (`«Привет, это» → «Привет, это тест.» → … → «Привет, это тест диктовки на русском языке.»`),
  total decode time 0.63 s, average 90 ms (0.8 s–3.0 s windows), final
  `finish()` 136 ms and exact normalized match
  `привет это тест диктовки на русском языке`. Full methodology and the
  timeline are in `research/local-asr/R8-partials-report.md`.
- **Limitation vs a true streaming model:** each partial is a fresh offline
  decode of the whole window, so (a) cost grows linearly with buffer length
  (still RTF ≈ 0.03–0.04 at 3 s, capped at 25 s), (b) partial text can
  revise/truncate the tail between updates (e.g. `«…русском язы.»` →
  `«…русском языке.»`; a 1.0 s prefix alone decodes as `«Привет, этот»`),
  and (c) very long dictations only keep/emit the last 25 s as partials (the
  final transcript path is unchanged and handles the full recording).

---

## Bring your own model (BYO)

Settings → Transcription → Local → **Import model** accepts either a local
folder path or an `https://` URL to a manifest. `http://` URLs are
rejected.

### Import from a folder

- **Folder with `manifest.json`:** the manifest is parsed and validated,
  every listed file is checked on disk (existence, size, sha256), and the
  folder is copied to `<app data>/models/<id>/`. The manifest is
  re-serialized into the installed copy.
- **Folder without `manifest.json`:** the layout is auto-detected from the
  filenames:
  - `nemo_transducer`: `encoder*.onnx` + `decoder*.onnx` + `joiner*.onnx`
    + `tokens.txt`
  - `whisper`: `*encoder*.onnx` + `*decoder*.onnx` + `*tokens*.txt`
  - When several candidates match, a `.int8.` file is preferred; otherwise
    the lexicographically first match is used. Unknown layouts fail with an
    error listing the expected files and the files found.
- For auto-detected imports, `size`/`sha256` are computed from the files,
  a manifest is generated (`name` = folder name, `version` "1",
  `license` "Unknown", `languages` `["und"]`, `translate` enabled for
  Whisper layouts, runtime defaults with `feature_dim` left unset so it is
  auto-detected at load), and an `id` **slug** is derived from
  the folder name: ASCII lowercase `[a-z0-9-]`, basic Cyrillic
  transliteration, collapsed separators, truncated to 64 chars (`model`
  as fallback).
- **The source folder is not modified.** Files are copied (symlinks are
  skipped, and directory nesting is capped at 8 levels — deeper trees are
  rejected with an import error, guarding against reparse-point/junction
  recursion); `manifest.json` is written only into the installed model
  directory.
- **No shadowing.** If the chosen id (slug or manifest `id`) collides with
  a catalog id or an already installed model, the import is refused with
  `id already taken: '<id>'` — rename the folder or change the manifest
  `id`. Catalog entries cannot be overridden this way.

### Import from a URL

`https://…/manifest.json` is downloaded and validated; the `id` must be
free (same collision rule), every listed file must have an `https` URL,
and files are downloaded into `<models>/<id>.tmp/`, verified by size and
sha256, then atomically renamed into `<models>/<id>/`.

### BYO limitations

- **`feature_dim` auto-detection is best-effort.** It reads only the ONNX
  protobuf metadata of the `nemo_transducer` encoder (no ONNX Runtime
  needed): it looks for a 3-D input `[batch, features, time]` with a
  concrete second dimension in `1..=1024`. Symbolic dimensions, unusual
  input orders, or unparseable files fall back to `80`. If a model still
  fails with a shape error, the engine reports the distinct
  `feature_dim_mismatch` error (hint: set `runtime.feature_dim` in the
  installed `manifest.json`, e.g. `64` for GigaAM or `80` for Whisper).
  Explicit `runtime.feature_dim` always overrides auto-detection.
- **Whisper does not auto-detect `feature_dim`** — it always uses the
  standard 80-bin default unless `runtime.feature_dim` is set explicitly.
- There is no catalog shadowing; give a custom model its own `id`.
- Imported models are listed alongside catalog entries but have no
  "Download" button (they are already local); they can be selected, removed,
  and their status is re-checked on list.

---

## Storage layout and lifecycle

- Models live under **`<app data>/models/<id>/`** (`manifest.json` +
  model files), where `<app data>` is the app's config/data directory
  (`paths.config_dir()`), next to `config.db`, `history.db`, etc.
- Verification marker: **`<models>/<id>/.verified`** is a small JSON file
  `{ "manifest_sha256": "<64 lowercase hex>", "verified_at": <unix seconds> }`.
  It is written after a successful install or import (both already verify
  every file's sha256), and after a successful `ModelStore::verify(id)`.
  `local_models_list` / `ModelStatus::Installed { path, size, verified }`
  reports `verified: true` only when the marker exists **and** its
  `manifest_sha256` matches the SHA-256 of the current `manifest.json`.
  Editing the manifest (or replacing the model with another manifest) makes
  the marker stale → `verified: false` until verified again. A failed
  verification removes the marker.
- Scratch folders in the same directory:
  - `<id>.tmp/` — in-progress downloads/imports
  - `<id>.old/` — previous model moved aside during a reinstall swap
  - `<id>.old-<timestamp>/` — fallback name used when a stale `<id>.old`
    could not be deleted; the install continues and the scan ignores it
  - Hidden folders (leading `.`), `*.tmp`, `*.old` and `*.old-<digits>`
    folders are ignored by the model list scan.
- **Install / reinstall:** precheck free disk space (`>= sum of files[].size`;
  uses `statvfs` on Unix and is skipped on platforms without it), then
  download each file into `.tmp/`. The declared `files[].size` is enforced
  while streaming: if the server sends more bytes than declared for a file,
  the download aborts immediately with a size-mismatch error and `.tmp/` is
  removed (nothing past the cap is written). On success, files are verified
  (size + sha256), `manifest.json` is written into the staging folder, and the
  folder is atomically renamed into place. Reinstalling an existing model
  first moves it to `.old/` and restores it if the swap fails. A stale
  `.old/` directory left by an interrupted swap is deleted first; if that
  deletion fails (e.g. locked/read-only files) it is renamed to
  `<id>.old-<timestamp>` (best-effort) and the install continues (F7).
  During the swap there is a brief window between the two renames in which
  the model folder is absent: a host with the engine already cached keeps
  serving from memory, while a cold load racing the window returns
  `ModelNotInstalled` and succeeds on retry once the swap completes (F9).
  On integrity failure (size/sha mismatch), cancellation, or any error other than a resumable network/IO failure, the `.tmp/` folder is removed; a transient network/IO failure keeps `.tmp/` for Range resume (see below).
- **Progress and cancel:** `local-model-progress {id, bytes, total}` events
  are emitted throttled (≥1% step or ≥500 ms, i.e. roughly 10 Hz);
  `local_model_install_cancel(id)` flips an in-flight install's cancel flag.
- **HTTP Range resume (large files only):** files larger than 8 MB
  (`RESUME_THRESHOLD_BYTES = 8_000_000`) download into `<file>.part` with a
  sibling `<file>.part.meta` (`url`, `etag`, `last_modified`, `bytes`) and a
  `.resume` marker inside `<id>.tmp/`. If a download stops on a transient
  network/IO error, the staging directory is kept; clicking Download again
  sends `Range: bytes=N-` (plus `If-Range: <etag|last-modified>` when known).
  A `206 Partial Content` appends to the part, while a `200 OK` (server
  ignored Range or the validator changed) truncates and restarts that file
  from byte 0. Already-completed files in the staging directory are reused
  only if their size + sha256 still verify. After the file is complete it is
  size/sha256-verified and renamed into place; `.resume` and stray `.part*`
  artifacts are removed before the model folder is published. Cancellation and
  integrity failures (size/sha mismatch) discard `<id>.tmp/` entirely, so the
  next attempt begins from byte 0. Files ≤ 8 MB stream directly and begin again
  from byte 0 if interrupted.
- **List/status:** `local_models_list` returns catalog entries plus
  on-disk folders (`id, name, size_bytes, license, languages,
  capabilities, status: not_installed | installed{path,size,verified} |
  broken{reason} | downloading{bytes,total}, is_active, is_builtin,
  update_available`).
  Status checks verify that every declared file exists with the declared
  size; `verified` reflects the persistent `.verified` marker (fresh
  manifest sha256). The full sha256 check runs at install/import time, on
  **Verify**, and before `local_model_set_active` — not on every list.
- **Remove:** `local_model_remove(id)` calls the host's `unload_if(id)`
  first, then deletes the folder. If an in-flight transcription still holds
  an engine handle (`Arc` reference count > 1), removal fails with
  `model '<id>' is in use; try again after the current recording
  finishes` and leaves the files intact. (The blocking inference task is not
  cancelled by the 5-minute timeout, so the slot stays busy until it
  actually finishes.) If the removed model was the active local backend,
  `active_provider` is reset to `"groq"`.
- **Structured error codes + localization:** every `local_model_*`
  command returns `Result<T, LocalModelError>` where `LocalModelError` is
  `{ "code": "<stable id>", "message": "<English fallback>" }`. Codes are
  defined by `StoreError::code`, `ManifestError::code`, `HostError::code`
  and `EngineError::code` in `voxis-core` plus the command-level codes
  (`invalid_input`, `config_error`, `internal`). The frontend maps
  `settings.localModels.errors.<code>` (en + ru) via
  `src/lib/localModelErrors.ts`; unknown codes fall back to `message`.
  `LOCAL_MODEL_ERROR_CODES` is the single list guarded by the i18n parity
  test.
- **Model switch while recording:** the active engine is cached in one
  slot; a request holds its own clone for the duration of inference, so
  switching the selected model does not corrupt or fail the in-flight one;
  the next transcription picks up the new model.

---

## Security notes

- **sha256 means integrity, not authenticity.** Manifests are
  user-controlled input (BYO folder/URL) and the sha256 values live inside
  the manifest itself. Verification proves the downloaded/copied bytes
  match the manifest; it does **not** prove the manifest came from a
  trusted party. Treat a manifest URL as code-execution-equivalent input
  (it points at native ONNX model files) and only import from sources you
  trust.
- **HTTPS only.** Manifest file URLs and manifest URLs must start with
  `https://`; `http://` is rejected. Redirects are followed up to 10 hops,
  and only same-scheme redirects are allowed (an `https://` → `http://`
  downgrade, or any other scheme change, is rejected). The bundled catalog
  additionally pins every URL to a 40-hex commit.
- **No path traversal.** Model ids are validated with the strict regex and
  cannot be `.`/`..` or end in `.tmp`/`.old`; all manifest paths must be
  relative with no `..` or root prefixes; folder import skips symlinks;
  the id is re-validated defensively before being used as a directory name.
- The model manifest parser rejects unsupported schemas/engines/
  architectures and unknown runtime providers (`"cpu"` and, on manifests
  portable across platforms, `"coreml"` are accepted; CoreML only takes
  effect on macOS builds).

---

## Third-party components and licenses

- **`sherpa-onnx` / `sherpa-onnx-sys` 2.0.4** — Apache License 2.0.
  Linking it into the app triggers the Apache-2.0 attribution/NOTICE
  obligation: keep the upstream license/NOTICE text in the distribution
  (and any `NOTICE` section for bundled binaries). **Status (v0.2.2):**
  satisfied — `src-tauri/resources/THIRD_PARTY_NOTICES.md` ships in the app
  bundle alongside `resources/silero_vad_v4.onnx`. It embeds the full
  upstream Apache-2.0 license text (from
  `k2-fsa/sherpa-onnx`'s `LICENSE`; upstream has no `NOTICE` file),
  the MIT license of ONNX Runtime (statically linked inside the sherpa-onnx
  static archives), the MIT license of the Silero VAD model, a summary of
  the other components bundled via sherpa-onnx (kaldi-native-fbank, Kaldi,
  OpenFST, kissfft, sentencepiece, utf8proc), the Windows VC++ runtime
  redistributable notice, and notes that the GigaAM-v4 / Whisper models are
  MIT and downloaded separately (not in the binary). Bundling: the file is
  listed in `bundle.resources` in `src-tauri/tauri.conf.json` (Linux
  `.deb`/`.rpm` and macOS `.app`/`.dmg`), in the object-form resources map
  in `src-tauri/tauri.windows.conf.json` (NSIS installer, so the Windows
  merge-patch does not drop it), and copied into the portable zip by
  `scripts/build-all-platforms.sh`. It lands at
  `<resource dir>/resources/THIRD_PARTY_NOTICES.md` next to the VAD model
  (macOS `Voxis.app/Contents/Resources/resources/…`, Linux app resource
  dir, Windows `<install dir>\resources\…`). There is still no in-app
  licenses screen; the notice is a bundled file only.
- **Catalog models** — MIT (GigaAM-v4 export; Whisper large-v3-turbo from
  upstream `openai/whisper`). They are **not** bundled in the app binary;
  the user downloads them separately. See the catalog table for the HF
  re-host provenance caveat on Whisper.
- **Single ONNX Runtime (sherpa-onnx 1.28.2).** Silero VAD now runs through
  `sherpa-onnx`'s `VoiceActivityDetector`, sharing the same ONNX Runtime
  1.28.2 static archive as local ASR (VAD onset prefill defaults to 6 frames,
  ~180 ms). The old `ort` dependency (via
  `vad-rs`, ONNX Runtime 1.24.2 static) has been removed: linking both
  exported `_OrtGetApiBase` twice, which caused duplicate-symbol failures
  on Linux and a `/MD` vs `/MT` CRT conflict on Windows. Only
  `sherpa-onnx`'s ONNX Runtime remains (see
  `research/local-asr/G0-platforms-report.md` for the spike history).
- Static linkage adds roughly 20–29 MB to the release binary (macOS arm64
  spike: ~27–29 MB total demo binary) — acceptable for desktop; iOS never
  enables the feature.

---

## Build and development

- **Feature:** `voxis-core` has optional dependencies `sherpa-onnx = 2.0.4`,
  `rubato = 5.1.1`, `tokio` grouped under
  `local-asr = ["dep:sherpa-onnx", "dep:rubato", "dep:tokio"]`. `src-tauri`
  enables `features = ["rdev", "local-asr"]`; `cargo check -p voxis-core`
  without the feature stays clean (this is the iOS-purity path). No separate
  `coreml` feature exists in crate `sherpa-onnx` 2.0.4 for R9, but the prebuilt
  macOS static libraries are CPU-only (ONNX Runtime CoreML EP not compiled
  in): `runtime.provider = "coreml"` currently logs a CoreML→CPU fallback and
  runs on CPU. Enabling real CoreML requires a CoreML-enabled sherpa-onnx/ORT
  build (see `research/local-asr/R9-coreml-report.md`).
- **MSRV:** the declared `rust-version = "1.77.2"` applies to the
  no-feature build (including iOS). Enabling `local-asr` raises the
  **effective** MSRV of that build to **>= 1.88**: `sherpa-onnx-sys` pulls
  the build dependency `zip` 9 (needs rustc ≥ 1.88), and `rubato` 5.x
  declares `rust-version = 1.87`. Desktop builds with the feature therefore
  need Rust 1.88+.
- **Build-time downloads (anonymous):** on every clean build,
  `sherpa-onnx-sys` downloads prebuilt static archives from GitHub
  Releases. The versions are pinned by the crate versions, but the
  downloads are network-dependent; an offline build needs a warm Cargo
  cache (or vendored dependencies). CI builds already require network.
- **Golden end-to-end tests (opt-in, ignored):**

  ```bash
  cargo test -p voxis-core --features local-asr --test local_asr_golden -- --ignored --nocapture
  ```

  `VOXIS_LOCAL_MODEL_DIR` points to a models root laid out like
  `<app data>/models/` (`<root>/<id>/manifest.json` + files). For
  convenience it also accepts the raw G0b download layout
  (`<root>/gigaam/` + `<root>/whisper/` with no manifests) and stages a
  temporary root with symlinks and the bundled catalog manifests. If unset,
  the tests return early and are skipped; if set but the model/WAV is
  missing, they fail with the checked paths. `VOXIS_LOCAL_GOLDEN_WAV`
  overrides the default TTS fixture path. Each run prints the GigaAM and
  Whisper transcriptions plus cold/warm RTF.
- **Partials bench (opt-in, ignored):**

  ```bash
  VOXIS_LOCAL_MODEL_DIR=/tmp/g0b-models \
    cargo test -p voxis-core --features local-asr --test local_asr_partials \
    -- --ignored --nocapture
  ```

  Same `VOXIS_LOCAL_MODEL_DIR` / `VOXIS_LOCAL_GOLDEN_WAV` contract as the
  golden test. Streams the GigaAM fixture in 100 ms chunks with the default
  500 ms interval and prints per-decode latency/RTF, the partial timeline and
  the final `finish()` text; asserts the final normalized transcript.
- Unit/store tests run with the feature:
  `cargo test -p voxis-core --features local-asr`.

---

## Limitations and out of scope

- **No true streaming recognizer** / no diarization: partial results are
  produced by re-decoding a growing window with the offline engine
  (`PartialTranscriber`, backend only — not yet wired to the overlay UI); see
  [Streaming / partials (backend)](#streaming--partials-backend).
- **CPU by default; CoreML opt-in on macOS** — `runtime.provider` accepts
  `"cpu"` (default on all platforms) or `"coreml"` (honoured on macOS builds
  only; non-macOS and CoreML creation failures fall back to `"cpu"` with a
  warning). No CUDA/DirectML or other execution providers.
- **No background auto-update** — shipped builds leave `REMOTE_CATALOG_URL`
  empty, so the remote catalog is off by default. When a build configures it,
  updates surface via **Check catalog updates** + **Update** on the card;
  otherwise reinstall/import replaces an existing model manually.
- **Verification is a persisted snapshot, not continuous integrity
  monitoring:** `verified` means "this manifest sha256 passed a full
  size+sha256 check", not that files are re-hashed on every list. A
  same-size tamper after verification is caught by **Verify** or by
  `local_model_set_active` (which verifies before activating).
- **No signed manifests** — integrity via sha256 only, no authenticity
  guarantees.
- **Desktop only** — the `local-asr` feature is not enabled for
  iOS/mobile plugin builds; cloud transcription is unchanged there.
- **Download resume is limited to HTTP Range for files > 8 MB:** a server
  that ignores `Range` or changes the validator restarts that file from zero;
  cancelled or integrity-failed downloads discard staging. Downloads use the
  manifest URLs directly (the bundled catalog points at Hugging Face); no
  mirrors/proxies.
- **No local LLM post-processing** (only ASR is local); dictionary /
  post-processing pipeline is unchanged.
- **Translate** only for Whisper (`capabilities.translate`); not for
  `nemo_transducer`.
- Auto-detected BYO `nemo_transducer` manifests leave `feature_dim` unset;
  the engine detects it from the encoder ONNX graph (falling back to `80`)
  and explicit `runtime.feature_dim` overrides it.
- Catalog shadowing is forbidden: a user model cannot reuse a catalog id.
