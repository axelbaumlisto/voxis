# UI audit test harness (Task 16)

Artifacts for repeatable Settings layout regression coverage and the Linux
container smoke gate. Nothing here replaces the desktop-compositor manual
sign-off below — native OS widgets and compositor behavior are explicitly out
of scope for headless Chromium/Xvfb.

## Files

| Path | Purpose |
|---|---|
| `e2e/settings-snapshots.spec.ts` | Mocked-IPC Playwright spec capturing every Settings section in EN/RU + key states. |
| `e2e/helpers/tauriMock.ts` | Shared Tauri IPC mock base (`installTauriMock`) used by the settings/local-model E2E specs: config/models state, events, `invokeOverrides`, and handler extension. |
| `e2e/fixtures/settingsMock.ts` | Settings-snapshot adapter over `installTauriMock` (deterministic locale/config/models, Cloud/Local, providers, prompts, themes, diagnostics). |
| `scripts/container-smoke.sh` | Linux container gate: Arch/Debian + Xvfb + PulseAudio null-sink + TTS fixture WAV + xdotool, runs the real `voice` binary. Supports `--infra-only` for environments without a Linux binary. |
| `research/ui-audit/snapshots/` | Generated layout-regression PNGs (`<locale>/section-*.png`, full-page collapsed-Advanced shot). Generated artifacts — not source. |
| `research/ui-audit/container-smoke/` | Default container-smoke evidence dir (`run.log` + failure screenshots/OCR state). |
| `research/ui-audit/manual-signoff/` | To be filled by the desktop-compositor sign-off run (checklist below). |

## Settings snapshots (mocked IPC)

```bash
bunx playwright test e2e/settings-snapshots.spec.ts
```

- Mounts the real React app against `e2e/fixtures/settingsMock.ts`
  (`window.__TAURI_INTERNALS__`), no Tauri binary or container required.
- Locale is seeded via `localStorage.i18nextLng` before first paint; OS plugin
  is simulated as macOS; viewport is fixed at 1280px; `prefers-reduced-motion`
  plus injected CSS disable transitions/animations and scrollbar-width
  differences; screenshots are element-scoped (no Layout clock).
- Per locale (`en/`, `ru/`), writes 10 PNGs into `research/ui-audit/snapshots/`:
  - `section-transcription.png`, `section-recording-hotkey.png`,
    `section-output.png`, `section-overlay.png`, `section-history-privacy.png`,
    `section-advanced-about.png` (expanded) — configured Cloud baseline,
    LLM collapsed
  - `section-output-llm-enabled.png` — LLM post-processing expanded
  - `section-transcription-local.png` — Local provider selected (local panel)
  - `section-transcription-unconfigured.png` — empty API key + setup card
  - `settings-page-collapsed-advanced.png` — 1280×900 page with Advanced
    collapsed (baseline state)
- Asserts all six section headings in the active locale, no horizontal overflow
  in the Settings body, Save button visible and fully inside the viewport
  (x/y/width/height), and that every PNG exists, is non-empty, and has a valid
  PNG signature. Native `<select>` popups, GTK folder picker, and overlay
  transparency are not covered by this spec.
- **Refreshing the checked-in PNGs:** this spec always captures and overwrites
  `research/ui-audit/snapshots/<locale>/*.png` (no `SNAPSHOT_UPDATE` flag
  needed). After an intentional Settings UI change, run the command above and
  commit the updated PNGs together with the UI change. For a regression check,
  run the same command and inspect `git diff --stat
  research/ui-audit/snapshots` / `git diff -- research/ui-audit/snapshots`:
  unexpected PNG changes are layout regressions. Run the spec twice to confirm
  the captured hashes are stable before committing.
- Determinism notes: keep the fixed viewport, locale seeding, reduced-motion
  CSS, and `settle()` double-rAF waits intact. The shared IPC harness lives in
  `e2e/helpers/tauriMock.ts`; `settingsMock.ts` only adds the snapshot fixtures.

## Container smoke gate

```bash
# 1) Validate the harness itself (Xvfb, PulseAudio null-sink, TTS fixture) —
#    no app checks, all app checks reported as SKIP. Fast and binary-free.
bash scripts/container-smoke.sh --infra-only

# 2) Full gate against a Linux voice binary (built from this tree or release):
bash scripts/container-smoke.sh --binary /path/to/voice
bash scripts/container-smoke.sh --version 0.2.2

# Debian/arm64 image example (Arch is the default linux/amd64 image):
VOXIS_PLATFORM=linux/arm64 bash scripts/container-smoke.sh --image debian:trixie --binary /path/to/voice
```

Options: `--binary PATH`, `--version VER`, `--image IMAGE` (default
`archlinux:latest`), `--out DIR` (default `research/ui-audit/container-smoke`),
`--fixture-wav PATH`, `--infra-only`, `--keep-container`. Env equivalents:
`VOXIS_BINARY`, `VOXIS_VERSION`, `VOXIS_IMAGE`, `VOXIS_OUT`,
`VOXIS_FIXTURE_WAV`, `VOXIS_PLATFORM`, `VOXIS_RELEASE_URL`.

The script prints `[PASS]/[FAIL]/[SKIP]` lines and a `PASS=.. FAIL=.. SKIP=..`
summary (non-zero exit on any FAIL). It cleans up the container on exit via a
trap.

### Covered by the script

- Infra: Xvfb 1280×900, session DBus, PulseAudio `module-null-sink` monitor
  carrying non-silent fixture audio, TTS WAV generated with `espeak-ng` (or
  mounted via `--fixture-wav`).
- No-device hotkey → single localized `Could not list audio devices` surface,
  Linux-aware copy (no "microphone permission" blame), tabs/no-reflow intact.
- Unconfigured hotkey → localized `missing_api_key` copy + `Open Settings` →
  Settings setup card (`Finish setup to start dictating`).
- Fresh launch provider mode matches `config.db.active_provider` (Cloud and
  Local scenarios), all six Settings sections, min-size clamp (400×300 request
  clamps to ≥860×600).
- `retention_limit=0` + 3 rows preserved across startup, normalized to `never`
  on Save; corrupt inert config (`backend=bogus`, `history_days=0`,
  `overlay_size=huge`, `typing_delay=9999`) still saves.
- Record via null-sink + fixture WAV: Recording Overlay mapped while holding
  the hotkey, hidden at idle and after error; cloud 401 shows localized copy
  without raw provider body.
- Auto-type own-window guard: Voxis focused → clipboard-only (`Auto-type
  skipped...` log, clipboard contains transcription, history row added).
- `history_enabled=false` → no history row despite successful transcription.
- Onboarding EN/RU (welcome + localized Skip; Skip is clicked in both locales
  and sets `first_run_completed=true`).
- `llm.api_key` placeholder/copy: enabling LLM post-processing shows
  `Required for LLM post-processing` + suggestions-fallback copy.
- VAD legacy `vad_enabled=true`/`vad_backend=none` reads as off; one toggle +
  Save writes `true/threshold` (no Silero model) or `true/silero` (seeded
  `silero-vad` installed model).
- Advanced/About: diagnostics export failure (target-file collision) +
  success (secret redacted), profile export empty-path/unwritable-path errors +
  success, update-check idle + offline localized error, Run onboarding again
  (keeps `api_key`, sets `first_run_completed=false`, opens onboarding).
- Local model import/verify/delete with a tiny offline fixture and in-app
  ConfirmDialog cancel/confirm; History entry delete, History Clear, Dictionary
  delete in-app confirm dialogs (Escape cancels, Tab+Return confirms).
- RU copy/pluralization for 1/2/5 history rows (`1 запись`, `2 записи`,
  `5 записей` + RU nav copy).
- Tray no-host non-fatal, single-instance handoff (second launch exits, one
  process stays), Esc quits when tray is unavailable, in-app Quit exits.

### Explicit SKIPs (matches `scripts/container-smoke.sh` exactly)

- **All app checks (`--infra-only`)** — harness validates container infra only;
  no voice binary is exercised, so every app check is reported as SKIP.
- **Local model Download install** — needs network + ~247 MB download;
  import/verify/delete are exercised offline with a valid tiny fixture.
- **Broken warm-engine** — requires a real warmed ASR engine; cold
  broken/status/delete paths are covered by unit/UI tests and the local model
  fixture path.
- **Update check checking/available/up-to-date** — deterministic offline
  container maps `api.github.com` to 127.0.0.1; idle + localized error are
  verified, positive states are covered by unit tests.
- **X button close/hide-or-quit** — Xvfb has no window manager/titlebar; Esc
  no-tray quit + `close_action` unit tests cover the decision; native X button
  is in the desktop manual sign-off.

Everything else the script checks is required: missing/not-found elements or
missing proof (e.g. transcription log before asserting `history_enabled=false`,
exact tray-unavailable log line, profile export, Run onboarding again, in-app
Quit) are reported as FAIL, not SKIP. Compositor/GTK items are verified only in
the manual sign-off below, not by the script.

### Verified in this environment

`bash -n scripts/container-smoke.sh` and `shellcheck` (docker
`koalaman/shellcheck:stable`) pass. `bash scripts/container-smoke.sh
--infra-only` was executed end-to-end in Docker (`archlinux:latest` under
`linux/amd64`): Xvfb + DBus, PulseAudio null-sink, TTS fixture WAV and monitor
capture check PASSed (see `research/ui-audit/container-smoke/run.log`). The
full app-check run requires a Linux `voice` binary built from this tree (or a
release download); it was not executed in the Task 16 environment because no
Linux binary was present and a full container Rust build was out of budget.

### Xvfb / software-GL caveats

- No compositor: transparent overlay windows may render as opaque/black, so
  overlay transparency and click-through hit-testing must be checked on a real
  composited desktop.
- No window manager: no titlebar/X button, no native window snapping, window
  focus is driven via `xdotool`; tray has no StatusNotifier/AppIndicator host,
  so the script exercises the no-tray Esc-quit path.
- WebKit runs with `WEBKIT_DISABLE_COMPOSITING_MODE=1 LIBGL_ALWAYS_SOFTWARE=1
  GDK_BACKEND=x11`.
- Fixture audio goes through a PulseAudio null-sink (`vsink` +
  `vsink.monitor`) mapped from ALSA `default` via `~/.asoundrc`; the monitor
  has high default latency, so the script uses low-latency playback/capture and
  holds recordings through the latency tail.
- OCR-driven interactions use Tesseract (`eng+rus`) on 2× upscaled root
  screenshots and are inherently approximate; failure branches save a
  screenshot + app log to the evidence directory where applicable.
- GTK native select popups / folder dialogs are OS-themed (documented caveat,
  custom combobox not implemented).

## Desktop-compositor manual sign-off checklist

Run on a real composited desktop (macOS, Windows, or a Linux Wayland/X11
compositor with a StatusNotifier host), not Xvfb. Save evidence under
`research/ui-audit/manual-signoff/` as `NN-<item>.png` + `notes.md` containing
date, OS/compositor, binary commit/version, and pass/fail per item.

- [ ] **Overlay transparency** — idle overlay is fully hidden; during
  Recording/Transcribing the pill background is genuinely translucent/blurred
  with no black rectangle or opaque frame, text/icon/color readable. Evidence:
  screenshot over a colorful window, plus `NN-overlay-recording.png`,
  `NN-overlay-transcribing.png`.
- [ ] **Click-through hit-testing** — while Recording/Transcribing, clicking on
  the overlay passes the click to the app underneath (test with a text
  field/button behind the overlay); no click is swallowed by the overlay
  surface. Theme preview remains interactive/draggable only while visible.
  Evidence: notes + before/after click result.
- [ ] **Drag grip** — open Settings → Overlay, preview the theme (or trigger
  Recording); the drag/resize grip exists only while the window is visible;
  dragging moves the overlay and persists custom position; resizing persists
  custom size; returning to idle hides the window again. Evidence:
  `NN-drag-grip.png` + resulting config values.
- [ ] **Folder picker Ctrl+L** — Settings → Transcription → Local → Choose
  folder…: the GTK dialog opens; Ctrl+L accepts a typed path; the previously
  empty list/disabled Open state still allows selecting a valid model folder
  (or the documented wont-fix workaround is confirmed: paste the folder path
  into the Import input). Evidence: `NN-folder-picker.png`.
- [ ] **Native select popup** — Settings selects (Language/Model/Position/
  Theme) open OS-themed popups with currently selected value highlighted and
  all options reachable by keyboard; documented caveat: native popups stay
  OS-themed (no custom combobox). Evidence: `NN-native-select.png`.
- [ ] **History-search blackout** — type into History search while the
  History page is open (WebKitGTK/X11): confirm no intermittent black/blank
  frame or lost focus; search results/counter update. Evidence:
  `NN-history-search.png` + notes on attempt count.
- [ ] **Margin-field black-frame repro** — Settings → Overlay → Margin (px):
  type/clear/enter values repeatedly and save; confirm no transient black
  frame / full-window repaint flash (WebKitGTK/X11), numeric validation inline
  still works, and invalid values block Save. Evidence: notes + screenshot
  sequence if reproducible.

**Evidence path:** `research/ui-audit/manual-signoff/` (create on first run;
keep screenshots and `notes.md` together). *Xvfb/software-GL caveat:* these
items are not valid under headless Xvfb — transparency/click-through depend on
the compositor, titlebar/X button on a window manager, and GTK dialogs/popups
on a real desktop session. Any item not observed on a composited desktop must
stay unchecked/unclaimed in the sign-off notes.
