# Voxis UI/UX Audit — Area B (Settings / Dictionary / Overlay / History)

- **Scope:** Settings (save UX, validation, locale, window resizing), Dictionary (CRUD, pending suggestions, learning mode, tall layout), Overlay (enable/position/size/margin/theme preview/export-to-edit/reinit), History (list, search, copy, clear, failed entries, empty state).
- **Environment:** Arch Linux container (amd64 under Rosetta), Xvfb `:99` at 1440×900, `WEBKIT_DISABLE_COMPOSITING_MODE=1`, `LIBGL_ALWAYS_SOFTWARE=1`, `XDG_CONFIG_HOME=/root/.config`, app window ≈900×690 at (270,97). Overlay is a separate frameless window positioned per overlay settings. App log at `/tmp/app.out`.
- **Evidence:** 100 PNGs in `screenshots/` (numbered `01`–`94`, several with `a/b/c/d` variants). Everything cited below was inspected directly from those screenshots or from `/tmp/app.out`; items that could not be confirmed are marked *(not verified)*.
- **Not exercised:** system tray menu (no tray/notification host in Xvfb; app log shows `tray: Post-processing: true/false` at 13:20:52, but no visual evidence exists), History per-entry edit/delete (no such controls exist in `src/pages/HistoryPage.tsx`), microphone/recording (out of scope).

---

## Findings

### F01 — High — Settings: primary Save button is clipped at the right edge in every state/locale
- **Area:** Settings header
- **What's wrong:** The `Save` button is cut off on its right side in the default window size — it runs into/under the vertical scrollbar gutter. It is clipped in English, Russian, clean and dirty states, and becomes worse when a validation banner pushes the header row.
- **Evidence:** `02-settings-top.png`, `52-margin-abc-save-result.png`, `80-typing-delay-validation-error.png`, `85-settings-russian-top.png`, `90-settings-english-restored.png`, `91-window-500x400-settings.png`. In `52` and `80` the error text squeezes the language selector and Save button further, and Save is visibly cut in half.
- **Repro/expected:** Open Settings at default size → Save button's right border is missing. Expected: Save fully visible with padding from the viewport/scrollbar edge; header row should wrap or reserve space for a status/error message instead of colliding with the button.

### F02 — High — Settings: validation errors appear as raw banners in the header, far from the offending field; invalid numeric input is accepted silently
- **Area:** Settings validation / Overlay / Output
- **What's wrong:**
  1. Non-numeric input is accepted into number fields: typing `abc` in Overlay → Margin shows `abc` with only the focus ring, no inline error (`50-margin-abc.png`).
  2. Clicking Save then emits the raw Tauri/serde error in the header: `invalid args 'config' for command 'save_config': invalid type: string "abc", expected i32` (`52-margin-abc-save-result.png`). This is a developer-facing message and is rendered three lines tall on top of the header row, squeezing the Save button.
  3. Range validation for Output fields is also only shown in the header: `typing_delay: typing_delay must be 0-1000, got 2000` (`80-typing-delay-validation-error.png`), while the field itself (Output section, several screens below) shows no error state.
  4. After a rejected Margin save, the screen stays scrolled on the Overlay section where Margin silently shows `30` again — the user must scroll to the top to discover why the save did not happen (`48-overlay-margin-invalid-save.png`, `54-overlay-scrolled-with-error.png` shows the Overlay section with no error present).
- **Repro/expected:** Enter `abc` in Margin, click Save → raw serde error at top, no error next to Margin. Expected: inline field-level error adjacent to the input, input restricted/rejected on blur, no raw Rust error strings; if a global banner is kept, scroll/focus the invalid field and keep the error visible near it.

### F03 — High — Overlay window renders as an opaque black rectangle floating over the app's footer and bottom content on every page
- **Area:** Overlay / global layout
- **What's wrong:** The overlay window (separate frameless window) has a solid dark/black rectangular background that is larger than the visible theme content and sits on top of the Voxis window whenever the app's bottom edge meets the overlay position (bottom-left, bottom-center). On History/Dictionary/Settings it covers the keyboard-hint footer (`h History`, `w Dictionary`, `c Copy`, `Esc Hide`) and the bottom of cards. For the `Default` theme the rectangle contains only a thin blue dashed line, so it looks like an empty black box pasted over the UI.
- **Evidence:** `28-overlay-default-crop.png` (default theme: black box + dashed blue line over the `voxis → Voxis` row), `37-theme-metaballs3d-preview.png`, `38-theme-allaquarium.png`, `39-theme-default-from-allaquarium.png`, `41-theme-metaballs3d-saved-reinit.png`, `43-theme-export-to-edit.png`, `45-overlay-controls.png`, `46-overlay-size-large-selected.png`, `48-overlay-margin-invalid-save.png`, `64-history-copy-toast.png`, `66-history-clear-confirm.png`, `71-history-with-failed.png`, `73-history-after-retry-failed.png`, `87-dictionary-russian.png`, `90-settings-english-restored.png`, `02-settings-top.png` / `30-overlay-enabled-off-dirty.png` (bottom-left black box + dashed line at 280–350×760–850).
- **Caveat:** Xvfb has no compositor and `WEBKIT_DISABLE_COMPOSITING_MODE=1` / software GL is set, so part of the opaque background / missing transparency may be environment-specific *(transparency on a composited desktop not verified)*. The z-order overlap over the app's footer is nevertheless layout reality whenever the overlay is anchored to the bottom of the screen near the app window.
- **Repro/expected:** Enable overlay at Bottom Center (Medium/Large) with the app window open → overlay's black frame covers footer hints, even while not recording. Expected: transparent overlay background (only the animated pill/visual), and/or the app window should not be positioned behind the overlay by default.

### F04 — Medium — History: search with no matches shows the wrong empty state ("No transcriptions yet"), header count stays unfiltered
- **Area:** History / search
- **What's wrong:** Searching `zzz` with 10 entries renders the generic empty state copy: "No transcriptions yet. / Start recording to see your transcriptions here." — implying the user has no history, even though the header still says "View your past transcriptions (10 entries)". No "No results for 'zzz'" message and no quick way to clear the filter.
- **Evidence:** `62-history-search-no-results.png` (also visible with filter `hello` in `66-history-clear-confirm.png` / `67-history-empty-before-refresh.png`).
- **Repro/expected:** History with seeded entries → type `zzz` in search. Expected: "No results for 'zzz'" (and optionally a "Clear search" action); header count should reflect filtered results or be labelled "10 entries total".

### F05 — Medium — History: retrying a failed entry renders a stray red error line outside the failed-entry card
- **Area:** History / failed transcriptions
- **What's wrong:** After clicking `Try Again`, an extra red text line `Transcription failed: API key not configured` appears above the failed-transcription card, outside its red border, while the card itself simultaneously shows `Transcription failed: HTTP 401 Unauthorized — invalid API key. Check Settings → API Key.` Two different error strings for one failure, one of them detached from the card layout.
- **Evidence:** `73-history-after-retry-failed.png` (compare `71-history-with-failed.png`, where the two failed cards render cleanly).
- **Repro/expected:** History with a failed entry and no API key → click `Try Again`. Expected: a single error message inside the card (or a per-attempt status inside the card), no orphaned text between the header and the card.

### F06 — Medium — Dictionary: the entry list (primary content) is below the fold; first row is clipped mid-line at the scroll boundary
- **Area:** Dictionary / layout
- **What's wrong:** Pending Suggestions + Learning mode + Add New Entry cards take the entire first two viewport heights, so the dictionary entries list is fully below the fold at the default window size and only a clipped top edge (or half a row) is visible even at 900×900. After "Approve all" (`24-dict-after-approveall.png`) only the top border of the list panel is visible, giving no feedback that entries were added; the scroll boundary cuts the first row mid-line with no bottom padding.
- **Evidence:** `14-dictionary-tall-900x900.png` (one row visible at the bottom edge, half cut), `17-dictionary-edited.png` (entry row cut at y≈690), `24-dict-after-approveall.png` (list panel body invisible), `25-dict-generate-from-history-error.png`, `87-dictionary-russian.png` (entry `teh → the` half clipped under footer).
- **Repro/expected:** Open Dictionary with ≥1 entry. Expected: entries list visible above the fold (collapse Pending/Learning/Add into compact sections or place entries directly under the header), and consistent bottom padding so a row is never sliced mid-line.

### F07 — Medium — Settings: no visible dirty state, no save confirmation; Save looks identical before and after saving
- **Area:** Settings / save UX
- **What's wrong:** Comparing the header before and after saving (`31-settings-top-dirty.png` vs `32-settings-after-save-disabled.png`) shows an identical blue `Save` button, no "Unsaved changes" indicator, and no "Saved" toast/badge. After clicking Save (`57-save-click1.png`, `58-save-click2.png`, `84-after-save-valid.png`) the only feedback is the disappearance of the error banner (when there was one). Save is only at the top of a 7-screen-long page (`02`–`07`), so the user must scroll to the top to learn whether edits are pending.
- **Evidence:** `30-overlay-enabled-off-dirty.png` (toggle off, dirty) vs `41-theme-metaballs3d-saved-reinit.png` (saved), `31` vs `32`, `83-top-before-save-valid.png` vs `84-after-save-valid.png`, `90-settings-english-restored.png`.
- **Repro/expected:** Toggle Overlay Enabled, scroll up. Expected: sticky Save footer or unsaved-changes indicator; Save disabled or visually distinct when clean; transient "Saved" confirmation after save.

### F08 — Medium — Settings: no minimum window size; layout breaks at 350×250 and scroll viewport mis-sizes at 500×400
- **Area:** Settings / responsive layout
- **What's wrong:** The window can be resized down to 350×250. At that size the header row collapses: the language selector and Save button overlap/clip each other, the body collapses to an empty grey strip with no readable card content, and only the tabs and footer remain functional. At 500×400 the scroll viewport ends mid-card ("…anywhere." clipped) with a large unused empty band between the clipped card and the footer, and no visible scrollbar indicating the page is scrollable.
- **Evidence:** `91-window-500x400-settings.png`, `92-window-350x250-settings.png`, `93-window-restored.png`.
- **Repro/expected:** Resize window to 350×250 (WM allows it). Expected: enforce a minimum window size (e.g. ~800×600) or reflow header controls/content so nothing overlaps or disappears; scrollbar should be visible in compact viewports.

### F09 — Low — Russian locale: title-bar status string is ungrammatical / missing punctuation
- **Area:** i18n / Russian locale
- **What's wrong:** Russian status bar reads `Готов Нажмите Ctrl (Right) для записи` — literal concatenation of "Ready" + "Press Ctrl (Right) to record" with no separator or inflection. Other Russian strings (tabs, Settings headers, Dictionary, footer hints) are translated and fit, and the layout holds at default size (only the Save clipping from F01 applies).
- **Evidence:** `85-settings-russian-top.png`, `86-history-russian.png`, `87-dictionary-russian.png`, `88-settings-output-overlay-russian.png`, `89-settings-russian-top-check.png`, `90-settings-english-restored.png`.
- **Repro/expected:** Switch language to Русский. Expected: `Готов. Нажмите Ctrl (Right) для записи` (or separate status and hint strings).

### F10 — Low — Native `<select>` dropdowns render with the light/white system theme against the dark UI
- **Area:** Settings / Overlay, language, theme, learning mode selects
- **What's wrong:** Opening the Position dropdown shows a white popup list with black text and a blue default highlight, clashing with the dark custom-styled controls around it. Same native popup is used by the language, Size, Theme, Audio Sensitivity and Learning mode selects.
- **Evidence:** `33-overlay-position-dropdown-open.png` (white list with 11 positions), `36-theme-dropdown-open.png`, `85-settings-russian-top.png`, `90-settings-english-restored.png`.
- **Repro/expected:** Open Position dropdown. Expected: dark-themed listbox consistent with the app, or at least matched colors/fonts.

### F11 — Low — Dictionary: "Generate from History" error is stale, undismissable, and remains after switching learning mode
- **Area:** Dictionary / pending suggestions
- **What's wrong:** Clicking `Generate from History` without an API key shows `No Groq API key configured. Add your API key in Settings.` in red inside the Pending Suggestions card. The message has no dismiss action, remains visible after changing Learning mode to "Review first (I approve)" (`26-dict-learning-mode-changed.png`) and alongside "No pending suggestions." copy, and the button stays enabled for repeated identical failures. There is no link/shortcut to Settings → API Key.
- **Evidence:** `25-dict-generate-from-history-error.png`, `26-dict-learning-mode-changed.png`, `19-dict-pending-suggestions.png` / `20` (clean 0-pending state).
- **Expected:** Dismissable/transient error, cleared when the user leaves/retries, with a direct way to open API key settings.

### F12 — Low — History: failed-transcription cards lack timestamp/language/duration metadata and sit above the search field
- **Area:** History / failed entries
- **What's wrong:** Failed cards show only the error text and `Try Again` / `Dismiss` buttons; unlike history cards they have no timestamp, language badge or duration, and they are stacked above the Search input so the search filter does not apply to them. Long error text wrapping inside the card is correct (positive), and `Dismiss`/`Try Again` are wired (log: `Failed audio removed: id=002`, retry re-runs transcription).
- **Evidence:** `71-history-with-failed.png`, `72-history-after-dismiss-failed.png`, `73-history-after-retry-failed.png`; `/tmp/app.out` 13:27:17–13:27:18.
- **Expected:** Consistent metadata on failed cards and a clear placement (e.g. collapsible section or below the search field) so search and empty-states behave predictably.

### F13 — Low — History: no per-entry edit/delete; bulk Clear uses native `window.confirm` (dialog not captured)
- **Area:** History / management
- **What's wrong:** History entries only offer `Copy`; there is no way to edit or delete a single entry (verified in `59-history-seeded-top.png`, `71-history-with-failed.png`; `src/pages/HistoryPage.tsx` has only `handleClear`). Clearing is all-or-nothing via `window.confirm(t("history.confirmClear"))`, a blocking browser dialog inconsistent with the dark custom UI. Screenshot `66-history-clear-confirm.png` already shows the cleared state (0 entries, empty state), so the confirm dialog itself was not captured *(native confirm appearance/behaviour not verified; `67-history-empty-before-refresh.png`, `69-history-clear-immediate.png`, `70-history-clear-later.png` track post-clear state)*. After clearing, the stale search term (`hello`) remains in the search box.
- **Expected:** Per-entry delete (and rename/edit if supported) with an in-app confirmation; clear confirmation themed in-app; reset search filter when history is cleared.

### F14 — Low — Dictionary: entry rows are clipped by the scroll container/footer without bottom padding
- **Area:** Dictionary / list layout
- **What's wrong:** The first/last visible entry row is sliced horizontally at the bottom edge of the scroll area (English `17-dictionary-edited.png`, Russian `87-dictionary-russian.png` where `teh → the` and `Изменить`/`Удалить` are half cut off).
- **Expected:** Bottom padding equal to the gap above the footer so rows never end mid-height at the viewport edge.

### F15 — Low — Settings: local model card content clipped mid-line inside the Provider card
- **Area:** Settings / Provider
- **What's wrong:** The "Whisper large-v3-turbo (multilingual, int8)" card shows the language list cutoff at its bottom border mid-line (`… fr,` then a clipped second line) with no internal scroll or expand affordance; only the `GigaAM-v4` card is fully readable. Same clipping in English and Russian.
- **Evidence:** `02-settings-top.png`, `85-settings-russian-top.png`, `90-settings-english-restored.png`.
- **Expected:** Remove the fixed card height / clamp text with a "more" affordance, or allow the card to grow.

### F16 — Low — Overlay reinitialize after first save logs a duplicate-webview failure
- **Area:** Overlay / save & reinit
- **What's wrong:** On the first save after changing overlay settings the app logs `WARN voice_lib::overlay_native: Webview overlay failed: Failed to build overlay webview: a webview with label 'overlay' already exists` (`/tmp/app.out` 13:16:52, during `reinit_overlay: margin=30, position=bottom_center, size=medium`), immediately followed by successful theme/state re-emission and resize. Visually the overlay still appeared afterwards (`41-theme-metaballs3d-saved-reinit.png`, `45-overlay-controls.png`), so the duplicate-window leak is not clearly user-visible *(visual impact of the failed build not verified)*, but it indicates the old overlay webview is not torn down before rebuilding.
- **Expected:** Destroy/reuse the existing `overlay` webview on reinit; no warning/error on save.

### F17 — Low — Transient full-window black frame while typing in Margin field
- **Area:** Settings / rendering
- **What's wrong:** `47b-margin-abc-typed.png` captured only the overlay pill on a fully black screen (app window not painted), while the preceding and following shots (`50-margin-abc.png`) render normally. Likely a WebKit redraw/compositing stall under software GL or a capture timing artifact *(uncertain, environment-dependent)*.
- **Expected:** Window repaints reliably when the overlay preview and settings interact; investigate if reproducible on a real compositor.

### F18 — Low — Settings text was fully selected during the silence-timeout validation check; error not visible
- **Area:** Settings / validation coverage
- **What's wrong:** `94-silence-timeout-validation.png` shows the entire Settings content highlighted (blue selection over all labels/cards) and no validation message in the viewport. The silence-timeout validation error therefore could not be confirmed from the screenshot *(not verified)*. This is likely a stray Ctrl+A/selection artifact from the scripted input rather than an app bug, but it makes the screenshot unusable as evidence.
- **Expected:** Re-verify Silence auto-stop out-of-range validation with a clean shot (field + error message visible).

---

## Positives observed

- **Dictionary CRUD & learning:** add (`10-dictionary-add-filled.png`, `11-dictionary-added.png`), inline edit (`15`–`17-dictionary-edited.png`, `voxis → Voxis App`), delete (`18-dictionary-after-delete.png`), pending suggestions header with count and approve/approve-all (`19`–`24-dict-after-approveall.png` — 5 entries persisted), learning-mode select (`26-dict-learning-mode-changed.png`) all work and Russian labels fit (`87-dictionary-russian.png`, `Изменить`/`Удалить`, `Добавить`).
- **Dictionary error clarity:** missing API-key error for "Generate from History" is clear and actionable, even if persistent (F11).
- **Overlay previews:** theme dropdown switches the live overlay immediately (`37-theme-metaballs3d-preview.png`, `38-theme-allaquarium.png`, `39-theme-default-from-allaquarium.png`), all three themes render (metaballs 3D, All Aquarium fish, Default dashed-line idle), Size `Large` applies after save (`46-overlay-size-large-selected.png`, log reinit `size=large`), and position dropdown offers all 9 positions including Bottom Center (`33-overlay-position-dropdown-open.png`, `34`, `35`).
- **Export to edit:** inline confirmation `Editing copy: /root/.config/voxis/themes/metaballs3d_custom` appears under the buttons (`44-theme-export-result-scrolled.png`, log `Exported theme metaballs3d to metaballs3d_custom`) — clear, if visually subtle.
- **History basics:** seeded list with timestamps, language badges (`en`/`ru`) and duration (`59-history-seeded-top.png`, `60`, `61`), long transcript truncates cleanly with ellipsis (`59`), Russian text renders (`59`), search filters correctly (`63-history-search-hello.png`), Copy shows a green `Copied!` toast that auto-expires (`64`, `65`), failed cards wrap very long error text inside the red border without colliding with Try Again/Dismiss (`71`), dismiss and retry are wired (`72`, `73`, log).
- **Settings content:** two-column section layout is readable at default size (`02`–`07`), Output toggles/slider/typing-delay/beeps controls respond (`75`–`82`), Russian locale translates headers, cards, hints, dropdowns and footer keys (`85`–`89`), and switching back to English restores the layout (`90-settings-english-restored.png`).
- **Window restore:** after resizing tests the window restores to the original size cleanly (`93-window-restored.png`).

---

## Coverage matrix (screenshots)

| Area | Screenshots |
|---|---|
| Empty/initial + Settings scroll | 01–07 |
| Dictionary | 08–27, 87 |
| Overlay (default crop, toggles, position, previews, export, controls, size, margin) | 28–58 |
| History (seeded, search, copy, clear, failed) | 59–73 |
| Output settings | 74–84 |
| Russian locale | 85–89 |
| Window min-size resize | 91–93 |
| Silence-timeout validation | 94 |

*Report generated during recovery after the original audit session timed out; app source was not modified and the audit container was removed after report generation.*
