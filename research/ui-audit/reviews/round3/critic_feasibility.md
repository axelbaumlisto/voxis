# Round-4 code-feasibility re-check — `settings-ui-fixes.md` v3

Reviewer: feasibility critic (fresh context, read-only)
Target: `.pi/plans/settings-ui-fixes.md` v3 (16 tasks)
Repo: `/Users/ish/work/voxis` @ main

## Verdict: NEEDS-MINOR-FIXES

Every task is implementable with existing code; no impossible acceptance criteria were found. Remaining issues are wrong identifiers/assumptions, two missing file entries, one dependency-sequencing hole, and one new crate that is not available offline. Correct these and the plan is PLAN-EXECUTABLE.

---

## Global / Verify-command checks (all valid unless noted)

- Workspace root `Cargo.toml:10` members: `src-tauri`, `crates/voxis-core`, `crates/tauri-plugin-voxis`, `crates/tauri-plugin-voxis/examples/host-min/src-tauri`, `crates/voxis-fake-stt`.
- `cargo test -p voxis-core --features local-asr` — valid; feature `local-asr` defined at `crates/voxis-core/Cargo.toml:112`.
- `src-tauri` package = `voice` with `[lib] name = "voice_lib"` and `[[bin]] name = "voice"` (`src-tauri/Cargo.toml:2,11,16`). Therefore `cargo check -p voice`, `cargo test -p voice --lib`, and filtered `--lib status|onboarding|local_models|tray` are syntactically valid (filters match tests in `local_models.rs`; `onboarding`/`tray` filters may match 0 tests today and still exit 0 — weak but not wrong; prefer adding named tests).
- `bun run test:run` = `vitest run`; `bun run test:e2e` = `playwright test`; `test:rust` builds examples first (`package.json`).
- `src/lib/__tests__/` has `status.test.ts`, `errors.test.ts`, `localModelErrors.test.ts`, `settingsRegistry.test.ts`, `config.test.ts`, `validation.test.ts` → Task 1/2/6 test paths are real. `src/i18n/__tests__/parity.test.ts` exists.
- Playwright: `testDir: ./e2e`, `webServer: bun run dev` on `:5173`, chromium project; `e2e/helpers/tauriMock.ts` already exists → Task 16 mock-IPC harness and `e2e/settings-snapshots.spec.ts` are feasible and can reuse that helper. `scripts/` dir exists for `container-smoke.sh`; `research/ui-audit/README.md` does not exist yet (new, fine).
- All files listed across Tasks 1–15 exist **except** `src/components/ConfirmDialog.tsx` (explicitly new in Task 7) — verified programmatically for: `orchestrator/transcription/{error,config,output}.rs`, `orchestrator/{state,recording}.rs`, `setup/{state,overlay,window}.rs`, `overlay_native/{webview,backend,mod}.rs`, `src-tauri/src/overlay/`, `commands/{local_models,recording,onboarding,config,overlay}.rs`, `styles/{index,settings,history,dictionary}.css`, `locales/{en,ru}.json`, hooks (all named), settings components (all named), `FailedTranscriptionList.tsx`, `e2e/local-models.spec.ts`, fixtures `crates/voxis-core/src/storage/fixtures/pre_t1/config_db.sql`.

---

## Corrections required (minor)

### 1. Task 8 / Task 15 — overlay `init_lock` does not exist; "already fixed" is only half true
- `grep -rn "init_lock\|INIT_LOCK" src-tauri/src` → **no matches anywhere**.
- The only existing mitigation is synchronous destroy-before-rebuild for a wrong-sized overlay window: `src-tauri/src/overlay_native/webview.rs:186-191` (`"If a wrong-sized window exists, destroy it synchronously first"`, `old.destroy()`), plus `window.show()` at `webview.rs:161,347,647`.
- Concurrency is **not** fully guarded: `setup/overlay.rs:8-19` (`init_overlay_on_startup`) spawns `orch.init_overlay(&config)` with no `is_overlay_running` check, while `init_overlay_on_window_focus` (`setup/overlay.rs:21-37`) does check `is_overlay_running`. Startup init + focus event right after launch can still race.
- Fix plan text: replace "`init_lock`" with "destroy-before-rebuild guard at `webview.rs:186-191`"; change Task 15 Step 3 from "verify existing init_lock + regression test" to "verify destroy-before-rebuild; add missing single-flight guard for startup+focus init if test shows a race; regression test". Also Task 8 acceptance should not claim double-init is already impossible.

### 2. Task 8 — idle hide actually missing; `set_ignore_cursor_events` platform caveat
- `webview.rs:659-660`: `hide()` only emits `OverlayState::Idle` (`self.emit(STATE, &Idle)`), it does **not** call `w.hide()` — Task 8's premise is confirmed accurate.
- `show()` calls `w.show()` (`webview.rs:637-647`); no `set_ignore_cursor_events` call exists anywhere in `overlay_native/` (grep confirmed). Feasible on `WebviewWindow`, but Tauri's `set_ignore_cursor_events` is not implemented on all Linux WMs/X11; Task 8 should document a platform caveat / no-op fallback for Linux (Task 16's compositor check covers it).
- Preview/drag grip: grip handling lives in `webview.rs` (`custom_pos`/`custom_w/h`, comments at `webview.rs:127,263-266,452,713`), and `e2e/overlay-grip.spec.ts` exists → the "grip works when visible / hidden in idle" special case is implementable. Note window hiding in idle will hide the grip, so acceptance must explicitly say "grip only exists/works while the overlay is shown (REC/Transcribing/preview)" — currently worded ambiguously ("grip доступен когда окно видно" is OK, keep it).

### 3. Task 3 — min size is config-only and window.rs is only an event handler
- `setup/window.rs:9-19` contains only `handle_window_event` (focus → `init_overlay_on_window_focus`). No size/clamp code exists (grep for min/inner_size/set_min_size/clamp returned nothing).
- `src-tauri/tauri.conf.json:17-18` currently has only `width: 900, height: 700`. Add camelCase `minWidth`/`minHeight` to `app.windows[0]`.
- Correction: acceptance "клампится в реальном окне" is satisfied by Tauri enforcing `minWidth/minHeight` on the created main window; there is no app-level clamp to implement and `setup/window.rs` indeed needs no change. State it that way so an implementer doesn't invent a resize listener. (Container smoke step "resize below min → clamp" is fine as an OS-enforcement check.)

### 4. Task 1 — validate_config location/callers and inert fields confirmed; naming accuracy
- `validate_config` is `crates/voxis-core/src/config/validation.rs:102`. It currently validates `language`, `backend` (line 113), `dictionary.learning_mode`, `overlay.position`, `overlay.size` (line 126), `typing_delay` (131), `history_days` (132), `dictionary.learning_threshold`, `silence_timeout_ms`, `max_recording_ms`, `hotkey`.
- Confirmed missing from validation (matches Task 1): `retention_period`, `retention_limit`, `overlay.margin`, `hotkey_hold_ms`, `vad.*` frames, `paste_shortcuts`, `api_url_override`, `overlay.backend`.
- Confirmed inert-field save blockers: `backend`, `history_days`, `overlay.size`, `typing_delay` are validated at save (callers: `src-tauri/src/commands/config.rs:47`; also lines 117/139 in tests). Save-time validation is **in `commands/config.rs`, not in `ConfigSqliteStorage::save()`** — Task 1 correctly lists `commands/config.rs`, but acceptance should say "save-validation in `save_config` (`commands/config.rs:47`) drops inert/hidden fields", not "storage save".
- **Unrelated same-named function:** `src-tauri/src/orchestrator/transcription/config.rs:7` has its own `validate_config` (API-key readiness, returns `Result<(), &'static str>`). Do not touch it for validation ranges; Task 2 lists `orchestrator/transcription/error.rs` (exists) but not `transcription/config.rs` — fine, just don't confuse the two.
- `cleanup_by_retention` confirmed (`history_sqlite.rs:99-135`): `preserve_limit` runs `LIMIT ?1` with **no guard for 0** → `preserve_limit=0` deletes the entire history table. `"never"` returns `Ok(0)`. Default policy is `"never"`, limit 100 (`config/mod.rs:531-537`). Task 1's guard requirement is real and correct.
- `crates/voxis-core/src/config/consts.rs`: `DEFAULT_OVERLAY_POSITION = "bottom_center"` (:244), `DEFAULT_OVERLAY_THEME = "metaballs3d"` (:259), `VALID_OVERLAY_POSITIONS` includes `bottom_left` and `bottom_center` → both old and new values remain valid. Good.

### 5. Task 2 — Layout duplication and `status.ts` claims verified; error.rs is trait-only
- `src-tauri/src/error.rs` is only the `IntoCommandError`/`BoxedIntoCommandError` traits mapping any error to `String` (line 6 `fn cmd_err(self) -> Result<T, String>`). Adding the `{code, detail}` wire shape there is exactly the right hook.
- `src/lib/status.ts:18-31`: error takes precedence over state (`if (error) return "error"`), and `getStatusText` returns `` `! ${error}` `` at line 31; `getStatusIcon` returns `"!"` at line 59. Task 2's claims are accurate.
- `src/components/Layout.tsx:132` renders `header-error` inline **and** lines 137-139 render the status bar with `statusClass`/`statusText` → duplicate error surface confirmed; consolidation feasible. Note `Layout.tsx:174` also feeds `error ? "error" : state` into `SpectrumVisualizer` — changing priority must keep that in sync.
- Acceptance "нет ... `! !`" — the pixel/duplicate is `!` from `status.ts:31` plus `getStatusIcon` `!` at line 59 + explicit `!` in JSX? Check `Layout.tsx:132-139` when removing; fine.
- **Missing detail:** Task 2 also needs `src-tauri/src/lib.rs` only if the event payload type changes registration; event payloads go through `OrchestratorState`/`app.emit`, no lib.rs change needed. OK as-is.

### 6. Task 4 — probe feasible, but `lib.rs` missing from Files; only two onboarding commands today
- `src-tauri/src/commands/onboarding.rs` has exactly 2 commands (`is_first_run`, `mark_first_run_complete`). A new probe command (e.g. `onboarding_probe_capture`) must be registered in `tauri_specta::collect_commands![...]` at `src-tauri/src/lib.rs:102-195` (onboarding commands at 170-171, `list_audio_devices` at 195). **`src-tauri/src/lib.rs` is not in Task 4's Files list — add it** (Task 9 lists it; Task 4 should too). Also regenerated `src/bindings.ts` if bindings are committed (specta autogenerates per `src-tauri/Cargo.toml:46` comment "autogenerates src/bindings.ts") — verify whether `src/bindings.ts` is tracked; if so add it to Files for Tasks 4/5/12/13.
- Probe itself is feasible without new deps: `list_audio_devices` (`commands/recording.rs:46`) already wraps `src-tauri/src/audio/devices.rs` using `cpal::default_host()` / `default_input_device()` (`devices.rs:10,52,141,153`). A cpal "open default input" probe can live next to it. `useAudioDevices.ts` exists.
- `formatHotkey` is in `src/lib/status.ts`; `useHotkeyDisplay.ts:11` already imports/uses it; initial fallback is `"Ctrl+R"` (line 15) — copy in Onboarding must use the same helper, feasible.
- Setup-card placement: `SettingsPage.tsx` + registry section "Transcription" to be created in Task 10; Task 4 only needs a conditional card in Settings/Transcription and History guidance (`HistoryPage.tsx` exists) — sequencing with Task 10 (which restructures sections) should note the card is rendered by the new section renderer; acceptable but mention in Task 10 that it must keep the setup-card.

### 7. Task 5 — `run_set_active` exists and does NOT take an unloader; verify also lacks one
- `run_set_active(paths: &AppPaths, id: &str)` at `src-tauri/src/commands/local_models.rs:692` uses `ModelStore::new(models_dir(paths))` (line 693) — no `unloader`, so the old active engine is not unloaded. Task 5's requirement is real.
- `run_verify(models_dir(paths), id.to_string())` is called from `run_set_active` without an unloader (`local_models.rs:686`); `local_model_remove` already passes `Arc<dyn ModelUnloader>` (`local_models.rs:653-655`). `ModelUnloader` trait is `crates/voxis-core/src/transcription/local/store.rs:63-71`; `LocalModelHost` implements it (`host.rs:282`); `ModelStore::with_unloader` at `store.rs:181`; `verify` at `store.rs:525`; `list` at `store.rs:201`.
- `handleSelect` in `LocalModelsPanel.tsx:185-190` calls `service.setActive(id)` which invokes `setActiveLocalModel` (`useLocalModels.ts:310-312` → `commands.ts:721-722`). Plan's "убрать instant persist/`run_set_active` из handleSelect" is accurate about the instant persist, but `run_set_active` is the **backend** function name; the frontend symbol to remove is `setActive`/`setActiveLocalModel`. Clarify wording.
- `local_models_list` already ignores active flag when provider is cloud (`local_models.rs:754` test `list_models_ignores_active_flag_when_provider_is_cloud`) — Task 5's "local card не Active при Cloud" partly enforced server-side; ensure UI renders from `active_provider`.
- Existing test file `src/components/settings/__tests__/LocalModelsPanel.test.tsx` exists; `e2e/local-models.spec.ts` exists. Good.

### 8. Task 6 — overlay config has BOTH `enabled` and `backend`; mapping feasible; stale doc
- `OverlayConfig` has `enabled: bool` (`config/mod.rs:155-156`, default `true` at :199) **and** `backend: String` (`:173-174`, default `"webview"` via `default_overlay_backend()` at `:211-214`). Registry exposes both `overlay.enabled` (`settingsRegistry.ts:353`) and `overlay.backend` (`:406`, custom component `overlay-backend-select`).
- Mapping on→`"webview"`, off→`"none"`, any non-none reads as on is feasible; legacy values `auto/native/subprocess/nspanel` already fall back to webview per comment at `config/mod.rs:211-214` (note doc comment at `:170` still says `"auto"` is default — stale, fix it as part of "устаревшая пометка" cleanup). Implement `enabled = backend != "none"` on load or keep both written together; Task 6 should state which field is canonical to avoid two sources of truth.
- All Task 6 hidden keys confirmed present in registry: `cloud_provider` (:111), `overlay.size` (:370), `auto_enter` (:265), `typing_delay` (:324), `notifications` (:332), `text_processing` (:531), `overlay.audio_boost` (:386), `shortcut_bindings` (:210), `always_on_microphone` (:235). `dictionary.path` and `history_days` indeed have **no** registry entries (already no UI).
- "Requires restart" notice exists: `OverlayBackendSelector.tsx:47` (`data-testid="overlay-backend-restart-notice"`).
- `settingsRegistry.test.ts` asserts sections and a VAD section test (lines 42, 53); updating section assertions and VAD test is required and feasible.

### 9. Task 7 — sequencing hole: per-entry History delete doesn't exist yet; Local model already has an inline confirm
- `delete_history_entry` Rust command exists (`src-tauri/src/commands/history.rs:80`) but there is **no TS wrapper** in `src/lib/commands.ts` (only `clearHistory` at :241) and **no delete in `useHistory.ts`** (`useHistory.ts:3-21` has only `clear`). `HistoryEntry.tsx` renders only Copy (no delete button/prop). So Task 7's acceptance "per-entry History delete uses ConfirmDialog" cannot be completed within Task 7's stated Files (`commands.ts`, `useHistory.ts` are not listed) and Task 7 has `Depends: —`.
- Actual `window.confirm` sites: `src/pages/HistoryPage.tsx:23` (clear) and `src/components/dictionary/DictionaryEntry.tsx:43` (delete). Local model delete is **already** an inline confirm (not `window.confirm`): `LocalModelsPanel.tsx:71` `confirmDeleteId` state, JSX at `:617-641` with testids `local-model-delete-confirm-*` and existing inline handling; it calls `service.remove` at `:233` → `removeLocalModel` (`commands.ts:717`). Replacing that inline UI with `ConfirmDialog` is still valid, just describe it as a replacement.
- Required fix: (a) keep Task 7 = `ConfirmDialog` + History **Clear** + Dictionary delete + Local model delete (replace inline); (b) move the whole per-entry History delete (TS wrapper in `commands.ts`, `useHistory.deleteEntry`, `HistoryEntry` button, ConfirmDialog usage) into Task 13, which already lists them and Depends on Task 7. Remove per-entry delete from Task 7 acceptance.
- Existing tests to update: `src/components/dictionary/__tests__/DictionaryEntry.test.tsx:184` asserts `window.confirm` was called — must change; `HistoryPage` tests under `src/pages/__tests__/` likewise.

### 10. Task 9 — single-instance crate is NOT available offline; tray has no id/handle and menu strings are hardcoded
- `src-tauri/Cargo.toml` deps (:39-46) include `tauri-plugin-store/shell/notification/os/dialog` — **no single-instance plugin**; `Cargo.lock` has no `tauri-plugin-single-instance`, and `~/.cargo/registry/cache` has no cached `single*` crate. Adding `tauri-plugin-single-instance = "2"` requires network access. If the container/build is offline, either prefetch/vendor the crate or implement an app-level single-instance fallback (e.g. lockfile + socket/signal to re-show). Flag this explicitly in Task 9 with a fallback path; otherwise `cargo check -p voice` after Step 2 will fail offline.
- Tray: `tray/mod.rs:20` returns `Result<(), Box<dyn Error>>` and is `?`-propagated at `setup/mod.rs:81` → non-fatal fix confirmed. Menu labels are hardcoded English (`tray/mod.rs:27-46`: "Show", "Copy Last Message", "Post-processing", "Demo Overlay", "Quit") and tooltip is `"Voice - Voice Dictation"` (:84). `TrayIconBuilder::new()` has **no `.id(...)`** and the handle is dropped (`let _tray = ...` :78) — so "rebuild menu on locale change" requires storing a stable tray id or the `TrayIcon` in managed state (or `app.tray_by_id(...)` with an explicit id). Add a note to Task 9 Files/Steps (still within `tray/mod.rs`/`setup/mod.rs`).
- `toggle_postprocess` handler currently only logs (`tray/mod.rs:142` `"Post-processing: {}"`), it does not persist/emit — Task 9's persist+event requirement is real.
- `demo` item is already `#[cfg(debug_assertions)]` (:29-56) — "оставить/убрать debug-only" is satisfied by leaving it; say so.
- `show` menu item exists (:27, :95-100) — Task 9's "in-app Show не нужен" is fine; in-app Quit does not exist yet in settings/Advanced (registry has no quit key, added by Task 10).
- `setup_tray` best-effort: note after making it non-fatal, `setup/mod.rs:81` should `tracing::warn!` and continue so `setup_configure_exit` (`setup/mod.rs:118`) still runs.

### 11. Task 10 — all named components exist; registry currently has Provider/Recording/Output/Overlay/VAD sections
- `src/lib/settingsRegistry.ts` current sections: Provider (:104-167), Recording (:173-250), Output (:260-345), Overlay (:357-416), VAD (:422-...), plus others. `vad.enabled` is **not** a registry key today (only `vad.backend` at :418) — Task 10's single VAD toggle is a new key writing both `vad.enabled` and `vad.backend` (config fields at `config/mod.rs:109-131`: `enabled`, `backend`, `threshold`, `onset_frames`, `hangover_frames`, `prefill_frames`; `vad.prefill_frames` field exists). Feasible.
- All components named in Files exist: `AudioFeedback.tsx`, `CrashDiagnosticsStatus.tsx`, `ExportDiagnostics.tsx`, `ProfileShare.tsx` (uses file export/import via `start_profile_share`/`export_profile_file`, not a folder picker — `commands.ts:661-685`), `UpdateNotice.tsx`, `LlmPromptManager.tsx`, `LocalModelsPanel.tsx`, `OverlayBackendSelector.tsx`, `AlwaysOnMicrophone.tsx`, `ShortcutBindingList.tsx`, `InputField.tsx`, `FieldWrapper.tsx`.
- `history_enabled` and `min_recording_ms` config fields exist (`config/mod.rs:339,304`) — IA decisions feasible.
- `retention_period` options currently `never` / `preserve_limit` (`settingsRegistry.ts:501-519`); "preserve_limit jargon" removal is copy/registry work in scope.
- LLM provider/model/key, prompts, update check commands exist (`commands/prompts.rs`, `commands/providers.rs`, `commands/update_check.rs`) — feasible.

### 12. Task 11 — `.settings-grid` claim verified; folder picker only in LocalModelsPanel
- `src/styles/settings.css:26-30`: `.settings-grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(320px, 1fr)); gap: var(--spacing-md); }` — no `align-items`, default `stretch`. Claim accurate; adding `align-items: start` is feasible.
- Folder picker call site: `src/components/settings/LocalModelsPanel.tsx:251` (`open({ directory: true, multiple: false })`), button testid `local-models-choose-folder` (:765). `ProfileShare.tsx` does not use a folder picker. Scope the "folder picker Ctrl+L" acceptance to LocalModelsPanel (GTK portal caveat); won't-fix with manual workaround is the realistic option since it's an OS dialog behavior.
- `LlmPromptManager.tsx` exists; LLM collapsed/compact rows are CSS+renderer changes in scope.
- Copy items ("солид", "Готов. Нажмите…", `/Users/...` etc.) are in `src/i18n/locales/{en,ru}.json` and TSX; grep-able, feasible; parity test exists.

### 13. Task 12 — command/state names confirmed
- Commands: `local_models_list`, `local_model_install`, `local_model_install_cancel`, `local_model_import`, `local_model_remove`, `local_model_set_active`, `local_model_verify` (`src/lib/commands.ts:695-726`). Rust `ModelStatus` variants: `NotInstalled`, `Installed { path, size, verified }`, `Broken { reason }` (`crates/voxis-core/src/transcription/local/store.rs:32-42`) — "Broken", "On disk" (size from `Installed.size`), verified marker all real. `StoreError` has `AlreadyDownloading`, `Json`, `ShaMismatch`, etc. (`store.rs:79-100+`) — raw JSON→human copy feasible. `DownloadsRegistry`/`LocalModelProgress` exist (`commands.ts:196`).
- "Check catalog updates" — `list_models_merges_remote_catalog_updates_and_new_entries` test at `local_models.rs:1483` shows remote catalog refresh exists; hiding UI while keeping refresh merge is feasible.
- File list includes `crates/voxis-core/src/transcription/local/**` and `LocalModelsPanel.tsx`/tests — all exist.

### 14. Task 13 — History files exist; delete wiring needs `commands.ts` (currently absent from Files)
- `src/components/history/{HistoryEntry,HistoryList,FailedTranscriptionList}.tsx` exist; `useHistory.ts`, `useFailedTranscriptions.ts` exist.
- Add `src/lib/commands.ts` (and `src/lib/__tests__/commands.test.ts` if touched) to Task 13 Files for `deleteHistoryEntry(id): invoke("delete_history_entry", { id })`; currently `commands.ts` has only `clearHistory` (:241). Also update `HistoryPage.tsx` tests; check `src/components/history/__tests__/` exists.
- Failed list placement below search + metadata (timestamp/language/duration already on `HistoryEntry.tsx:23-33`) feasible.

### 15. Task 15 — files exist; naming correction per item 1
- All listed files exist (`commands/suggestions.rs`, `llm/provider/mod.rs`, `output/mod.rs`, `orchestrator/transcription/output.rs`, `overlay_native/webview.rs`, `commands/local_models.rs`). `src/lib/settingsRegistry.ts` exists for `llm.api_key` copy.
- Replace `init_lock` wording with destroy-before-rebuild (`webview.rs:186-191`) + startup/focus single-flight decision (per item 1). Regression test can assert one overlay creation and no duplicate webviews via `is_overlay_running`/count.
- Auto-type own-window guard: `src-tauri/src/output/mod.rs` and `orchestrator/transcription/output.rs` exist; Tauri focused check achievable via `app.get_webview_window("main").is_focused()` — feasible.

### 16. Task 16 — harness feasible; scope container script
- `e2e/helpers/tauriMock.ts`, `e2e/helpers/voiceApp.ts`, `e2e/fixtures/audio/` exist; Playwright config `webServer` is `bun run dev` (Vite) with baseURL `http://localhost:5173` — mocked-IPC spec can run without the Tauri binary.
- `scripts/container-smoke.sh` new; `Dockerfile.gui-linux`, `Dockerfile.ci`, `run.sh` exist as prior art. Container checks listed (fresh launch provider==config.db, overlay idle hidden/REC visible, retention 0, corrupt config save, min-size clamp, onboarding, local model, confirm dialogs) are all reachable with the planned backend/UI changes; note "native select/GTK" and transparency/click-through must stay in the separate compositor check (plan already says this).
- `src/bindings.ts` (specta autogen) — if tracked, commands added in Tasks 4/5/12/13 require regenerating it; Task 16/each task should mention `bun run tauri` or the build step that regenerates bindings. Verify before starting (not confirmed tracked in this pass).

---

## Remaining missing files / wrong commands summary

| Task | Issue | Fix |
|---|---|---|
| 1 | save validation lives in `commands/config.rs:47`, not storage save; unrelated `orchestrator/transcription/config.rs:7` `validate_config` | wording; don't touch the other fn |
| 3 | "клампится в реальном окне" implies code; `setup/window.rs` has no size code | rely on `tauri.conf.json` `minWidth/minHeight`; no window.rs change |
| 4 | new probe command needs registration in `src-tauri/src/lib.rs:102` (collect_commands), not in Files | add `src-tauri/src/lib.rs` (+ `src/bindings.ts` if tracked) |
| 5 | `run_set_active` is backend; frontend symbol is `setActiveLocalModel`/`setActive` | reword step/acceptance |
| 6 | canonical field ambiguous (`overlay.enabled` vs `overlay.backend`), stale `"auto"` doc at `config/mod.rs:170` | define canonical mapping + doc fix |
| 7 | per-entry History delete doesn't exist yet (`commands.ts` lacks wrapper, `HistoryEntry` lacks delete); `Depends: —` | move per-entry delete to Task 13; Task 7 = dialog + Clear/Dictionary/Local model inline replacement |
| 7 | Local model delete is an existing inline confirm (`LocalModelsPanel.tsx:617-641`), not `window.confirm` | describe as replacement |
| 9 | `tauri-plugin-single-instance` absent from `Cargo.lock` and cargo cache | prefetch/vendor or provide offline fallback; note tray needs id/handle to rebuild |
| 8/15 | `init_lock` doesn't exist; startup/focus init race remains (`setup/overlay.rs:8-37`) | correct to destroy-before-rebuild + assess single-flight guard |
| 8 | `set_ignore_cursor_events` Linux support unclear | document platform fallback |
| 11 | folder picker is only `LocalModelsPanel.tsx:251` | scope acceptance |
| 13 | `src/lib/commands.ts` missing from Files | add for `deleteHistoryEntry` wrapper |
| all | `cargo test -p voice --lib <filter>` valid but `onboarding`/`tray` may match 0 tests | add named tests or drop filters |
| all | `src/bindings.ts`/specta regen not mentioned | confirm tracked; add regen step |

No task was found impossible; no Verify command is invalid as written, given the corrections above.

---

## Residual risks

1. Offline build with `tauri-plugin-single-instance` (Task 9) — needs network or app-level fallback.
2. Task 8 `set_ignore_cursor_events` behavior on Linux X11/Wayland (compositor check required; may need no-op fallback).
3. Overlay startup/focus init race (Task 8/15) may surface flaky duplicate overlay in container unless single-flight guard is added.
4. Task 7/Task 13 sequencing must be corrected before execution to avoid a dangling per-entry delete in Task 7.
5. `src/bindings.ts` regeneration (specta) after adding probe/local-model params — must be included in the build loop.

Report path: `/Users/ish/work/voxis/research/ui-audit/reviews/round3/critic_feasibility.md`
