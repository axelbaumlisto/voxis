# UX / Information-Architecture Critique — Voxis Settings

Reviewer: senior UX / information-architecture critic (fresh context).
Inputs: `research/settings-redesign/SETTINGS_INVENTORY.md` (cited as **INV §x**), `SCREENSHOTS.md`, the 11 PNGs in `research/settings-redesign/screenshots/` (cited by filename), `src/pages/SettingsPage.tsx`, `src/lib/settingsRegistry.ts`, `src/components/settings/*`, `src/styles/settings.css`, `src/i18n/locales/en.json`. No project files were modified.

---

## 0. Bottom line

The current Settings page is a **flat config dump**: 47 registry entries in 8 sections, rendered as one auto-filling 3-column grid (`repeat(auto-fill, minmax(320px, 1fr))`, `.settings-grid`) of label → control → inline help. It mirrors the shape of `AppConfig` rather than the user's jobs.

Consequences visible in the screenshots:

- The 3-column auto-flow **scrambles the reading order** of sections: at 1200×900 the page is 3416 px tall in Cloud mode (`00-settings-full.png`) and the left column reads *Provider → Overlay → History*, the middle *Recording → VAD → Advanced*, the right *Output → LLM* (`10-settings-local-full.png`). "Advanced" appears mid-page.
- The **single most important Cloud field — API Key — sits below ~1,250 px of local-model management** (`01-provider.png`, 1750 px section), because the Local Models panel renders in Cloud mode too (INV §1.1).
- **Eight controls are exposed but do nothing at runtime** (INV §4.3: `auto_enter`, `typing_delay`, `notifications`, `backend`, `text_processing`, `always_on_microphone`, plus `overlay.size` and `overlay.audio_boost` read into params that are never consumed — INV §4.2). One more, `cloud_provider`, ships with a description admitting it is "An informational label only" (`01-provider.png`).
- **Four concepts are duplicated across two controls each**: hotkey vs shortcut bindings; auto-enter vs auto-submit-key; overlay enabled vs overlay "backend" switch; VAD backend/off vs the three frame fields that stay editable while it is Off (`05-vad.png`). Plus a fifth collision outside the grid: the header's UI-language `<select>` and Provider's transcription `Language` are both labelled "Language" (`10-settings-local-full.png`).
- Hierarchy is flat: `.settings-section-title` and `.settings-field-label` are both `font-size: var(--font-md)` (`src/styles/settings.css:38-46`, `72-73`). In `04-overlay.png` the section title "Overlay", the field "Overlay" (backend switch) and its description all compete at the same weight.
- The page has **no in-page navigation, no search, no first-run path, no per-field reset, and no visible defaults** (INV §2.1–2.2 for defaults; only `shortcut_bindings` has a Reset, `02-recording.png`).

The redesign should be an **intent-first, 5-section single-column page** (Transcription → Dictation → Text output → Appearance → Advanced) with a first-run "essentials" card, conditional progressive disclosure instead of exposing everything, dead controls deleted or quarantined, duplicates merged into one control each, and unit-aware controls replacing raw millisecond/frame inputs.

---

## 1. Prioritized findings

Severity: **P0** = breaks comprehension or core task; **P1** = significant friction / misleading; **P2** = polish, trust, i18n.

### P0-1. Auto-flow 3-column grid destroys section order and creates dead space
**Evidence:** `10-settings-local-full.png` (1200×2901) and `00-settings-full.png` (1200×3416). Columns have wildly different heights (Provider ≈ 1600 px, Recording ≈ 1050 px, Output ≈ 700 px), so `SettingsPage.tsx:337` grid places rows at the tallest cell: Overlay starts under Provider at ~y=965, History under Overlay at ~y=1400, VAD under Recording, Advanced under VAD, LLM under Output. Section sequence on screen is no longer Provider→Recording→Output→Overlay→VAD→LLM→History→Advanced; it is three independent columns with ragged ends (Output column ends at ~y=780 while its row continues to ~y=965; VAD column ends at ~y=1390 while LLM runs to ~y=1820). With 8 sections and no anchor nav, a user who wants "Language" or "LLM" must scan three columns. The bottom status bar ("History Dictionary Settings Copy Esc Hide") confirms app-level tabs are the only navigation.
**What to do:** Single vertical content column (`max-width: 720–780px`), or a sticky left section rail (~200 px) + one content column; never `auto-fit` sections side by side. Max one section per ~1.5 viewport heights. Add in-page anchors + search box anchored to the rail.

### P0-2. Cloud setup is buried under local-model management
**Evidence:** `01-provider.png` (379×1750): order is Transcription source → Local models header + disk usage → 5 model cards (~900 px) → Import model (~80 px) → *then* Provider select, API Key, Model, Language, Custom Endpoint. In the app at 900 px viewport (`00-settings-full.png`), the Cloud user never sees API Key without scrolling ~1.5 screens. In Local mode the same section still carries the Import form and browser catalog (`09-provider-local.png`), and after cloud fields are hidden the section ends with a lone "Language" select below "Import model" — an orphaned field.
**Root cause:** `LocalModelsPanel` renders cards in both modes (INV §1.1 note: "LocalModelsPanel renders model cards regardless of Cloud/Local mode"), and `visibleWhen: cloudOnly` only hides individual cloud rows, not the local manager.
**What to do:** Make the two modes mutually exclusive panels under the Transcription source control. Cloud panel: API key first, then Model, then Language. Local panel: active-model summary card first, then 1–2 recommended models, everything else under "Manage models (5) ▾". Never render the model catalog inside the Cloud panel (a one-line cross-link is enough).

### P0-3. Overlay section has two switches for the same thing, and the section title collides with a field label
**Evidence:** `04-overlay.png`: switch 1 at top — label "Enabled", help "Show recording overlay" (`overlay.enabled`, INV §1.4). Switch 2 at bottom — label "Overlay", help "Show the on-screen indicator (the animated pill) while recording" (`overlay.backend`, registry key maps `"webview"`/`"none"` to a boolean; INV §1.4 "Overlay"). The section header is also "Overlay". Three "Overlay" texts in a 532 px card, two of them toggles that both claim to control whether the overlay is visible. There is no hint that the second one is a renderer/backend selector — its name, label and description are all described in user-visible terms identical to `overlay.enabled`; only after toggling does "Requires restart to take effect." appear (`en.json overlayBackendRestart`). The backend is documented as a single cross-platform value (`crates/voxis-core/src/config/mod.rs`: "Single cross-platform overlay backend").
**What to do:** Keep exactly one switch "Show overlay while recording" (`overlay.enabled`). Delete the `overlay.backend` switch from the UI (or, if it must be diagnosable, put read-only "Renderer: WebView" under Advanced). If a restart is required anywhere, show a persistent "Restart needed" chip, not a post-toggle note.

### P0-4. Three overlapping "what happens after transcription" controls, one of them dead
**Evidence:** `03-output.png` order: Auto-type (on) → Auto-enter ("Press Enter after typing", off) → Append trailing space → Translate to English → Auto-submit after typing (dropdown "Off (don't submit)"). `auto_enter` has **zero runtime reads** (INV §4.1: "NOT USED … src-tauri/src hits = 0"); `auto_submit_key` is the live control consumed at `src-tauri/src/orchestrator/transcription/output.rs:51`. So the UI presents two independent Enter toggles, one of which does nothing, separated by three unrelated rows, and the working one's dropdown includes "Enter".
**What to do:** Delete `auto_enter` from the page. Replace the `auto_submit_key` row label and options with a "Submit key" control placed immediately after "Insert text": `Off (default) · Enter · ⌘/Super+Enter · Shift+Enter`. Keep "Append trailing space" next to it. Also describe the `auto_type = false` state — today the help only says "Automatically type transcribed text" (`03-output.png`, no description for the off state, and no separate clipboard-width setting exposed).

### P0-5. Hotkey vs. Shortcut bindings: two keybinding editors with contradictory defaults and a clipped table
**Evidence:** `02-recording.png` shows:
- Top: `Hotkey` select = "Right ⌃" (`hotkey` default `ctrl_r`, INV §1.2/§2.1).
- Middle: `Shortcut bindings` table with rows `Transcribe` → `alt_r` and `Transcribe + LLM post-process` → `ctrl+alt_r` — defaults `default_bindings()` (INV §2.2: `transcribe` = `alt_r` = Right Alt/⌥), i.e. **a different default key than the Hotkey select**. The 10-full-page chrome shows the live status "Ready Press Ctrl (Right) to record", contradicting the binding table's `alt_r` in the same session (`10-settings-local-full.png` top bar vs Recording card).
- Registry text admits it: "The legacy single Hotkey above stays for back-compat." (`en.json shortcutBindingsDesc`, `settingsRegistry.ts:215-217`).
- Visual defects: the table overflows its 320 px column — both "Reset" buttons are clipped to "Rese" at the right card edge; the Action column wraps "Transcribe + LLM post-process" to three lines and its description ("Record, transcribe, then run the LLM on the result using the active prompt") to five lines; primary input shows raw internal key ids `alt_r` / `ctrl+alt_r` with "Default: alt_r" underneath (`02-recording.png`).
**What to do:** One shortcut system: the bindings list is the only editor, row 1 is mandatory "Dictate" (no delete), additional rows for "Dictate + LLM" etc. Use a key-capture field ("Press keys…" → renders Right ⌃ chip) instead of a free-text combo input. Migrate the stored `hotkey` into the first binding and remove the `hotkey` select from the UI (keep config field read for back-compat, not shown). Rebuild the table as stacked rows: action name (1 line) + key chip + Reset icon; put the long description in a tooltip/inline subtext of one line. Verify which handler actually fires (HotkeyListener uses `config.hotkey`, INV §4.1; bindings resolve via `post_process.rs:64`) and fix the status-bar label so it reflects the binding.

### P0-6. LLM sub-app is fully expanded while disabled, and its copy is wrong
**Evidence:** `06-llm.png`: "Enable LLM" is **off**, yet the rest of the card renders fully active: LLM Provider dropdown + unlabeled 30 px `+` button, LLM Model, API URL (readonly input showing a truncated `https://api.groq.com/openai/v1/chat/compl`), LLM API Key + tiny "Show", an inline "Active prompt:" select that breaks the vertical label-over-control pattern of every other row, a clipped "+ Add" button (`Add` cut off at the right border), and two fully expanded prompt editor rows (name input + × delete + textarea for "Grammar fix" and "Concise reply"). The section is 621 px of enabled-looking UI for a disabled feature.
Also: the API-key placeholder "Leave empty to use main API key" is **false for this path** — `build_llm_provider` only uses `config.llm.api_key` (INV §1.6 notes; fallback exists only in batch suggestions). The registry/localisation description `llmPromptsDesc` ("…the legacy llm.prompt string is used (back-compat)") is developer-facing; it is not visible in `06-llm.png`, so if it starts rendering it is another leak.
**What to do:** When LLM is off, render one collapsed group: title "LLM post-processing", status "Off", one-line purpose ("Fix grammar and punctuation with an LLM after transcription"), and the enable switch. When on, show Provider + Model + API Key in a compact 3-row block (fix the provider "+" → text button "Add provider…" in a modal, or fold it into the provider dropdown). Move prompt templates out of the inline flow into a "Prompt: [Grammar fix ▾] · Manage prompts…" row that opens a modal/drawer; only one prompt is summarised at a time. Fix the API-key placeholder to state the truth (or implement main-key fallback in `build_llm_provider`). Align "Active prompt" label above the control; make "+ Add" a normal-width outline button.
Cross-link: "Dictate + LLM" shortcut binding should show which prompt it uses (`prompt_id: None` → active prompt) — currently invisible (`02-recording.png`).

### P0-7. Exposed controls with no runtime effect (trust-breaking)
**Evidence:** INV §4.3 summary: zero runtime reads for `auto_enter`, `typing_delay`, `notifications`, `backend`, `history_days`, `text_processing`, `always_on_microphone`, `dictionary.path`; `overlay.size` and `overlay.audio_boost` are passed into `CreateOverlayParams` but never read by `create_overlay` / `WebviewOverlay`; `cloud_provider` is used only as a failed-audio label. Each one is presented as a working setting:

| control (screenshot) | what it claims | reality |
|---|---|---|
| `Typing Delay (ms)` = 12 (`03-output.png`) | adjustable typing speed, **no description at all** | `typing_delay`: 0 runtime reads; `OutputHandler::default()` hardcodes 12 (INV §4.1) |
| `Notifications` switch (`03-output.png`) | "Show desktop notifications" | `notifications`: 0 runtime reads (INV §4.1) |
| `Display Backend` (`08-advanced.png`) | select Auto/X11/Wayland/macOS/Windows; **no description** (though `settings.backendDesc` exists unused) and shows Linux options on the macOS mock | `backend`: 0 runtime reads (INV §4.1) |
| `Text Processing` (`08-advanced.png`) | "Apply dictionary replacements" | `text_processing`: 0 runtime reads (INV §4.1); dictionary also has its own page/tab |
| `Always-on microphone` (`02-recording.png`) | checkbox "Keep microphone capture warm between recordings" | backend reads = 0; on non-macOS the UI itself says "not yet honoured on this platform … enabling it has no effect" (`en.json alwaysOnMicrophoneUnsupported`) yet the checkbox stays enabled |
| `Size` / `Audio Sensitivity` (`04-overlay.png`) | overlay size & mic sensitivity | read into params never consumed (INV §4.2) — two placebos in the Appearance card |
| `Provider` select (`01-provider.png`) | choose Groq or OpenAI | self-described as "informational label only … regardless of this selection" (INV §1.1) |
| `Paste Shortcuts` (`03-output.png`) | "Keyboard shortcuts for paste (Linux only)" | shown unconditionally on the macOS mock; Linux-only label; three checkboxes for a niche path |
| `model`, `language`, `streaming`, etc. | — | not all are checked here; treat this table as the minimum to remove |

**What to do:** Policy: *no control in Settings without a runtime consumer*. Either wire it or remove it from the page before the redesign ships. Quarantine candidates under **Advanced › Developer** behind a "Experimental" label (typing delay, custom frame tuning), but do not present placebos as user-facing settings. If a capability is unsupported on the current platform, hide the row entirely (platform-gated `visibleWhen`), don't render a disabled checkbox plus apology.

### P0-8. No first-run or "is it working?" path; nothing validates the required Cloud setup
**Evidence:** The header shows only `Configure your voice dictation preferences` and a Save button (`SettingsPage.tsx:306-327`). There is no checklist, no required-field indicator on API Key, and no test control for Cloud transcription (`01-provider.png` — the only "Verify" buttons belong to local model cards). Error feedback is a single `settings-error` span next to the Save button in the header (`SettingsPage.tsx:326`), far from the culprit; the only inline validation is `api_url_override` shape and audio-device listing (`SettingsPage.tsx:254-270`). `first_run_completed` exists and onboarding writes it (INV §5.1), but Settings has no knowledge of setup state. The live status bar already says "Press Ctrl (Right) to record" (`10-settings-local-full.png`) — the natural place to surface "needs API key", but it doesn't.
**What to do:** Add a top-of-page **Setup card** rendered only while setup is incomplete (`first_run_completed == false` OR cloud with empty `api_key` OR local with no installed/active model):
1. **Transcription source** — segmented Cloud API / On this device (with one-line privacy/where-audio-goes text).
2. **If Cloud:** API key input with "Test & save" (inline result: ✓ Works / error + fix hint, not a header-only error). **If Local:** recommended model card with a single primary "Download" + progress inline.
3. **Your shortcut** — key-capture "Hold these keys" showing the current Right ⌃, hold/toggle mini-choice.
4. "Finish setup" collapses the card and sets the same state onboarding uses. Non-first-run but broken config (empty key) shows a slim amber banner "Cloud transcription needs an API key — Fix" linking to the field.
Also expose a "Test transcription" button in the Cloud panel next to API key/model.

### P1-1. Flat visual hierarchy and full-width controls in a 320 px card
**Evidence:** `src/styles/settings.css`: `.settings-section-title { font-size: var(--font-md) }` (line 38-40) equals `.settings-field-label { font-size: var(--font-md) }` (line 72-73); only weight distinguishes them. Screenshots `01`–`09` show every row as label (14 px semibold) → grey help (11–12 px) → 100%-width control, so a 3-line paragraph and a switch carry the same vertical weight. Controls therefore stretch to 320 px regardless of content: long URLs truncate ("https://api.groq.com/openai/v1/chat/compl" in `06-llm.png`; "https://your-server/v1/audio/transcriptio" in `01-provider.png`), while switches become tiny 36×20 chips stranded at the far right of the row (`03-output.png`, `04-overlay.png`).
**What to do:**
- Section heading 20 px/semibold + 1-line purpose; group sub-headings 11 px uppercase muted inside a section (there are currently **zero** sub-headings in any section, even in 8-item Provider/Recording/Output).
- Standard field row: label left (14 px medium), control right, max 260 px for switches/selects; inputs max-width 420 px; descriptions clamped to one line with an inline "?" expand (or a short help line + docs link).
- Switch = full-row click target, min-height 44 px; action buttons 36 px min; keep one primary (blue) control per viewport.
- Rebuild the `Shortcut binding` table and `LLM provider` `+`/`Show`/`Add` buttons at normal sizes (today `Show` is ~40 px wide and the `+` is icon-only; `02-recording.png`, `06-llm.png`).

### P1-2. Developer vocabulary leaks into end-user labels and help
**Evidence (all literally rendered in the screenshots / `en.json`):**
| location | current text | problem |
|---|---|---|
| `07-history.png` | label "Recent limit (preserve_limit policy)"; desc "'Never' keeps everything; 'preserve_limit' keeps only the N most recent (see Recent Limit below)." | internal enum name and cross-reference instead of plain language |
| `02-recording.png` | "The legacy single Hotkey above stays for back-compat."; option "Hold (legacy)"; desc "Hold: record while the key is held (legacy)." | tells users the default activation mode is legacy; two systems explained rather than unified |
| `01-provider.png` | label "Custom Endpoint URL (Advanced)" inside the main Provider card; desc "See the self-hosted transcription setup docs for details."; hint "Start the server first with `docker compose -f docker-compose.selfhost.yml up -d`" | "(Advanced)" is a tag compensating for bad placement; docker CLI syntax in a consumer settings page; the only docs reference is plain text, not a link |
| `04-overlay.png` | helper under VAD/Overlay: "Waveform sensitivity (higher = more responsive for quiet mics)" for a placebo control; "Visualization preset (built-in and custom themes)" | describes implementation-ish behaviour; "presets" vs "theme" is not disambiguated |
| `06-llm.png` | "API URL — Automatically set by provider"; readonly URL truncated | exposes an internal endpoint as a read-only input; wastes a row and confuses (looks editable, isn't) |
| `05-vad.png` | section named "VAD"; labels "Onset (frames)", "Hangover (frames)", "Prefill (frames)" with "(default: N)" appended to help; placeholder for Prefill shows 2 while default is 6 (INV §1.5) | acronym + audio-DSP jargon; help duplicates the default already shown; placeholder contradicts |
| `02-recording.png` | "Hold Threshold (ms)" / "Silence auto-stop (ms)" / "Max recording length (ms)" | raw ms units and a two-page range spec ("5000-300000; 0 = off", "10000-780000 (~13 min … the raw audio buffer keeps a separate, larger safety backstop)") |
| `08-advanced.png` | "Display Backend" with Auto/X11/Wayland/macOS/Windows | OS names offered as options on every OS; no description rendered |
| `03-output.png` | "Paste Shortcuts … (Linux only)" | platform note rendered as parenthetical on macOS |

**What to do:** Rewrite every label/help to user vocabulary; keep impl notes in comments or an "?" popover. Apply "explain by outcome, not mechanism": "Stops recording after this much silence" with a unit picker; "Keep the microphone warm between recordings (uses more battery)". Section names: "Transcription", "Dictation", "Text output", "Appearance" instead of "Provider", "VAD", "Overlay". Fix VAD prefill placeholder to match default (or remove placeholders once unit controls exist). Make "self-hosted docs" a real link.

### P1-3. Raw millisecond / frame number inputs with no units or friendly bounds
**Evidence:** `02-recording.png`: three numeric text fields (300, 60000, 600000) whose help text carries the ranges and the decoding formula: "Detection uses a 10 s rolling window (stop ≈ N + 10 s); brief isolated words do not reset it. 5000-300000; 0 = off." and "10000-780000 (~13 min, the transcription API limit); 0 = off (recording still stops at ~13 min …)". `05-vad.png`: three more numeric fields (frames) with "(default: 3/5/6)" in help. `04-overlay.png`: "Margin (px)" 30. `03-output.png`: "Typing Delay (ms)" 12 (dead control, no help). `07-history.png`: "Recent limit" 100. That is 9 bare number inputs; only `api_url_override` and audio errors validate inline, and a bad `silence_timeout_ms` value has no error surface until save (if at all — `hotkey_hold_ms`, `vad.*`, `retention_limit` aren't validated, INV §2.3).
**What to do:**
- Replace with unit-aware controls: Silence auto-stop = `Off · 30 s · 1 min · 2 min · 5 min · Custom…` (default 1 min); Max recording length = `Off · 5 min · 10 min · Custom…` (ceiling shown next to custom, not in a paragraph); Hold threshold = `ms` stepper (only relevant in Hold mode); Margin = px stepper with 4–120 practical bounds; VAD frames → hide behind "Advanced tuning" with plain-language presets first ("Light / Balanced / Aggressive silence trimming").
- "0 = off" becomes an explicit `Off` option or switch, never a magic number.
- Show invalid state inline next to the field, block save, and include the allowed range in the error, not only in help.

### P1-4. Section order/grouping follows the config struct, not user jobs
**Evidence:**
- **"Language" is in Provider but isn't a provider setting.** It is a transcription parameter used by both modes; in Local mode it is the only surviving field, stranded beneath "Import model" (`09-provider-local.png`, `10-settings-local-full.png`). Worse, the page header's UI-language `<select>` is also "Language" (`SettingsPage.tsx:312-322`, `aria-label=t("common.language")`, options English/Русский) — two controls with the same accessible name and different meanings on the same screen. Users changing the wrong "Language" is the predictable outcome.
- **History is a 2-row top-level section** (`07-history.png`, 242 px) sitting between LLM and Advanced, while a separate top-level History *page* exists in the app tabs (`10-settings-local-full.png` bottom bar). Retention is a rarely-touched, privacy-flavoured setting and should live with History (gear) or Advanced; its "Recent limit" input stays enabled while retention = "Never (keep everything)".
- **VAD is a top-level section named by acronym** (`05-vad.png`) and it renders backend "Off (no filtering)" while Onset/Hangover/Prefill stay enabled and editable — three irrelevant controls for an off feature, with no section-level disable.
- **Output conflates insertion, typing mechanics, feedback, and platform-specific paste** (`03-output.png`: auto_type/auto_enter/trailing space/translate/auto-submit/audio feedback/typing delay/notifications/Linux paste shortcuts in one card). Audio feedback ("beeps so you know the hotkey registered") is recording feedback, not output.
- **LLM is top-level** although it is a post-processor of output; it is useless without text output and identical in mental model to "Text processing" (dictionary).
- **Advanced is a dumping ground of 4 unrelated things** (`08-advanced.png`): a live feature with misleading name (Text Processing), diagnostics, updates, and **Share profile to device** — a major feature with 5 inline controls (interface select, Start, destination path, passphrase, Export button) sitting at the very bottom of the page, below "Check for Updates".
- **Translate to English** lives in Output, but it's a transcription-language parameter gated by the active local model (`10-settings-local-full.png` shows its orange disabled note). It belongs beside Spoken language, where the gating note is understandable.

**What to do:** Regroup by the five jobs in §2. Within each section order by consequence: what the user came for first; conditionals hidden until parent is on; expert parameters inside a labelled disclosure.

### P1-5. No defaults, no reset, no "modified" affordance
**Evidence:** Defaults are visible only as VAD help parentheticals "(default: 3)" (`05-vad.png`) and as `Shortcut bindings` row sublabels "Default: alt_r" (`02-recording.png`). Elsewhere a user cannot tell whether `300`, `60000`, `600000`, `30`, `12`, `100`, `0.6` are defaults or customised. Only shortcut bindings offers Reset. There is no "Reset all settings", no per-field undo, and the global Save button is the only indication that anything changed (`SettingsPage.tsx:328-334`: disabled when `!hasChanges`). Turning a feature off (LLM, overlay) keeps derived controls editable with no visual dependency.
**What to do:** Show the default value in help/meta for every non-obvious field ("Default: 1 min") and a "Reset" text button on any field whose value ≠ default; add a dot/“modified” marker on the section in the rail; add "Reset all settings" at the bottom of Advanced with confirmation. Hide or disable dependent controls when their parent switch is off (LLM, VAD, overlay, submit-key's trailing space? — keep independent, but VAD/LLM must gate).

### P1-6. Mixed save semantics and out-of-reach error/save UI
**Evidence:** `SettingsPage.tsx`: header Save is disabled unless `hasChanges`; errors surface only in the header (`settings-error`), and only `api_url_override` gets inline validation (plus audio-device error). Meanwhile `ShortcutBindingList` takes no props and writes directly through `list_shortcut_bindings`/`update_shortcut_binding`/`reset_shortcut_binding` (INV §3.2), `LocalModelsPanel` persists `set_active`/`remove` immediately (`handlePersistedConfigChange`, `SettingsPage.tsx:76-81`), and `overlay.theme` Preview / `Export Diagnostics` / `profile_share` act immediately. Save sits at the top-right of a 3400 px page (`SettingsPage.tsx:306-334`), so a user editing the last section must scroll to the top to commit. Nobody can tell which edits are already applied.
**What to do:** Pick one model and commit to it. Recommendation: **auto-save per control** (debounced; visible "Saved / Saving… / Couldn't save — Retry" chip sticky in the header or a bottom bar; inline field-level errors), because the page already has direct-write widgets and no atomic multi-field transaction. Reserve buttons for actions ("Preview", "Test connection", "Export…"). If the product insists on explicit Save: make the bar sticky with "N unsaved changes", scroll to the first invalid field on error, and move direct-write widgets into the same dirty-state model (or visibly mark them "applies immediately").

### P1-7. Long values, clipped controls, and card status noise
**Evidence:**
- Clipping inside the 320 px columns: `Reset` → "Rese" (`02-recording.png`), `+ Add` → `+` and clipped "Add" (`06-llm.png`), endpoint URL input and LLM API URL truncated mid-token (`01-provider.png`, `06-llm.png`).
- Provider card overload (`01-provider.png`, `09-provider-local.png`): installed GigaAM card carries "Installed" (top right), "Verified ✓" badge, "Update available" badge, "247.4 MB License: MIT Catalog", "Languages: ru, en", "Translate to English: not supported" and three to four buttons — of which TWO are blue primary ("Update" and "Select"; in Local mode "Update" is primary and the active state is just the word "Active" squeezed between Update and a disabled Verify). "Delete" is a solid red filled button on every card, the most saturated element in the section.
- Raw language-code dump: 4 lines of comma-separated ISO codes on the downloading Whisper card ("af, am, ar, as, az, ba, be, bg, bn, bo, br, bs, ca, cs, cy, da, de, el, en, es, et, eu, fa, fi, fo, fr, gl, gu, ha, haw, he, hi, hr, ht, hu, hy, id, is, it, ja, jw, ka, kk, km, kn, ko, la, lb, ln, lo, lt, lv, mg, mi, mk, ml, mn, mr, ms, mt, my, ne, nl, nn, no, oc, pa, pl, ps, pt, ro, ru, sa, sd, si, sk, sl, sn, so, sq, sr, su, sv, sw, ta, te, tg, th, tk, tl, tr, tt, uk, ur, uz, vi, yi, yo, zh") — duplicated on both Cloud (`01`) and Local (`09`) screens. No user reads that.
- "Broken" card shows raw error "Missing file: encoder.onnx" in red with only Delete as an action (`01-provider.png`) — no repair/re-download.
- Duplicate progress: top-of-app blue bar "Downloading Whisper large-v3-turbo (multilingual, int8) 50% Cancel" (`10-settings-local-full.png`) duplicates the card's own progress bar and Cancel button (`01-provider.png`).
**What to do:** Card anatomy = name (1 line) + state chip ("Active" | "Installed" | "Downloading 50%") + size; move details behind twisty/“Details”; one primary per card (Download for missing, Select for installed, Update as outline when available); Delete inside a "⋯" menu with confirm. Languages summary → "30+ languages" / "Russian & English" from catalog metadata, never the raw list. Broken → primary "Re-download" or "Remove", keep reason one line. Suppress the global download bar while the Provider section is visible.

### P1-8. No search, no section navigation
**Evidence:** Settings is a 2900–3400 px page with 8 section cards and 47 fields; the app chrome offers only History / Dictionary / Settings tabs (`10-settings-local-full.png`). There is no filter, no anchor list, no deep-linking (`#section`). With 14 language options, 9 overlay positions, 5 local models and 8 sections the user has no way to answer "where is the setting that…" except scrolling 3 columns.
**What to do:** Sticky left rail listing the 5 sections (plus groups under Advanced), an instant filter input ("Filter settings…") that filters fields across sections and expands matches, and per-section deep links so Support/docs can point to "Transcription › Cloud › API key". Keyboard `/` focuses filter. Keep the existing app tabs.

### P2-1. i18n and copy-consistency gaps
**Evidence:** Many user-visible option labels have no `labelKey` and render English in the Russian locale: provider options `Groq`/`OpenAI` (INV §1.1), hotkey option labels (INV §1.2), model names `whisper-large-v3` / `whisper-large-v3-turbo`, `auto_submit_key` options hardcoded in the component (`Off (don't submit)`, `Cmd+Enter (macOS)`/`Super+Enter (other)` — INV §1.3), paste shortcut labels, `Default` in the audio-device list, plus component labels `Show`, `+`, `Add`, `Start`, `Export Diagnostics`, `Exporting…`, `Export profile file…` (some in `08-advanced.png`/`06-llm.png`). Mixed RU/EN will be obvious in a translated build.
**What to do:** Route every visible string through `en.json`/`ru.json`; unit labels ("ms", "px") localise; “Cmd/Super” should be platform-derived, not written as "Cmd/Super" (`translateToEnglishDesc` says "Groq / OpenAI task=translate" — implementation note in help; drop).

### P2-2. Header and chrome
**Evidence:** Header subtitle "Configure your voice dictation preferences" is filler (`SettingsPage.tsx:309`, `en.json description`) and costs a row; UI language select sits between the title and Save with no visible label except the current value "English" (`10-settings-local-full.png`), inviting the confusion with transcription Language described above. The status bar text "Press Ctrl (Right) to record" is genuinely useful but contradicts the bindings default.
**What to do:** Remove the subtitle; move UI language to Appearance with label "Interface language"; keep the title row for page-level actions (search / save state). Make the status bar derive its key label from the live Dictate binding.

### P2-3. Accessibility / interaction risks from the screenshots
- Active segmentation (Cloud vs Local, 01/09) is conveyed only by the blue fill; add a check/weight cue (`aria-pressed` may exist in code — visual state alone is low-contrast in dark theme).
- Switch rows: only the 36×20 switch toggles; the label/help block should be the click target (hit area < 44 px today).
- Icon-only `+` provider action (`06-llm.png`) and narrow `Show` button (`01`, `06`) need accessible names ≥ 32 px targets.
- `Reset` clipping in the shortcut table (`02-recording.png`) suggests horizontal overflow in a 320 px grid — at narrower app widths this will clip more controls; single-column fixes it.
- Contrast of helper text (`--fg-muted` at `font-xs`) against the dark card is low; bump to at least 4.5:1 and ≥ 12.5 px. (Not measured here — verify with the design tokens.)

---

## 2. Target information architecture

### 2.1 Page shell

```
┌ Settings ────────────────────────────────────────────── [Filter settings…] [Saved ✓] ┐
│ ┌──────────────┐  ┌──────────────────────────────────────────────────────────────┐ │
│ │ Transcription│  │  (sticky rail, 200 px)   (single content column, 720–780 px)  │ │
│ │ Dictation    │  │  First-run setup card — only when setup incomplete            │ │
│ │ Text output  │  │  Transcription                                                │ │
│ │ Appearance   │  │  …                                                            │ │
│ │ Advanced ▸   │  │  Advanced                                                     │ │
│ │  · History   │  │  …                                                            │ │
│ │  · Transfer  │  └──────────────────────────────────────────────────────────────┘ │
│ │  · Diagnostics│                                                                │
│ │  · Developer │                                                                │
│ └──────────────┘                                                                │
└──────────────────────────────────────────────────────────────────────────────────┘
```
- One vertical column; **never** a multi-column auto-flow grid (fixes P0-1).
- Rail highlights the section in view; search filters and expands matching fields across the whole page; sections are deep-linkable.
- Header action cluster shows **save state** (auto-save model) or a sticky "N unsaved changes · Save" bar; no error text stranded in the header.
- Remove page subtitle; move UI language selector out of the header.

### 2.2 Sections (5 + Advanced), with contents in order

#### 1. Transcription — *"What turns your voice into text"*
| order | control | source field(s) | notes |
|---|---|---|---|
| 1 | **Source** segmented: `Cloud API` / `On this device`; caption changes with selection ("Audio is sent to Groq" / "Audio never leaves this device") | `active_provider` | Only mandatory choice. |
| 2 | **Cloud panel** (only when Cloud): ① **API key** (password + Show + "Test & save"; required marker + inline error if empty) ② **Model** (`whisper-large-v3` "Most accurate" / `whisper-large-v3-turbo` "Faster") ③ **Spoken language** (`Auto-detect`, 13 languages) | `api_key`, `model`, `language` | API key first. Move `Provider` select out of the UI (or reintroduce only if it actually routes). |
| 3 | **Local panel** (only when Local): ① Active model summary card ("GigaAM-v4 RNNT · Russian & English · 247 MB · **Active**") + Change ② Recommended/other models: at most 2 cards (installed/active + one suggested) ③ **"Manage models (5) ▾"** disclosure: full card list, disk usage "On disk: 494.8 MB", "Check catalog updates", Import model (path/Choose/Import) | `active_provider`, `local_backend`, local model commands | Broken card gets primary "Re-download" and Delete in ⋯. No raw language list. No progress duplication. |
| 4 | **Spoken language** (Local: right after the active model summary) | `language` | Always in Transcription, both modes; filtered options + gating note already exists. |
| 5 | **Translate to English** switch (directly beneath Spoken language) | `translate_to_english` | Keep existing disabled note for local models; rename help to "Transcribe in English, translating from the spoken language" without "Whisper/task=translate". |
| 6 | **Advanced** disclosure: Base URL / Custom endpoint (cloud only) + "Self-hosted server docs →" link; "Use local server" preset button | `api_url_override` | Rename label to "Custom endpoint URL"; remove "(Advanced)" from label, docker compose CLI from help. |

Removed/relocated: `cloud_provider` select (remove or wire), `Provider` label, `Local models` from Cloud mode, `Import model` out of main flow, `Theme`/other sections unchanged.

#### 2. Dictation — *"How recording starts, stops, and sounds"*
| order | control | source field(s) | notes |
|---|---|---|---|
| 1 | **Shortcuts** list: row 1 `Dictate` [Right ⌃] (key capture, no delete); + "Add shortcut" for `Dictate + LLM` [⌃⌥R]; per-row Reset; one-line "Two shortcuts: raw text, or text polished by your LLM prompt." | `shortcut_bindings` (+ migrate `hotkey`) | Single source of truth; replaces the legacy Hotkey select. Key-capture UI, not free-text `alt_r`. Status bar reads from here. |
| 2 | **Activation** segmented: `Hold to record` (default) / `Tap to start, tap to stop`; conditional **Hold threshold** [300 ms stepper] shown only for Hold | `hotkey_mode`, `hotkey_hold_ms` | Drop "(legacy)" from Hold and all back-compat prose. |
| 3 | **Microphone**: device select; then (platform-supported only) "Keep the microphone warm between recordings" with battery note. Remove on platforms where it is not honoured. | `audio_device`, `always_on_microphone` | Hide the checkbox entirely where backend doesn't honour it (unless product chooses to wire it — then keep on macOS only). |
| 4 | **Auto-stop** subhead: ① Silence auto-stop — `Off · 30 s · 1 min · 2 min · 5 min · Custom…` (default 1 min) ② Max recording length — `Off · 5 min · 10 min · Custom…` (default 10 min; ceiling 13 min shown inline on Custom) | `silence_timeout_ms`, `max_recording_ms` | Unit-aware; "0 = off" gone; the 10 s rolling-window explanation lives in a "?" popover. |
| 5 | **Trim silence before transcription** (VAD) — collapsed disclosure, default Off: master switch, quality select (`Balanced (recommended)` / `Fast` / `Best accuracy` → maps to `vad.backend` threshold/silero and wires `vad.enabled`), help "Removes leading/trailing silence to cut transcription cost and time." Advanced frame tuning (onset/hangover/prefill) moves under Advanced › Developer, or a nested "Frame tuning" disclosure with defaults shown correctly (prefill default 6). | `vad.enabled` (new), `vad.backend`, `vad.onset_frames`, `vad.hangover_frames`, `vad.prefill_frames` | Fixes VAD top-level/acronym/always-editable/placeholder-mismatch problems. |
| 6 | **Recording feedback** subhead: "Beep when recording starts and stops" switch + volume slider (inline, disabled when off) + "Play test beep" text button | `audio_feedback` | Moved from Output; `auto_feedback` help trimmed to one line. |

Removed/relocated: `hotkey` select (merged), `shortcut_bindings` legacy paragraph (deleted), `paste_shortcuts` → Advanced (Linux only), `notifications` → removed/hidden until wired, `VAD` section (folded here), `Hold threshold` (conditional).

#### 3. Text output — *"What happens to your words after transcription"*
| order | control | source field(s) | notes |
|---|---|---|---|
| 1 | **Insert text** subhead: ① "Type the text for me" switch (`auto_type`; off state help: "Text is copied to the clipboard instead" — confirm with product) ② "Append a space after each dictation" switch ③ **Submit key after inserting**: `Off (default) · Enter · ⌘ Enter · Shift+Enter` (platform-specific label) | `auto_type`, `append_trailing_space`, `auto_submit_key` | Merges `auto_enter` into this select. One "after transcription" group, adjacent rows. |
| 2 | **LLM post-processing** card: master switch "Fix grammar with an LLM after transcription" (default off). **Off state:** one line "Off — your text is inserted as transcribed." **On state:** Provider select + "Add provider…" text button, Model select, API key password field with corrected help ("Uses this key for post-processing" or implement main-key fallback), Prompt row `[Grammar fix ▾] · Manage prompts…` (opens modal with prompt list + editor). | `llm.enabled`, `llm.provider`, `llm.model`, `llm.api_key`, `llm.prompts` | Everything gated by the switch (today 06-llm shows all controls active with LLM off). Prompt editor leaves the main page. If `auto_submit_key`/shortcuts reference a prompt, expose it on the "Dictate + LLM" row. |
| 3 | Link row: "Personal dictionary →" (opens Dictionary page) | replaces `text_processing` | `text_processing` has no runtime consumer; dictionary has its own tab. |

Removed/relocated: `auto_enter` (delete), `typing_delay` (delete or Advanced › Developer, default 12 ms shown), `notifications` (delete/hide), `paste_shortcuts` (Advanced, Linux only), `audio_feedback` (→ Dictation), `translate_to_english` (→ Transcription), `text_processing` (→ link).

#### 4. Appearance — *"What you see while recording, and in what language"*
| order | control | source field(s) | notes |
|---|---|---|---|
| 1 | **Overlay while recording** switch (default on). Remove the second "Overlay" backend switch entirely. | `overlay.enabled` | One switch, one name. |
| 2 | When on: ① **Position** — 3×3 anchor picker instead of 9-item dropdown ② **Margin** (px stepper; hidden when position = Center) ③ **Theme** — visual thumbnail list/grid with Preview; "Reload" + "Export theme to edit" as secondary actions under "Theme tools" ④ Remove **Size** and **Audio Sensitivity** until they have an effect. | `overlay.position`, `overlay.margin`, `overlay.theme` | `overlay.size` and `overlay.audio_boost` have no runtime effect (INV §4.2); hiding them removes two placebos from the most visual section. If Size gets wired later, expose it then. |
| 3 | **Interface language**: English / Русский select, labelled "Interface language" | i18n (header select) | Resolves the two-"Language" collision. |
| 4 | (Only if `backend` is ever wired) **Display backend** with platform-valid options only. Otherwise omit. | `backend` | Not a user decision today. |

Removed: `overlay.backend` switch, `overlay.size`, `overlay.audio_boost`, backend select, header language select.

#### 5. Advanced — *"Rarely changed, recovery, and diagnostics"* (collapsed groups, never a 4-block dump)
Order groups and rows:
1. **History** — "Keep history for: `Forever (default) · 3 days · 2 weeks · 3 months · Only the N most recent`" (merges `retention_period` + `retention_limit`; the N field appears only for "Only the N most recent", showing default 100). One-line help "Old entries are removed at startup." Link "Open History →". (Putting this in the History page's own gear is also acceptable; choose one home, not two.)
2. **Move settings to another device** — one row "Transfer settings to another device…" opening a modal/panel with the existing QR (LAN) and encrypted-file tabs (interface select, Start/Stop, destination path, passphrase, Export) plus the privacy sentence. `profile_share` must not sit inline at the bottom of a page as 5 bare controls.
3. **Diagnostics** — "Export diagnostics" (button + one-line help; success shown as toast with "Reveal in Finder/Explorer" instead of an inline path); "Crash diagnostics" appears as an alert row at the top of Advanced only when `get_crash_diagnostics` returns a notice (preserve current conditional render).
4. **Updates** — "Check for updates" button + current version; "Voxis vX.Y.Z · Release notes ↗" row. `check_for_update`.
5. **Developer** (collapsed by default, label "Developer options") — Debug mode (with "Open debug folder"); Typing delay (only if kept, default 12 ms); VAD frame tuning (onset/hangover/prefill, defaults 3/5/6); any experimental/unsupported rows quarantined here until wired.
6. **Reset** — "Reset all settings to defaults…" destructive outline button with confirmation. Also per-field reset links across all sections.

Removed from Advanced: `Text Processing` (dead), `Display Backend` (not wired; also platform-inappropriate options), `Paste Shortcuts` unless platform = Linux (then here, under "Platform" or Developer), `debug` stays in Developer, `Share profile` inline block → modal row.

### 2.3 What is removed, merged, or moved (single table)

| current item | disposition |
|---|---|
| `Provider` select (`cloud_provider`) | **Remove** from UI (self-described as informational; only used as failed-audio label). Or make it actually route requests, then keep in Cloud panel. |
| `auto_enter` | **Remove** (superseded by `auto_submit_key`; zero runtime consumer). |
| `auto_submit_key` | **Keep**, relabel "Submit key after inserting"; options Off / Enter / ⌘Enter / ShiftEnter; default Off; include in Text output next to auto-type. |
| `overlay.backend` switch | **Remove**; one overlay switch (`overlay.enabled`). |
| `overlay.size` | **Hide/remove** until it affects the window (INV §4.2). |
| `overlay.audio_boost` ("Audio Sensitivity") | **Hide/remove** until wired (`set_audio_boost` has no callers). |
| `typing_delay` | **Move** to Advanced › Developer (or drop) until wired; show default 12 ms. |
| `notifications` | **Hide** until wired. |
| `backend` ("Display Backend") | **Hide/remove**; not wired and options are platform-irrelevant. |
| `text_processing` | **Replace** with "Personal dictionary →" link. |
| `always_on_microphone` | **Hide on unsupported platforms**; if wired on macOS, keep under Dictation › Microphone with battery note. |
| `paste_shortcuts` | **Move** to Advanced, render only on Linux. |
| `hotkey` select + `shortcut_bindings` | **Merge** into one Shortcut list (Dictate + optional actions), key-capture input; migrate `hotkey` into `transcribe` binding. Fix default mismatch (ctrl_r vs alt_r) and status bar. |
| `vad.backend` + frames | **Collapse** to "Trim silence before transcription" switch + quality preset in Dictation; frame fields → Advanced › Developer; fix prefill placeholder 2→6. |
| `retention_period` + `retention_limit` | **Merge** to "Keep history for" (+ conditional N field); remove `preserve_limit` jargon; move to Advanced › History (or History page gear). |
| `llm.*` + `llm.prompts` | **Gate** everything on "Enable LLM"; prompt editor → modal via "Manage prompts…"; fix "Leave empty to use main API key" copy. |
| `profile_share` | **Collapse** to row + modal/panel (QR tab, encrypted-file tab). |
| `export_diagnostics`, `check_for_update`, `crash_diagnostics_status` | **Group** under Advanced › Diagnostics / Updates as rows with one-line help; export result as toast. |
| `translate_to_english` | **Move** next to Spoken language in Transcription; keep local gating note. |
| `overlay.theme` action buttons | **Keep** Preview; group "Reload + Preview" and "Export theme to edit" under "Theme tools". |
| `api_url_override` | **Move** into Cloud panel's Advanced disclosure; drop "(Advanced)" from label; replace docker CLI with docs link. |
| `audio_feedback` | **Move** to Dictation › Recording feedback. |
| Header UI-language select | **Move** to Appearance as "Interface language". |
| — | **Add:** setup card / first-run path, inline "Test transcription" (Cloud), per-field Reset + visible defaults, "Reset all settings", filter/search, section rail. |

### 2.4 First-run experience (concrete)

1. **Trigger:** show the Setup card at the top of Transcription if `first_run_completed === false` OR (`active_provider !== "local"` AND `api_key === ""`) OR (`active_provider === "local"` AND no installed+active model). It is dismissible only when the minimum is met (Cloud: key present; Local: active installed model). Do not show on every visit once done — collapse to a single "Setup complete ✓" chip in the rail or remove.
2. **Step 1 — Transcription source:** two large segmented cards: "Cloud API (Groq) — fast, needs internet & API key" / "On this device — private, downloads a model (≈250 MB–1.6 GB)". One sentence each, no paragraph.
3. **Step 2 — Credential or model:**
   - Cloud: API key field + "Test & continue" button that calls a real transcription probe on a tiny built-in sample and reports ✓/error inline; required marker. Model defaults to `whisper-large-v3`; one-line "Advanced model settings" link.
   - Local: single recommended card ("GigaAM-v4 RNNT · Russian & English · 247 MB") with one primary "Download" button, inline progress, auto-select when finished; "See all models" link.
4. **Step 3 — Shortcut:** "Press the keys you want to hold" capture box showing `Right ⌃` (current effective binding); radio "Hold to record (default)" / "Tap to start & stop"; note "You can change this later."
5. **Step 4 — "Finish setup"** → collapses card, marks `first_run_completed`, shows a 5-second confirmation toast with "Try it now: hold Right ⌃ and say something".
6. **Recovery states:** empty Cloud key banner (amber, slim) above Transcription; Local mode with zero installed models renders an empty-state card with a Download CTA instead of an empty list + Import form; broken model card surfaces "Re-download" primary, not just Delete; "Test transcription" row in the Cloud panel mirrors the setup test for later diagnosis.

### 2.5 Defaults display and reset rules

- For every non-obvious field, meta text shows the effective default (`Default: 1 min`, `Default: 30 px`, `Default: 12 ms`, `Default: 100 entries`, `Default: Off`), not baked into parenthetical help like VAD does today.
- Any field whose value ≠ default gets an inline "Reset" text button; the rail shows a dot on sections containing modified values.
- "0 = off" is never a value — represent Off as an explicit option.
- Placeholders equal the default only for genuinely empty fields; for VAD (and numeric inputs generally) remove semantic placeholders once unit controls exist. Fix `vad.prefill_frames` placeholder `2` vs default `6` regardless (INV §1.5).
- "Reset all settings" at the bottom of Advanced, with confirmation listing what resets (all except local models on disk; state explicitly).

### 2.6 Local vs Cloud provider panel (behaviour spec)

| aspect | Cloud | Local |
|---|---|---|
| Visible primary fields | API key (first, required), Model, Spoken language | Active model summary, Spoken language (filtered), model download/selection |
| Local model catalog | **Not rendered.** One-line cross-link: "Need offline or private dictation? Use an on-device model →" | Rendered: 1–2 suggested/installed cards; rest under "Manage models (N) ▾"; Import inside Manage |
| Advanced/endpoint | "Custom endpoint URL" in collapsed Advanced inside Cloud panel; docs link; preset button | Not applicable |
| Language handling | Full list + Auto-detect | Filtered to active model's languages; disabled note if no model installed (existing `localGating` copy is good — reuse) |
| Translate to English | Available | Disabled with existing note "not supported by the active local model" |
| Provider select | Omit unless wired to routing | n/a |
| Persistence of the other mode | Switching modes preserves both modes' stored config; say so in the caption ("Your Cloud settings are kept") | same |

This removes the current failure where the Cloud panel begins ~1250 px down (`01-provider.png`) and the Local panel orphans "Language" under Import (`09-provider-local.png`).

---

## 3. Evidence index (quick map)

| finding | primary evidence |
|---|---|
| P0-1 grid scrambling, page heights | `10-settings-local-full.png`, `00-settings-full.png`, `SCREENSHOTS.md` (3416/2901 px), `SettingsPage.tsx:337` |
| P0-2 Cloud setup buried | `01-provider.png` (API key at ~1250 px), `09-provider-local.png`, INV §1.1 notes |
| P0-3 Overlay duplicate switch | `04-overlay.png`, INV §1.4, `en.json overlayBackendDesc/overlayEnabledDesc/overlayBackendRestart` |
| P0-4 auto-enter vs auto-submit | `03-output.png`, INV §1.3, §4.1 (`auto_enter` zero reads) |
| P0-5 hotkey vs bindings, clipped Reset, conflicting defaults | `02-recording.png`, `10-settings-local-full.png` status bar, INV §1.2/§2.2, `en.json shortcutBindingsDesc` |
| P0-6 LLM expanded when disabled, false key placeholder | `06-llm.png`, INV §1.6 notes, `en.json llmPromptsDesc` |
| P0-7 dead controls | INV §4.3, §4.1, §4.2; `03-output.png`, `04-overlay.png`, `08-advanced.png`, `02-recording.png`, `01-provider.png` |
| P0-8 no first-run / cloud validation | `SettingsPage.tsx:306-334`, `10-settings-local-full.png`, INV §5.1 (`first_run_completed`), §2.3 (validation gaps) |
| P1-1 flat hierarchy, tiny controls, truncation | `settings.css:38-46,72-78`, `01`–`09` |
| P1-2 developer copy | `05-vad.png`, `07-history.png`, `02-recording.png`, `01-provider.png`, `06-llm.png`, `en.json` |
| P1-3 ms/frame inputs | `02-recording.png`, `05-vad.png`, `03-output.png`, `07-history.png` |
| P1-4 grouping wrong | `09-provider-local.png`, `10-settings-local-full.png` (two "Language" controls), `07-history.png`, `05-vad.png`, `08-advanced.png`, `SettingsPage.tsx:312-322` |
| P1-5 defaults/reset | `02-recording.png` ("Default: alt_r"), `05-vad.png`, `SettingsPage.tsx:328-334` |
| P1-6 mixed save semantics | `SettingsPage.tsx` (`hasChanges`, header error, `markConfigSaved`), INV §3.2 |
| P1-7 clipped controls / card noise / language dump | `02-recording.png`, `06-llm.png`, `01-provider.png`, `09-provider-local.png`, `10-settings-local-full.png` |
| P1-8 no search / nav | `10-settings-local-full.png`, `SettingsPage.tsx:337` |
| P2 i18n | INV §1.1–1.3 (literal labels), `06-llm.png` (`Show`, `+`), `08-advanced.png` (`Start`, export labels) |

## 4. Residual risks / open questions for the team

1. **Which shortcut path actually triggers recording at runtime** — `hotkey` (`setup/state.rs:183`) vs `shortcut_bindings` (`post_process.rs:64`)? Merging the UI requires product/eng confirmation of precedence and a migration for existing users (`hotkey` value → `transcribe` binding). This should be settled before implementing P0-5.
2. **Auto-type off behaviour** — is text copied to clipboard? Copy must be verified before writing the "off" help string. No clipboard-width setting is exposed today; confirm that's intentional.
3. **`auto_submit` vs chat clients**: the description promises "so chat clients send the message"; on Linux/macOS/Windows this depends on the output backend. Fine to keep, but test per-platform.
4. **Removing dead controls** may surface user complaints only if users were relying on the placebo; keep a short "moved to Developer" note for `typing_delay`/`debug` if helpful, and don't silently delete values from `config.db` (keep config fields for back-compat).
5. **Hidden history controls**: `history_enabled` and `history_days` exist without UI (INV §5.1); decide whether "Keep history for" replaces `history_days` semantics (it already drives retention at startup, `setup/mod.rs:101-115`) and whether a true off switch for history is needed.
6. **Local model metadata**: language-code lists and model sizes come from the catalog; the "30+ languages" summarisation needs a catalog field or a rendered count, otherwise show only languages that match the current Spoken language selection.
7. **i18n debt** is larger than settings labels (provider modal, local panel buttons, status bar); budget a pass so RU doesn't show `Show`/`+`/`Start`/`alt_r`.
8. **Placeholder/not-shown state**: crash diagnostics is only visible when a crash notice exists (`08-advanced.png` note) — make sure the new Advanced layout still reserves a place for it when triggered and stays quiet when not.

---

*Report generated from static screenshots, source, and the inventory. Visual measurements (heights, positions) are read off the 1200×900 captures in `research/settings-redesign/screenshots/`; contrast and hit-target sizes should be re-verified against design tokens during implementation.*
