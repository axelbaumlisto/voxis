# Area C — End-to-end dictation UX, local models flows, error states, cross-cutting UI/a11y audit

Date: 2026-12-16 (UTC)
Auditor: UI/UX auditor C
Container: `archlinux:latest` pulled `--platform linux/amd64` (x86_64 under OrbStack Rosetta)
Host: macOS arm64, OrbStack Docker 29.8.2, OrbStack kernel `7.2.12-orbstack-00394-gbecdd6130068`
Artifact under test: published GitHub release `voxis-linux-x64-gui`
(`56,753,888` bytes, SHA-256 `2d5e0579dc8ddcef11a36faec9ca0203608e02325883176076ddadfb5743cfdc`;
`/opt/voxis --version` → `voxis 0.2.2`). Resources (`silero_vad_v4.onnx`,
`THIRD_PARTY_NOTICES.md`) extracted from `Voxis_0.2.2_amd64.deb`
(SHA-256 `44dbf63f0b6509075f8ef30775e644f8fbb33bf7de6448a8915deffb0a6cf8d8`) to
`/usr/lib/Voxis/resources/`.

Stack on Arch (newer WebKitGTK than the Debian/trixie runs):
- `webkit2gtk-4.1 2.54.5-1`, `gtk3 1:3.24.52-2`, `glib2 2.90.2-1`, `libsoup3 3.8.2-1`
- `pulseaudio 17.0+r134+g77d25a1e6-2`, `tesseract 5.5.5-1`, `ttf-dejavu`
- Display: `Xvfb :99 -screen 0 1280x900x24` (no X compositor / no window manager)
- Env: `DISPLAY=:99 WEBKIT_DISABLE_COMPOSITING_MODE=1 LIBGL_ALWAYS_SOFTWARE=1
  GDK_BACKEND=x11 XDG_CONFIG_HOME=/root/.config XDG_RUNTIME_DIR=/tmp/runtime-root`
- Audio: PulseAudio `module-null-sink` (`null_sink`), default source `null_sink.monitor`,
  `~/.asoundrc` maps ALSA `default` → `type pulse` (same working method as
  `research/local-asr/real-device-container-report.md`, no `/dev/snd` needed).
  RMS check while playing `/audio/tts/01.wav`: `rms 0.1009 peak 0.5399`.
- Model: `~/.config/voxis/models/gigaam-v4-rnnt-int8/` staged from
  `/models/gigaam` (`encoder.int8.onnx`, `decoder.onnx`, `joiner.onnx`, `tokens.txt`)
  plus `manifest.json` copied from entry 0 of `research/local-asr/catalog.json`.
- Repo source was NOT modified. All outputs are only under
  `research/ui-audit/area-c/`.

## Verdict

**Real Linux v0.2.2 dictation works end-to-end on Arch with GigaAM int8**
(local, no VAD): both TTS fixtures produced exact history rows
`«Привет, это тест диктовки на русском языке.»` (01.wav) and
`«Сегодня пятница, 26 ноября 2026 года.»` (02.wav), and model switching
(catalog GigaAM → imported model) also transcribed correctly.

However the audit found **17 UI/UX issues**, several high-impact and
release-blocking for a polished Linux UX: onboarding names the wrong default
hotkey, error banners are unreadable and collide in the header, the recording
overlay is an almost invisible blue bar that is also visible while idle, stale
errors hide live recording/transcribing state, and local-model error paths leak
raw backend/path text.

Severity counts: **High 3 · Medium 7 · Low 7**.

## Coverage performed

- Fresh-profile onboarding (Mic → Hotkey → Try it), test microphone button.
- Main empty History, Settings top/scroll states (two-column layout, shortcut
  bindings, cloud fields, local models panel, VAD, LLM, Overlay sections).
- Local models panel: installed/active/verified, verify checking → success,
  verify failure on missing file, broken model state, inline delete confirm
  (cancel and confirm), switch active model to imported model, imported model
  card, import success, import bad-folder / http URL / unreachable https URL /
  duplicate catalog id errors, import progress indicator, Check catalog updates.
- Real dictation attempts (hotkey `Control_R` hold + `paplay /audio/tts/01.wav`
  and `02.wav` through `null_sink`):
  - Local GigaAM active → success (history + auto-type observed)
  - Local broken model (cold) → error state
  - Local broken model (warm engine) → silently succeeded
  - Local selected, no installed model → error state + banner
  - Cloud with empty API key → error state
  - Cloud with invalid API key (`sk-invalid-test`) → real Groq HTTP 401 error
- Recording/transcribing status bar and overlay window screenshots; overlay
  window captured separately (`xdotool search --name "Recording Overlay"`).
- Cross-cutting visual/a11y review: colors/contrast computation, font sizes,
  target sizes, clipping, scrolling, missing glyphs (none observed; DejaVu
  Sans Mono fallback renders Cyrillic, checkmarks, bullets, circles).

## Findings

### 1. [High] Onboarding tells users to hold AltGr (right Alt), but the default hotkey is Right Ctrl
- Screenshots: `screenshots/02-onboarding-hotkey-altgr.png`,
  `screenshots/03-onboarding-step3-altgr.png`, `screenshots/04-main-ready.png`,
  `screenshots/05-settings-top-save-clipped.png`
- Repro: fresh config (`~/.config/voxis` without `config.db`), launch app → onboarding
  Step 2 says “By default you hold AltGr (right Alt) to record” and Step 3 repeats
  “Hold AltGr in any text field…”. Meanwhile the app log says
  `Hotkey listener started: ctrl_r`, the saved config is `hotkey|ctrl_r`,
  the main status bar says `Press Ctrl (Right) to record`, and Settings → Hotkey
  shows `Right Ctrl`. Holding `Control_R` with audio recorded and transcribed
  successfully; following the onboarding instruction would not trigger dictation.
- Expected: onboarding copy must use the real default binding (Right Ctrl) or a
  single source of truth for the hotkey label. (Screenshots/status/settings use
  `formatHotkey`; onboarding hardcodes "AltGr".)

### 2. [High] Error text in the header is unreadable, collides with the app title/clock, and long errors break the layout
- Screenshots: `screenshots/19-broken-model-dictation-error.png`,
  `screenshots/20-cloud-invalid-key-error.png`,
  `screenshots/15-broken-model-state.png` (post-error header),
  `screenshots/18-local-no-model-dictation-error.png`
- Repro: any transcription error whose message is longer than ~40 chars
  (e.g. broken model missing `tokens.txt`, cloud invalid key). The header renders
  the error again in `.header-error` with `color: var(--error)` (#ff0000) on the
  blue `.header` background (#1e90ff) — measured contrast **1.24:1**. For long
  errors the title `Voxis` and the error run together with no gap
  (`VoxisTranscription failed: ...`), the error text is clipped by the clock,
  and the status bar wraps to two lines, growing the header/status area and
  shifting the whole page down.
- Expected: single, readable error surface; contrast ≥ 4.5:1; truncate with
  ellipsis/tooltip without overlapping title/time; do not let the status bar
  reflow the page (or cap lines).

### 3. [High] Recording overlay is effectively invisible, has no pill/state affordance, and is mapped/visible while idle
- Screenshots: `screenshots/27-overlay-idle.png`,
  `screenshots/25-overlay-recording.png`, `screenshots/26-overlay-transcribing.png`,
  plus root captures `screenshots/01-onboarding-mic.png` (bottom-left strip),
  `screenshots/04-main-ready.png`, `screenshots/23-recording-normal.png`
- Evidence: the “Recording Overlay” X11 window is `320x108` at `+30+762` with
  `Map State: IsViewable` while the app is idle/Ready (including on onboarding).
  Its content is only a ~2 px-tall blue bar strip (Default theme `bars` renderer,
  16 bars), visible at bottom-left of every page; during recording and
  transcribing only the tiny bar heights change, with the same blue gradient
  and no pill/orb background, no colour change for recording vs transcribing,
  and no readable text. Onboarding promises “The pill overlay shows recording
  state” / “You’ll see the pill overlay glow while recording”, and Settings says
  “Show the on-screen indicator (the animated pill) while recording”.
- Caveat: Xvfb has no compositor, so transparent-window compositing is not
  representative; however the DOM itself only renders the blue bars and the
  window is explicitly `IsViewable` at idle, so the missing pill/visibility
  problem is not purely a compositor artefact.

### 4. [Medium] Stale error overrides live Recording/Transcribing status and persists across provider/model changes
- Screenshots: `screenshots/22-recording-stale-error-status.png` (recording,
  status bar still red error + `!!` while spectrum bars are red/recording),
  `screenshots/04-main-ready.png` / d1/l1 (cloud error still shown after switching
  to Local), n1/n2 (old broken-model error still shown after clicking Local and
  during the next recording), `screenshots/18-local-no-model-dictation-error.png`
- Repro: (a) cloud empty API key → error; switch transcription source to Local
  and save → error remains; (b) trigger recording → status bar still shows the old
  error instead of `● REC Recording... Release Ctrl (Right) to stop`; (c) after
  a new error occurs during a recording, status stays error for the whole
  transcribing phase. Code reference: `src/lib/status.ts` `getStatusClass` /
  `getStatusText` return `error` before checking `state`.
- Expected: active recording/transcribing state must take visual precedence over
  a previous error; clear errors on provider/model change or at recording start.

### 5. [Medium] Raw internal error strings are shown to users (duplicated prefixes, absolute paths, double “!”)
- Screenshots: `screenshots/19-broken-model-dictation-error.png`,
  `screenshots/18-local-no-model-dictation-error.png`,
  `screenshots/20-cloud-invalid-key-error.png`,
  `screenshots/28-history-error-cards.png`
- Evidence:
  - `!! Transcription failed: Local engine error: local engine error: missing
    model file: /root/.config/voxis/models/gigaam-v4-rnnt-int8/tokens.txt`
    (duplicated "local engine error:", raw absolute path, icon `!` + text `! ` = `!!`).
  - `Failed to create transcription client: Local model not installed: gigaam-v4-rnnt-int8`
    (jargon, no actionable “Download/Choose model” guidance).
  - Cloud 401: `Transcription failed: API error: Invalid API Key` (raw provider
    wording, repeated in header and status bar).
  - Broken card reason is raw/unlocalized: `missing file 'tokens.txt'`.
  - History page keeps the two failed entries as big red cards before the
    transcriptions, consuming most of the list viewport.
- Expected: localized, user-actionable messages mapped from error codes (like
  the local-model import errors already do), one error surface, no filesystem
  paths.

### 6. [Medium] “Check catalog updates” always fails with a network-blaming error in v0.2.2 (remote catalog unconfigured)
- Screenshot: `screenshots/31-catalog-check-error.png`
- Repro: Settings → Local models → **Check catalog updates**. Online (container
  could reach `api.groq.com` and returned HTTP 401; import HTTPS error path also
  reached the network), the UI shows:
  `Could not check catalog updates: Could not fetch the remote catalog. Check
  your internet connection and try again.`
- Root cause in repo (read-only inspection): `crates/voxis-core/src/config/consts.rs`
  defines `REMOTE_CATALOG_URL = ""` and `REMOTE_CATALOG_SHA256 = ""`; the backend
  returns `CatalogError::NotConfigured` (`catalog_unavailable`), whose UI copy
  tells users to check their internet connection. Either pin a real URL or hide
  the button / show “not configured in this build”.

### 7. [Medium] Broken model stays usable with a warm engine while UI says “no installed local model is active”; list is stale until Verify/restart
- Screenshots: `screenshots/35-broken-warm-recording.png` (recording in broken
  state), `screenshots/15-broken-model-state.png` (fresh restart Broken state),
  `screenshots/16-verify-failed-broken.png` (after clicking Verify),
  `screenshots/19-broken-model-dictation-error.png` (cold restart error),
  b1/b3/b5/b2 raw captures
- Repro: with a working local GigaAM installed and used once (engine cached in
  process), remove `tokens.txt` from the model dir while the app is running.
  Navigate History → Settings: the card still shows Installed + Verified ✓
  (list not revalidated on remount). Click Verify: card flips to Broken
  (`missing file 'tokens.txt'`), banner appears (“Local transcription is
  selected, but no installed local model is active…”), Select/Verify disappear
  and On disk shows 0.0 MB. Trigger a dictation anyway: **it still transcribes
  successfully** (`[PERF] Transcription API: 183ms, text: "Привет, это тест
  диктовки на русском языке."`) and writes a history row, because the cached
  engine is reused. After app restart the same broken state correctly fails
  with the missing-tokens error.
- Expected: either invalidate/re-verify the cached engine before use, or keep
  status/behaviour consistent; refresh model status when Settings regains
  focus/opens.

### 8. [Medium] Shortcut bindings table is squeezed into a narrow column and wraps into unreadable fragments
- Screenshot: `screenshots/06-settings-shortcut-bindings-cramped.png`
- Repro: Settings scrolled to Recording → Shortcut bindings (900×700 default
  window). The Action column is ~100 px wide: “Transcribe + LLM post-process”
  wraps over 4 lines (`Transcribe + / LLM post- / process`), its description
  becomes one or two words per line (`Record, / transcribe, / then run the / LLM
  on the / result using / the active / prompt`), and `Default: alt_r` sits
  tight under the combo input next to `Reset`.
- Expected: give the action/description column sufficient width (flex-basis /
  full-width rows on narrow layouts), keep name/description/combo on a grid,
  or stack rows below a width breakpoint.

### 9. [Medium] Re-importing a model whose manifest id matches a catalog id fails with a misleading “already exists” error after deletion
- Screenshot: `screenshots/14-import-id-taken-misleading.png`
- Repro: delete the installed catalog GigaAM model (card shows Not installed;
  `~/.config/voxis/models/` is empty), then import a local folder containing
  the same files and `manifest.json` with `id: gigaam-v4-rnnt-int8`. UI shows
  red error: `A model with this id already exists. Rename the folder or use a
  different id.` even though no folder/model is installed. Importing an
  identical folder with id `gigaam-test-import` succeeds
  (`screenshots/32-imported-model-card.png`).
- Expected: either allow importing a catalog-id model as the installed copy
  (replacing/restoring the not-installed catalog entry), or state that the id
  is reserved by the built-in catalog (not “already exists”).

### 10. [Medium] Accessibility: contrast failures and small targets/text
- Evidence / measurements (computed from `src/styles/index.css` tokens):
  - Header error `#ff0000` on header accent `#1e90ff`: **1.24:1** (fails AA
    massively; also visually illegible in `screenshots/20-cloud-invalid-key-error.png`).
  - Status bar error/recording: white `#fff` on `#ff0000`: **4.0:1** (fails AA
    4.5:1 for normal 14 px text; `screenshots/22-recording-stale-error-status.png`,
    `screenshots/23-recording-normal.png`).
  - Inline error red `#ff0000` on card surface `#1c1c1c`: **4.26:1** (fails AA
    normal text; `screenshots/15-broken-model-state.png`,
    `screenshots/10-import-bad-folder.png`, `screenshots/31-catalog-check-error.png`).
  - Passing: `--fg-muted #9a9a9a` on `#0c0c0c` 6.95:1, on `#1c1c1c` 6.06:1;
    accent text 6.04:1; primary/black buttons 6.49:1; warning 9.91:1.
  - Small text: 11 px metadata/languages/error-adjacent labels and 12 px footer;
    custom scrollbar ~8 px wide; buttons ~28–31 px tall; checkbox ~20 px;
    toggle 32×16 px. Arch/DejaVu Mono renders them legibly but dense.
- Expected: use a lighter red or dark text on error surfaces meeting 4.5:1
  (e.g. white on #d32f2f ~5.4:1 or black on #ff0000 5.25:1), fix header error
  color (dark text on accent or move error out of header), and slightly larger
  scrollbar/toggles/targets.

### 11. [Low] Import progress indicator wording/state is wrong for local folder imports
- Screenshot: `screenshots/13-import-progress-indicator.png`
- Repro: import a local folder (e.g. `/tmp/gigaam-alt`). A global progress bar
  appears above the tabs reading **“Downloading Importing model 0%”** with a
  bare `Cancel` button, even though the operation is a local copy (no download)
  and already completed quickly. Button also changes to `Importing...`.
- Expected: “Importing model…” (no percentage/Downloading) for local folder
  imports; separate wording for URL imports.

### 12. [Low] Settings Save button is clipped by the scrollbar rail and scrolls out of view
- Screenshots: `screenshots/05-settings-top-save-clipped.png`,
  `screenshots/31-catalog-check-error.png`
- Repro: open Settings at 900×700. The `Save` button sits at the top-right of
  the scrollable content; its right border is overlapped by the 8 px vertical
  scrollbar, and scrolling down to edit Local models/Overlay/LLM hides Save and
  the language/environment selector completely (no sticky header, no visible
  unsaved-changes indicator).
- Expected: reserve scrollbar gutter/padding so controls are not under the
  scrollbar; make Save sticky or show unsaved state in the footer.

### 13. [Low] Two-column layout stretches cards to the taller column, creating large empty areas and needless scrolling
- Screenshots: `screenshots/06-settings-shortcut-bindings-cramped.png` (empty
  left card rectangle), `screenshots/33-cloud-api-key-fields.png`,
  `screenshots/28-history-error-cards.png` context; earlier raw `12/14/15`.
- Repro: scroll through Settings. The left “Provider” card stretches to the
  height of the much taller right “Recording” card, leaving a ~150–400 px blank
  dark rectangle above the next left card (“Output”), and the page becomes very
  long.
- Expected: `align-items: start` (or masonry-like independent columns) so cards
  hug content.

### 14. [Low] Import model input is too narrow — placeholder and URLs are truncated
- Screenshots: `screenshots/06-settings-shortcut-bindings-cramped.png`,
  `screenshots/10-import-bad-folder.png`, `screenshots/33-cloud-api-key-fields.png`
- Repro: Settings → Import model row at 900 px width. The input is ~160 px
  wide: placeholder reads `Folder path or htt` (clipped), and long paths/URLs
  scroll without an ellipsis, so users cannot see the full value they entered.
- Expected: let the input flex to fill available row width (with Choose
  folder/Import wrapping below on narrow widths).

### 15. [Low] Broken model reports “On disk: 0.0 MB” while its files still occupy ~247 MB
- Screenshots: `screenshots/15-broken-model-state.png`,
  `screenshots/16-verify-failed-broken.png`,
  `screenshots/18-local-no-model-dictation-error.png`
- Repro: remove `tokens.txt` (or otherwise break an installed model) then
  refresh/Verify. Card shows Broken, but disk usage drops from `247.4 MB` to
  `0.0 MB` even though `encoder.int8.onnx` etc. remain on disk.
- Expected: count broken model directories’ actual file sizes in “On disk” (or
  label it “installed (verified) models”).

### 16. [Low] History polish: pluralization, time format, and error cards dominate the list
- Screenshots: `screenshots/29-history-1entries.png`,
  `screenshots/28-history-error-cards.png`
- Evidence: with one entry the subtitle says `View your past transcriptions
  (1 entries)`; entry timestamps are 12-hour locale (`1:08:43 PM`, `1:21:56 PM`)
  while the app header clock is 24-hour (`13:09:09`); two failed-audio error
  cards push the actual transcriptions below the fold (History list inner
  scroll).
- Expected: proper singular/plural, consistently formatted timestamps, and
  compact collapsible failed-audio cards.

### 17. [Low / unconfirmed] Auto-type while Voxis itself is focused does not insert text and can scroll/jump the Settings page
- Screenshot: `screenshots/34-autotype-scrolled-settings.png`
- Observation: during the 13:08 local dictation, Voxis Settings was the focused
  window and `auto_type=true`. The transcription was recorded in history and
  History updated, but the text appeared nowhere in Settings; the Settings page
  jumped from the top to the LLM-prompts section (and a “Delete this prompt”
  tooltip was visible over a button at the old pointer position). A later run
  with `02.wav` did not reproduce the scroll jump. Likely Space/typed key events
  (enigo types via XTEST remapped keycodes) reaching the page body scroll
  container / global shortcuts.
- Expected: either type into the focused editable field, or if focus is not an
  editable target, avoid scrolling/activating Voxis’s own UI during auto-type
  (e.g. blur/blocks handled by app while injecting). Worth a focused repro run.

## Things that worked well (positive notes)

- Real local GigaAM transcription on Arch WebKitGTK 2.54.5: exact Russian
  results for 01.wav and 02.wav; first load ~1.1–1.4 s, cached ~183 ms.
- Local model switching via **Select** persists `local_backend` immediately
  (`gigaam-test-import`) and transcodes with the newly selected model; imported
  model shows the `Imported` label and Verified badge.
- Delete inline confirmation (“Delete local model "…"? Yes, delete / No”)
  works, requires no modal, and switches provider back to Cloud when deleting
  the active model.
- Verify: transient `Checking…` state, persistent `.verified` badge, and
  failure feedback `Verification failed: A model file is missing…` plus raw
  broken reason.
- Import error feedback for empty/bad folder (`This model layout is not
  supported…`), insecure URL (`Only https:// URLs are allowed.`), unreachable
  HTTPS (`Could not download the model. Check your internet connection…`) is
  shown inline in red under the input, localized.
- Cloud invalid API key correctly surfaced Groq’s `API error: Invalid API Key`
  and saved failed audio (`failed_audio/003`); Cloud valid-looking UI fields
  exist (API key masked with Show, Model select, Custom Endpoint URL).
- Status bar recording/transcribing presentation is clear when no stale error
  is present (`● REC Recording... Release Ctrl (Right) to stop` red,
  `◐ Transcribing... Please wait` amber, matching red/green spectrum).
- No missing icons/glyphs (✓, ●, ◐, ○, arrows, Cyrillic all render with DejaVu
  Sans Mono fallback; font stack names JetBrains/Fira/etc. are not installed but
  monospace fallback is coherent).
- Admin/technical: release binary launches under Xvfb+dbus with PulseAudio null
  sink; `libayatana-appindicator` deprecation warning only; tray window created.

## Screenshot index (descriptive copies; raw names also remain in `screenshots/`)

| File | Shows |
|---|---|
| `01-onboarding-mic.png` | Fresh onboarding Step 1 (+ idle overlay bar at bottom-left) |
| `02-onboarding-hotkey-altgr.png` | Step 2 copy claiming AltGr default |
| `03-onboarding-step3-altgr.png` | Step 3 repeating AltGr instruction |
| `04-main-ready.png` | Main History empty, status `Press Ctrl (Right)`, overlay bar |
| `05-settings-top-save-clipped.png` | Settings top, Save under scrollbar, Local models installed+verified |
| `06-settings-shortcut-bindings-cramped.png` | Shortcut bindings squeezed; Import row narrow; empty stretched card |
| `07-local-installed-verified.png` | GigaAM Installed ✓ + Active/Verify/Delete |
| `08-local-verify-checking.png` | Verify in `Checking…` state |
| `09-local-delete-confirm.png` | Inline delete confirmation |
| `10-import-bad-folder.png` | Import bad folder error |
| `11-import-http-url.png` | Import http URL error |
| `12-import-url-unreachable.png` | Import https unreachable error |
| `13-import-progress-indicator.png` | “Downloading Importing model 0%” indicator |
| `14-import-id-taken-misleading.png` | Catalog-id re-import fails as “already exists” |
| `15-broken-model-state.png` | Broken model card + banner + Disk 0.0 MB |
| `16-verify-failed-broken.png` | Verify failure inline error |
| `17-local-no-model-banner.png` | Local selected, no installed model banner |
| `18-local-no-model-dictation-error.png` | No-model dictation error status/header |
| `19-broken-model-dictation-error.png` | Cold broken-model error; header overlap + 2-line status |
| `20-cloud-invalid-key-error.png` | Cloud 401 invalid key error (header red-on-blue) |
| `21-cloud-transcribing.png` | Transcribing status (amber) + green spectrum |
| `22-recording-stale-error-status.png` | Recording but stale error shown in status bar |
| `23-recording-normal.png` | Normal recording status (red) |
| `24-transcribing-normal.png` | Normal transcribing status (amber) |
| `25-overlay-recording.png` | Overlay window content during recording (tiny blue bars) |
| `26-overlay-transcribing.png` | Overlay window content during transcribing |
| `27-overlay-idle.png` | Overlay window content at idle (visible blue bar line) |
| `28-history-error-cards.png` | History with failed-audio error cards + transcriptions |
| `29-history-1entries.png` | `(1 entries)` pluralization bug |
| `30-dictionary.png` | Dictionary page |
| `31-catalog-check-error.png` | Check catalog updates error (unconfigured catalog) |
| `32-imported-model-card.png` | Imported model card (Verified ✓, Imported) |
| `33-cloud-api-key-fields.png` | Cloud Provider/API Key/Model fields |
| `34-autotype-scrolled-settings.png` | Settings jumped to LLM prompts after auto-type |
| `35-broken-warm-recording.png` | Recording while model marked Broken (warm engine) |

## Cleanup

Container `voxis-c`, Arch image and any generated docker resources were removed
after the audit (`docker rm -f`, image removal, `docker system prune -af`).
Repo source unchanged; only `research/ui-audit/area-c/report.md` and
`research/ui-audit/area-c/screenshots/` were written.
