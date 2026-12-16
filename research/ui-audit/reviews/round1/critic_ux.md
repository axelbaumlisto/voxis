# Round-2 UX / IA critic — FIX_PLAN review (real clicks, v0.2.2 Linux GUI)

Reviewer: areview round-2 UX/IA critic. Fresh context, own Arch Linux container (OrbStack,
`archlinux:latest`, webkit2gtk-4.1, Xvfb 1280x900x24, software GL, no audio device:
`/dev/snd` absent), release binary `voxis-linux-x64-gui` v0.2.2 + resources from the .deb.
Real `xdotool` clicks/keys + `import` screenshots + `tesseract` OCR; 0 source files modified.
Screenshots: `research/ui-audit/reviews/round1/ux-shots/`.

Data reviewed: `FIX_PLAN.md`, `UI_AUDIT_SYNTHESIS.md`, `area-{a,b,c}/report.md` headings,
`research/settings-redesign/SYNTHESIS.md`.

---

## 1. What I reproduced live (claim → observation → evidence)

| Claim in FIX_PLAN / audit | Verified in my container? | Evidence |
|---|---|---|
| Onboarding step 1 "Test microphone" false positive | **YES.** No `/dev/snd`; clicking "Test microphone" prints "Microphone access granted". Settings → Audio Device (same session) says "Could not list audio devices. Check microphone permission." | `onboarding-step1-mic-test-FP.png`, `settings-cloud-scrolled.png` |
| Onboarding teaches AltGr while default is Right Ctrl | **YES.** Step 2: "By default you hold AltGr (right Alt) to record." Step 3: "Hold AltGr in any text field…". Status bar reads "Press Ctrl (Right) to record", Hotkey select shows "Right Ctrl", `config.hotkey=ctrl_r` (sqlite). | `onboarding-step2-altgr-copy.png`, `onboarding-step3-no-input.png`, `settings-top-local.png` |
| Onboarding step 3 "Try it" no real try-it / no skip | **YES.** Step 3 is static text only; actions are "Back" and "Done - take me to the app" (no Skip/Close, no input field). Step labels rendered as chip-like tabs. (I did not conclusively test tab click inertness — clicked active tab only.) | `onboarding-step3-no-input.png` |
| Header error unreadable / overlaps title & clock / reflows page | **YES, strongly.** Pressing Right Ctrl with no device produced: red text in the blue title bar colliding with "Voxis" and the clock ("…un…13:42:57"); a second full-width bright-red banner below with literal "! !" prefix and raw OS error "Failed to get default input config: The requested device is no longer available. For example, it has been unplugged."; the tab bar and Settings header shifted down ~20px (tabs y 171→190, "Settings" 214→238). Error is rendered **twice** (title bar + banner). | `after-record-error.png`, `window-500x400.png` |
| Stale / raw errors | **YES.** "Could not check catalog updates: Could not fetch the remote catalog. Check your internet connection and try again." stays visible inside the Provider card even after switching to Cloud mode and after the unrelated hotkey error; double "! !" seen. Raw serde/type text not re-tested (covered by area-b F02). | `after-record-error.png`, `settings-cloud-top.png` |
| Save button clipped by scrollbar / scrolls away | **YES.** Save at top-right extends into/under the scrollbar rail (right ~10px under the rail, both at 900x700 and 500x400); at the bottom of the page Save is not present at all. Save renders bright-blue/enabled on first open with no edits (no dirty affordance). | `settings-top-local.png`, `settings-bottom.png`, `window-500x400.png` |
| Stretch grid empty cards | **YES.** `settings-bottom.png`: left column is one huge empty bordered card (~490px tall) next to the right column; top rows stretch Provider/Recording cards. | `settings-bottom.png`, `settings-top-local.png` |
| Cloud buried under Local panel | **YES.** In Cloud mode (Cloud highlighted), the Provider card still renders: Local models (GigaAM + Whisper with a 30-language wrapped blob), Download, Import model, then the dead "Provider — An informational label only…" select, and only then Groq API Key and Model — roughly one extra viewport below the fold. Local warning banner disappeared on clicking Cloud **without pressing Save**, while persisted `active_provider=groq` stayed unchanged in config.db. On first launch (fresh config: `active_provider=groq`) Settings opened with **Local (on-device) highlighted** + amber "Local transcription is selected, but no installed local model is active" banner. | `settings-cloud-top.png`, `settings-cloud-mid.png`, `settings-cloud-scrolled.png`, `settings-top-local.png` |
| Dead / duplicate controls | **YES.** Live: dead "Provider" select with developer copy; "Always-on microphone" toggle enabled with in-card "not yet honoured on this platform… enabling it has no effect"; Overlay → "Size" (dead `overlay.size`); Output → "Auto-enter" toggle (dead `auto_enter` or duplicate of `auto_submit_key=off`); shortcut-bindings table squeezed (Action wraps "Transcribe + LLM post-process" 6 lines; 80px Combo inputs) with defaults `alt_r` / `ctrl+alt_r` contradicting actual hotkey `ctrl_r`; import input placeholder clipped to "Folder path or htt". | `settings-cloud-mid.png`, `settings-cloud-scrolled.png` |
| Overlay idle strip | **YES.** Idle overlay = ~320px-wide dashed blue strip at bottom-left (x 30–350, y≈797), visible over the desktop below the app on every screen (also at bottom of Settings/History). Window geometry tool reports separate "Recording Overlay" 320×108 @ (30,762). | `overlay-idle-main.png`, `settings-bottom.png` |
| Overlay recording state | **YES, no pill/orb/text.** Recording shows a red bar equalizer overlaid at bottom-center spanning ~440px (at 500×400 it covers almost the full app width over Settings content). No state label/icon/pill; bars overlay footer/content. | `after-record-error.png`, `window-500x400.png` |
| Overlay default position/theme (`bottom_center` + `metaballs3d` per F1.4) | **Contradicted.** UI shows Position "Bottom Left"; log says `get_current_overlay_theme … returning: default`; window is at bottom-left. `resize_for_theme -> 320x108`. | `settings-cloud-scrolled.png`, `/tmp/voice.log` |
| Min window / small size | **YES breaks.** At 500×400: only the top of one card visible, Save still clipped, error banner + title collision worse, overlay bars cover the remaining content. | `window-500x400.png` |
| No audio device path | Hotkey is correctly detected (`Hotkey released: ControlRight`), then fails at recorder start with raw ALSA/device error surfaced to user. | `after-record-error.png` |

Not independently re-verified (trusting reports, flagged where it affects the plan): cloud 401
flow, Local "Active" badge under Cloud, broken-model warm engine, local model download/import
flows, History/Dictionary specifics, ru locale.

---

## 2. Does F1 fix the real issues?

**Direction is right; F1 covers the P0 set. But it has one factual error, one contradiction,
and several under-specified points that would ship partial fixes.**

### F1.1 Onboarding — mostly right, de-scope P0
- Correct: hotkey copy must be derived from `config.hotkey` (not hardcoded); mic test must
  open a real capture device; Add Skip/Close.
- **Gap (Medium):** Step 1 should not gate on a "Test microphone" that can only fail in a
  no-device environment; the error copy must match what Settings shows ("Could not list audio
  devices…") and offer a Skip/Continue anyway. Plan mentions "понятная ошибка", not the
  continue-anyway path.
- **Over-scoped P0 (Medium):** "Шаг 3 'Try it': реальное поле ввода + попытка диктовки"
  is a mini-feature. On a machine with no mic it will just fail at the last step and undo the
  trust fix. P0 should be: honest copy (remove "Try it" promise → "How it works" / show the
  actual hotkey), add Skip/Close, non-chip step labels; real try-it is P2.
- **Missing (Low):** onboarding "Done" must not leave stale state; Steps 2–3 both mention
  AltGr; plan says steps 2 and 3 — good. Also status-bar "Press Ctrl (Right)…" wording is
  inconsistent with "Right Ctrl" in the select; unify one hotkey label helper (incl. ru).

### F1.2 Status bar / errors / header — right, but under-specified
- **High:** Plan treats the error as one surface; actual UI renders **two** (title-bar text
  + full-width red banner) and both contain raw OS text, with the banner prefixed "! !" by the
  client. Fix must (a) pick one surface (recommend: strip inside header with fixed height, or
  overlay toast), (b) remove the duplicate banner and "! !" prefix, (c) guarantee **zero
  layout reflow** (observed tabs/header shift 20px on error), (d) show an actionable localized
  message (e.g. "No microphone detected — connect one or check permissions") and keep raw
  detail behind a Details/tooltip.
- **High:** "backend already returns codes — check where raw leaks" is optimistic: the
  no-device error arrives as an `anyhow`-style string from `orchestrator::recording`. Regex
  sanitization in the frontend (stripping paths/prefixes) is fragile. Add a typed error code
  enum at the Rust boundary + i18n map, with raw text only in logs/Details.
- **Medium:** Contrast — red (`#ff0000`) on the blue title bar is ~1.2:1 and collides with
  title/clock. Plan's "≥4.5:1" is right, but moving the error out of the title bar into a
  dedicated dark-surface pill/banner is safer than recoloring on `#1e90ff`. Do not turn live
  REC/Transcribing state red-adjacent (REC needs reserved color).
- **Medium:** Plan omits stale-error clearing on **navigation** (Settings→History), window
  close/reopen; add clear on route change too. Also "Could not check catalog updates …
  Check your internet connection" is wrong advice when remote catalog is unconfigured
  (F2.4 addresses the button but not the generic error mapping).
- **Medium:** Save UX — plan covers sticky/dirty/saved/inline-validation. Add: (1) Save must
  be disabled when not dirty (currently bright-blue enabled on first open), (2) unsaved-changes
  guard when leaving Settings/closing window, (3) Save must not sit in the scrollbar rail
  (add right gutter/padding rather than just position:sticky), (4) numeric fields reject
  non-numeric at input time (clamp on blur) not only validation message.

### F1.3 Local/Cloud state — right problem, needs a stronger invariant
- **High:** Observed source-of-truth divergence beyond the audit's "Active badge": fresh
  launch with `active_provider=groq` opened showing Local selected + local-mode warning;
  clicking Cloud hid the banner immediately without Save and left DB at `groq`. Define one
  invariant: UI state = persisted `active_provider` on load; the Cloud/Local control is
  **pending** until Save/Aplly (or switches immediately with explicit toast and DB write).
  Never mix "click changes view but not DB" with "Select model silently writes DB".
  Recommend: explicit Save for provider/API key/model; model "Select" only sets active local
  model and **must not** change `active_provider`; add a cargo/vitest regression for
  load-render consistency.
- **Medium:** In Cloud mode, don't just reorder cloud fields — **hide the Local panel**
  (models list, on-disk, Download, Import) behind a disclosure/link ("Switch to Local"). The
  Whisper card's 30-language blob alone is ~400px; collapse to first 3 languages + "+N".
  In Local mode, hide API key/model.
- **Medium:** Dead "Provider — An informational label only…" select must be deleted from the
  UI (it also has copy saying routing ignores the selection right below the Cloud/Local
  segmented control — directly contradictory). F2.2 lists `cloud_provider`; keep that, and
  ensure the segmented control is the only provider affordance.

### F1.4 Overlay — plan's baseline facts are wrong; fix accordingly
- **High:** F1.4 says "проверить default position/theme (`bottom_center` + `metaballs3d`)".
  Reality: Position = **Bottom Left**, resolved theme = **`default`**, size 320×108. Do not
  hardcode assumptions; read defaults from config/DEFAULT and verify after fix.
- **High:** Idle strip is not a 2px artifact: it is the full 320×108 overlay window visible at
  bottom-left (dashed blue line at y≈797) and it overlays desktop/app footer region. Plan
  should specify: hide overlay (`hide()`) when idle, and ensure click-through
  (`set_ignore_cursor_events(true)`) or hide when the app window is under it; consider
  repositioning bottom-center only when recording if that's the intended design.
- **Medium:** Recording currently draws a red bar equalizer over the bottom of the app window
  (at 500×400 it spans nearly the whole window over Settings). The FIX must include a real
  visual-state surface (pill/orb + "Recording"/"Transcribing" text/icon). Keep the
  env-caveat for transparency on Xvfb, but the bar-overlay/z-order and idle visibility are
  not env artifacts.
- **Low:** reinit duplicate-webview log is correctly included; add a test that after Save
  there is only one overlay webview/window (xdotool/window count in container).

---

## 3. Does the proposed IA (6 sections + Advanced) hold up?

**Sound in principle.** 47 cards / 3416px full-page must be cut; 6 sections + collapsed
Advanced matches what I saw (the page is a schema dump with camera-ready dead controls).
But the plan has a contradiction and several unplaceful settings:

1. **Contradiction (High):** F2.2 says remove `always_on_microphone` from UI, while F2.1
   lists `always_on_microphone` in Advanced. Pick one. Given live evidence (enabled toggle
   with "not yet honoured on this platform… no effect"), hide it on unsupported platforms and
   only show it in Advanced on macOS once implemented — don't ship a dead toggle in Advanced.
2. **Missing from every section (Medium/High):** settings present in `config.db` but not
   mapped anywhere in F2.1/F2.2: `audio_feedback_enabled` / `audio_feedback_volume`,
   `history_enabled`, `debug` (only implied by "diagnostics"), UI `language` (top-right
   selector), and "Clear history". Either place them (suggest: Output → audio feedback
   volume; Privacy & History → history_enabled + clear history; General/Advanced → UI
   language/debug) or mark them explicitly out-of-scope/hidden. Verify the plan against all
   47 inventory keys, not the 15 headline cards.
3. **`shortcut_bindings` (Medium):** Putting the broken table in Advanced is not enough —
   it's editable, its "Combo" values are inert (`update_shortcut_binding` only writes a
   string), its defaults (`alt_r`, `ctrl+alt_r`) contradict the actual hotkey (`ctrl_r`),
   and Save can overwrite edits. Decision: **hide it entirely** until rebind/validation/
   config-changed lands (Phase B), or render read-only + "Reset" and fix defaults. Making
   dead controls editable in Advanced undermines the dead-control cleanup goal.
4. **Overlay section (Medium):** includes `theme` — make sure the theme picker lists
   builtin + user themes and shows the actual default (`default`, not assumed `metaballs3d`).
   `overlay.audio_boost` is listed in Advanced as "margin/boost" in SYNTHESIS; FIX_PLAN
   doesn't decide connect-vs-hide — decide (recommend hide until wired, since `level.rs`
   hardcodes 800.0).
5. **Section cut for Recording (Low):** timings (silence/max) moved to Advanced is good;
   Hold threshold only matters for Hold mode — either keep it next to "Activation mode" or
   note the dependency; "Ignore silence" needs its default checked (`vad_enabled=true`,
   `vad_backend=none` in DB — the single switch must derive truthy correctly, not show ON
   while the backend is none).
6. **F2.3 layout (Medium):** rejecting `align-items: stretch` is right, but don't implement
   with CSS `columns`/masonry — it visually reorders cards and breaks tab/reading order.
   Use CSS grid with `align-items:start` (rows sized to content) or two explicit flex column
   stacks, and single-column below ~700px. The current 500×400 screenshot shows the page is
   unusable before any of this; `minWidth/minHeight` (~720×560) is needed as a floor, with
   the 500×400 acceptance case becoming "stacked single column, no clipping".
7. **F2.3 native controls (Low/Medium):** CSS cannot reliably dark-theme GTK native `<select>`
   popups and the GTK file dialog. Add `color-scheme: dark` on `:root` + launch/GTK dark
   theme (`GTK_THEME=Adwaita:dark`) or replace selects with a custom dark popover; the
   file-dialog light theme needs the GTK setting. (In my run the provider select popup was
   already dark, so verify the exact env where area-b F10 reproduces.)
8. **Cloud/Local IA (High, ties to F1.3):** "Cloud fields on top, Local panel doesn't
   dominate" is necessary but insufficient: hide the inactive provider's panel entirely;
   keep Language/Translate under Transcription for both; put cloud API key/model **above**
   the Local panel in Cloud mode and never render the dead Provider info-select.
9. **F2.4 micro-UX** is accurate and worth doing, add: collapse the model "Languages" blob;
   make "Check catalog updates" absent or disabled with "Catalog source not configured"
   (and don't blame the user's internet); sanitize parser errors; make "On disk" sum actual
   files. All secondary to #2/#3/#8.

### What is over-engineered or lower priority
- Real "Try it" interactive onboarding step (F1.1) — de-scope to P2.
- History per-entry edit/delete (F3) — new feature, not a bug fix; defer behind wrong-empty
  state, filtered count, stray red retry line, in-app Clear confirm.
- Settings search / reset-to-defaults (mentioned in settings-redesign SYNTHESIS, not in
  FIX_PLAN) — fine to leave out; don't add now.
- Phase C schema cleanup of removed fields — not needed; keep F2.2's "fields remain for
  compatibility" stance. But note validation-on-load trap: because removed fields
  (`backend`, `history_days`, `overlay.size`) stay in config and were save-validated but not
  load-validated (SYNTHESIS §2), a corrupt legacy value can still block **all** saves.
  Add load-time sanitization/ignore for these fields (+ test), not just retention validation.

---

## 4. P0 ordering correction (concrete)

The plan's F1/F2 split delays some of the cheapest, highest-impact fixes behind the big IA
refactor. Recommend an F1 quick-wins slice done **first** (small diff, highest trust gain):
1. Backend error codes + single no-reflow error surface; delete duplicate banner/"! !"; map
   no-device error to actionable copy; clear error on provider change/route change.
2. Save button inside content gutter (not scrollbar rail); disabled when clean; dirty +
   "Saved" state; unsaved guard.
3. Hide dead controls immediately via registry gating: `cloud_provider` (Provider select),
   `overlay.size`, `auto_enter`, `always_on_microphone` (Linux), `shortcut_bindings` table.
4. Provider mode: hide inactive provider panel; on load render from persisted
   `active_provider`; stop optimistic view change without persistence; collapse language blob.
5. Onboarding: actual hotkey in copy; mic-test real/error + continue-anyway; Skip/Close.
6. Overlay: hide when idle, click-through, real recording pill; correct default position/theme
   (`bottom_left`/`default`, not assumed values).

Then F2 IA restructure, then F3.

---

## 5. Corrections to tests/acceptance in FIX_PLAN

- Mocked Playwright screenshots won't catch: Save clipped by WebKit scrollbar, real OS error
  strings, native file-dialog theming, overlay z-order/click-through, or provider/DB
  divergence on load. Keep them for layout regression, but add real-binary container smoke:
  - launch fresh → screenshot → assert provider mode matches `config.db.active_provider`;
  - trigger no-device hotkey error → assert **one** error surface, no overlap with title/clock
    (OCR/DOM geometry), page does not reflow (header y unchanged);
  - resize 500×400 / 350×250 → assert min-size clamp and single-column stacking;
  - record → assert overlay has visible text/pill and idle overlay window is hidden;
  - `retention_limit=0` + `retention_period=preserve_limit` → assert history not wiped, and
    corrupt `backend`/`history_days`/`overlay.size` in config.db → app still saves.
- Add Rust unit tests for the error→code mapping (no paths/prefixes/`!` in user copy) and
  load-time validation sanitization; these cannot be reliably done in frontend string munging.

---

## 6. Residual risks / unverified
- Xvfb + software GL: overlay transparency/compositing and z-order may differ on a real
  composited desktop; idle visibility and recording bars-over-footer are still real.
- No audio device in container: happy-path recording (pill/transcribing state, waveform)
  could not be exercised; only failure path + overlay rendering. Local LLM/VAD flows and
  ru-locale copy rely on area reports.
- Native select popup appeared dark in my run (area-b saw light); confirm dark-control fix
  on the env where F10 reproduces (GTK theme may vary).
- I could not verify "Select auto-persists while Cloud/Local needs Save" end-to-end because
  no local model is installed; the inverse divergence (persisted `active_provider=groq` vs
  Local selected on load) was observed directly.
