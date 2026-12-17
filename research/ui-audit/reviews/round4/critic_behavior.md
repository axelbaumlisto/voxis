# Round-5 Behavior / Regression / Edge-Case Review — critic_behavior

Scope: full diff `6b2d568..HEAD` vs `.pi/plans/settings-ui-fixes.md` (v4).
Method: read-only review of the diff + targeted code reads; ran targeted frontend tests
(`bunx vitest run src/lib/__tests__/errors.test.ts src/i18n/__tests__/parity.test.ts src/pages/__tests__/HistoryPage.test.tsx src/hooks/__tests__/useSettings.test.ts` → 65/65 pass).
Did not run cargo tests or the container smoke script (time/read-only budget).

**Verdict: MINOR-FIXES** — architecture and the big handshakes hold up (dirty-close/quit tokens,
overlay hide/show, local-model unload/verify, retention load/save/cleanup, EN/RU key parity
428/428), but there are 4 real behavior regressions plus 2 smaller correctness gaps. None are
data-loss/security blockers.

## Findings (highest severity first)

### F1 [HIGH] VAD toggle can never select the bundled Silero backend
- **Files:** `src/lib/settingsRegistry.ts:101` (`isSileroVadInstalled`), `src/pages/SettingsPage.tsx:821`
- **Why it's wrong:** `isSileroVadInstalled` scans `listLocalModels()` for an installed model whose
  id contains `"silero"`. But Silero VAD is **bundled** at `src-tauri/resources/silero_vad_v4.onnx`
  (`src-tauri/src/audio/vad/silero.rs:158`) and is **not** an entry in the local transcription
  model catalog (`crates/voxis-core/src/transcription/local/catalog.json` has no silero model).
  In production `isSileroVadInstalled(localModels)` is therefore always `false`.
- **Failure scenario:** user turns on "Voice activity filter (skip silence)" → toggle writes
  `enabled=true, backend="threshold"` even though Silero is installed/bundled and supported by
  `build_vad` (`src-tauri/src/audio/vad/mod.rs:109-126`). Plan acceptance for Task 10 explicitly
  requires `backend=silero` when the Silero model is installed. Unit tests pass only because
  `settingsRegistry.test.ts:895` fabricates a fake `LocalModelInfo { id: "silero-vad", status:
  installed }`.
- **Minimal KISS fix:** don't derive Silero availability from the local *transcription* model list.
  Since the ONNX resource ships with the app, either (a) always pick `"silero"` on enable (the
  Rust `build_vad` already degrades gracefully to no VAD if loading fails), or (b) expose a tiny
  backend capability flag/command (`silero_vad_available`) and gate on it, falling back to
  `"threshold"`. Update `isSileroVadInstalled` tests to reflect the real source of truth.

### F2 [MED] "Generate from History" without an API key loses its localized copy + Settings link
- **Files:** `src-tauri/src/commands/suggestions.rs:314`, `src/pages/DictionaryPage.tsx:25-39` (`describePendingError`)
- **Cause:** step 15 changed the backend error from `"No Groq API key configured. Add your API key in Settings."`
  to the plain string `"No LLM API key configured. Add one in Settings."`.
  `describePendingError` matches `/api key.*not configured|no groq api key/i`; the new string
  matches neither (`api key configured` has no `not`). It falls through to `describeError`, which
  for an unstructured string (`code: "unknown"`) returns the raw English detail with
  `showSettings=false`.
- **Failure scenario:** RU UI, fresh install, user clicks Generate from History → banner shows
  English `"No LLM API key configured. Add one in Settings."` instead of
  `dictionary.generateNeedsApiKey`, and the "Open Settings" link (`errorSettingsHref`) is absent —
  the exact first-run unconfigured path this task was meant to fix. `dictionary.generateNeedsApiKey`
  already exists in EN/RU with the new wording, confirming the regex was simply not updated.
- **Minimal KISS fix:** have the Rust command return the structured `missing_api_key` payload
  (`ErrorPayload::new("missing_api_key", ...)`) so `describeError`/`errorAction` handle it in both
  locales; if keeping plain strings, widen the regex to `/api key.*(not )?configured|no (?:groq |llm )?api key/i`.

### F3 [MED] Theme preview leaves the idle overlay visible and interactive after leaving Settings
- **Files:** `src-tauri/src/commands/overlay.rs:225-245` (`preview_visualization_theme` →
  `show_idle_preview_window`), `src/components/settings/ThemeSelect.tsx:42-60,99`
- **Cause:** with the new idle-hide rule, `preview_visualization_theme` explicitly calls
  `show_idle_preview_window(&app)` which *shows* the window with click-through **disabled**
  (`PREVIEW_INTERACTIVE=false`). Nothing hides it again when preview ends: `ThemeSelect` has no
  unmount/blur cleanup, `SettingsPage` unmount does not hide the overlay, and navigating away
  (link, shortcut, hide-to-tray) leaves the window mapped at Idle in interactive mode.
- **Failure scenario:** user opens Settings → Overlay, selects/previews a theme, then navigates to
  History or closes the window to tray. The overlay stays on-screen (idle), swallows mouse clicks
  over the region underneath (interactive), and violates the "idle overlay is hidden / click-through"
  contract from Task 8 until the next recording session emits Idle again.
- **Minimal KISS fix:** hide the preview when leaving the picker: `useEffect` cleanup in
  `ThemeSelect` (or `SettingsPage` unmount) calling `hideOverlay()` (already exists in
  `src/lib/commands.ts:406`), restricted to when a preview was started; also make the command /
  backend re-apply `set_click_through(true)` when hiding. Add a regression test for
  "preview then unmount → hide called".

### F4 [MED] Keyboard-shortcut navigation bypasses the Settings unsaved-changes guard
- **File:** `src/hooks/useSettings.ts:187-292` (`useUnsavedChangesGuard`), `src/hooks/useKeyboardShortcuts.ts:19`
- **Cause:** the guard only intercepts capture-phase anchor `click`, `Escape`, and `beforeunload`.
  In-app navigation via Layout keyboard shortcuts (`H`/`W`/`S` etc. → `navigate()` in
  `useKeyboardShortcuts`) is neither a link click nor Escape, so it navigates away from a dirty
  Settings page with no confirm dialog; the page unmount cleanup then emits
  `settings-dirty-changed=false` and `app://exit-cancelled`, discarding edits. This also happens
  while the discard-confirm dialog is open (acknowledged in the SettingsPage comment at
  `SettingsPage.tsx:250-254`).
- **Failure scenario:** edit a setting, press the History shortcut → navigated away, changes lost
  with no prompt, contrary to Task 3 acceptance ("unsaved guard на навигации/Esc/hide/close").
- **Minimal KISS fix:** expose a module-level "settings dirty" flag (or a small custom event the
  guard answers) that `useKeyboardShortcuts` checks before `navigate`; if dirty, dispatch the
  guard's `requestLeave(() => navigate(path))` (or simply ignore navigation shortcuts while
  `isConfirmOpen`/dirty and let the user use links). One shared check in `handleShortcut`'s
  navigation callback is enough.

### F5 [LOW-MED] Settings save errors are shown as raw English detail (config_validation not mapped)
- **Files:** `src/pages/SettingsPage.tsx:1095-1103` (footer renders `{error}`), `src/hooks/useSettings.ts:160`
- **Cause:** `useSettings.save()` stores `getErrorMessage(err)` (structured detail string) in
  `error`; the footer prints it directly instead of `describeError(t, err)`. For a
  `config_validation` rejection (e.g. corrupt loaded `language`/`dictionary.learning_mode` not
  editable/visible, or backend-only validation like `learning_threshold`), the user sees raw
  English `"retention_limit: retention_limit must be at least 1 when retention_period is
  preserve_limit"`-style text in RU too, and `errors.config_validation`
  (`en.json:47`/`ru.json:47`) is unused here. No field focus is available for these backend errors.
- **Minimal KISS fix:** keep the raw error in hook state but render
  `describeError(t, error).text` in the footer (optionally append detail under a tooltip/`<details>`);
  client-side numeric/URL validation already covers the normal paths.

### F6 [LOW] Own-window guard only covers auto-type; paste mode still injects into Voxis itself
- **File:** `src-tauri/src/orchestrator/transcription/output.rs:37-72`, `src-tauri/src/output/mod.rs:36-42`
- **Cause:** `resolve_output_mode(auto_type, own_window_focused)` returns `ClipboardPaste` whenever
  `auto_type=false`, even if a Voxis window is focused. In that mode
  `copy_and_paste_with_shortcuts` sends a paste shortcut into the focused Voxis input
  (e.g. Settings API-key field). Users who disable Auto-type (the common workaround when they see
  the typing bug) are not protected by the new guard.
- **Minimal KISS fix:** in `resolve_output_mode`, check `own_window_focused` first and return
  `ClipboardOnly` for both AutoType and ClipboardPaste (the existing AutoType-only test still
  passes; add one for `(false, true) → ClipboardOnly`). This also matches the plan's "не печатать,
  clipboard-only" intent.

## Verified clean / no issue found

- **Retention:** load normalization (`preserve_limit`+0 → `never`, limit preserved), save
  rejection with localized wire detail, `cleanup_by_retention(preserve_limit, 0)` no-op and tests
  all read coherent; `config_sqlite` still calls `normalize_config` at end of `load()`.
- **Overlay hide/show & click-through:** `WebviewOverlay::show` hides for Idle/Hidden and shows
  click-through for active states; legacy `show_overlay`/`hide_overlay` use the same policy; grip
  hover handles stay hidden when window hidden; reduced-motion helper is embedded in generated
  theme bundles consistently with `src/theme-engine/motion.ts`.
- **Close/quit handshake:** Rust `SettingsDirtyState` token + ack + unacknowledged-only timeout
  looks deadlock-free; double-dialog is avoided via `closingRef`; cancel/unmount clears pending;
  tray-less close quits; `quit_app` cleans owned socket/pid files and writes clean-shutdown marker.
- **Local models:** `in_catalog` true for catalog entries incl. broken, false for user imports;
  broken card shows Re-download only when `in_catalog`; `verify`/`list`/`set_active` unload warm
  engine; remove resets active provider on backend and frontend mirrors persisted change.
- **History per-entry delete:** scoped `deleteErrors` per card, in-flight dedup, rollback-free
  local removal only on success, structured detail sanitized through `getErrorMessage`.
- **Dictionary:** delete uses `ConfirmDialog`; generate error reset on mode change / dismiss;
  approved list placement/empty state present.
- **Suggestions endpoint/model:** batch provider reuses `build_llm_provider_with_key` honoring
  `llm.api_url`/`llm.model` (test with mockito present).
- **i18n:** EN/RU key sets identical (428/428); all `APP_ERROR_CODES` have `errors.*` entries in
  both locales.
- **E2E testids:** snapshot/settings/local-model specs reference testids that exist in source
  (`local-model-${id}`, `local-models-mode-*`, `settings-section-toggle-Advanced`, etc.).

## Top actions
1. Fix VAD Silero availability source (F1) — the only plan-acceptance behavior that is outright false.
2. Fix the suggestions no-key error mapping (F2) and add a test with the new backend message in EN/RU.
3. Hide preview overlay on Settings/ThemeSelect unmount (F3).
4. Guard keyboard-shortcut navigation while Settings is dirty (F4).
5. Render save errors via `describeError` (F5) and include paste mode in own-window guard (F6).

## Residual risks / not verified
- Did not run `cargo test -p voxis-core --features local-asr` / `cargo test -p voice --lib`;
  Rust-side claims above are from code reading + existing test bodies.
- Did not execute `scripts/container-smoke.sh` (docker/Xvfb not run); its selectors/titles/config
  table schema were spot-checked only (`Recording Overlay`, `^Voxis$`, config table `(key,value)`
  match), OCR/coordinate flows unverified.
- Did not run the full Playwright suite; only selector existence and fixture ids were checked.
- `SettingsPage` dirty-close handshake has intricate effect ordering (`closingRef`,
  `escReplayRef`, `confirmedLeaveRef`); covered by reading and existing tests, but a live
  Escape→Discard→Quit run in a container is still the best confidence check.
