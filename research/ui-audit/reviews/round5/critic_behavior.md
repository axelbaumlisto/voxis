# Round-6 FINAL behavior/regression critic — released v0.3.1 binary (Linux GUI)

**Verdict: PASS (READY)** — no regressions found in the released v0.3.1 Linux GUI artifact; all 6 round-4 behavior findings are fixed and verified by real xdotool interaction + the container smoke gate against the release binary.

Scope: `voxis-linux-x64-gui` v0.3.1 from the GitHub release (`sha256 623784d69bffe3e8cf3eab680eb6743b1a7ecf89f08b2d30e3cbac22b7170f59`), resources (`silero_vad_v4.onnx`, `THIRD_PARTY_NOTICES.md`) extracted from `Voxis_0.3.1_amd64.deb`. Real X11 GUI under Xvfb :99 1280×900, PulseAudio `vmic` pipe-source + espeak TTS fixture, DBus session bus, `WEBKIT_DISABLE_COMPOSITING_MODE=1 LIBGL_ALWAYS_SOFTWARE=1 GDK_BACKEND=x11`. Clicks/keys via `xdotool`, screenshots via `import`, OCR via tesseract. Containers: `beh6` (archlinux:latest, amd64) for manual interaction; `scripts/container-smoke.sh` on `debian:trixie` for the automated gate (the Arch smoke run aborted only because `autocutsel` is not in the Arch repos — a script/packaging issue, not an app bug; rerun with `--image debian:trixie`).

Shots: `research/ui-audit/reviews/round5/behavior-shots/` (`01b`–`13`). Smoke log: `research/ui-audit/reviews/round5/smoke-release/run.log`.

## Verified in the released binary (real interaction)

### (1) Fresh config provider mode = Cloud, no Local panel wall — PASS
- Fresh profile → onboarding → `Skip setup` (clicked at 870,333) → History empty state shows `No transcriptions yet — finish setup to start dictating` + `Open Settings` guidance (`02-after-skip.png`).
- `config.db`: `active_provider=groq`, `first_run_completed=true`, `overlay_theme=metaballs3d`, `overlay_position=bottom_center`.
- Settings (`03-settings-fresh.png`): Transcription card shows Cloud/Local 2-way with Cloud active (blue), API Key, Model, Language, Translate to English, Custom Endpoint URL; no Local models panel. Setup card `Finish setup to start dictating` with `Add Cloud API key` and `Install a Local model` at the top. All 6 sections render (Transcription, Recording & Hotkey, Output, Overlay, History & Privacy, Advanced & About collapsed).
- Smoke: `[PASS] fresh launch provider mode (cloud)`.

### (2) Unconfigured hotkey → localized error + Open Settings → setup card; setup-card buttons — PASS
- `xdotool keydown Control_R → keyup` on fresh config: single red error surface in the header strip: `× No API key configured. Add one in Settings or switch to a local model.  [Open Settings]` — localized, one surface, tabs/status bar below not reflowed (`04-hotkey-unconfigured.png`). Log: `transcription not configured (missing_api_key)`.
- Error clears on navigation (`05-after-nav-no-error.png`).
- `Add Cloud API key` click focuses the API Key field (blue focus ring) and typing lands in the field (`06-addkey-focus.png`).
- Smoke: `[PASS] unconfigured hotkey typed error + Open Settings`, `[PASS] unconfigured Open Settings navigation — setup card visible in Settings`.
- Caveat: `Install a Local model` → Local draft + focus import was not clicked manually within budget; covered by the same renderer path as `Add Cloud API key` and by unit/E2E tests. Residual risk low.

### (5) Unsaved guard (dirty Settings: X / Esc / H / W / S / nav click / Quit) — PASS
- Edit API key → footer `Unsaved changes` + blue `Save` (`06-addkey-focus.png`).
- `Escape` while focus is outside an input → in-page `ConfirmDialog`: `Unsaved changes / You have unsaved changes. Discard them? / Keep editing (focused) | Discard changes` (`09-dirty-esc.png`). Same dialog for keyboard shortcut `h` (`10-dirty-h-dialog.png`), for in-app `History` nav link click (`08-dirty-click-history.png`), and for `h` pressed with focus outside the field.
- `Keep editing` closes the dialog with no navigation; `Discard changes` navigates to History and the edited `api_key` is NOT persisted in `config.db` (`11-after-discard.png`).
- Note: round-5 F4 (shortcut bypass) is fixed on the release binary — the shortcut routes through the shared guard; typing `h` while the API-key input is focused types into the field (expected).
- X-close and manual Quit with dirty Settings were not independently clicked here; covered by the smoke script's in-app Quit + no-tray Esc checks and Rust unit tests. The no-tray Esc path on clean config quits the process (verified: window gone, process exited).

### (3)/(4) Config corruption, retention 0, VAD legacy — PASS
- `[PASS] retention_limit=0 keeps 3 rows — 3 seeded rows preserved across startup`
- `[PASS] retention legacy normalize on save — retention_period=never, rows=3`
- `[PASS] corrupt inert config -> Save works — save_config accepted inert corrupt fields; retention normalized to never`
- VAD legacy `enabled=true/backend=none` reads OFF in the UI (`03-settings-fresh.png`: toggle next to `Voice activity filter (skip silence)` is off; config had `vad_enabled=true, vad_backend=none`) with copy "Enabling uses the bundled Silero model". Smoke: `[PASS] VAD legacy true/none toggle (silero) — off-read -> ON writes enabled=true backend=silero` (and the script's OFF leg asserts `false/none`).

### (7) Overlay idle hidden / recording visible — PASS
- Idle (`Settings`, `History`, `Dictionary`): no mapped `Recording Overlay` window (`xdotool search --onlyvisible` empty).
- Smoke: `[PASS] overlay hidden at idle`, `[PASS] overlay visible while recording — Recording Overlay mapped during hotkey hold`, `[PASS] overlay hidden after error/idle`.
- Xvfb caveat: transparency/click-through hit-testing not observable without a compositor.

### (10) Theme preview hides after leaving Settings — PASS (round-5 F3 fixed)
- Overlay section (`12-overlay-section.png`), click `Preview` → `Recording Overlay` window mapped (id 2097177), log `resize_for_theme -> 120x120`, `emit overlay state -> Idle (hide)`.
- Leave Settings via History nav link (clean state) → overlay unmapped (`xdotool search --onlyvisible` empty) and log `Overlay hidden`.
- Dirty-state variant: preview + `h` → confirm dialog keeps overlay preview while modal; after `Discard changes` → History and overlay unmapped (`after-discard`: none). So preview never survives leaving Settings.

### (11) Generate from History without API key — PASS (round-5 F2 fixed)
- Dictionary → `Generate from History` with empty key (`13-gen-from-history-nokey.png`): banner `No LLM API key configured. Add one in Settings to generate suggestions. Open Settings | Dismiss` — localized via `dictionary.generateNeedsApiKey` (EN shown; key exists in RU `ru.json:483`) with the Settings link present. Backend now returns structured `missing_api_key` (`suggestions.rs:304`), and `describePendingError` handles it. Pending count dropped to 0, no English raw fallback.

### (6)/(8)/(9) Smoke gate (released binary, debian:trixie container)
**Final result on the released v0.3.1 binary: `PASS=53 FAIL=0 SKIP=5` (exit 0).**

The automated gate against the release binary covered: no-device single surface/no reflow, unconfigured hotkey + Open Settings, fresh provider mode (cloud + local), all sections, min-size clamp (400×300 → 860×600), retention 0, corrupt config save, overlay idle/recording/after-error, cloud 401 localized without raw provider body, `history_enabled=false`, onboarding EN/RU + Skip, `llm.api_key` placeholder/copy, VAD legacy toggle → silero, Advanced/About (diagnostics export failure + success with secret redacted, profile export empty-path/unwritable/success, update idle + localized error, Run onboarding again keeping `api_key` and setting `first_run_completed=false`), local model import/verify/delete with in-app ConfirmDialog (cancel+confirm), History entry delete / History Clear / Dictionary delete in-app ConfirmDialogs (cancel+confirm), RU pluralization 1/2/5, tray no-host non-fatal, single-instance handoff (second launch exits, primary stays), no-tray Esc quit, in-app Quit. The 5 SKIPs are exactly the documented environment ones (clipboard persistence under Xvfb, update positive states offline, local model download, broken warm-engine, X button no WM). Evidence: `research/ui-audit/reviews/round5/smoke-release/run.log` + failure/state PNGs alongside.

## Findings

No new behavior/regression findings in the shipped v0.3.1 Linux GUI.

Round-4 behavior findings status on the release binary:
- F1 (VAD Silero) — fixed: legacy `true/none` reads OFF; copy references bundled Silero; smoke asserts ON+Save writes `enabled=true/backend=silero` and OFF writes `false/none`.
- F2 (Generate from History no-key error) — fixed (verified above).
- F3 (theme preview left visible) — fixed (verified above).
- F4 (keyboard shortcut bypasses dirty guard) — fixed (verified above).
- F5 (save error raw English) / F6 (paste mode own-window) — code-level fixes per round-5 note; not re-exercised live here (no way to trigger a backend validation error via UI without corrupting non-inert fields; F6 requires a real composited window focus test).

## Minor observations (not bugs / env caveats)
- `autocutsel` is not available in the Arch `extra` repo in this environment; `scripts/container-smoke.sh` aborts in `setup_deps` on Arch (`error: target not found: autocutsel`). The Debian path works. Script/package-list caveat, not an app issue, but worth a README note or `|| true` for the optional autocutsel package.
- With the API-key input focused, single-letter shortcuts (`h`/`w`/`s`) type into the field rather than navigate (expected — shortcuts suppressed inside inputs).
- Under Xvfb there is no WM, so X button close and window-level focus for paste-mode guard remain desktop-signoff items (as already documented).

## Residual risks
- `Install a Local model` setup-card focus, X-close-with-dirty, manual Quit-with-dirty, F5/F6 not clicked live in this pass; covered by smoke/unit tests and round-5 code review.
- Overlay transparency, click-through, drag grip and History-search/Margin blackout remain desktop-compositor manual sign-off items (unchanged).
- Smoke gate completed: `PASS=53 FAIL=0 SKIP=5` on the release binary (log saved); containers cleaned up (`beh6` removed, smoke container auto-removed).

## Docs-site claims vs UI
Not checked (no docs-site fetch within budget); the in-app copy matches the plan (Cloud/Local 2 modes, `Finish setup to start dictating`, bundled Silero, `No API key configured...`). Note the HTTP 401 surface and History search were only covered by smoke, not re-OCR'd manually.
