# UI/UX Audit — Area A: First-run onboarding + Settings (all 8 sections)

**Auditor:** UI/UX auditor A (delegated subagent)
**Date:** 2026-12-16
**Target:** real Voxis Linux GUI release **v0.2.2** (`voxis-linux-x64-gui`, 56,753,888 bytes) running in Docker
**Scope:** first-run onboarding, Settings page (Provider Cloud/Local, local model panel/import/verify/delete, and all 8 sections). No application source was modified.

**Result:** **22 findings — 0 blocker, 9 major, 13 minor.** Top issues: onboarding teaches the wrong hotkey (AltGr while the actual default is Right Ctrl), onboarding's microphone test falsely reports "granted" with zero audio devices, Settings cards stretch into huge empty bordered boxes because of the CSS grid, Cloud settings are buried under the Local-models panel, and the Overlay section has two conflicting toggles plus a stale "Requires restart" note.

---

## Environment & method

- OrbStack Docker, `archlinux:latest` pulled with `--platform linux/amd64` (ran as `x86_64` under Rosetta; verified with `uname -m`).
- Pacman packages installed: `gtk3 webkit2gtk-4.1 libayatana-appindicator librsvg libsoup3 alsa-lib dbus xorg-server-xvfb xdotool imagemagick tesseract tesseract-data-eng tesseract-data-rus sqlite python ttf-dejavu curl xclip xdg-utils` (pacman needed `--disable-sandbox` inside Docker: `error restricting syscalls via seccomp: 22`).
- Release binary at `/app/voice`; `silero_vad_v4.onnx` + `THIRD_PARTY_NOTICES.md` extracted from `Voxis_0.2.2_amd64.deb` into `/app/resources/`. `ldd` reported no missing libraries.
- `Xvfb :99 -screen 0 1280x900x24`, `dbus-run-session`, `DISPLAY=:99 WEBKIT_DISABLE_COMPOSITING_MODE=1 LIBGL_ALWAYS_SOFTWARE=1 GDK_BACKEND=x11 XDG_CONFIG_HOME=/root/.config`.
- Fresh config: `/root/.config/voxis` (SQLite `config.db` with `first_run_completed=false`). Onboarding appeared on first launch; after "Done" relaunch skipped it (`first_run_completed=true` verified in `config.db`).
- Interaction via `xdotool mousemove/click/type/key`; screenshots via `import -window root`; diagrams cropped with ImageMagick; OCR checks with `tesseract`.
- **Deliberate test fixtures** (in container only, under `/root/.config/voxis/models/`):
  - `gigaam-v4-rnnt-int8/manifest.json` with missing model files → **Broken** state, reason `missing file 'encoder.int8.onnx'`.
  - `broken-demo/manifest.json` with malformed JSON → **Broken** imported model (`invalid manifest JSON: key must be a string at line 1 column 3`).
  - Real GigaAM model was actually downloaded through the UI's own **Download** button (247.4 MB; completed in ~10 s, `.verified` marker written), then `.verified` deleted to test unverified → Verify flow.
  - `/root/demo-import/` (5-byte `encoder.onnx` + valid `manifest.json` id `demo-import`) imported through the real file picker to test the success path, then deleted through the Delete confirm.
  - DB edited for the legacy-backend test (`active_provider=local`, `local_backend=legacy-whisper-cpp`) and to re-show onboarding (`first_run_completed=false`).
- **Environment caveats** (important when reading findings):
  - No audio hardware/ALSA device in container: "Could not list audio devices" is expected; the *wording* and false-positive onboarding result are still valid findings.
  - No window manager/compositor: native GTK widgets/dialogs use the system light theme; this is partly environment-driven.
  - The 320×108 recording overlay window stays mapped at idle by design (`webview.rs` comment: "pill must remain visible at idle") and renders as a blue dashed strip at bottom-left; this is **not** reported as a bug.

---

## Findings

### A. First-run onboarding

#### 1. [Major] Onboarding teaches the wrong hotkey (AltGr) — actual default is Right Ctrl
- **Where:** Onboarding Step 2 "Hotkey" body and Step 3 "Try it" body (`onboarding.hotkeyBody`, `onboarding.tryBody`); also Recording → Hold Threshold description ("e.g. AltGr+R").
- **What:** Step 2 says *"By default you hold AltGr (right Alt) to record."* and Step 3 repeats *"Hold AltGr in any text field..."*. But the actual default is **Right Ctrl**: the status bar directly above reads *"Ready Press Ctrl (Right) to record"*, Settings → Recording → Hotkey shows **Right Ctrl**, and `config.db` has `hotkey|ctrl_r`. A new user following onboarding will hold the wrong key and nothing will record.
- **Screenshots:** `screenshots/02-onboarding-hotkey.png`, `screenshots/03-onboarding-try.png`, `screenshots/04-main-after-onboarding.png`, `screenshots/05-settings-top.png`, `screenshots/07-settings-scroll3.png`.
- **Repro:** fresh config → onboarding Step 2 → compare text ("AltGr") with status bar after finishing ("Press Ctrl (Right) to record") / Settings Hotkey value.
- **Note:** Onboarding copy hardcodes AltGr (macOS-style) instead of using the configured/default hotkey helper like the status bar does.

#### 2. [Major] "Test microphone" falsely reports success when no audio device exists
- **Where:** Onboarding Step 1 "Microphone" → **Test microphone**.
- **What:** Clicking **Test microphone** in the container (no audio devices at all) immediately shows *"☑ Microphone access granted"*. Later, Settings → Recording → Audio Device displays red text *"Could not list audio devices. Check microphone permission."* The onboarding test only checks a permission flag (on Linux always granted) and never verifies a capture device or actual audio input. Users with a broken/absent mic leave onboarding believing it works.
- **Screenshots:** `screenshots/01-onboarding-test-mic.png` vs `screenshots/07-settings-scroll3.png`, `screenshots/43-cloud-fields2.png`.
- **Repro:** fresh config/no audio device → Step 1 → click Test microphone → success text; then finish onboarding → Settings → Recording → Audio Device shows red error.

#### 3. [Minor] Step 3 "Try it" is not an actual try-it step
- **Where:** Onboarding Step 3.
- **What:** The step only contains two sentences of instructions plus **Done — take me to the app**; there is no text field to dictate into, no live recording indicator, no overlay preview, no status of whether the hotkey registered, and no "Try again"/result feedback. A user cannot actually test the core flow inside onboarding.
- **Screenshot:** `screenshots/03-onboarding-try.png`.
- **Repro:** advance to Step 3 — only prose + Back/Done buttons are present.

#### 4. [Minor] No skip/close on onboarding; step indicator tabs look clickable but are inert
- **Where:** Onboarding header step list `1. Microphone  2. Hotkey  3. Try it`.
- **What:** There is no **Skip** / **Close** action; the only way out is walking through all three steps and clicking Done. The step labels are underlined/highlighted like tabs, but clicking "3. Try it" while on Step 1 does nothing.
- **Screenshots:** `screenshots/66-onboarding-again.png`, `screenshots/67-onboarding-step-click-test.png` (identical after clicking "3. Try it").
- **Repro:** fresh onboarding → click "3. Try it" → remains on Step 1; no skip button exists.

#### 5. [Minor] Onboarding visual hierarchy: tiny content cluster in a large 900×700 window, unstyled secondary buttons
- **Where:** All onboarding steps.
- **What:** Content occupies roughly the top-left 400×300 of the 900×700 window, leaving a large empty dark area. **Test microphone**, **Next →**, **Back**, and **Done** are raw default-styled buttons; primary actions (Next/Done) are not visually primary, so the eye has no clear call to action. (TUI-mono look is intentional in the app, but onboarding lacks the primary-accent treatment used in Settings.)
- **Screenshots:** `screenshots/00-start.png`, `screenshots/01-onboarding-test-mic.png`, `screenshots/02-onboarding-hotkey.png`, `screenshots/03-onboarding-try.png`.

---

### B. Settings page shell / layout / saving

#### 6. [Major] Settings card grid stretches every card in a row — large empty bordered areas and staggered sections
- **Where:** `.settings-grid` (`src/styles/settings.css`: `display:grid; grid-template-columns:repeat(auto-fill,minmax(320px,1fr))`, default `align-items: stretch`). Visible at default 900×700 window (2 columns).
- **What:** Each pair of cards (Provider/Recording, Output/Overlay, VAD/LLM, History/Advanced) is forced to the height of the taller card, but short cards keep their border, so their content ends and a **large empty bordered box** remains:
  - Recording: blank from the Audio Device error (~y 300) down to ~y 633 (`screenshots/44-cloud-endpoint.png`, `screenshots/43-cloud-fields2.png`).
  - VAD: blank from Prefill (~y 540) down to ~y 696 (`screenshots/60-vad-llm.png`).
  - Overlay: blank below the duplicate toggle (`screenshots/57-overlay-controls.png`, `screenshots/58-overlay-bottom-toggle.png`).
  - History: giant blank box occupying most of the left column (`screenshots/11-settings-scroll7.png`, `screenshots/12-settings-bottom.png`).
  - Also sections flow in independent columns, so the reading order breaks: Provider ends long before Recording, and the next row starts only after the tallest card. Empty vertical space totals well over a screen.
- **Repro:** open Settings at 900×700 default window with 1–2 models installed; scroll through all rows and observe blank card interiors.

#### 7. [Major] Save UX: header scrolls away, no dirty indicator or save confirmation, subtle disabled state
- **Where:** Settings `<header class="page-header">` with language select + **Save** (`src/pages/SettingsPage.tsx`), inside the scrolling `.settings-page`.
- **What:** The 8-section form is several screens tall, but the **Save button and language selector are in normal flow at the very top** — they scroll completely out of view after the first wheel ticks. Users editing Output/Overlay/LLM/Advanced (bottom half) get no visible Save action and must scroll ~all the way back up. There is no "Unsaved changes" indicator. Disabled vs enabled Save differs only by `opacity: 0.5` (sampled colors: enabled `srgb(27,132,235)` vs disabled `srgb(19,72,124)` — easy to miss, especially with dark blue). After a successful Save (`config.db` `active_provider` changed to `groq`, log `save_config called`), the UI shows **no** toast/confirmation; screenshot after save is visually identical to before. Clicking the dimmed Save when nothing changed silently does nothing (no tooltip/explanation).
- **Screenshots:** `screenshots/05-settings-top.png` (disabled Save), `screenshots/41-provider-cloud-mode.png` (enabled Save, dirty), `screenshots/50-after-save-success.png` / `screenshots/51-save-immediate.png` (after save, no confirmation), `screenshots/10-settings-scroll6.png` (header not visible while editing).
- **Repro:** change anything valid → Save turns brighter → click Save → no confirmation; scroll up/down to observe header visibility; click dimmed Save without edits → no feedback.

#### 8. [Minor] Form validation is not surfaced near Save (disabled Save + error far below)
- **Where:** Custom Endpoint URL field (`apiUrlOverrideValid`), Save button.
- **What:** Typing an invalid URL (`ftp://bad`) correctly shows inline red *"Must be a valid http:// or https:// URL"* under the field and disables Save (`disabled={!hasChanges || saving || !apiUrlOverrideValid}`). However there is **no error message or field reference near the Save button / top of page**, and no auto-scroll to the invalid field: at the top the only effect is that Save looks slightly dimmer and clicking it does nothing. On a multi-screen form the user can easily not know which field blocks saving.
- **Screenshots:** `screenshots/46-scrolled-top-url-invalid.png` (top: no error, dimmed Save), `screenshots/47-after-save-invalid-url.png` (clean top after clicking dimmed Save — no feedback), `screenshots/49-url-error-location.png` (inline error only at the field ~2 screens down).
- **Repro:** scroll to Custom Endpoint URL → type `ftp://bad` → scroll to top → observe no message; click Save → nothing happens.

---

### C. Provider — Cloud/Local, local models, import, verify, delete

#### 9. [Major] In Cloud mode, Cloud settings are buried under the Local models panel
- **Where:** Settings → Provider (first card), `LocalModelsPanel` always rendered inside the Provider section.
- **What:** Even with **Cloud** selected as transcription source, the Provider card leads with the full **Local models** list — `On disk`, `Check catalog updates`, and two large catalog cards (GigaAM + Whisper large-v3-turbo with a 3-line wrapped language list) — before the actual cloud controls. Provider/API Key/Model/Language/Custom Endpoint are far below the fold (roughly 1.5–2 screens). This inverts the information hierarchy: cloud users must skip past ~1,000 px of on-device model marketing/management to enter an API key. Matches the hierarchy complaint in `research/settings-redesign/SYNTHESIS.md`.
- **Screenshots:** `screenshots/05-settings-top.png` (top of Provider in Cloud mode: Local models dominate), `screenshots/43-cloud-fields2.png` (API Key/Model only visible after scrolling), `screenshots/44-cloud-endpoint.png`.
- **Repro:** Provider → Cloud selected → note API Key/Model are not visible at default window size; scroll down 2 screens to reach them.

#### 10. [Major] Dead "Provider" select (Groq/OpenAI) with developer-facing "informational label only" description
- **Where:** Provider → **Provider** select (below Import model), Cloud mode.
- **What:** The control is a first-class dropdown with Groq/OpenAI options, but its own description says: *"An informational label only. Transcription routing follows the Custom Endpoint URL field below when it is set; otherwise the default Groq endpoint is always used, regardless of this selection."* Per `SYNTHESIS.md`, `cloud_provider` is informational only (used for failed-audio/debug labels) and no routing uses it. Selecting OpenAI therefore misleads users into thinking they switched to OpenAI while requests still go to Groq; the description is developer documentation, not user copy. Dropdown options observed: Groq, OpenAI.
- **Screenshots:** `screenshots/43-cloud-fields2.png` (label + description + select), `screenshots/54-cloud-endpoint-2.png` (dropdown open showing Groq/OpenAI).
- **Repro:** Provider → Cloud → scroll to Provider → open dropdown.

#### 11. [Major] Conflicting local/cloud state + inconsistent persistence (Select auto-switches/persists; Cloud/Local toggle needs Save)
- **Where:** Provider → Transcription source Cloud/Local, local model card action buttons (`Active`).
- **What:**
  1. With **Cloud** saved as active provider (`active_provider=groq`), the installed GigaAM card still shows a disabled **Active** button (because `local_backend=gigaam-v4-rnnt-int8`), with no visual highlight on the card and no hint that "Active" only means the local backend, not the current transcription source. A cloud user sees a local model marked Active (`screenshots/61-top-before-delete-import.png`, `screenshots/40-gigaam-active.png`).
  2. Selecting a model with **Select** immediately switches `active_provider` to `local` and persists without clicking Save; the mode button flips to Local and cloud fields disappear (`screenshots/31-select-demo-model.png` → `screenshots/32-after-select-top.png`; confirmed persisted across restart in `screenshots/37-restart-settings.png` and `config.db` `active_provider=local`).
  3. By contrast, clicking the Cloud/Local toggle alone only changes local form state and is lost on restart unless Save is pressed: clicking Local and restarting reverted to Cloud (`screenshots/14-provider-local-mode.png` → `screenshots/17-settings-with-broken-models.png`).
  This mix of instant-persist and Save-required paths is hard to predict and can silently lose provider changes.
- **Repro:** (a) have GigaAM active locally, switch to Cloud via toggle + Save → GigaAM card still says Active; (b) click Local toggle, restart without Save → reverts to Cloud; (c) click Select on a model without Save → active provider/locally persisted immediately.

#### 12. [Minor] Choose-model / "legacy backend" banner wording is misleading when models ARE installed
- **Where:** Provider amber banner shown when `active_provider=local` and `local_backend` matches no installed model (including legacy values such as `legacy-whisper-cpp`).
- **What:** With `active_provider=local`, `local_backend=legacy-whisper-cpp`, and a fully installed + verified GigaAM on disk, the banner reads: *"Local transcription is selected, but no installed local model is active. Choose a model below or download one."* — it says to "download one" when a model is already installed, and never names the actual problem (a legacy/unknown backend value) or says "click Select next to a model". Earlier, with nothing installed, the same copy said "Choose a model below or download one" though there was nothing to choose (only Download). No distinct "legacy backend" banner was found; this choose-model banner is all that appears for legacy backend values.
- **Screenshots:** `screenshots/69-legacy-backend-banner.png`, `screenshots/69b-legacy-banner-zoom.png` (legacy value + installed GigaAM), `screenshots/14-provider-local-mode.png` / `screenshots/15b-provider-local-zoom.png` (nothing installed).
- **Repro:** set `active_provider=local`, `local_backend=legacy-whisper-cpp` with GigaAM installed → Settings shows the banner above the installed model.

#### 13. [Minor] Import model: placeholder clipped; nonexistent path maps to misleading "disk error"
- **Where:** Provider → Local models → **Import model** input + buttons.
- **What:**
  - The input is ~166 px wide; its placeholder is clipped to **"Folder path or htt"** (full string: "Folder path or https:// manifest URL"), hiding both the https:// manifest option and the word "URL" (`05b`, `18`, `30`, `43`, tesseract confirms "Folder path or htt").
  - Submitting a nonexistent path (`does-not-exist`) produces *"A disk error occurred while accessing the model files."* instead of "Folder not found / Enter a model folder path" — generic `io` error mapping hides the actual user mistake. Error text is small red beneath the form.
- **Screenshots:** `screenshots/18-provider-models-scroll.png`, `screenshots/30-import-demo-buttons.png`, `screenshots/19-import-invalid-path.png`.
- **Repro:** type `does-not-exist` in Import model → click Import → observe generic disk error; view placeholder before typing.

#### 14. [Minor] Broken/imported model cards expose raw errors & folder names; broken builtin shows Download + conflicting progress; size mismatch
- **Where:** Local models list — Broken states.
- **What:**
  - Malformed user manifest renders raw parser internals to the user: **"invalid manifest JSON: key must be a string at line 1 column 3"**, with model name replaced by raw folder name `broken-demo`, size `0.0 MB`, and `Languages: —  Translate to English: not supported` (em dash placeholder). No localized error code (`invalid_manifest`) is used for the card reason.
  - Broken built-in GigaAM shows **Download** (blue) and a solid bright-red **Delete** side by side; there is no "Repair/Reinstall" wording. Clicking Download immediately restarts a 247 MB download, and **while downloading the card still displays the "Broken" badge and red `missing file 'encoder.int8.onnx'`** alongside a progress bar and Cancel — contradictory states simultaneously.
  - Broken GigaAM still reports `247.4 MB` (from catalog size in manifest) while the `On disk` total is `0.0 MB`; before install that makes the two numbers disagree right next to each other.
- **Screenshots:** `screenshots/17-settings-with-broken-models.png`, `screenshots/18-provider-models-scroll.png`, `screenshots/34-download-broken-gigaam.png`, `screenshots/35-download-complete.png`.
- **Repro:** create `models/broken-demo/manifest.json` with `{ broken json` → Settings; create GigaAM manifest without model files → Broken → click Download.

#### 15. [Minor] Folder picker: light native dialog over dark app; Ctrl+L path entry leaves list empty and Open disabled
- **Where:** Import model → **Choose folder…** (GTK native file chooser).
- **What:** The picker opens as a bright white GTK dialog on a dark app (system theme default, environment-dependent). Navigating with the visible location bar / Ctrl+L and typing a full folder path (`/root/demo-import`, `/root`) followed by Enter showed an **empty listing and a disabled "Open" button**; clicking Open did nothing. Only clicking **Home** in the sidebar then selecting the folder worked (returned `/root/demo-import` correctly into the import field). A keyboard-oriented user can get stuck here; should also be verified on a normal GTK-themed desktop.
- **Screenshots:** `screenshots/20-choose-folder-dialog.png` (empty Recent), `screenshots/21-folder-dialog-path-typed.png`, `screenshots/22-folder-dialog-after-enter.png`, `screenshots/24-after-open-click.png`, `screenshots/25-dialog-root.png` (empty after Ctrl+L `/root`), `screenshots/26-dialog-home.png` (listing appears after Home), `screenshots/28-after-import-selected.png` (path filled).
- **Repro:** Import model → Choose folder… → Ctrl+L → type `/root` → Enter → list is empty, Open insensitive; click Home → folder list appears → select folder → Open → path returned.

#### 16. [Minor] Download indicator causes full-page layout shift; Catalog check error wording duplicated/fails despite working network
- **Where:** Global status bar (`LocalModelsIndicator`) during download; Provider → **Check catalog updates**.
- **What:**
  - When a download starts, a `Downloading GigaAM-v4 RNN-T (RU/EN, int8) 39% [Cancel]` strip is injected above the tab bar, shifting the entire window contents (tabs, Settings header, grid) down ~28 px (`screenshots/34-download-broken-gigaam.png` vs `screenshots/35-download-complete.png` / `screenshots/05-settings-top.png`). The label starts 3 px from the window edge with no padding, next to a boxy Cancel button.
  - `Check catalog updates` fails in the container with *"Could not check catalog updates: Could not fetch the remote catalog. Check your internet connection and try again."* — duplicated phrasing, and "check your internet connection" is misleading because the same container successfully downloaded 247 MB from Hugging Face seconds earlier (so either the catalog endpoint is blocked/unset or the error mapping is wrong). Treat endpoint reachability as environment-dependent; the duplicate wording is real.
- **Screenshots:** `screenshots/34-download-broken-gigaam.png`, `screenshots/65-catalog-check.png`.
- **Repro:** click Download on a model (observe strip + shift); click Check catalog updates.

---

### D. Remaining Settings sections & dead/duplicate controls

#### 17. [Major] Overlay section: two conflicting toggles for one thing + stale "Requires restart" note injected mid-sentence
- **Where:** Settings → Overlay: top switch **Enabled** ("Show recording overlay") and bottom switch **Overlay** ("Show the on-screen indicator (the animated pill) while recording", the legacy `overlay.backend` selector rendered as on/off).
- **What:** Both switches start ON. Toggling the bottom **Overlay** switch off:
  - leaves the top **Enabled** switch ON — the card now displays contradictory states (`Enabled` ON, `Overlay` OFF), with no explanation of which one wins;
  - inserts tiny text **"Requires restart to take effect."** between the switch and the wrapped description, so the description reads as two fragments around the switch/note ("Show the on-screen indicator (the  [switch] Requires restart to take effect. animated pill) while recording");
  - per `SYNTHESIS.md`, that restart note is outdated (overlay reinit reads fresh config) and `overlay.backend` on/off duplicates `overlay.enabled`.
- **Screenshots:** `screenshots/57-overlay-controls.png` (both switches on), `screenshots/58-overlay-bottom-toggle.png`, `screenshots/59-overlay-dup-toggle-toggled.png` (Enabled on / Overlay off + restart note).
- **Repro:** Settings → Overlay → toggle bottom "Overlay" switch off → observe top "Enabled" unchanged and the note.

#### 18. [Major] Dead / ungated controls still present across Output, Overlay, VAD, Recording, Advanced
Per `research/settings-redesign/SYNTHESIS.md` (verified against code there) and visually confirmed live here:
- **Output:** `Auto-enter` ("Press Enter after typing", dead — replaced by `auto_submit_key`), `Typing Delay (ms)` = 12 (no consumers; OutputHandler hardcodes 12), `Notifications` toggle ON (no consumers) — all still interactive (`screenshots/58-overlay-bottom-toggle.png`).
- **Overlay:** `Size` = Medium (not read by webview overlay) and `Audio Sensitivity` = "Medium (800)" (`overlay.audio_boost` not wired; level.rs hardcodes 800.0) — presented as working selects (`screenshots/57-overlay-controls.png`, `screenshots/58-overlay-bottom-toggle.png`).
- **VAD:** dropdown says **"Off (no filtering)"** yet `Onset (frames)`, `Hangover (frames)`, `Prefill (frames)` remain enabled/editable (no disabled gating). The top-level VAD on/off toggle (`vad.enabled`) is not exposed. (`screenshots/60-vad-llm.png`).
- **Recording:** `Always-on microphone` checkbox `Keep microphone capture stream warm between recordings` is clickable on Linux while the bordered note directly below says *"This option is not yet honoured on this platform... enabling it has no effect."* — control should be disabled/hidden instead of inviting a no-op change (`screenshots/30-import-demo-buttons.png`, `screenshots/43-cloud-fields2.png`).
- **Advanced:** `Text Processing` toggle ON (no consumers; dictionary always applied), `Display Backend` = Auto (only validated, never read) — still editable (`screenshots/10-settings-scroll6.png`, `screenshots/11-settings-scroll7.png`).
- Also `Hold (legacy)` label on the primary Activation mode select is confusing legacy jargon in a main setting (`screenshots/43-cloud-fields2.png`).
- **Repro:** open each section; the controls accept input/state changes even though no runtime code consumes them (or the UI says they have no effect).

#### 19. [Minor] Shortcut bindings table and LLM prompt manager are cramped, wrapping and clipping text
- **Where:** Recording → Action/Combo/Reset table; LLM → Active prompt / `+ Add` / prompt list.
- **What:**
  - Action column is so narrow that "Transcribe + LLM post-process" wraps over 4 lines and its description over 6 lines ("Record, transcribe, then run the LLM on the result using the active prompt"); Combo inputs (185 px) and `Reset` buttons make an uneven, tall table with 2 rows spanning ~150 px (`screenshots/07-settings-scroll3.png`, `screenshots/62-models-list-before-delete.png`).
  - LLM: `Active prompt:` wraps to two lines; the `+ Add` button collapses to ~40 px wide and wraps the label vertically (`+` above `Add`); prompt name rows (`Fix grammar` + ×) and textareas are ~50 px high with internal scrollbars that clip prompt text (e.g. "Email tone" cut off at "Return ONLY the…"); `— Use legacy llm.prompt —` is developer jargon. Copy is also dev-facing ("raw transcribe / transcribe + LLM post-process", "legacy single Hotkey… back-compat").
- **Screenshots:** `screenshots/60-vad-llm.png`, `screenshots/10-settings-scroll6.png`, `screenshots/07-settings-scroll3.png`.
- **Repro:** open LLM section at 900 px width; inspect prompt rows / Active prompt row.

#### 20. [Minor] Platform-specific copy/path issues, missing link, overloaded descriptions
- **Where:** Recording → Audio Device; Advanced → Share profile to device; Provider → Custom Endpoint URL / descriptions.
- **What:**
  - No audio device → red *"Could not list audio devices. Check microphone permission."* on Linux, where there is no microphone-permission prompt; the Audio Device select remains enabled showing "Default" despite the error (`screenshots/43-cloud-fields2.png`, `screenshots/44-cloud-endpoint.png`).
  - Share profile destination placeholder is clipped (*"Destination path (e.g. /Users/you/Desktop/voxis-l…"*) and uses a **macOS** example path on Linux (`screenshots/11-settings-scroll7.png`, `screenshots/12-settings-bottom.png`).
  - Custom Endpoint URL helper says *"See the self-hosted transcription setup docs"* with **no link**, and tells users to run `docker compose -f docker-compose.selfhost.yml up -d` inside the GUI (`screenshots/56-local-server-preset.png`).
  - Several descriptions are long developer prose where user guidance should be concise: "Groq/OpenAI task=translate", "Cmd/Super/Shift + Enter", "legacy llm.prompt", "informational label only", etc. (`screenshots/57-overlay-controls.png`, `screenshots/60-vad-llm.png`).
- **Repro:** open those sections on Linux without audio hardware.

#### 21. [Minor] Very small control hit targets
- **Where:** All settings switches (32×16 px track, 10 px knob in `settings.css`), checkboxes (e.g. "Enable beeps", "Keep microphone capture stream warm…", "Ctrl+V"), `Reset` buttons, LLM `×` and `+ Add` buttons, theme Preview/Reload/Export buttons.
- **What:** Most interactive controls are far below a comfortable ~24 px minimum target height. Toggles render as a 16 px-tall pill with a 10 px knob; checkboxes are native ~13 px squares; the theme buttons are three tiny bordered boxes crammed side by side. Misclicks are likely, especially on high-DPI/touch and for motor-impaired users.
- **Screenshots:** `screenshots/57-overlay-controls.png`, `screenshots/58-overlay-bottom-toggle.png`, `screenshots/60-vad-llm.png`, `screenshots/62-models-list-before-delete.png`.
- **Repro:** visual inspection + `src/styles/settings.css` `.switch { width:32px; height:16px }`, `.switch-slider::before { 10px }`.

#### 22. [Minor] Verify / Delete micro-UX: layout shifts, enabled destructive actions during verify, tiny "No" in confirm
- **Where:** Local model cards: **Verify**, **Delete** + inline confirm.
- **What:**
  - Clicking **Verify** turns it into `Checking...`; during verification **Select** and red **Delete** stay enabled (risking file changes mid-hash, even if backend rejects). When finished, the `Verified ✓` badge appears on its own new line above metadata, increasing card height ~19 px and shifting everything below (`screenshots/38-verify-inprogress.png` → `screenshots/39-verify-done.png`, compare `screenshots/37-restart-settings.png` unverified).
  - Delete confirmation is inline (not a modal): *`Delete local model "GigaAM-v4 RNN-T (RU/EN, int8)"?`* replaced the action row with a large solid-red **Yes, delete** and a small dark **No** button (~41 px wide). It works and names the model (positive), but the safe choice is the least prominent button and the confirmation text is the same size as metadata, easy to miss; bright-red Delete buttons are the most visually dominant elements on the page (`screenshots/33b-delete-confirm-zoom.png`, `screenshots/63b-demo-delete-confirm-zoom.png`).
- **Repro:** delete `.verified` marker from an installed model → restart → click Verify (observe Checking… and other actions still enabled) → click Delete → confirm dialog.

---

## Dead / duplicate control cross-check (vs `SYNTHESIS.md`)

| Control | UI location observed | Live behaviour in v0.2.2 | Status per SYNTHESIS |
|---|---|---|---|
| `cloud_provider` ("Provider" select) | Provider, Cloud mode | Options Groq/OpenAI; description admits "informational label only" | dead → remove from UI |
| `overlay.size` ("Size") | Overlay | Editable select Medium | dead → remove from UI |
| `overlay.audio_boost` ("Audio Sensitivity") | Overlay | Editable select "Medium (800)" | not wired → hook or remove |
| `overlay.backend` (second "Overlay" switch) | Overlay bottom | Conflicting with Enabled; adds stale "Requires restart" note | duplicate → merge |
| `auto_enter` | Output | Editable toggle | dead → remove |
| `typing_delay` | Output | Editable input 12 | dead → remove |
| `notifications` | Output | Editable toggle ON | dead → remove/implement |
| `text_processing` | Advanced | Editable toggle ON | dead → remove |
| `backend` ("Display Backend") | Advanced | Editable select Auto | dead → remove/Advanced |
| `always_on_microphone` | Recording | Checkbox clickable despite "not yet honoured" note | Advanced/remove on Linux |
| `vad.*` frames while VAD off | VAD | Dropdown "Off (no filtering)", frame inputs still enabled | confusing gating |
| `dictionary.path`, `history_days`, `local_backend` select | — | Not shown in UI (already hidden) | OK |

---

## Positive notes (things that worked well)

- **Onboarding completion persists**: `first_run_completed=true`, relaunch skips onboarding; Back/Next navigation works; status bar displays the real configured hotkey ("Ready Press Ctrl (Right) to record").
- **Real local model lifecycle works end-to-end**: Download of the 247.4 MB GigaAM-v4 completed quickly with percent + MB progress and a Cancel button; install wrote `.verified` and showed **Installed / Verified ✓**; deleting `.verified` + restart produced the unverified **Installed** state; **Verify** ran ~1 s ("Checking…" → "Verified ✓" badge + `.verified` restored); **Select** marked the model **Active** and switched provider to Local; **Delete** showed a named confirmation and actually removed the folder, refreshed the list and disk usage.
- **Broken state is detected and explained** for a missing built-in file (`missing file 'encoder.int8.onnx'` in red) and for malformed user manifests (the reason is raw, but at least the card is clearly marked Broken and still deletable).
- **Import via valid folder works**: native picker returned `/root/demo-import` into the input; importing a valid tiny model produced a Verified card. Cancel/error paths did not crash the app.
- **Live URL validation works** (inline red "Must be a valid http:// or https:// URL", Save disabled), and **Use Local Server (Self-Hosted)** correctly fills `http://localhost:8000/v1/audio/transcriptions`.
- **Cloud/Local mode visuals**: selected button is filled accent blue, unselected is outlined; cloud-only fields hide in Local mode; Language field shows Auto-detect in Local mode; saving persists `active_provider` (verified in SQLite).
- **Banner**: the choose-model banner appears when Local is selected with no active installed model, with clear amber styling.
- **App stability**: the release binary ran the full session under Xvfb + software GL + no audio devices; no crashes, no white screen; all 8 Settings sections rendered; DB and config writes persisted across several restarts. Tray warning (`libayatana-appindicator is deprecated`) is harmless.

---

## Coverage matrix

| Area / section | Checked | Notes |
|---|---|---|
| Onboarding Step 1 Microphone | ✅ | Test microphone clicked; false positive found |
| Onboarding Step 2 Hotkey | ✅ | Copy mismatch found |
| Onboarding Step 3 Try it / Done | ✅ | Non-interactive; completion persisted |
| Onboarding restart persistence, step-tab click | ✅ | |
| Settings → Provider (Cloud) | ✅ | Cloud fields, Provider select, API key, Model, Language, Custom Endpoint, URL validation, Use Local Server preset |
| Settings → Provider (Local) | ✅ | Cloud/Local toggle, choose-model banner, legacy-backend banner, all model card states, Download, Verify, Select, Delete confirm + delete, Import invalid + picker + valid import, Check catalog updates |
| Settings → Recording | ✅ viewed | Hotkey, Hold Threshold, Silence, Max length, Shortcut bindings, Activation mode, Always-on mic, Audio Device; dead/gating & layout findings; not edited (except viewed) |
| Settings → Output | ✅ viewed | All controls observed (dead controls listed); not toggled |
| Settings → Overlay | ✅ viewed + toggled | Enabled vs duplicate Overlay switch toggled; Preview/Reload/Export/theme select not exercised |
| Settings → VAD | ✅ viewed | Dropdown + 3 frame inputs; not edited |
| Settings → LLM | ✅ viewed | Enable off but full form expanded; prompt manager inspected; not edited |
| Settings → History | ✅ viewed | Retention select + Recent limit; huge stretch blank |
| Settings → Advanced | ✅ viewed | Text Processing, Debug Mode, Display Backend, Export Diagnostics, Check for Updates, Share profile; only Display Backend inspected; Export/Update/Share not clicked |
| Save flow (valid/invalid) | ✅ | Dirty → Save → DB persisted; no confirmation; invalid blocks Save |

**Not exercised:** Download Cancel, Whisper download, theme Preview/Reload/Export, Export Diagnostics, Check for Updates, Share profile Start/Export, actual dictation (no audio device), audio-feedback preview.

---

## Screenshot index (key files)

All under `research/ui-audit/area-a/screenshots/`:

- Onboarding: `00-start`, `01-onboarding-test-mic`, `02-onboarding-hotkey`, `03-onboarding-try`, `66-onboarding-again`, `67-onboarding-step-click-test`, `68-onboarding-done-return`.
- Main shell: `04-main-after-onboarding`, `16-restart-after-onboarding`.
- Settings scroll-through (all sections): `05-settings-top`, `05b-provider-cloud-zoom`, `06-settings-scroll2`, `07-settings-scroll3`, `08-settings-scroll4`, `09-settings-scroll5`, `10-settings-scroll6`, `11-settings-scroll7`, `12-settings-bottom`.
- Local mode / models: `14-provider-local-mode`, `15b-provider-local-zoom`, `17-settings-with-broken-models`, `18-provider-models-scroll`, `35-download-complete`, `37-restart-settings`, `38-verify-inprogress`, `39-verify-done`, `40-gigaam-active`, `69-legacy-backend-banner`.
- Import flow: `19-import-invalid-path`, `20`–`28` picker & field, `29-after-import-demo`, `30-import-demo-buttons`, `63-demo-delete-confirm`, `64-after-delete-demo`.
- Broken/re-download: `17`, `34-download-broken-gigaam`, `65-catalog-check`.
- Cloud/URL: `42`–`44`, `46`–`50`, `54-cloud-endpoint-2`, `56-local-server-preset`, `61-top-before-delete-import`.
- Overlay/VAD/LLM: `57-overlay-controls`, `58-overlay-bottom-toggle`, `59-overlay-dup-toggle-toggled`, `60-vad-llm`.
- Verify/Delete: `33-delete-confirm-gigaam`, `33b-delete-confirm-zoom`, `38`, `39`, `63`, `63b`.

---

## Summary for triage

**Blockers:** none observed in Area A.

**Fix-first majors:**
1. Onboarding hotkey copy (AltGr → actual configured hotkey / Right Ctrl).
2. Onboarding Test microphone false success.
3. Settings grid card stretching → huge empty bordered areas / misaligned rows.
4. Save UX: sticky Save footer/header + dirty/saved feedback + surface validation at Save.
5. Cloud mode hierarchy: put Cloud fields first, collapse Local models under a "Local (on-device)" section.
6. Remove dead/duplicate Provider select with "informational label only" copy.
7. Resolve conflicting local "Active" state in Cloud mode and unify persistence (Select vs Save).
8. Merge Overlay Enabled/Overlay duplicate switches; drop stale "Requires restart" note.
9. Remove/disable remaining dead controls (Typing Delay, Notifications, Auto-enter, Overlay Size/Audio Sensitivity, Display Backend, Text Processing, ungated VAD fields, always-on-mic on Linux).
