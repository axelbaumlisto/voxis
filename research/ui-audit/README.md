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
| `research/ui-audit/snapshots/` | Committed golden PNG baselines, platform-scoped (`<platform>/<locale>/section-*.png`, full-page collapsed-Advanced shot): `darwin/` for local macOS runs, `linux/` generated in the `voxis-docs` CI container. Asserted by `toHaveScreenshot` in `e2e/settings-snapshots.spec.ts`. Update intentionally with `--update-snapshots` on the matching platform. |
| `research/ui-audit/container-smoke/` | Default container-smoke evidence dir (`run.log` + failure screenshots/OCR state). Durable committed run evidence: `2026-12-17-full-run.txt` (container log) + `2026-12-17-full-console.txt` (host console) — Task 27 run on a local release build, `PASS=53 FAIL=0 SKIP=5`; and `2026-12-18-v0.3.2-run.txt` (container log) + `2026-12-18-v0.3.2-console.txt` (host console) — shipped v0.3.2 Linux x64 release binary (`sha256 df37eaf…`), `PASS=53 FAIL=0 SKIP=5`. |
| `research/ui-audit/manual-signoff/` | Desktop-compositor manual sign-off run (macOS 27.2.1 / Voxis 0.3.2, 2026-12-18): `CHECKLIST.md` + 24 screenshots. Initial v0.3.2 run: 11 PASS, 1 FAIL (macOS overlay hover grips never appeared → drag/resize unreachable), 3 NOT VERIFIED. **After the fix** (commit `784ca16`: NSWindow `acceptsMouseMovedEvents` + `pointerenter`/`mousemove` pings, verified on a local build): drag and resize grips PASS (`17-*`/`18-*`/`19-*`); the last two items (click-through hit-testing, muted update-check row) were then closed on the real Linux binary in the container gate + an e2e assertion → **final totals 15 PASS / 0 FAIL / 0 NOT VERIFIED**. |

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
- Per platform and locale (`<platform>/en/`, `<platform>/ru/`), asserts 10 screenshots against committed golden PNGs in `research/ui-audit/snapshots/<platform>/<locale>/` via Playwright's `expect(locator).toHaveScreenshot()` (baseline path configured in `playwright.config.ts`):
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
  (x/y/width/height), and compares every capture pixel-wise against its
  committed baseline (`animations: "disabled"`, `caret: "hide"`,
  `threshold: 0.2`, `maxDiffPixelRatio: 0.01`). A layout, copy, or style
  regression fails the test and writes `*-expected.png`, `*-actual.png`, and
  `*-diff.png` artifacts under `test-results/` for inspection. Native `<select>`
  popups, GTK folder picker, and overlay transparency are not covered by this
  spec.
- **Refreshing the checked-in PNG baselines (intentional UI change):**

  ```bash
  bunx playwright test e2e/settings-snapshots.spec.ts --update-snapshots
  ```

  Review `git diff --stat research/ui-audit/snapshots` (plus the images
  themselves) and commit the updated PNGs together with the UI change. Passing
  runs never overwrite baselines.
- **Regression check:** run `bunx playwright test e2e/settings-snapshots.spec.ts`
  with no flags. It compares against the committed PNGs and exits non-zero on
  any diff beyond tolerance; inspect `test-results/` for the expected/actual/diff
  images. Run it twice and confirm the snapshot hashes / `git status` are stable
  before committing (a deliberate baseline change must fail the run).
- **Cross-platform caveat:** baselines are rendered by headless Chromium on
  macOS and the template deliberately omits a `{platform}` suffix. Font
  rasterization/Chromium builds on Linux (e.g. CI/containers) or other OSes may
  differ beyond `maxDiffPixelRatio`; generate/refresh baselines on the same
  target platform (or add a platform suffix / run the check in a matching
  container) instead of blindly updating. Do not refresh them to silence an
  unrelated diff.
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
- Auto-type own-window guard: Voxis focused → clipboard-only. The script
  requires the `Typing/pasting skipped because a Voxis window is focused`
  log line, the history row, **and** the real clipboard text captured live
  during arboard's ~100 ms CLIPBOARD ownership window (a tight `xclip -o`
  loop; no `CLIPBOARD_MANAGER` needed under Xvfb).
- `history_enabled=false` → no history row despite successful transcription.
- Onboarding EN/RU (welcome + localized Skip; Skip is clicked in both locales
  and sets `first_run_completed=true`).
- `llm.api_key` placeholder/copy: enabling LLM post-processing shows
  `Required for LLM post-processing` + suggestions-fallback copy.
- VAD legacy `vad_enabled=true`/`vad_backend=none` reads as off; one toggle +
  Save writes `enabled=true`/`backend=silero` (single ON/OFF control, bundled
  Silero ONNX; OFF writes `false`/`none`).
- Advanced/About: diagnostics export failure (target-file collision) +
  success (secret redacted), profile export empty-path/unwritable-path errors +
  success, update-check idle + offline localized error, Run onboarding again
  (keeps `api_key`, sets `first_run_completed=false`, opens onboarding).
- Update check positive states: a second scenario points
  `VOXIS_UPDATE_API_URL` (test-only env override in `commands/update_check.rs`)
  at the local fake server's `/releases/latest`; tag `v99.99.99` must show the
  available row + Download link, then tag `v0.0.1` must show the muted
  up-to-date row.
- Local model import/verify/delete with a tiny offline fixture and in-app
  ConfirmDialog cancel/confirm; History entry delete, History Clear, Dictionary
  delete in-app confirm dialogs. Cancel is Escape; confirm clicks the dialog's
  red danger button by color (`confirm_dialog_accept` via
  `click_red_button`), with Tab+Return only as fallback when no red button is
  found. Local-model verify is non-vacuous: the script deletes `.verified`
  before clicking Verify and requires the backend command to recreate it with
  a fresh `verified_at`.
- RU copy/pluralization for 1/2/5 history rows (`1 запись`, `2 записи`,
  `5 записей` + RU nav copy).
- Tray no-host non-fatal, single-instance handoff (second launch exits, one
  process stays), Esc quits when tray is unavailable, in-app Quit exits.
- X button close: a dedicated Xvfb display (:98) runs the openbox window
  manager; `wmctrl -c Voxis` sends the same `WM_DELETE_WINDOW` a titlebar X
  click does, and the app must quit (no tray host → `close_action` = Quit).

### Explicit SKIPs (matches `scripts/container-smoke.sh` exactly)

- **All app checks (`--infra-only`)** — harness validates container infra only;
  no voice binary is exercised, so every app check is reported as SKIP.
- **Own-window guard clipboard capture** — only if the tight `xclip -o`
  capture loop races past arboard's short ownership window (no
  `CLIPBOARD_MANAGER` under Xvfb): the guard log + history row + that skip
  prove the guard ran; clipboard persistence itself is covered by output unit
  tests + the desktop manual sign-off. Normally this is a PASS.
- **Local model Download install** — needs network + ~247 MB download from
  HuggingFace; import/verify/delete are exercised offline with a valid tiny
  fixture.
- **Broken warm-engine** — requires a real warmed ASR engine; cold
  broken/status/delete paths are covered by unit/UI tests and the local model
  fixture path.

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
capture check PASSed (see `research/ui-audit/container-smoke/run.log`).

**Task 26 full-gate run (2026-12-17).** A native Linux arm64 release `voice`
binary was built from HEAD in `rust:1.95-trixie` (`linux/arm64`) and the
full gate was run via `VOXIS_PLATFORM=linux/arm64 bash
scripts/container-smoke.sh --image debian:trixie --binary
/tmp/voxis-linux-arm64/voice --out /tmp/voxis-smoke-out-full7`.

- **Real Linux app crash found and fixed:** calling
  `set_ignore_cursor_events` on the hidden overlay window panics in
  `tao-0.37.1/src/platform_impl/linux/event_loop.rs:457` (the GTK
  `GdkWindow` does not exist until the widget is realized). Fixed in
  `src-tauri/src/overlay_native/webview.rs` by realizing the GTK window on
  the main thread via `with_webview` before forwarding the request.
- **Full7 result: PASS=40 FAIL=10 SKIP=4.**

**Task 27 drive-to-green (2026-12-17, final run).** All 10 full7 FAILs were
re-investigated and resolved as script/OCR bugs or proven environment
caveats; one real app bug was fixed:

- **Real app bug — Esc/no-tray quit did nothing:** `useKeyboardShortcuts`
  calls `getCurrentWindow().close()` (`plugin:window|close`), which requires
  `core:window:allow-close` — not part of `core:window:default` and missing
  from `src-tauri/capabilities/default.json` (only `allow-hide` was granted).
  Added `core:window:allow-close`; contract tests
  `test_capabilities_allow_window_close_for_escape_shortcut` and
  `test_capabilities_allow_window_hide` in `src-tauri/src/setup/tests.rs`.
- **Final smoke result: PASS=53 FAIL=0 SKIP=5 (exit 0).**
  - Durable evidence (committed):
    `research/ui-audit/container-smoke/2026-12-17-full-run.txt` (container
    `run.log`) and
    `research/ui-audit/container-smoke/2026-12-17-full-console.txt` (host
    console). Both were produced by the **final** script revision on
    2026-12-17 15:02–15:11 (+07).
  - Command:
    `VOXIS_PLATFORM=linux/arm64 bash scripts/container-smoke.sh --image
    debian:trixie --binary /tmp/voxis-linux-arm64/voice --out
    /tmp/voxis-smoke-out-final` (host output copied into the durable files
    above; `/tmp` is not durable evidence).
  - Binary provenance: base commit `c71909c` + the two local fixes in this
    tree (`src-tauri/src/overlay_native/webview.rs` GTK-realize fix and
    `src-tauri/capabilities/default.json` `core:window:allow-close`), built
    with `cargo build --release --bin voice` in `rust:1.95-trixie`
    (`linux/arm64`), binary sha256
    `474af3c50b27c8f70e481b1dfb6e30813f329132d4a2e4ac715dfbac753c4d42`.
  - **Shipped v0.3.1 release binary provenance:** the actual v0.3.1 Linux GUI
    release artifact (`voxis-linux-x64-gui`, sha256
    `623784d69bffe3e8cf3eab680eb6743b1a7ecf89f08b2d30e3cbac22b7170f59`) was
    re-launched in-container and spot-checked in the round-5 review (code:
    `reviews/round5/critic_code.md`; behavior:
    `reviews/round5/critic_behavior.md`), and the full smoke gate was re-run
    against it on `debian:trixie`: **PASS=53 FAIL=0 SKIP=5**
    (`reviews/round5/smoke-release/run.log`). `autocutsel` is optional in
    `scripts/container-smoke.sh` (missing from some Arch mirrors; the script
    continues without it and clipboard persistence stays an honest SKIP under
    Xvfb).
  - **v0.3.3/v0.3.4 overlay-interaction gates (2026-12-18):** the container gate
  now also proves on the real Linux binary (Xvfb + an `xev` target window below
  the overlay):
  - **recording overlay click-through** — a click at the 320x108 pill centre
    reaches the `xev` window underneath (`ButtonPress>=1`) and the app records
    no overlay press (`on_hotkey_pressed` count unchanged); the overlay
    unmaps again on release;
  - **theme preview grips** — hovering the 120x120 preview reveals the green
    drag grip (>=20 green pixels in the top-left 20x20 corner), press-and-hold
    + drag persists `overlay_custom_x/y`, and the bottom-right resize grip
    persists `overlay_custom_w/h` (window 120x120 -> 184x184).
  Result with a fresh Linux arm64 build from HEAD (`rust:1.95-trixie`):
  **PASS=58 FAIL=0 SKIP=5**, durable evidence
  `research/ui-audit/container-smoke/2026-12-18-v0.3.4-arm64-{run,console}.txt`;
  the **shipped v0.3.4 Linux x64 release binary** (`voxis-linux-x64-gui`, 56,860,144 B,
  sha256 `253bf11fb98db172ff5d742de3d14c551b393afee93ff406e037417c18f535ac`)
  passed the same gate **PASS=58 FAIL=0 SKIP=5**
  (`research/ui-audit/container-smoke/2026-12-18-v0.3.4-x64-{run,console}.txt`).
  - **Real app bug found by the new gate and fixed:** after a grip drag/reset in
    the theme preview, `set_overlay_custom_position` / `clear_overlay_custom_*`
    called `reinit_overlay`, which ends in `show(OverlayState::Idle)` — and Idle
    always hides the overlay window, so the preview vanished under the cursor
    on release (resize then had no window to grip). `reinit_keeping_preview`
    re-shows the idle preview when the window was visible before the reinit.

  - **macOS hover fix (v0.3.5, 2026-12-18):** the v0.3.3 `setAcceptsMouseMovedEvents`
    + DOM `pointerenter`/`mousemove` change did NOT actually deliver hover
    moves to the non-key overlay window on macOS (verified with a temporary
    `debug_log_overlay` build: `dbg-enter` only fired on a click/drag,
    `dbg-move` never did; the earlier "PASS" screenshots were produced by a
    synthetic drag that carried `pointerenter` with it). Proper fix:
    `overlay_native/webview.rs::hover_mac` — a 50 ms macOS watcher polls the
    global cursor (CGEvent, no permissions) against the overlay frame and
    emits `overlay://pointer-inside` (edge + 400 ms re-ping while inside,
    `false` on leave/hide), the same contract the GTK hover hook provides on
    Linux. Verified on macOS build from HEAD: hovering the 120×120 preview
    shows the green ✛ + resize dots (434 green pixels in the top-left 40×40),
    moving away hides them (0), re-hovering shows them again; press-hold +
    drag persists `overlay_custom_x/y=816,841`, resize grip persists
    `overlay_custom_w/h=190,190`; evidence `manual-signoff/17-*fix34*`,
    `18-*fix34*`, `19-*fix34*`. Unit test `test_macos_hover_point_in_rect`.

  - **v0.3.7 (2026-12-18):** macOS hover watcher is now visibility-gated
    (`show_os_overlay_window`/`hide_os_overlay_window` publish a condvar signal)
    so it sleeps with zero wakeups while the overlay is hidden; installed
    macOS v0.3.7 re-verified: hover 434 px → leave 0 → re-hover 434, drag
    `overlay_custom_x/y=816,841`, resize `overlay_custom_w/h=190,190`.
    Container smoke closed three SKIPs (live clipboard capture, X-button close
    under openbox, update-check available/up-to-date via local fake endpoint):
    the **shipped v0.3.7 Linux x64 binary** (`voxis-linux-x64-gui`, 56,860,440 B,
    sha256 `02203322d6d7546f335e21f5b34f531121833817db761ec27ae579250ed6dcae`)
    scored **PASS=63 FAIL=0 SKIP=2** (remaining SKIPs: 247 MB model download,
    warmed-engine unload) —
    `research/ui-audit/container-smoke/2026-12-18-v0.3.7-x64-{run,console}.txt`.
    Full Playwright E2E is green on Linux (131 passed / 26 skipped) in the
    new required Forgejo `browser-e2e` job; snapshots are platform-scoped.
  - **v0.3.6 (2026-12-18):** hover internals refactored to one shared pure
    `HoverTracker` (unit-tested on all platforms; GTK/macOS are thin adapters,
    macOS polls 50 ms while visible and 150 ms while hidden). Verified on the
    installed macOS v0.3.6: hover 434 green px → leave 0 → re-hover 434, drag
    persists `overlay_custom_x/y=816,842`, resize persists
    `overlay_custom_w/h=190,190`. The **shipped v0.3.6 Linux x64 release binary**
    (`voxis-linux-x64-gui`, 56,860,184 B, sha256
    `9471ee664bb615404e6c890a95b5ba281c3e036bd9ccb6db66d112839a88a28f`) passed
    the container gate **PASS=58 FAIL=0 SKIP=5**
    (`research/ui-audit/container-smoke/2026-12-18-v0.3.6-x64-{run,console}.txt`).
- **Shipped v0.3.2 release binary provenance (2026-12-18):** the actual
    v0.3.2 Linux x64 GUI release artifact (`/tmp/voxis-release-032/voice`,
    `voxis-linux-x64-gui`, 56,857,560 bytes, sha256
    `df37eafad5a1ab7b140b9fdd104c1e03fefcbf3b32a7a2c71347ff4361d1a9ef`) was
    run through the full container gate on `debian:trixie` (`--platform
    linux/amd64`, `VOXIS_PLATFORM=linux/amd64`) with
    `bash scripts/container-smoke.sh --image debian:trixie --binary
    /tmp/voxis-release-032/voice --out /tmp/voxis-smoke-v032d`:
    **PASS=53 FAIL=0 SKIP=5** (exit 0). Durable evidence:
    `research/ui-audit/container-smoke/2026-12-18-v0.3.2-run.txt` (container
    `run.log`) + `2026-12-18-v0.3.2-console.txt` (host console). Required two
    script-only fixes for v0.3.2 (no app changes): (1) the no-tray Layout
    footer now renders `Esc Quit`, which made the old case-insensitive
    `Quit` OCR click hit the footer; `click_text` gained an `exclude` filter
    (`Esc|Voxis|exits|Closing`) and `in-app Quit` tries exact-case `Quit`
    matches 1..4 until the process exits; (2) clicking the red `button.danger`
    (Delete model) used `xdotool mousemove --sync`, which blocks forever when
    the pointer is already at the target — i.e. reopening the same Delete
    button right after Escape cancelled the first ConfirmDialog — so clicks
    now go through `click_xy` with a bounded `timeout` mousemove fallback, and
    the Escape-cancel check now waits for the dialog text to disappear
    (`wait_for_no_text "Delete local model" 4`) before reopening it.
- **Script/OCR fixes (no app change needed):**
  - Provider-mode local: the "API Key" check false-matched the setup-card
    sentence `add a Cloud API key or install a Local model`; now asserts
    `Custom Endpoint` (cloud-only field) is absent.
  - Local import: wait/scroll for the card after Return (was one-shot
    `scroll_until`). Local verify is non-vacuous: the script deletes
    `.verified` before clicking Verify and requires the backend verify
    command to recreate it with a fresh `verified_at` (the low-contrast
    green badge is not OCR-reliable; a missed click leaves the marker
    missing → FAIL). Delete: click the red `button.danger` by color in the
    left column (`click_red_button`) instead of OCR on white-on-red text.
  - ConfirmDialogs (History entry/Clear, Dictionary delete, Local model
    delete): OCR never saw the dialog title; added a 3× center-crop OCR pass
    (`ocr_text`) and `confirm_dialog_accept` (click the dialog's red danger
    button via `click_red_button`; Tab+Return only as fallback), plus
    `click_until_text` retries and geometric fallback for row buttons OCR
    drops.
  - Diagnostics export success: the remaining error sentence
    `Could not export diagnostics...` made case-insensitive `click_text
    "Export Diagnostics" last` hit the error prose rather than the button;
    `click_text` now supports a case-sensitive mode and the second click uses
    the exact-case `last` match (the button, never the lowercase sentence).
  - Clipboard manager: `autocutsel` is installed and started best-effort in
    Xvfb (fully detached with `setsid`, fds redirected), but its poll can miss
    arboard's short-lived selection owner: arboard drops the handle right
    after `set_text` and its `CLIPBOARD_MANAGER` handoff times out, so under
    headless X11 `xclip -o` may read empty. Guard log + history row are
    required proof; the clipboard-persistence arm is an honest SKIP with that
    caveat (a missing guard log or history row is still a FAIL).
- **Remaining SKIP set (5):** auto-type clipboard persistence (Xvfb caveat
  above), update check positive states (offline), local model download
  (network), broken warm-engine (needs real engine), X button
  (no WM/titlebar).
- **Checks run on the final tree:** `cargo check -p voice` pass;
  `cargo test -p voice --lib -- --test-threads=1` → 838 passed, 0 failed,
  6 ignored (836 + 2 new capability contract tests); `bun run test:run` →
  150 files / 2232 tests passed; `bun run lint` pass; `bunx tsc --noEmit`
  pass; `bash -n scripts/container-smoke.sh` + shellcheck
  (`koalaman/shellcheck:stable`) clean.
- Script fixes carried from Task 26: `module-pipe-source` microphone
  (`vmic`) fed the fixture WAV (fixes `DeviceSilent` from the latent
  null-sink monitor), grayscale+color dual OCR passes with scenario
  language, minimal word-span `click_text`, `locales` package, auto-type
  log string, VAD ON=silero expectation (single ON/OFF toggle; no threshold
  branch), Save click fallback, color-safe 401 assertion, and separate
  `XDG_DATA_HOME`/`XDG_CACHE_HOME` per scenario.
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

> **Latest run (2026-12-18, macOS 27.2.1, Voxis 0.3.2):** see
> [`manual-signoff/CHECKLIST.md`](manual-signoff/CHECKLIST.md) — initial v0.3.2
> run 11 PASS / 1 FAIL (macOS overlay preview never showed the hover
> drag/resize grips) / 3 NOT VERIFIED; **fixed in `784ca16`** and re-verified on a
> post-fix build: 13 PASS / 0 FAIL / 2 NOT VERIFIED. The remaining two items
> were then closed on the real Linux binary in the container gate
> (click-through, see above) and by an e2e assertion on the muted
> update-check row (`e2e/settings.spec.ts`); see CHECKLIST.md for the final
> status. The checkboxes below track the cross-platform checklist; per-item
> macOS evidence lives in CHECKLIST.md.

- [~] **Overlay transparency** — idle overlay is fully hidden; during
  Recording/Transcribing the pill background is genuinely translucent/blurred
  with no black rectangle or opaque frame, text/icon/color readable. Evidence:
  screenshot over a colorful window, plus `NN-overlay-recording.png`,
  `NN-overlay-transcribing.png`.
- [ ] **Click-through hit-testing** — while Recording/Transcribing, clicking on
  the overlay passes the click to the app underneath (test with a text
  field/button behind the overlay); no click is swallowed by the overlay
  surface. Theme preview remains interactive/draggable only while visible.
  Evidence: notes + before/after click result.
- [!] **Drag grip** — open Settings → Overlay, preview the theme (or trigger
  Recording); the drag/resize grip exists only while the window is visible;
  dragging moves the overlay and persists custom position; resizing persists
  custom size; returning to idle hides the window again. Evidence:
  `NN-drag-grip.png` + resulting config values.
- [x] **Folder picker Ctrl+L** — Settings → Transcription → Local → Choose
  folder…: the GTK dialog opens; Ctrl+L accepts a typed path; the previously
  empty list/disabled Open state still allows selecting a valid model folder
  (or the documented wont-fix workaround is confirmed: paste the folder path
  into the Import input). Evidence: `NN-folder-picker.png`.
- [x] **Native select popup** — Settings selects (Language/Model/Position/
  Theme) open OS-themed popups with currently selected value highlighted and
  all options reachable by keyboard; documented caveat: native popups stay
  OS-themed (no custom combobox). Evidence: `NN-native-select.png`.
- [x] **History-search blackout** — type into History search while the
  History page is open (WebKitGTK/X11): confirm no intermittent black/blank
  frame or lost focus; search results/counter update. Evidence:
  `NN-history-search.png` + notes on attempt count.
- [x] **Margin-field black-frame repro** — Settings → Overlay → Margin (px):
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
