## v0.3.7 (Voxis desktop)

### Changed / quality gates
- **Zero idle wakeups for the macOS hover watcher.** The overlay show/hide
  paths now go through `show_os_overlay_window` / `hide_os_overlay_window`
  (`overlay_native/webview.rs`), which publish visibility to the macOS hover
  watcher and wake it through a condvar. While the overlay is hidden (the
  default idle/tray state) the watcher sleeps — no more 50 ms/150 ms polling
  of the main thread.
- **Full Playwright E2E is green on Linux and gated in Forgejo CI.**
  `browser-e2e` job runs the whole suite (131 passed / 0 failed / 26 skipped)
  in the `voxis-docs` image (voxis-ci + Playwright 1.58.2 chromium). Settings
  pixel snapshots are now platform-scoped:
  `research/ui-audit/snapshots/{platform}/{locale}/` (`darwin` baselines for
  local macOS runs, `linux` baselines generated in the CI container). Two
  stale specs were fixed: `clipboard-output` toggled a removed
  "notifications" field (`label.switch` is now a `span.switch`; it now uses
  the "Append trailing space" switch) and `permissions` hit a strict-mode
  violation on two `a[href="/settings"]` links.
- **Container smoke closes three of the five environmental SKIPs**:
  - clipboard contents are captured live during arboard's short ownership
    window (proves the real clipboard text, not just the history row);
  - the X button close path runs under a real window manager (Xvfb + openbox,
    `wmctrl -c` sends `WM_DELETE_WINDOW`);
  - update check available/up-to-date states are exercised against a local
    fake releases endpoint (`VOXIS_UPDATE_API_URL` override in
    `commands/update_check.rs`; unset in normal builds).
  Remaining documented SKIPs: the ~247 MB catalog model download from
  HuggingFace and warm-engine unload (needs a real warmed ASR engine).

## v0.3.6 (Voxis desktop)

### Changed
- **Overlay hover internals: one policy for every platform.** The
  `overlay://pointer-inside` signal is now produced by a single pure
  `HoverTracker` state machine in `overlay_native/webview.rs::hover`
  (enter + 400 ms re-ping while inside, `false` once on leave, silent while
  hidden), unit-tested on all platforms. The GTK and macOS layers are thin
  adapters over it: GTK shares one tracker across the webview + toplevel
  widgets, macOS splits frame reading (main thread) from cursor reading
  (CGEvent) and polls at 50 ms only while the overlay is visible, dropping
  to 150 ms while it is hidden (no more 20 Hz main-thread wakeups in the
  idle/tray state). The frontend drops redundant DOM listeners and keeps
  `pointermove`/`pointerleave` only as a fallback.
- No user-visible behaviour change intended; macOS hover reveal/leave/re-hover
  and drag persistence re-verified on the macOS build; Linux GTK path
  compile-checked and re-gated in the container smoke on the shipped binary.

## v0.3.5 (Voxis desktop)

### Fixed
- **macOS overlay hover grips, for real.** The v0.3.3 change
  (`setAcceptsMouseMovedEvents(true)` + DOM `pointerenter`/`mousemove`) did not
  actually deliver hover moves to the non-key (`focusable(false)`) overlay
  window on macOS — the earlier PASS was produced by a synthetic drag that
  carried `pointerenter` with it (confirmed with a temporary debug build:
  `enter` only on click/drag, `move` never). AppKit simply does not send
  mouse-moved events to a non-key window. Fixed with a macOS hover watcher
  (`overlay_native/webview.rs::hover_mac`): a 50 ms thread polls the global
  cursor position (CGEvent, no permissions) against the overlay frame and
  emits `overlay://pointer-inside` (edge + 400 ms re-ping while inside,
  `false` on leave/hide) — the same contract the Linux GTK hover hook
  provides. Verified on macOS: hover reveals the green ✛ + resize dots,
  leaving hides them, drag persists `overlay_custom_x/y`, resize persists
  `overlay_custom_w/h`; unit test `test_macos_hover_point_in_rect`.

## v0.3.4 (Voxis desktop)

### Fixed
- **Theme preview vanished after dragging/resetting the overlay grip.** The
  grip's persist commands (`set_overlay_custom_position`,
  `clear_overlay_custom_position`, `clear_overlay_custom_size`) rebuild the
  overlay via `reinit_overlay`, which ends in `show(OverlayState::Idle)` — and
  Idle always hides the OS window. The preview therefore disappeared under
  the cursor on release and the resize grip had no window left to grab.
  `reinit_keeping_preview` now re-reveals the idle preview when the window was
  visible before the reinit.

### Verification
- New container-gate checks on the real Linux binary: recording-overlay
  click-through (an `xev` window below the 320×108 pill receives the click)
  and theme-preview grips (hover reveals the green drag grip; hold-drag
  persists `overlay_custom_x/y`; resize persists `overlay_custom_w/h`).
  Linux arm64 build from HEAD: **PASS=58 FAIL=0 SKIP=5**
  (`research/ui-audit/container-smoke/2026-12-18-v0.3.4-arm64-*.txt`).
- New e2e lock: the update-check result row renders as a muted status row
  (no button border, `--fg-muted` colour).
- Manual sign-off closed: **15 PASS / 0 FAIL / 0 NOT VERIFIED**.

## v0.3.3 (Voxis desktop)

### Fixed
- **macOS overlay hover grips never appeared.** The overlay `NSWindow` is
  non-key (`.focusable(false)`) and AppKit defaults `acceptsMouseMovedEvents`
  to `NO`, so WKWebView never received mouse-moved events and the drag/resize
  grips (`body.pointer-inside`) were unreachable on macOS theme preview.
  Fixed by enabling `setAcceptsMouseMovedEvents(true)` in the macOS overlay
  tuning (`overlay_native/webview.rs`) and adding `pointerenter`/`mouseenter`
  + window `mousemove` pings in `useHandleVisibility`; verified on macOS by
  real hover + drag + resize (grips visible, `overlay_custom_x/y/w/h`
  persisted) — manual sign-off now 13 PASS / 0 FAIL / 2 NOT VERIFIED.
- **Verification tooling only:** `scripts/container-smoke.sh` — bounded
  `click_xy()` (xdotool `mousemove --sync` could block forever when the
  pointer was already at the target), tray-aware `Esc Quit` exclusion for the
  in-app Quit check, and dialog-close wait after local-model delete cancel;
  durable evidence for shipped v0.3.2 Linux binary (53 PASS / 0 FAIL / 5 SKIP)
  and macOS manual sign-off (`research/ui-audit/manual-signoff/`).

## v0.3.2 (Voxis desktop)

### Fixed
- **Round-6 UI polish (T32).** Built-in LLM prompts are shown in the UI
  language (English defaults seeded by the backend; edited prompts keep their
  stored text), a modal on top of Settings (e.g. the prompt manager) owns
  Escape instead of stacking the unsaved-changes dialog, the footer Escape
  hint truthfully reads `Hide` with a tray and `Quit` without one, the pinned
  Settings header has a soft scroll-edge fade, and the onboarding microphone
  body no longer tells non-macOS users to grant macOS permissions.
- **Round-6 cleanup (T33).** Overlay drag/resize grip labels and tooltips are
  localized (EN/RU); `RecordingError` is the structured `AppErrorPayload`
  (single `parseAppError` decoder; dead `normalizeError` shim removed);
  `LocalModelInfo.in_catalog` is required with no `is_builtin` fallback;
  Rust `setup::window::events` constants mirror the TS `APP_EVENTS` table
  with a parity test; `window.rs` listener registration shares one
  `listen_with_state` helper; `api_url_override` placeholder is localized and
  registry tests assert every non-numeric input/password placeholder has a
  `placeholderKey`; container-smoke treats `autocutsel` as optional on Arch.

## v0.3.1 (Voxis desktop)

### Fixed
- **Settings UI polish from macOS screenshots (EN/RU).** Localized remaining
  hardcoded English in Theme preview/export controls, auto-submit options,
  always-on microphone checkbox, provider form placeholders/labels, prompt
  default name, audio device "Default"/"(current)" labels, and API key
  placeholders; hotkey display now consistent and localized across the select,
  status bar, onboarding and Hold Threshold (`Cmd (Right)`/`Правый Cmd` on
  macOS, `Super` elsewhere); setup card gained actionable buttons (focus API
  key / switch to Local and focus import); disabled Save styling muted;
  version mock and snapshots refreshed to 0.3.0 baseline.
- **Docs**: settings documentation (EN/RU) and README/self-hosted/local-models
  guides updated for the six-section Settings layout and Custom Endpoint URL;
  Homebrew formula synced to released v0.3.1 artifacts.

## v0.3.0 (Voxis desktop)

### Added
- **Settings redesign (6 sections + collapsed Advanced & About).** Transcription
  (Cloud/Local, honest custom-endpoint field with docs link), Recording & Hotkey,
  Output (incl. Audio Feedback and LLM post-processing card), Overlay, History &
  Privacy (retention + `history_enabled`), Advanced & About. Working features that
  had lost their UI (audio feedback, diagnostics export, profile export, update
  check, always-on microphone) are back in the right place; dead/duplicate
  controls removed from the UI (fields stay in config for compatibility).
- **Local models micro-UX**: clear error codes and localized broken-model reasons
  (`reason_code`), re-download for broken catalog models, reinstall flow for
  repeated catalog-id import, honest "not configured in this build" catalog notice,
  real on-disk size, language list collapse, import `Importing…` state, concurrent
  download indicator fixes.
- **First-run outcome**: onboarding setup card when no provider is configured,
  History guidance + Settings link, typed `missing_api_key`/`missing_local_model`
  errors with "Open Settings", "Run onboarding again" action.
- **Structured errors**: `{code, detail}` payloads for error events and command
  rejections with EN/RU localization, single no-reflow error surface (contrast
  ≥4.5:1), status priority Recording/Transcribing > error, stale-error clearing.
- **In-app ConfirmDialog** for History Clear/per-entry delete, Dictionary delete,
  Local model delete and unsaved-settings discard (no native `window.confirm`).
- **Tray & window lifecycle**: localized tray menu/rebuild on language change,
  Copy Last Message gating, Post-processing toggle sync, non-fatal tray setup on
  Linux without StatusNotifier, close/Esc hide-to-tray or quit contract with
  dirty-settings guard, offline single-instance handoff, in-app Quit.
- **Failed transcription metadata**: real `language` and `duration` (from WAV)
  persisted and shown in failed-history cards.
- **Verification harness**: mocked Playwright settings snapshots EN/RU as a real
  pixel-regression gate (`toHaveScreenshot`), full Linux container smoke script
  (`scripts/container-smoke.sh`) with Xvfb + PulseAudio + TTS fixture + OCR/xdotool.

### Changed
- **Default overlay position is bottom-center and default theme is `metaballs3d`**
  (was bottom-left / `default`). Existing profiles keep stored values.
- Numeric settings validate ranges inline + server-side (parity test); Save UX
  pinned header/footer with dirty/saved/saving states, unsaved-changes guard for
  links, Escape, keyboard navigation shortcuts and close/quit.
- Settings layout/a11y: `align-items: start`, ≥44px switch rows, ≥32px icon
  buttons, ≥12px text, focus-visible, reduced-motion (incl. all overlay themes),
  RU pluralization and copy pass.
- Local model import/verify/delete flows; `local_model_set_active` command removed
  (Select is dirty+Save).
- Local ASR broken-reason classification moved from English regexes into Rust
  structured codes; `suggestions` honor `llm.api_url`/`llm.model`; `llm.api_key`
  copy made honest (fallback only in suggestions); own-window auto-type guard
  covers both typing and paste modes (clipboard-only).

### Fixed
- **Linux overlay startup crash** (`set_ignore_cursor_events` on hidden/unrealized
  GTK window panicked in tao) — realize GTK widget on main thread before applying
  click-through.
- **Esc on Linux without a tray did nothing** — missing `core:window:allow-close`
  capability.
- **`retention_limit=0` wiped the entire history** — guard + cross-field validation
  + load normalization (`preserve_limit`+0 → `never`).
- **Corrupt inert config values blocked every save** — load-time sanitization and
  save validation only for active fields.
- **Concurrent breadcrumbs ring writes could lose the newest record** — CAS
  publication fix; parallel test flakiness fixed (hotplug latch, recorder/orchestrator
  fake streams).
- **VAD toggle always fell back to threshold** — Silero VAD is bundled; ON now
  writes `enabled=true, backend=silero`, OFF `false/none`.
- **Theme preview left idle overlay visible/interactive after leaving Settings** —
  ThemeSelect unmount cleanup.
- **Keyboard shortcuts H/W/S bypassed Settings unsaved guard** — guard now applies.
- **Generate from History without API key showed raw English** — structured
  `missing_api_key` + RU localization + Open Settings link.
- **Auto-type into own window** — both AutoType and ClipboardPaste modes skip
  typing/paste when a Voxis window is focused (clipboard-only).
- **Onboarding taught AltGr** while actual default hotkey is Right Ctrl; mic test
  false-positive when no audio devices — real capture probe with explicit error.
- **ConfirmDialog / native dialogs**: History Clear and Dictionary delete no
  longer rely on native `window.confirm` (silently true in containers).
- `vad.prefill_frames` placeholder 2→6; `shortcut_bindings` hidden; `cloud_provider`
  informational select removed; overlay backend merged into `overlay.enabled`;
  stale "Requires restart" note removed.
- Windows cross-check (`cargo xwin check -p voice`) and macOS desktop build/launch
  verified for this release.

## Unreleased

### Changed
- **Default overlay position is now bottom-center and the default theme is
  `metaballs3d`** (was bottom-left / `default`). Existing profiles keep their
  stored values; fresh configs and upgraded installs without explicit overlay
  values use the new defaults.

## v0.2.2 (Voxis desktop)

### Added
- **Third-party notices now ship in the app bundle**
  (`src-tauri/resources/THIRD_PARTY_NOTICES.md`): full Apache-2.0 license
  text for embedded `sherpa-onnx`, MIT license for statically linked ONNX
  Runtime, MIT license for the bundled Silero VAD model, a summary of the
  other components linked via sherpa-onnx (kaldi-native-fbank, Kaldi,
  OpenFST, kissfft, sentencepiece, utf8proc), and the Windows VC++ runtime
  redistributable notice. Bundled on macOS/Linux (`.app`/`.dmg`/`.deb`/
  `.rpm`), in the Windows NSIS installer
  (`src-tauri/tauri.windows.conf.json`), and in the Windows portable zip
  (`scripts/build-all-platforms.sh`).

### Fixed
- **Apache-2.0 attribution gap from local ASR (v0.2.0/v0.2.1).** The
  license/notice text for `sherpa-onnx` and ONNX Runtime is now part of the
  distribution, closing the open compliance item tracked in
  `docs/LOCAL_MODELS.md`.

## v0.2.1 (Voxis desktop)

### Fixed
- **macOS build / Homebrew tap restored for 0.2.0's local-ASR release.** The
  v0.2.0 tag shipped without the signed macOS DMG and bare arm64 binary (and
  therefore without the Homebrew formula bump) because `tauri build` refused
  the mismatched `tauri-plugin-dialog` Rust crate 2.8.4 vs npm
  `@tauri-apps/plugin-dialog` 2.9.0. The JS package is pinned to **2.8.4** to
  match the crate; the full release (Linux, Windows, signed/notarized macOS
  DMG + tar.gz, Homebrew tap 0.2.1) is published from this tag.

## v0.2.0 (Voxis desktop)

### Added
- **Local (on-device) transcription.** Voxis can now transcribe fully offline
  inside the app process (no server, no Python) via embedded `sherpa-onnx`
  (single ONNX Runtime 1.28.2) with a two-model catalog:
  `gigaam-v4-rnnt-int8` (GigaAM-v4 RNN-T, RU/EN, MIT, 247 MB — default) and
  `whisper-large-v3-turbo-int8` (99 languages, MIT, translate to English,
  1.04 GB; slow on CPU). Settings → Provider gets a Cloud / Local
  switch; in Local mode the cloud fields are hidden and `translate_to_english`
  / language options are gated by the active model capabilities.
- **Model manager UI**: catalog + imported models with statuses (Not installed /
  Downloading with % and MB / Installed / Broken + reason), Download, Cancel
  (neutral notice), on-demand **Verify** (sha256) with a persistent
  `Verified ✓` badge, Select, inline-confirm Delete (active model resets to
  cloud), total "On disk" size, per-card errors, and **Import model…** from a
  folder (native folder picker) or an https manifest URL.
- **Robust downloads**: shared `DownloadsRegistry` (install and URL-import share
  progress/cancel and duplicate protection), HTTP Range resume (`.part` +
  `.resume` staging, `If-Range`/206/200 restart), per-file size cap, streaming
  progress events and a global **LocalModelsIndicator** visible outside Settings;
  one download owner via `useLocalModelsService`.
- **Bring your own model**: folder auto-detect (`nemo_transducer` / `whisper`),
  automatic `feature_dim` detection from ONNX metadata (no manual manifest edit
  for GigaAM-class models), typed error codes localized in EN/RU, and a
  sha256-pinned **remote catalog** (`local_catalog_refresh`, "Check catalog
  updates", `update_available` / Update action).
- **Model verification state**: `.verified` marker (manifest sha + timestamp)
  written on install/import/verify; `set_active` verifies before activating;
  corrupt/same-size-tampered models cannot be activated.
- **Incremental partial transcription backend** (`PartialTranscriber`):
  throttled re-decode of the growing buffer on the offline engine (500 ms,
  25 s window) with final `finish()` — wired for future live-overlay UI.
- **Profile transfer** now carries `active_provider` / `local_backend` (the
  model itself is not transferred; the Settings banner prompts to install/choose).

### Changed
- **Silero VAD now runs through sherpa-onnx** instead of `vad-rs`/`ort`. This
  removes the duplicate ONNX Runtime: fixes the Linux link failure (146
  multiple-definition symbols) and the Windows `/MD` vs `/MT` CRT mismatch, so
  the desktop binary links cleanly with one ORT 1.28.2.
- **VAD onset prefill default 2 → 6 frames** (~180 ms): the first word of an
  utterance is no longer trimmed by the Silero first-window lag.
- Runtime `provider` opt-in: `"cpu"` (default) or `"coreml"` (macOS only,
  automatic fallback to CPU).
- `debug_socket` is now `cfg(unix)`, so Windows debug builds compile.
- Docs: new `docs/LOCAL_MODELS.md` (catalog, manifest schema, BYO import,
  security notes, UI, remote catalog) and updated
  `docs/SELF_HOSTED_TRANSCRIPTION.md`.

### Fixed
- Golden `data_gate` config snapshot updated for the new VAD prefill default;
  clippy `field_reassign_with_default` in a local-models test.

# Changelog

## Unreleased

### Changed
- **The Secure Input banner reads like a sentence and no longer blames
  `loginwindow`.** When macOS cannot attribute Secure Input to an app it
  writes `loginwindow`'s pid into the console-users record; the banner
  repeated that as "held by loginwindow (pid 421)" and sent the reader after a
  system process while a browser password field was the real holder
  (2026-11-19). `credible_holder` now reports no holder for that placeholder
  and for a pid whose process no longer resolves, and the text says what to
  do either way: close any password or sign-in prompt (a browser login tab is
  a common cause), then lock and unlock with the password rather than Touch
  ID. A named app is shown as macOS's hint — without the pid.

## guest-js 0.11.0

### Added
- **The pill is user-resizable.** `VoxisOverlayElement.setSize(edge, { live })`,
  `MountOverlayOptions.size` (an initial/persisted override, so the pill is
  born at the host's size) and the `el.userSize` getter — the seam a host
  needs to run its own resize grip, as Voxis desktop's overlay does. One
  square edge, clamped to `[MIN_OVERLAY_EDGE, MAX_OVERLAY_EDGE]` (`[56, 1024]`)
  by the new pure `clampOverlayEdge` (same bounds/semantics as the desktop's
  `src/overlay/resize.ts`); it applies to the expanded size only, survives
  `setTheme`, and `setSize(null)` drops back to the theme's manifest size.
  `{ live: true }` is the drag-frame variant (pill box only, no theme
  remount); the final `setSize(edge)` remounts the theme once at the new size.

## Unreleased

### Added
- **Stable-name release assets for the website's latest-download links**:
  `voxis-windows-x64-setup.exe` (copy of `Voxis_<ver>_x64-setup.exe`) and
  `voxis-macos-arm64.dmg` (copy of `Voxis_<ver>_aarch64.dmg`). The landing links
  `releases/latest/download/<name>`, which cannot carry a version.

## guest-js 0.10.2

### Fixed
- **A chosen orb theme never showed on the pill.** The five orb themes were
  built into `themes/generated/` and offered by the plugin's settings, but
  `ThemeRegistry` did not list them, so the host fell back to the default
  theme. They are registered now (with their manifest sizes); a test keeps
  the registry equal to the generated set.

## tauri-plugin-voxis 0.8.1 / guest-js 0.10.1

### Added
- **One automatic retry when the provider refuses a transcription** (403 /
  «Access denied» / «Forbidden» / Cloudflare), 1.5 s after the refusal,
  cancel-aware. A key refusal (401) or a dead network is not retried. New
  plugin setting `retryOnRefusal` (manifest toggle, default **on**), kept in
  `<plugin dir>/retry-on-refusal` so a turned-off value survives a restart.

## v0.1.22 (Voxis desktop)

### Fixed
- **The Windows app did not start on a PC without the Microsoft Visual C++
  Redistributable.** `voice.exe` imports `MSVCP140.dll` / `MSVCP140_1.dll`
  (ONNX Runtime, via `ort`), which need `VCRUNTIME140.dll` /
  `VCRUNTIME140_1.dll`; a clean Windows has none of them and the process exited
  with `0xC0000135 STATUS_DLL_NOT_FOUND` before printing anything (even
  `--version`). The **installer now carries the runtime** — those four DLLs
  land in the install directory next to `voice.exe`, no separate download.
- **New portable download** `voxis-windows-x64-portable.zip`:
  `voxis.exe` + the four runtime DLLs + the Silero VAD model, unpack and run. The bare
  `voxis-windows-x64-gui.exe` asset is unchanged and **still needs the
  Microsoft Visual C++ Redistributable 2015–2022** installed on the PC.

### Removed
- **`typing_bench.exe` no longer ships in installs** (dev-only auto-type
  latency benchmark). It is now a cargo example: `cargo run --release --example
  typing_bench`.

## v0.1.21 (Voxis desktop)

No app changes beyond 0.1.20.

### Fixed
- **The bare macOS binary `voxis-macos-arm64` is notarized** (it was only
  Developer-ID signed, so a browser download was blocked by Gatekeeper;
  `brew install` was not affected). A bare Mach-O cannot be stapled — Gatekeeper
  checks its ticket online.

## v0.1.20 (Voxis desktop)

### Added
- **Settings → "Export to edit"** next to the theme selector: copies the
  selected theme (builtin or yours) to `<config>/themes/<id>_custom` and shows
  the folder; the selection does not change.
- **`voxis --version` / `-V` and `--help`** print and exit without starting the
  app (the Homebrew formula test checks the version).

### Fixed
- Theme errors (export, preview) show the real message instead of
  "Unknown … error".
- Startup retire of untouched old builtin copies ignores OS files Finder/Explorer
  drop into folders (`.DS_Store`, `._*`, `Thumbs.db`, `desktop.ini`); they move
  along with the folder.

## v0.1.19 (Voxis desktop)

No app changes beyond 0.1.18.

### Changed
- **macOS build moved to macOS 26 + Xcode 26.6** (the shared build VM; was the older
  macOS 14 VM): every Mach-O in `Voxis.app` is signed inside-out with
  Developer ID + hardened runtime + microphone entitlement; the app and the DMG
  are notarized and stapled. The Homebrew `voxis-macos-arm64` binary is now the
  same build as the DMG's, re-signed standalone (was a separate build lane).
- The overlay plugin for hosts is released separately as `tauri-plugin-voxis`
  0.8.0 / guest-js 0.10.0 (see the plugin section below).

## v0.1.18 (Voxis desktop)

### Changed
- **Builtin themes live in the app binary**: they update and disappear with the
  app (no frozen first-launch copy), and the bare `voxis-linux-x64-gui` /
  `voxis-windows-x64-gui.exe` builds have them with no themes folder next to the
  binary. `<config>/themes` holds only your themes: a valid folder with a
  builtin's id shadows it, an export lands as `<id>_custom` (then `_custom_1`,
  `_custom_2`, …).
- **Startup moves untouched old builtin copies** to `<config>/themes-retired/`
  (rename only, nothing deleted; collision → `<id>.1`). Edited copies stay and
  keep shadowing (as long as they are a valid theme); a copy that cannot be moved
  is retried on the next start, and a copy edited only in whitespace (even inside
  strings) counts as untouched. Untouched copies of removed builtins no longer
  linger in Settings (the 28 orbs dropped in v0.1.16) — edited copies stay.
- **A selected theme that no longer exists falls back to `default`** (and the
  fallback is saved); a present-but-broken user theme keeps its selection.

## v0.1.17 (Voxis desktop)

Re-release of 0.1.16 with correct artifacts. 0.1.16's Linux binary, .deb and
.rpm were stale (built from an older image after the Linux docker build failed
silently), and it shipped no signed macOS DMG (Apple notary 403: a developer
agreement had expired). No app changes beyond 0.1.16.

### Fix
- **Release pipeline**: the Linux lane now fails on a failed `docker build`,
  clears last run's outputs first and checks the `.deb` carries this version;
  the macOS lane prints Apple's notarytool error instead of a bare `rc=1`.

## v0.1.16 (Voxis desktop)

### Remove
- **Orb themes trimmed to five**: SHDR-03, SHDR-06, SHDR-07, Rocaille, Falls.
  28 other `orb_*` builtins removed (sources, bundled `src-tauri/themes`,
  guest-js generated copies, plugin `BUILTIN_THEMES`). A user whose selected
  theme was removed falls back as for any missing theme. Already-seeded copies
  in `<config>/themes` are not deleted by the app.

### Fix
- **Linux: overlay blinking.** WebKitGTK's DMA-BUF renderer flickers
  transparent windows on Arch/AMD Mesa and NVIDIA; `WEBKIT_DISABLE_DMABUF_RENDERER=1`
  is now set at startup unless the user set it.

### Add
- **The overlay can be moved by a grip.** A green ✛ in the top-left corner:
  press-and-hold (300 ms) to drag, a short tap passes through, double-click
  returns to the preset position. The spot is persisted (`overlay.custom_x/y`)
  and survives restarts and theme switches.
- **Both grips appear only on hover** and fade out after the pointer leaves;
  they stay pinned for the whole drag/resize.
- **Live theme preview**: picking a theme in Settings shows it on the overlay
  immediately.
- **Linux: the overlay window is built at the theme's footprint** (and rebuilt
  on a size change) — KWin/XWayland ignores runtime resizes of a Dock window,
  so the window used to stay larger than the orb.
- **The overlay can be resized from its bottom-right corner.** A grip appears
  on hover (next to the existing move grip) and drags a SQUARE edge —
  every theme draws into a square canvas, and the orb shaders normalise by
  `min(w, h)`, so a rectangular window would squash them. While the user moves
  OR resizes, the overlay draws its own outline: an orb fills the window edge
  to edge, so nothing else says where the window ends. The size is persisted
  (`overlay.custom_w/h`), wins over the theme's manifest footprint, and
  survives restarts and theme switches; a double-click on the grip drops it
  back to the theme. Limits 56…1024 logical px, clamped on BOTH sides
  (`orchestrator/overlay_resize.rs` is the single definition, and a test
  asserts the TS mirror in `src/overlay/resize.ts` agrees).
- The gesture plumbing both grips need (pointer capture, one call per
  animation frame, last-position flush on release) now lives in
  `overlay/gesture.ts` with its own tests — `DragGrip` and `ResizeGrip` differ
  only in what they compute from the pointer. The resize grip reads its
  starting edge from `innerWidth/innerHeight` (the overlay webview fills the
  window exactly), and the Rust side has ONE `apply_overlay_size` used by both
  the per-frame command and the persisted one.
- Why not `startResizeDragging()`: with `decorations:false` +
  `transparent:true` + `macOSPrivateApi:true` AppKit accepts that gesture and
  then silently declines to resize. The grip therefore drives the geometry
  itself (`resize_overlay_window` per rAF frame, like the move grip already
  did), which is the documented workaround for this exact window shape.
  The window's `min_inner_size == max_inner_size == footprint` pin is gone
  (it would clamp every resize to zero); `resizable(false)` stays, because it
  only disables OS borders/gestures, not programmatic `set_size`.

## v0.1.15 (Voxis desktop)

### Change
- **One WebGL lifetime for every shader theme** (`builtin/_shared/gl-theme.ts`):
  canvas + 2× supersample, context, compile/link, the full-screen triangle,
  the rAF loop with its `visibilitychange` pause, and full disposal now exist
  ONCE. The orb adapter and both hand-rolled shader themes (metaballs3d,
  lavalamp) were three copies of that plumbing — the part that must not be got
  wrong is exactly the part not to triplicate. A theme now owns its shader and
  its uniforms; the surface clears, draws and cleans up. The refactor caught a
  real bug in itself: moving `drawArrays` into the surface left the orbs
  rendering NOTHING until it was put back, which the pixel probe showed
  instantly (area 38102 → 0 → 38101).

## v0.1.14 (Voxis desktop)

### Add
- **All 33 Orbkit orbs are now themes** (was 5): `orb_*` — Dispersion,
  Rocaille, and the rest of the set, each its shader plus a table of numbers
  behind `_shared/orb-kit.ts`. The adapter gained the two clocks the remaining
  shaders need (`uTime`, orbkit's half-speed ambient; `uAnim`, whose rate
  follows the voice), which is exactly the kind of gap the shared runtime
  exists to absorb once instead of 28 times.
- Licensing is mechanical: the 14 orbs Orbkit wrote are MIT; the 19 ported
  from XorDev are **non-commercial with attribution** (Voxis is free), and
  every manifest carries a `credit` string that names which is which — so if
  Voxis ever monetises, those 19 are a single grep away from being removed.
- Gates: `orb_family.test.ts` covers all 33 structurally (valid module, credit,
  square size); `e2e/orb-themes.spec.ts` mounts every one in real Chromium +
  SwiftShader and requires that the frame visibly changes with the voice level
  (a fingerprint of sampled pixels, not an aggregate threshold — full-frame
  orbs react in ways mean-brightness does not capture).

## v0.1.13 (Voxis desktop)

### Add
- **Orb theme family from Orbkit** (https://github.com/zzzzshawn/orbkit): five
  WebGL orbs ported to the overlay theme contract — `orb_hydrogen`
  (|psi|² orbital), `orb_ion` (plasma globe), `orb_nimbus` (volumetric cloud),
  `orb_phosphor` (CRT ASCII matrix), `orb_dither` (1-bit dithered dome). One
  shared adapter, `builtin/_shared/orb-kit.ts`, carries the whole contract:
  orbkit's `idle | thinking | speaking` states map onto our modes (recording
  → speaking with `uInput` ← `audioLevel`), its `integrate: true` rates become
  accumulated clocks so a mode change glides instead of jumping phase, colour
  uniforms (`uC_*`) come from the orb's schema, and every orb inherits the
  same 2× supersample / graceful-WebGL-fallback / full-dispose behaviour.
  Each theme is then only its shader plus a table of numbers. Every manifest
  carries a machine-readable `credit` — Orbkit's own orbs (these five) are MIT;
  if a themed port of XorDev's shaders is added later it is NON-COMMERCIAL
  only, and `credit` is what makes that mechanically removable.
  Gates: `src/theme-engine/builtin/__tests__/orb_family.test.ts` (structure,
  credit, square size) and `e2e/orb-themes.spec.ts` (real Chromium +
  SwiftShader: each orb compiles, draws, and changes with the voice level).

## v0.1.12 (Voxis desktop)

### Fix
- **A device re-enumeration is now a silent rebind, not an error** (owner
  2026-10-20: «деактивировал и деактивировал это не должно быть ошибкой»).
  0.1.11 caught the dead stream (2 s of exact zeros → visible error → next
  press reopens). It was still the wrong shape: the mic coming back is
  normal, and the app should simply follow it. `audio/hotplug.rs` registers
  one CoreAudio listener on `kAudioHardwarePropertyDevices` (plain C
  callback, no blocks, no new crates) and latches the change; the next
  `start()` drops the stale always-on stream without waiting on its teardown
  and opens the CURRENT device by name — so the first take after a USB blink
  works, with no message and no restart. The 2 s digital-silence guard stays
  as the safety net for the cases the listener cannot see (muted mic, a
  listener that failed to arm).

## `tauri-plugin-voxis` 0.8.0 / `@voxis/tauri-plugin-voxis` (guest-js) 0.10.0

- **Five new WebGL orb themes** — `orb_falls`, `orb_rocaille`,
  `orb_shdr_03`, `orb_shdr_06`, `orb_shdr_07` join
  `settings::BUILTIN_THEMES` and the generated guest-js set; nothing a 0.7.5
  host had was removed. Every shader theme (the orbs, `lavalamp`,
  `metaballs3d`, …) also now draws through ONE shared WebGL lifetime
  (`_shared/gl-theme.ts`) instead of each carrying its own
  canvas/context/rAF/dispose.
- **`voxis-core`'s `OverlayConfig` gains `custom_x`/`custom_y`/`custom_w`/
  `custom_h`** — the exact spot and size of a user-dragged/resized overlay
  (logical px, `None` = follow the preset `position`/`margin`/theme
  footprint), persisted as the `overlay_custom_*` keys. `ConfigSqliteStorage::
  set_overlay_theme` writes **just** the `overlay_theme` key, for a caller
  changing one setting of an already-loaded config — `save` would rewrite
  every key, including values `load` silently defaulted because it could not
  parse them. These are public fields, so a host constructing `OverlayConfig`
  with a struct literal must add them (hence the minor bump).
- **The desktop's dead-stream stop moved into `voxis-core`**: it now exports
  `guard::is_digital_silence`, `DEAD_STREAM_SILENCE_MS` and
  `StopReason::DeviceSilent` (used by the Voxis desktop's recording guard);
  the plugin does not emit it, so no host-facing contract changed.
- guest-js 0.10.0 is a **re-vendor**: the generated theme set gains the five
  new orb themes even though no hand-written API moved.

## `tauri-plugin-voxis` 0.7.5 / `@voxis/tauri-plugin-voxis` (guest-js) 0.9.5

- **The API key field's help no longer names a button that may not be on
  screen** (owner 17.10: on an iPhone/iPad with NO key stored, the field
  still read «Leave it empty to keep the saved key. To remove it, press
  «Forget the key».» — but «Forget the key» is only rendered when a key
  exists, so the sentence described a control the person could not see).
  The `apiKey` `help` is now state-neutral and lets the button speak for
  itself: en «Leave it empty to keep the saved key.» / ru «Пустое поле —
  оставить сохранённый ключ.». Nothing else changed; 0.7.4's copy fix
  (no `null`/`clearApiKey`/implementation words in human-facing strings)
  stays, and the guest-js test that pins this help now also rejects
  «Forget the key»/«Забыть ключ» in any human-facing manifest string — it
  found no other reference.

## `tauri-plugin-voxis` 0.7.4 / `@voxis/tauri-plugin-voxis` (guest-js) 0.9.4

- **The API key field's help text speaks to a person, not an implementer**
  (owner 16.10: on an iPhone 15 the Settings → Dictation (Voxis) field
  rendered «…a separate host action (an explicit null erase — see
  clearApiKey)…» verbatim). The manifest's `apiKey` `help` is now:
  en «Leave it empty to keep the saved key. To remove it, press «Forget
  the key».» / ru «Пустое поле — оставить сохранённый ключ. Чтобы удалить
  его, нажмите «Забыть ключ».». No identifiers, no `null`, no
  implementation words — the three-valued wire contract stays documented
  in `client.ts`/`CHANGELOG`, where it belongs. A guest-js test now pins
  that copy and rejects `null`/`clearApiKey`/`settings_set`/`host action`
  in any human-facing manifest string (label/help/hint/placeholder/
  disabledReason/successMessage/errorMessages); it found no other leak.

## `tauri-plugin-voxis` 0.7.3 / `@voxis/tauri-plugin-voxis` (guest-js) 0.9.3

- **A WRONG API key can now be REMOVED, not only replaced** (owner
  14–15.10: a device stuck with a bad key had to reinstall).
  `settings_set`'s `apiKey` becomes three-valued: **absent keeps** the
  stored key (unchanged — old guests sending partial patches are
  unaffected), **`null` erases** it (the secret is deleted from the
  `SecretStore`, `status.hasApiKey` flips to `false`, dictation stays
  enabled — only `start`'s `noApiKey` gate cares), and an
  **empty/whitespace string keeps** it (the «leave empty to keep» form
  value, unchanged). No separate command; `set_provider`'s `""` = clear
  semantics are untouched.
- guest-js 0.9.3: `VoxisSettingsPatch.apiKey` is documented as
  `string | null` with the three-valued semantics, and the client gains
  `clearApiKey()` — a helper sending `{ apiKey: null }`. The manifest's
  `apiKey` field spells the contract out in `help` (empty save keeps;
  removal is the explicit null erase via `clearApiKey`).

## `tauri-plugin-voxis` 0.7.2 / `@voxis/tauri-plugin-voxis` (guest-js) 0.9.2

- **The pill theme select shows theme names, not raw ids** (owner 14.10:
  `all_aquarium`, `didinium_drift`, `winamp_classic`). `settings_get`
  `status` gains `themes: { value, label: { en, ru } }[]` — `value` is the
  theme id, `label` the theme's own `theme.json` `"name"` (`All Aquarium`,
  `Lava Lamp`, `Metaballs 2.5D`, …; proper names, so `ru` = `en`). The
  manifest declares `status.themes` as `"options"` and the `theme` select's
  `optionsFrom` now points at it. `status.themeIds` stays (declared, still
  sent) for compatibility.
- Schema v1 (no version bump, additive): the `optionsFrom` item shape is
  now spelled out — `string` or `DynamicSelectOption { value, label }`
  with `label` either `{ en, ru }` or a plain string; new helper
  `dynamicOptionLabel(item, lang)`. `validateSettingsManifest` now also
  rejects an `optionsFrom` whose `status`/`host` path is not declared
  `"string[]"` or `"options"`.

## `tauri-plugin-voxis` 0.7.1 / `@voxis/tauri-plugin-voxis` (guest-js) 0.9.1

- **Hiding the pill no longer forgets its corner** (owner 14.10). The
  settings manifest's `overlayPlacement` select loses its 6th «hidden»
  option and keeps only the five positions (`bottom-right` default,
  `bottom-left`, `top-right`, `top-left`, `center`); a new host toggle
  `overlayHidden` (default `false`, «Hide the pill (hotkey or chip only)» /
  «Не показывать пилюлю (хоткей или чип)», `enabledWhen` `status.hasApiKey`)
  hides it. `overlayPlacement` and the offsets are `visibleWhen`
  `overlayHidden != true` (offsets additionally hidden for `center`).
  Hosts that persisted `overlayPlacement: "hidden"` should migrate it to
  `overlayHidden: true` + the default corner. Manifest-only change; no
  Rust behaviour change.

## `tauri-plugin-voxis` 0.7.0 / `@voxis/tauri-plugin-voxis` (guest-js) 0.9.0

- **The plugin describes its own settings.** guest-js exports a JSON settings
  manifest (`voxisSettingsManifest`, `settingsManifest()`; schema v1 types +
  `validateSettingsManifest` in `settings.ts`): sections of fields
  (`toggle`/`select`/`text`/`secret`/`number`/`status`/`action`/`file-import`),
  `{ en, ru }` labels, and declared behaviour — the API key is `required`
  (red until `status.hasApiKey`), every pill control is `enabledWhen`
  `status.hasApiKey` («No API key — the dictation pill is off»), the global
  hotkey and «Import from Voxis desktop» show only where the build has them.
  Host-owned prefs (`enabled`, `overlayPlacement`, offsets, `dictationChord`)
  are described with `store: "host"`. A host renders a tab from it instead of
  a hand-written Voxis form.
- **New commands `settings_get` / `settings_set`** (in `voxis:default`;
  desktop and mobile): `{ values, status }` over the existing profile,
  secret store, hotkey backend and theme — no second store. The API key is
  write-only (never returned; empty keeps it). Bad values reject
  `{ kind: "invalid", field, message }` and save nothing. guest-js:
  `getSettings()`, `setSettings(values)`.
## v0.1.11 (Voxis desktop)

### Fix
- **Dictation still died (and needed app restarts) after the USB mic
  re-enumerated** — the 0.1.10 fix only covered a stream with NO callbacks.
  Owner's Mac 2026-10-20: coreaudiod deactivated BY-V at 15:21:41 and
  activated it again 0.3 s later, but CoreAudio kept the OLD IOProc alive:
  callbacks kept arriving, every sample exactly 0.0. Three takes (3.7 s,
  0.5 s, 3.0 s) were recorded as pure digital silence, Whisper returned
  "Продолжение следует…", the hallucination guard threw it away — nothing in
  History, no error, and only an app restart produced a working stream
  (verified: `ffmpeg` from the same device had signal, so the hardware was
  fine). Two additions:
  1. the recording guard stops a take after 2 s whose PEAK is still exactly
     0.0 (`StopReason::DeviceSilent`) — a live mic always has a noise floor,
     so exact zeros mean a stale/muted stream, not a quiet room;
  2. `AudioRecorder::stop` treats "held ≥ 1 s with no non-zero sample" as
     `NoAudioFromDevice` (visible error), abandons the stale stream without
     joining it, so the NEXT press opens the device afresh — no restart.
  Tests: guard decision mapping, signalled-vs-silent stop paths, and the
  silent-while-callbacks-flow case.

## @voxis/tauri-plugin-voxis (guest-js) 0.8.0

- **`board: false`**: the expanded window without its dark `#111` board — only
  the theme is drawn (naked lays the always-shown `idleTheme` window over
  terminal text; owner 2026-09-29: «доска оверлея совсем прозрачной должна
  быть»). Default unchanged; the compact handle keeps its fill.
- **Fix: an `idleTheme` window was born 8px off where it then stayed.**
  `initialPosition` was the expanded window's top-left, while `setPosition`
  (0.7.0) means the compact resting spot and grows from it — so the host's
  first re-anchor to the SAME spot moved the window by the size difference
  (naked: window 64×64 at x=770 over a 56×56 ring at x=762 after the first
  viewport change). One rule (`placeAtRest`) now places both. A persisted
  position keeps its meaning (the pill's own last top-left).

## v0.1.10 (Voxis desktop)

Same code as v0.1.9. v0.1.9 shipped without macOS artifacts: the CI host's
persistent checkout carried a stray local edit that removed `macos-private-api`
from `src-tauri/Cargo.toml`, the VM built exactly that, and `transparent()`
failed to compile. Published tags are immutable, so this is the macOS release;
the release job now stashes host leftovers before building (`release.yml`).

## v0.1.9 (Voxis desktop)

### Fix
- **Dictation went silent after a USB microphone blinked, until the app was
  restarted** (owner's Mac, 2026-10-06, BY-V). CoreAudio deactivated the mic
  for 0.6 s and brought it back as a NEW device; the always-on stream (the
  "Pause/Play" fast-resume path on macOS) kept resuming the OLD one, which
  `play()`s without error and never calls back. Every hold — 6, 12, 16 s —
  came out as 0 ms of audio and was filed as a "too short" recording:
  nothing in History, no error anywhere. Two rules now:
  1. a resumed stream must deliver a callback within 400 ms or it is torn
     down and the device reopened by name (self-heal, no restart);
  2. a hold ≥ 1 s with zero callbacks is `NoAudioFromDevice` — a visible
     error ("Microphone delivered no audio for N s — check the device or
     pick another one in Settings"), and the dead stream is closed so the
     next start reopens. Taps under 1 s keep the quiet "too short" path.
  Tests drive both with a fake stream that honours Play/Pause/Close like
  cpal's loop but either calls back or stays silent.
- **Secure Input banner could stay stale in an occluded window.** WKWebView
  reports `document.visibilityState === "hidden"` while the window is covered,
  and the 5 s poll skipped that case — so the banner reflected the state from
  before the window was covered until the next poll after it came back
  (seen once on 0.1.8: Secure Input on, Voxis brought forward, no banner). The
  poll now runs unconditionally (microseconds) and re-reads on
  `visibilitychange`. Verified on-screen: dialog with a password field →
  banner names `osascript (pid …)` in a window nobody activated; dialog closed
  → banner gone within one poll.
- `HistoryPage` clipboard test flaked from worker starvation under load;
  its assertion now waits 5 s instead of 1.

## v0.1.8 (Voxis desktop)

### Add
- **"Secure Input is on — held by Terminal (pid 812)" banner** (macOS). While
  any app holds Secure Event Input (a password field, `sudo` in Terminal, a
  password manager's lock screen) NO process receives global keyboard events,
  so the Voxis hotkey goes dead with no error anywhere — the "полный ноль"
  hunt of 2026-09-18 spent an hour ruling this out by hand. Voxis now asks the
  OS (`IsSecureEventInputEnabled`) with the permission checks and every 5 s
  while visible, names the holder (`kCGSSessionSecureInputPID` via `ioreg` →
  `ps`), and shows a banner with no button: nothing Voxis can do about it,
  the text says who to look at. Off macOS the command always reports "off".
  `check_secure_input` command; `permissions::secure_input` with a tested
  pure parser; banner tests.

## v0.1.7 (Voxis desktop)

### Fix
- **Right Ctrl (`ctrl_r`) never worked as a hotkey on macOS** — and it is the
  app's default. `rdev`'s macOS keycode table (`key_from_code`) has no arm for
  virtual keycode 62 (Right Control), so a physical right-Ctrl press reached
  the listener as `Key::Unknown(62)` and could never match; left Ctrl and
  right Cmd were unaffected. Found live on the owner's Mac (Voxis silent on
  right Ctrl while a WebKit key probe showed the OS sending a clean
  `ControlRight`, keyCode 62 / location 2). Fixed with one shared repair seam,
  `voxis_core::hotkey::normalize_rdev_key` (macOS-only `Unknown(62) →
  ControlRight`), applied before matching in both rdev-fed listeners: the
  desktop app's `hotkey_callback` and `tauri-plugin-voxis`'s `RdevHotkey`.
  Tests pin that `Unknown(62)` drives a full press+release for `ctrl_r` and
  that other unknown codes stay invisible; the source gate (`no log or sink
  call outside a target-key guard`) still holds. Verified on hardware: real
  right-Ctrl hold → recording → transcript.

## v0.1.6 (Voxis desktop)

### Fix
- Six `AppConfig` fields were saved to `config.db` **as read-only defaults
  every time the app restarted**, silently discarding whatever the user had
  actually set in Settings: `api_url_override` (a configured self-hosted
  transcription endpoint quietly reverted to the Groq default on next
  launch), `min_recording_ms`, and `vad.backend` / `vad.onset_frames` /
  `vad.hangover_frames` / `vad.prefill_frames`. `ConfigSqliteStorage::save`/
  `load` write/read fields by hand (not a generic (de)serializer), and
  these six were read but never written — found while building
  `tauri-plugin-voxis`'s desktop-profile import path (Task 6/6b: a real
  round-trip through the profile importer got 0 requests at the configured
  `api_url_override`, because the value it read back from `config.db` was
  never the one that had been saved). Fixed in `crates/voxis-core/src/
  storage/config_sqlite.rs`. Added a guard test,
  `every_app_config_field_round_trips_through_sqlite`, that constructs a
  **fully non-default** `AppConfig` (including every nested struct, with
  no `..Default::default()` anywhere in the literal) and asserts save→load
  equality field-by-field via destructuring (so a newly-added `AppConfig`
  field that isn't wired into the destructuring pattern fails to compile,
  rather than silently passing an incomplete check) — the previous test
  covering this path used `..Default::default()` for most fields, which is
  exactly the style that let all six of these slip through unnoticed.

### New
- **"Share profile to device"** (Settings): sends the current provider,
  model, language, guard timeouts, dictionary, LLM providers/prompts, theme
  and hotkey to a phone/tablet running a `tauri-plugin-voxis` host, over
  two paths — a one-time QR code + LAN transfer (single-use token, 120s
  window or first successful fetch, whichever comes first; the QR's own
  256-bit key travels in the code, a 6-digit code shown alongside it is a
  second factor only, never transmitted) or a passphrase-protected `.vxp`
  file export (Argon2id + ChaCha20-Poly1305, phrase/key shown once). API
  keys and other secrets never touch the destination's on-disk profile
  storage — they route through the destination's own `SecretStore`.

### Dependencies
- `h2` 0.4.19 (RUSTSEC-2026-0258), `quinn-proto` 0.11.18
  (RUSTSEC-2026-0185), `rustls` 0.23.45 (RUSTSEC-2026-0285), `quick-xml`
  0.42.0 via tauri-plugin-notification 2.4.0 / plist 1.10.1
  (RUSTSEC-2026-0194, -0195) bumped. `cargo audit` is clean of
  vulnerabilities (12 unmaintained-warnings remain, transitive via
  tauri/gtk); policy file `.cargo/audit.toml`.

### Internal
- The engine (`AppConfig`, storage, transcription, LLM, learning, the
  recording guard, the WAV encoder, the hotkey parser, `VoxisProfile`) moved
  into a new pure-Rust workspace member, `voxis-core` — no `tauri`/`cpal`/
  `rdev`/`enigo`/`arboard` dependency, buildable for `aarch64-apple-ios`
  with zero feature flags. Voxis desktop (`voice_lib`) now consumes it via
  `pub use` plus a small tauri-specific shim layer; behaviour is unchanged
  (regression-gated by a full local-vs-post-split config/history/dictionary
  data snapshot test, plus the existing `cargo test --lib` suite). The
  Cargo workspace root moved from `src-tauri/Cargo.toml` to a new root
  `/Cargo.toml`; **`/Cargo.lock` now lives at the repo root**, not
  `src-tauri/Cargo.lock` — see `.pi/skills/voxis-deploy/SKILL.md`'s updated
  release checklist. This split is what makes `tauri-plugin-voxis` (below)
  possible: the plugin and Voxis desktop now share one engine instead of
  two copies of it.

## `tauri-plugin-voxis` 0.1.0 / `@voxis/tauri-plugin-voxis` (guest-js) 0.2.0

guest-js 0.2.0 (was 0.1.1): `<voxis-overlay>` renders every Voxis theme at its
manifest size (`overlay_width`/`overlay_height`, e.g. Lava Lamp 120×120,
Vorticella 240×240) while recording/transcribing and rests as a compact 56×56
handle with no theme mounted (no WebGL loop while idle); `idleTheme` opt-in,
`voxis-overlay-resize` event, `el.size`/`el.lifecycle`. iOS floor is **16.0**;
17+ APIs (mic-mute signal, Live Activity Stop) are gated at their call sites.


New, separate artifacts — not part of the Voxis desktop app release above.
Voxis's dictation engine (hotkey/tap → record → silence/duration guard →
transcribe → dictionary → optional LLM post-process), packaged as an
embeddable Tauri 2 plugin (desktop via `cpal`/`rdev`, iOS via
`AVAudioEngine`/Keychain) plus a typed guest-js client and a
`<voxis-overlay>` recording-pill web component, for third-party Tauri apps
that want Voxis-quality dictation inside their own app rather than
switching to the standalone Voxis app. First integration target: `naked`
(desktop + iPad, in progress in that project's own repo). See
**[crates/tauri-plugin-voxis/README.md](crates/tauri-plugin-voxis/README.md)**
(Rust) and
**[crates/tauri-plugin-voxis/guest-js/README.md](crates/tauri-plugin-voxis/guest-js/README.md)**
(TypeScript) for the full API/integration reference, and
**[docs/PLUGIN.md](docs/PLUGIN.md)** for the architecture/guarantees/test
gates this changelog entry doesn't repeat.

## v0.1.5

Silence guard calibrated on hardware: threshold −46 → −34 dBFS (room floor on a
MacBook Air built-in mic measured −44…−36 dBFS, so v0.1.4's guard never armed and a
silent take could still be transcribed and auto-typed as a Whisper hallucination).
Guard logs per-take peak RMS for future calibration. No other changes.

## v0.1.4

macOS release lane: sign every bundled executable (voice AND typing_bench) with
Developer ID + Hardened Runtime + entitlements; v0.1.3's notarization was rejected on
typing_bench, so v0.1.3 shipped without a DMG (Linux/Windows/Homebrew tarball
unaffected). No app-code changes.

## v0.1.3

Fixes the "stuck recording" class of incidents (recording never stops, RAM grows to
gigabytes, multi-GB WAV dumps, app goes deaf until restart) and adds a recording guard.

### Root cause fixed
- Press/release ordering race: a hotkey/overlay release arriving while the press was
  blocked in the (0.2–5 s) synchronous microphone-permission probe was silently dropped,
  leaving a recording nobody would stop. Now: single-flight start, release-pending
  checkpoints, deterministic — the recording either never starts or stops immediately.
- Microphone permission probe is native (AVFoundation, ~10–40 ms) instead of `osascript`.

### Recording guard (new settings, Recording section)
- Auto-stop after continuous silence (default 60 s + ~10 s detection window; 0 = off)
  with a warning beep 3 s before. A take that was silent from start to finish is
  discarded instead of transcribed, to avoid an auto-typed Whisper silence hallucination.
- Max recording length (default 10 min; 0 = off — recording still stops at ~13 min, the
  transcription limit; the raw audio buffer keeps a separate, larger safety backstop).
- Buffer is hard-capped at the native sample rate; memory is released on stop.

### Robustness
- One serialized stop path for hotkey release, toggle press, cancel button and the guard;
  toggle mode's tap-to-stop (previously dead code) works.
- Dead audio stream mid-recording recovers to idle with an error cue instead of pinning
  the app in "Recording" — on the next stop request, or automatically once the recording
  guard notices the stream died.
- Oversize audio (>25 MB) is rejected before any disk write or network call; the
  failed-audio and debug dumps no longer write multi-GB files.
- Overlay spectrum logging throttled; heartbeat no longer fsyncs every 10 s.

### macOS release pipeline
- CI now codesigns (Developer ID, Hardened Runtime + microphone/Apple-Events
  entitlements), notarizes and staples a DMG (falls back to an ad-hoc-signed DMG when
  signing secrets are absent; unstapled if Apple's queue exceeds 30 min — see
  `docs/MACOS_SIGNING_TODO.md`); own VM image and a host-wide launch lock.

## v0.1.2

First signed+notarized macOS DMG via the CI lane (commit e188a8d); no app-code changes.

## v0.1.1

CI/release-pipeline hardening (no user-facing app changes):
- Release publishes deb/rpm to both Forgejo and GitHub with hard-fail asserts.
- Homebrew tap `axelbaumlisto/homebrew-voxis` wired up with a tarball integrity
  gate (`brew install axelbaumlisto/voxis/voxis`, macOS arm64).
- Docs regeneration decoupled from release into a scheduled workflow that opens
  a PR to main (deploys to docs.voxis.top via GitHub Pages).
- Re-publish guard prevents overwriting an already-published tag.

## v0.1.0

First public release of Voxis — a private, local-first voice dictation app
(Tauri v2 + Rust core). Records audio via a global hotkey, transcribes through
a Whisper-compatible HTTP endpoint (Groq by default), and outputs text via
clipboard or auto-typing.

### Highlights
- Global push-to-talk hotkey with buffered concurrent recordings
- Whisper-compatible transcription (custom endpoints via `api_url_override`)
- Dictionary word-replacement + learning suggestions
- Optional LLM post-processing with multi-prompt templates
- Clipboard and auto-typing output backends
- Transcription history with SQLite storage
- Themeable recording overlay (manifest v2 theme engine)

### Downloads
- **Linux**: `voxis-linux-x64-gui` (binary), `Voxis_0.1.0_amd64.deb`, `Voxis-0.1.0-1.x86_64.rpm`
- **Windows**: `voxis-windows-x64-gui.exe` (portable), `Voxis_0.1.0_x64-setup.exe` (NSIS installer)
- **macOS**: unsigned Apple Silicon binary (`voxis-macos-arm64`) — DMG signing/notarization to follow

Binaries are unsigned in this release.
### tauri-plugin-voxis hardening (2026-09-16, before the first hosted release)
- `AudioCapture::start`/`stop` run on `spawn_blocking` (a slow capture backend / mobile IPC no
  longer blocks the plugin's async worker). A `cancel()`/`stop()` (incl. Hold-mode cancel on
  webview death and the iOS Live Activity Stop) arriving while `start()` is still opening the
  device is queued and applied the instant the session attaches — previously it would have been
  dropped (cancel) or, for Stop via Live Activity, panicked (aborting the app in release).
- `voxis://result` now carries `sessionId`; hosts correlate results by id (guest-js `dictate()`
  does), not by "the next result after my start()". The event fires after the session slot is
  freed, so a `start()` triggered by the result never hits `AlreadyRecording`.
- New `voxis://error {kind:"permissionDenied"}` when the desktop global-hotkey listener fails
  after registration (macOS Accessibility revoked) — was invisible to hosts.
- `secrets.json` written temp → fsync → rename (never half-written); `RecDir` sweep logs and
  continues past a stuck file; `CpalCapture::stop()` returns in ≤25 ms instead of up to 250 ms.
- iOS: `AVAudioEngine` is rebuilt after `mediaServicesWereReset` (was Failed until app restart).
- Dead `hound`/`regex` dependencies dropped; dictionary application shared with voxis-core.

