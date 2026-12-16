# Round-3 Code-Feasibility Critique — Settings/UI Fix Plan

Reviewer: areview round-3 CODE-FEASIBILITY critic (fresh context).
Target: `.pi/plans/settings-ui-fixes.md` (Tasks 1–15) vs actual repo (HEAD 5022027) + live Voxis v0.2.2 Linux GUI in an Arch container.
Live artifacts: `research/ui-audit/reviews/round2/feasibility-shots/01..07*.png`. Container `feas-rev` and `archlinux:latest` removed.

Verdict: **NEEDS-FIXES** — the plan is directionally right, every P0 symptom is real and reproduced live, and most File lists are close. But several tasks name the wrong file/layer, omit required files (some acceptance criteria cannot be met with the listed Files), contain one contradiction (Task 1), and rely on two things that do not exist yet (snapshot infra, a real mic probe). None are architectural blockers; all are fixable in the plan text.

## Live proof captured (v0.2.2 binary, Xvfb 1280x900, no audio device)

- **Onboarding (01–05):** default hotkey in v0.2.2 is `ctrl_r` (log: `Starting hotkey listener for: ctrl_r`). Status bar says "Press Ctrl (Right) to record", but step 2/3 copy says "hold AltGr (right Alt)" (`en.json:317,319`). Step 2 screenshot 03.
- **Fake mic test (02):** clicking "Test microphone" with zero audio devices printed "Microphone access granted". `OnboardingPage.tsx:60-76` only calls `listAudioDevices()`; there is no capture probe.
- **Onboarding completion writes defaults (config.db):** `overlay_position=bottom_left`, `overlay_theme=default`, `overlay_backend=webview`, `backend=auto`, `history_days=30`, `active_provider=groq`, `retention_period=never`, `retention_limit=100`. Flat key names (`overlay_position`, `overlay_size`, …), not nested JSON.
- **Idle overlay visible at bottom-left (01, 05):** 320×108 "Recording Overlay" window at (30,762), visible dotted strip in idle. Theme reported `default`.
- **No min window size:** `xdotool windowsize 2097157 400 300` → window became 400×300. No clamp.
- **Settings v0.2.2 (06):** Save button sits in header touching the scrollbar; 8 sections (Provider, Recording, Output, Overlay, VAD, LLM, History, Advanced), 2-column grid; Local-models wall fills the Provider card even with `active_provider=groq` and Cloud tab selected; "Check catalog updates" visible though `REMOTE_CATALOG_URL=""` in this build.
- **Corrupt config blocks Save with raw error (07):** set `backend=bogus`, `history_days=0`, `overlay_size=huge` in config.db, restarted, switched to Local, clicked Save. Header showed: `backend: Invalid backend 'bogus'; overlay.size: Invalid overlay.size 'huge'; history_days: history_days must be 1-365, got 0`. Save aborted, DB unchanged. Text overlapped the language select / Save button (no reflow, not localized, no error code).

## Prioritized feasibility corrections

### P0 — acceptance cannot be met with listed Files/Steps

1. **Task 2 — missing `src/lib/status.ts`, `src/lib/__tests__/status.test.ts`, `src-tauri/src/error.rs`.**
   - `src/lib/status.ts:33` prepends `"! "` to errors (`getStatusText`) and `getStatusIcon` returns `"!"`; `getStatusClass` returns `"error"` whenever an error exists, **overriding recording/transcribing** (`status.ts:19`) — directly contradicts the acceptance "Recording/Transcribing приоритетнее error". `status.ts` is not in Task 2 Files.
   - `src/lib/__tests__/status.test.ts` currently asserts the opposite ("error takes precedence over state", `"! API Error"`). Must be listed as updated.
   - `src-tauri/src/error.rs:23-41` is the single choke point where every command error becomes `e.to_string()` via `cmd_err()`. Introducing typed `{code, detail}` errors for cloud/recording/import/catalog requires changing this trait (or adding a parallel typed error) — it is not in Task 2 Files.
   - Producers confirmed: `src-tauri/src/orchestrator/transcription/error.rs:21` emits raw `"error"` string, `orchestrator/state.rs:150`, `orchestrator/recording.rs:836`; `Layout.tsx:132` renders `<span className="header-error">` **and** `Layout.tsx:137-139` renders the same error in the status bar → two surfaces, not one. Live screenshot 07 shows the header error also colliding with controls.
   - `local_models.rs:118` (`LocalModelError{code,message}`), `localModelErrors.ts`, and `localModelErrors.test.ts` are the model to copy; `en.json:8` `"error": "Error: {{message}}"` plus `"! "` is the source of duplicate prefixes. `useRecording.ts` listens only to `string` "error" (`useRecording.ts:82-84`) and clears error only on `transcription` and manual `start()` — not on `state-changed: recording`, provider/model/route change (`config-saved`), so clearing needs new listeners, not just a type change.

2. **Task 1 — acceptance contradiction + retention validation absent + exact normalization point.**
   - "`retention_limit=0` c раузе `preserve_limit`" must be one semantics: either 0 = unlimited (then `preserve_limit ⇒ limit ≥ 1` cross-field validation must NOT reject 0; keep UI min 1) or 0 is invalid. Current plan states both.
   - `validate_config` (`validation.rs:100-160`) does **not** validate `retention_period` or `retention_limit` at all today (only language/backend/learning_mode/overlay position+size/typing_delay/history_days/learning_threshold/guard/hotkey). Cross-field validation and policy enum validation must be added there.
   - `cleanup_by_retention` data-loss confirmed at `history_sqlite.rs:99-112` (`NOT IN (SELECT ... LIMIT ?1)` with 0 deletes all).
   - Exact normalization point: end of `ConfigSqliteStorage::load()` (`config_sqlite.rs:150-333`) calling a new `normalize_config(&mut AppConfig)` in `validation.rs`. That covers `get_config` (`commands/config.rs:14`), setup (`setup/mod.rs:45`) and `mark_first_run_complete`. Do NOT normalize only in setup. Keys are flat (`backend`, `history_days`, `overlay_size`, `overlay_position`, `overlay_theme`, `overlay_backend`).
   - Remove save-time rejection of inert/hidden fields in `save_config` (`commands/config.rs:46-52`); live screenshot 07 proves whole-config validation blocks Save. Keep validation for active fields (or replace with sanitize-on-save). Note `test_invalid_typing_delay` / `test_invalid_overlay_size` etc. in `validation.rs` assert the old validate_config contract — tests must be updated to reflect which fields remain validated.
   - `history_days` is not used by cleanup at all (`setup/mod.rs:101-109` passes only `retention_period`/`retention_limit`); it is effectively inert, as the plan implies.

3. **Task 5 — warm-engine invalidation path is not what the Files imply.**
   - `local_model_set_active` (`commands/local_models.rs:663-712`) loads config, saves it, and never touches `LocalModelHost`; it does not even take `State<Arc<LocalModelHost>>`. Install/import/remove already pass the host as `ModelUnloader` (`local_models.rs:492,574,653`), but `local_model_verify` (`:556`) and `local_models_list` (`:472`) do not. So "broken/deleted model invalidates warm engine" needs: verify/list to receive the unloader/host and call `unload_if` when a model becomes broken, and decide whether `set_active` must unload the previously warm model. Name these signatures in Steps; `setup/state.rs:233` registers `Arc<LocalModelHost>`.
   - `LocalModelsPanel.handleSelect` (`LocalModelsPanel.tsx:185-190`) calls `service.setActive(id)` which immediately persists via backend (`run_set_active` sets `active_provider=local` + `local_backend`). The plan must choose dirty+Save or explicit "Use this model" confirmation and update `e2e/local-models.spec.ts` accordingly.
   - Fresh-config provider: default `active_provider` is `groq` (live config.db); v0.2.2 UI wrongly shows the Local wall in Cloud mode because `Provider` section renders both active-provider custom panel and local list. Hiding inactive panel is in Files (LocalModelsPanel/SettingsPage), but note the `Provider` section in the screenshot shows **only** the Local panel above the fold; cloud fields are below, so "Cloud-поля сразу видны" requires reordering fields within the section, not just hiding one pane.

4. **Task 8 — two wrong premises and missing click-through implementation.**
   - Defaults single-source already exists since commit `5329984` (`consts.rs:244,259`; `config/mod.rs:589-610`; confirmed via `git show --stat 5329984`). The v0.2.2 `bottom_left`/`default` values came from that older binary saving full defaults in `mark_first_run_complete` (live config.db). On main this is a **regression test** task, not a code fix. Decide compat policy: upgraded users keep valid `bottom_left`/`default` (both still valid; `default` theme still ships); if intentional migration to `bottom_center`/`metaballs3d` is wanted, add a one-time migration (not in plan). Fix doc rot: `setup/state.rs:74` says "always `default`" but returns `DEFAULT_OVERLAY_THEME = "metaballs3d"`.
   - `webview.rs:651-660` `hide()` explicitly does **not** hide the OS window ("we don't actually hide … just emit Idle"). Idle-hide requires `w.hide()` (plus `show()` symmetry on REC/Transcribing). `set_ignore_cursor_events` is absent repo-wide; click-through must be added in `overlay_native/webview.rs` (and verified: Xvfb can check state/geometry, but real click-through hit-testing is best-effort there — xdotool clicks may still be delivered; document the limits). Theme preview (`overlay_manager.rs:141-155`) shows `Idle` and depends on a visible window; hiding in idle must special-case preview, and user drag/resize grip live on the overlay window — hiding at idle removes that affordance; acceptance should say how dragging works when hidden.
   - Verify filter: `cargo test -p voice --lib overlay` is a valid command (package `voice` in `src-tauri/Cargo.toml:2`, lib `voice_lib`, workspace member `Cargo.toml:10`), but it only matches test names containing "overlay" (`test_overlay_*` in `overlay/mod.rs`, `test_overlay_label_constant_is_stable`); `test_event_names_are_stable` and any new `test_default_*` will be skipped. Either add `test_overlay_` prefix to new tests or use `cargo test -p voice --lib`.

5. **Task 15 — auto-type guard is in Rust, not `useRecording.ts`.**
   - Typing happens at `src-tauri/src/orchestrator/transcription/output.rs:29` → `src-tauri/src/output/mod.rs:208` (`type_text`). Hotkey-driven dictation never goes through the frontend, so a `src/hooks/useRecording.ts` guard cannot prevent inserting into Voxis's own Settings window. Missing files: `src-tauri/src/output/**` and `src-tauri/src/orchestrator/transcription/output.rs` (and/or `dispatch.rs`). Feasible implementation: before `type_text`, check `app.webview_windows().values().any(|w| w.is_focused().unwrap_or(false))` and skip typing (optionally keep clipboard copy) — cross-platform Tauri API, no new platform crates.
   - Suggestions hardcode confirmed: `commands/suggestions.rs:96-104` uses `GROQ_CHAT_URL` and `"llama-3.3-70b-versatile"`; doc comment lines 85-89 says so. `batch_api_key` fallback (`llm.api_key` → top-level `api_key`) already exists at `:108-119` with tests, while live `build_llm_provider` (`llm/provider/mod.rs:53-61`) uses only `llm.api_key`. Acceptance wording "либо реально поддержан, либо копия исправлена": fallback IS supported for suggestions; fix copy or extend live pipeline, pick one.
   - Duplicate-webview reinit is already addressed on main: `OverlayManager.init_lock` (`overlay_manager.rs:12-19,39-49`), `ensure_init`, and synchronous `old.destroy()` before rebuild (`webview.rs:180-190`). Task 15 item should be "verify + regression test", not assume a known code bug.

### P1 — missing files / wrong assumptions that will cause rework

6. **Task 3 — missing `src/pages/settingsRenderers.tsx` and `src/lib/settingsRegistry.ts`; drop `setup/window.rs`.**
   - `convertToTypedValue` (`settingsRenderers.tsx:64-73`) converts integer strings to numbers but passes non-integer strings (e.g. "abc", "3.14") through as strings; these reach `AppConfig` numeric fields and serde returns the raw `invalid type: string, expected u32` error on Save. Inline validation needs a numeric widget mode, which lives in `settingsRenderers.tsx` + registry (`widgetType: "input"` for hotkey_hold_ms:177, silence_timeout_ms:188, max_recording_ms:199, typing_delay:324, overlay.margin:378, vad.*:428-451, retention_limit:518) — neither file is in Task 3 Files.
   - `setup/window.rs` only handles `WindowEvent::Focused`; window creation/size comes from `tauri.conf.json:17-18`. `minWidth`/`minHeight` belongs in `tauri.conf.json` only (live: 400×300 resize accepted today, so the fix is testable).
   - `useSettings.ts` has `hasChanges` (JSON.stringify) and `error`, but no dirty-field set / saved-confirmation state; Save disabled condition is only `!hasChanges || saving || !apiUrlOverrideValid` (`SettingsPage.tsx:328-337`) with no reason. Unsaved navigation guard needs a router/blocker decision (no existing guard found) — add to Steps.
   - `status.test.ts` update (see P0 #1) also applies if headers change error text.

7. **Task 4 — missing entry point files + hotkey helper source.**
   - Hotkey formatting already exists in `src/lib/status.ts:74-95` (`formatHotkey`/`formatHotkeySimple`, used by `useHotkeyDisplay.ts`); `"alt_r"` → "Alt (Right)", not "AltGr". Task 4 Files omit `src/lib/status.ts` and `useHotkeyDisplay.ts` (either import it in OnboardingPage or add a helper).
   - "Run onboarding again" entry in Settings requires editing `settingsRegistry.ts` and/or `SettingsPage.tsx` (currently no such key/component); both are absent from Task 4 Files (only `OnboardingPage.tsx` listed).
   - Backend: `commands/onboarding.rs` has only `is_first_run`/`mark_first_run_complete`; `list_audio_devices` exists (`commands/recording.rs:46`). A real capture probe is a new command (open default input via cpal / audio module, return typed error); Steps say "Реальный probe микрофона в бэкенде" without naming the probe semantics or its error code (ties into Task 2). Live proof of current fake behavior in screenshot 02.
   - No Skip/Close, no `aria-current`, `StepNav` uses `<span>`/`opacity` (`OnboardingPage.tsx:31-46`), no checklist; those are pure added work — acceptable, but acceptance "primary-кнопки Next/Done" needs CSS button class conventions (`.primary` exists).

8. **Task 9 — tray failure is fatal at startup; localization needs rebuild hook.**
   - `tray::setup_tray(app, &paths_ref)?` in `setup/mod.rs:83` aborts app startup on tray failure (Linux without StatusNotifier/missing appindicator). "Корректно при отсутствии tray" requires making that call non-fatal — `src-tauri/src/setup/mod.rs` is missing from Task 9 Files.
   - Tray menu labels are hardcoded English at build time (`tray/mod.rs:27-46`); the menu is built once in setup. Changing language in Settings is live (i18next) with no restart, so localized tray needs a rebuild function called on config/language change — Steps only say "Локализовать пункты tray".
   - "Demo Overlay" is already `#[cfg(debug_assertions)]` (`tray/mod.rs:43-45,152-159`); it is not in release builds. No prod change needed (optional: drop debug item too).
   - In-app Quit/Show and close-to-tray require a `CloseRequested` handler (window event) and/or commands; `setup/window.rs` and `commands/` are not in Task 9 Files (only tray/mod.rs, lib.rs/app entry, SettingsPage).

9. **Task 10/11 — no snapshot infrastructure exists; wrong CSS claim; broken inventory reference.**
   - Repo has zero snapshot tests (`toMatchSnapshot`/`__snapshots__` absent under `src/` and `e2e/`). Tasks 10/11 Acceptance + final Verification require "snapshot EN/RU" and "Playwright mocked snapshots", but no task step creates such a harness. Either add a task/step (new vitest render snapshots with mocked config, or mocked Playwright specs in `e2e/` — Playwright config exists with webServer `bun run dev`) or drop that acceptance item.
   - `src/i18n/__tests__/parity.test.ts` enforces EN↔RU key parity for every key — every new copy key must be added to both locales (true already in plan, worth noting as the test gate).
   - `settingsRegistry.test.ts` asserts "contains all required sections"/section count/VAD section (`:37-60,232-280`); Task 6 and 10 section merges break these and must be updated (Task 6/10 mention tests, Task 11 doesn't).
   - Task 11 acceptance says remove `align-items: stretch`; that declaration does not exist in `src/styles/settings.css` (`.settings-grid` at `:26-31` has no align-items; equal-height cards come from CSS Grid's default stretch). Reword to "add `align-items: start`".
   - "матрица из SETTINGS_INVENTORY": no file by that name exists under `research/` (only area reports/screenshots). Fix the reference.
   - Live 06: 8 sections; only 2 fit above the fold, and Provider already contains the huge local panel. The 6-section + collapsed Advanced restructure will be a large registry rewrite; feasible (registry is data-driven, 637 lines, `getSections`/`getSettingsBySection`), but budget for `settingsRenderers.tsx` + all `components/settings/*` used as custom widgets.

10. **Task 12 — catalog premise is valid but wording needs adjustment.**
    - `REMOTE_CATALOG_URL`/`REMOTE_CATALOG_SHA256` are both `""` (`config/consts.rs:231,235`), and `catalog.rs:73` has the "not configured" error; so hiding/"not configured in this build" is correct for this build. However `local_catalog_refresh` (`commands/local_models.rs:539`), remote-catalog merging (`6649f8a`), and the refresh UI (`LocalModelsPanel.tsx:386-416`) all exist — the fix is messaging/visibility only, not missing functionality.
    - `progressPercent` returns 0 when `total <= 0` (`LocalModelsPanel.tsx:31-35`) → the "Downloading/Importing 0%" complaint is reproducible from source; folder import must be a distinct mode, not a 0% bar. Files list is adequate.

11. **Task 13/14 — mostly feasible; backend delete already exists.**
    - `delete_history_entry` command already exists (`src-tauri/src/commands/history.rs:80`, registered `lib.rs:110`), but `src/hooks/useHistory.ts:7-21` exposes only clear/reload — Task 13 lists `useHistory.ts`, good; add it to Steps explicitly and check per-entry delete UI in `HistoryEntry.tsx` (currently no delete prop).
    - `FailedTranscriptionList` is already rendered above search (`HistoryPage.tsx:54`) while acceptance wants failed cards below search and "No results" for filtered empty state; `HistoryPage.tsx:16-20` filters client-side, count uses `entries.length` (`:35`) — all matches plan. Retry error currently comes from `useFailedTranscriptions.ts:11-58` as string; Task 13 depends on Task 7 (confirm) — fine.
    - `src/styles/history.css` and `dictionary.css` exist. Dictionary `PendingSection` receives `pendingError`; resets on learning-mode change and "ссылка в Settings" are UI-only. Feasible.
    - Task 14 Files includes `src/pages/DictionaryPage.tsx` and components; good.

12. **Verification / test expectations.**
    - Valid commands: `bun run test:run` (`vitest run`), `cargo test -p voxis-core --features local-asr` (member, feature exists `crates/voxis-core/Cargo.toml:112`), `cargo check -p voice` (workspace member, package `voice`). `cargo xwin` is only relevant on Windows-hosted checks; no repo script uses it.
    - Task 5 Verify says only "cargo tests" — specify exact command(s).
    - Subsuite filters: see #4 (`--lib overlay` only matches "overlay"-named tests). `cargo test -p voxis-core --features local-asr` compiles the local-asr feature; Task 12/15 rely on it, fine.
    - Existing tests that will fail until updated: `src/lib/__tests__/status.test.ts` (error precedence + "! "), `src/lib/__tests__/settingsRegistry.test.ts` (section count/names/VAD), `src/i18n/__tests__/parity.test.ts` (both locales), `localModelErrors.test.ts` (codes/i18n coverage), plus Playwright `e2e/local-models.spec.ts` and `e2e/history.spec.ts`/`dictionary.spec.ts` if confirm/select flows change.

### P2 — nice-to-have clarifications

- Task 2: add `src/lib/status.ts`, `src-tauri/src/error.rs`, `src/lib/__tests__/status.test.ts` to Files; define the wire shape (`{code, detail}`) for the `"error"` Tauri event and command rejections so `status.ts`/`useRecording.ts` parse it once.
- Task 1: note `retention_limit` is `u32` (`config/mod.rs:~416`) and flat storage keys; add policy enum + cross-field tests to the same `validation.rs` test module; decide 0 semantics before writing tests.
- Task 3: update `e2e`/vitest tests that render `SettingsPage` (header/Save layout changes); `useSettings` `markConfigSaved` exists for backend-persisted changes — reuse it.
- Task 8: `OverlayBackend` trait `hide()` documented behavior must change in `overlay_native/backend.rs` too (not just webview.rs) if other backends exist.
- Task 10/11: if adding a vitest snapshot harness, note jsdom + `@tauri-apps/api` mocks needed (existing tests mock `invoke`; see `src/lib/__tests__/commands.test.ts`).
- Task 15: `output/mod.rs` may need a "clipboard-only" mode when own-window focused so transcriptions are not lost.

## Per-task quick verdict

| Task | Feasible? | Main correction |
|---|---|---|
| 1 | yes | resolve 0 semantics; add retention validation; normalize at end of `ConfigSqliteStorage::load`; drop inert save validation |
| 2 | yes | add `status.ts`(+test), `error.rs`; single error surface removes duplicate Layout render; structured event payload |
| 3 | yes | add `settingsRenderers.tsx` + `settingsRegistry.ts` to Files; drop `setup/window.rs`; numeric widget/validation |
| 4 | yes | add `status.ts`/`useHotkeyDisplay.ts` + Settings entry files; real probe command |
| 5 | yes | name verify/list/set_active unload path + LocalModelHost state; pick Select semantics |
| 6 | yes | update registry tests; specify backend/enabled merge mapping |
| 7 | yes | no correction (both `window.confirm` sites confirmed) |
| 8 | yes | defaults already single-sourced (test only); actually hide window + add ignore-cursor; verify filter caveat |
| 9 | yes | non-fatal tray setup (setup/mod.rs); tray rebuild on locale change; demo already debug-only |
| 10 | yes | add snapshot harness task or drop snapshot criterion; fix SETTINGS_INVENTORY ref; update registry tests |
| 11 | yes | reword `align-items: stretch`; parity test; component sweep |
| 12 | yes | catalog not-configured is true in this build; messaging-only |
| 13 | yes | wire existing `delete_history_entry`; update `useHistory`; test updates |
| 14 | yes | no major correction |
| 15 | yes | auto-type guard is Rust output layer (add files); suggestions fix confirmed; reinit already fixed (verify/test) |
