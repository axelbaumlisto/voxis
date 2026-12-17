# Round-5 DRY/KISS critique — diff `6b2d568..HEAD` (settings-ui-fixes v4)

Reviewer: fresh read-only critic. Method: diff/name-status scan, targeted greps and small AST-ish scripts over `src/`, `src-tauri/`, `crates/voxis-core/`, `e2e/`. No files modified, no tests run. Budget-limited; items marked **[verify]** were not opened in full.

Stats: 225 files, +18 030 / −3 514; 49 test/spec files touched, 7 new test files; +161 lines in `en.json`.

**Verdict: NEEDS-REFACTOR** — no correctness blocker found, but the diff introduces several duplicated "second sources of truth" (error sanitizers/resolvers, Rust↔TS numeric ranges, four E2E IPC mocks, single-instance path logic with test-only copies). Fixing the P1 items deletes roughly 600–800 lines and removes the main drift risks.

---

## P1 — duplication / drift with real maintenance cost

### 1. Error sanitization + parsing + localization exist twice (JS and Rust), with different rules
- `src/lib/errors.ts:36-39` `ABS_PATH_RE`/`SECRET_RE` vs `src-tauri/src/error.rs:198-264` `sanitize_detail`/`sanitize_token`.
  - Rust redacts `api_key=`, `apikey=`, `token=`, `password=`, `secret=` tokens (`error.rs:259-264`); JS only redacts `gsk_…` / `sk-…`.
  - JS path regex uses a lookbehind (`(?<![\w:/])`) and `file://`/drive-letter patterns that stop at whitespace/quotes; Rust is whitespace-token based with punctuation trimming. Same detail can therefore come out differently depending on whether it passed through a Rust `ErrorPayload` or a frontend-only event/Error. It also means the JS sanitizer can leak `Authorization: token=...` / `password=...` that Rust would have redacted.
  - Minor portability risk: `(?<!…)` lookbehind requires WebKit ≥ 16.4; an older WebKitGTK throws at module evaluation, breaking the whole UI. Avoiding lookbehind also aligns the two sanitizers.
- Three overlapping parsers in `src/lib/errors.ts`: `parseAppError` (91), `normalizeError` (111), `getErrorMessage` (128).
  - `getErrorMessage` is identical to `parseAppError(err).detail` **except** the final `return String(err)` (line 146) is **unsanitized**, whereas `parseAppError` sanitizes `String(err)`. `normalizeError` (line 145) is likewise unsanitized. Three functions, three subtly different behaviors.
- `src/lib/errors.ts:149` `describeError` and `src/lib/localModelErrors.ts:66` `localModelErrorText` both decode `{code, detail|message}` and run the same `t(key) && t(key) !== key` lookup; `isRecord` is copy-pasted (`errors.ts:47`, `localModelErrors.ts:53`). `describeError` (155-166) additionally probes `settings.localModels.errors.*`, although `LocalModelsPanel` always resolves local-model errors through `localModelErrorText` — two different table orders/fallbacks for the same wire shape.
- `src/lib/localModelErrors.ts:99-135` `brokenReasonText` re-classifies English backend strings with 11 regexes that mirror the same strings Rust already classifies in `ErrorPayload::from_message` (`src-tauri/src/error.rs:40-170`) and `StoreError`/`ManifestError` codes. Any wording change on the Rust side silently degrades localized copy to raw English.

**Concrete simplification**
1. Pick one normalization pipeline in TS: `parseAppError` is the only decoder; `getErrorMessage` → `parseAppError(err).detail` (and decide once whether non-string unknown values get sanitized); keep `normalizeError` as a thin legacy adapter or remove it if only `useRecording`/`useAudioDevices` need it.
2. Extract `resolveErrorText(t, payload, tables: string[])` used by both `describeError` and `localModelErrorText`; delete duplicate `isRecord`.
3. Mirror Rust's token redaction rules in JS (or, better, sanitize once in Rust and keep JS only for non-wire strings) and add a shared corpus parity test (a short list of messages asserted against both implementations).
4. Replace `brokenReasonText`'s regex table by a structured reason kind emitted from `StoreError::Broken` (serialize `{code:"local_broken_model", reason_code, detail}`), keeping the sanitized detail as legacy fallback. Removes ~45 lines of regex and one whole classification table.

**Risk**: low-medium. Legacy unstructured error strings must keep rendering; migrate with tests in `errors.test.ts` / `localModelErrors.test.ts`.

### 2. Rust ↔ TS numeric validation is hand-copied and already asymmetric
- `src/lib/validation.ts:12-16` says `NumericRule` "Mirrors the server-side ranges in `crates/voxis-core/src/config/validation.rs`". In practice both files carry independent literals:
  - `retention_limit`: registry `src/lib/settingsRegistry.ts:494` `{min:1, max:4294967295}`; Rust `validation.rs:206-210` only checks `preserve_limit && limit == 0` (no explicit upper check, u32 is the type bound). `normalize_config` (`validation.rs:104-108`) deliberately keeps `limit = 0` with `retention_period = never`, so the registry's `min: 1` contradicts persisted valid states if the field is ever re-enabled/validated.
  - `max_recording_ms`: registry `settingsRegistry.ts:570` hardcodes `780000`; Rust reads `MAX_RECORDING_MS_CEILING` (`crates/voxis-core/src/config/consts.rs:152`). If the ceiling changes, one side drifts.
  - `min_recording_ms`: registry `settingsRegistry.ts:582` `0..10000`; no corresponding rule in `validate_config` at all — frontend-only constraint.
  - `dictionary.learning_threshold`: Rust validates `1..100` (`validation.rs:193-198`); not present in `settingsRegistry.ts` at all; `DictionaryPage.tsx:67` owns the threshold with its own bounds (`[verify]`).
  - `hotkey_hold_ms`, `vad.*`, `overlay.margin` are copied as literals on both sides (`validation.rs:199-203`, `settingsRegistry.ts:309,444,525-547`) — currently in sync, no test guards the parity.
- `src/lib/validation.ts:68-73`: magic constant `rule.max > 4_000_000_000` changes the error kind to `too_large`/`too_small`. This is a hidden coupling to the single `retention_limit` field: any future wide-range field silently changes UI copy. Replace with explicit rule metadata (`wideBounds?: true` or a `boundKey`).

**Concrete simplification**
- Make Rust the single source for ranges: expose/export a small list of `(key, min, max, allowZero)` (e.g. keep constants in `consts.rs` and add a generated TS module or a JSON fixture consumed by both + a parity test reading `settingsRegistry` and asserting equality). At minimum, add a Rust-side test that serializes the ranges and compare against the registry (like the i18n parity test).
- Remove the `> 4_000_000_000` heuristic.
- Decide `min_recording_ms` once: either validate in Rust too, or document it as UI-only and don't call the table a mirror.

**Risk**: low for a generated fixture, medium if introducing build-time codegen. No behavior change intended — this is drift prevention.

### 3. Four hand-rolled E2E Tauri IPC mocks
- `e2e/fixtures/settingsMock.ts` (290 lines, 16 `case` commands) is imported **only** by `e2e/settings-snapshots.spec.ts:5-7,72`.
- `e2e/settings.spec.ts` + `e2e/settings-save.spec.ts` still hand-roll `__TAURI_INTERNALS__` (13 and 16 cases; all 13 of settings.spec's commands, except `get_theme_colors`/`plugin:app|version`, overlap settings-save; 11 overlap settingsMock).
- `e2e/local-models.spec.ts:126-383` builds a fourth full mock (25 cases) whose `get_config`, `save_config`, `local_models_list`, `list_audio_devices`, `get_llm_providers`, `check_permissions`, `check_secure_input`, `get_audio_level`, `get_visualization_themes`, `is_first_run`, `plugin:event|listen`, `plugin:event|unlisten` (12 commands) duplicate `settingsMock.ts`.
- `e2e/helpers/tauriMock.ts:31`: `const origSetup = Object.getOwnPropertyDescriptor(...)` is never used (dead line).

**Concrete simplification**
- Grow `settingsMock.ts` into the one `installTauriMock(page, opts)` with shared base handlers (`get_config`, `save_config`, permissions, `plugin:event|*`, audio/themes/list devices, `is_first_run`, event-callback plumbing) plus an `invokeOverrides` / `handlers` map. `local-models.spec.ts` keeps only its `local_model_*` behavior and `invokeCalls` spy; `settings.spec.ts`/`settings-save.spec.ts` replace inline scripts with `installTauriMock`.
- Keep `tauriMock.ts` only as the legacy patch for specs with bespoke mocks (overlay/themes); delete the unused `origSetup` and drop duplicate default fallbacks once the shared mock covers them. Estimate −400–500 lines and one place to add a command.
- Also `local-models.spec.ts` defines `makeConfig` (line 39) while `clipboard-output.spec.ts:17` has its own `makeConfig`; fold into the fixture if reused.

**Risk**: medium (init-script ordering, callback plumbing). Migrate one spec at a time and rely on existing E2E runs.

### 4. Single-instance runtime duplicates its own path algorithms; tests exercise copies, not production code
- `src-tauri/src/setup/mod.rs` is ~620 lines; single-instance logic spans ~75-590.
- `instance_socket_path_with_fallback` / `instance_socket_path` (`setup/mod.rs:135-149`, both `#[cfg(all(unix, test))]`) re-implement the primary/fallback selection already done by `instance_primary_socket_path_in` / `fallback_socket_path` / `instance_socket_candidates` (lines 156-186). Tests for `long_temp_dir_falls_back_to_tmp` and `socket_paths_differ_per_config_dir` exercise the test-only copy, not the code that ships.
- `pid_lock_path_with_fallback` (189-201) is structurally identical to the test-only socket helper (same "primary fits? else fallback dir" decision); `instance_file_path_in` already parameterizes extension, yet fallback selection is written three times (socket test helper, prod socket candidates, pid candidates).
- `handoff_with_paths` (290-294) is a one-line wrapper around `handoff_with_paths_and_verifier` used only in prod.
- `process_looks_like_voxis` (259-288) spawns `ps` on macOS just to avoid PID-reuse signalling; and when verification is unavailable (`None`) the handoff path returns `true` (line 329-334), i.e. the duplicate process **exits without re-showing the existing window**. That is a wrong-outcome edge case as well as complexity.
- Everything is guarded by 12 single-instance tests (`setup/tests.rs:568-800`), several of which only test helpers.

**Concrete simplification**
- Parameterize the base dirs once: `instance_paths_in(primary_dir, fallback_dir, config_dir) -> InstancePaths { sockets: Vec, pid_locks: Vec }`; production calls it with `temp_dir()/"/tmp"`, tests with temp dirs. Delete the `cfg(test)` path functions and the duplicate fallback logic.
- Fold `handoff_with_paths` into `handoff_to_existing_instance`, and make the unverifiable-owner case not exit as if a handoff succeeded (or simply skip the PID fallback entirely — it exists only for the rare "socket unbindable" case and costs ~120 lines + subprocess checks; document/lower the KISS bar if dropped). Decide explicitly; either way, one implementation.
- **Risk**: startup behavior/race tests are valuable; retarget them to the production functions before deleting helpers. Keep `start_instance_listener` as the only entry point.

---

## P2 — boilerplate / dead weight / simplification opportunities

### 5. `setup/window.rs`: repeated listen/try_state boilerplate, trivial wrappers, unreachable match arms
- `wire_window_events` (`window.rs:290-346`) repeats `let handle = app.handle().clone(); app.listen(...) { if let Some(state) = handle.try_state::<SettingsDirtyState>() { … } }` 5× and plain listen 2×. A small `listen_with_state(app, event, |state, payload| …)` or a macro-free helper halves the block.
- `request_quit` (264-285) and `handle_window_event` CloseAction::AskFrontend branch (365-381) duplicate "begin request → show/emit → `spawn_pending_timeout`". Extract `ask_frontend(app, window: Option<&…>, action)`.
- `SettingsDirtyState::shared()` (159-161) is literally `self.clone()`; delete and call `.clone()` at the two call sites.
- Cross-action match arms are unreachable: `begin_quit_request` can only return `AskFrontend | ForceQuit`, yet line 284 matches `ForceQuit | ForceClose`; `begin_close_request` can only return `AskFrontend | ForceClose`, yet line 378 matches both. This is a smell of two boolean decisions encoded as 4 variants + `PendingExit` in two places. Simplification: `RequestDecision::{Ask(u64), Force}` plus the pending request already knows its `action`; callers already know which action they started. Removes dead arms and lets the second request just `complete_exit` with `pending.action`.
- **Risk**: low; the state machine has unit tests.

### 6. `tray/mod.rs`: locale persisted in two/three places; duplicated locale inventory
- `UiLocale::strings` (`tray/mod.rs:64-100`) hardcodes EN/RU menu copy in Rust, separate from `src/i18n/locales/{en,ru}.json`. Acceptable for tray bootstrap (needs labels before webview), but combined with:
  - `src-tauri/src/tray/mod.rs:37,140-156` persisting `<config>/ui-locale`,
  - frontend persisting `localStorage.i18nextLng` (see `e2e/fixtures/settingsMock.ts:170`),
  - frontend emitting `ui-language-changed` from `SettingsPage.tsx:204,1011` and hooks listening (`window.rs:328-333`),
  there are three stores of the current UI language that must be manually kept in sync. Pick one canonical store (e.g. config key or `ui-locale` read by frontend at boot; event is just a notification) and remove the redundant write path. **[verify]** how `SettingsPage` currently reads/writes locale at boot.
- The `dbus` dependency (`src-tauri/Cargo.toml:184`) is genuinely used (`tray/mod.rs:188-200`, Linux-only) — not dead.
- `tray_host_available_with` (177) is a test seam; fine, but `tray_host_available` has separate Linux/non-Linux bodies (fine, cfg).
- **Risk**: medium for locale consolidation (flash of wrong language on boot); do only if touching locale again.

### 7. Dead exports / stale references / orphan i18n keys left by removals
Confirmed by grep (non-test references):
- `src/lib/errors.ts:27` `AppErrorCode` — only its definition; unused type.
- `src/lib/localModelErrors.ts:51` `LocalModelErrorCode` — unused type.
- `LOCAL_MODEL_ERROR_CODES` (`localModelErrors.ts:14`) and `APP_ERROR_CODES` (`errors.ts:15`) are referenced only by parity tests. The parity tests are valuable, so keeping the arrays is defensible, but consider exporting them only under a test/shared contract module or using the types at call sites so they aren't purely test scaffolding.
- `src/lib/errors.ts:178` `errorAction(code): "open_settings" | null` — a one-literal union checked only in `Layout.tsx:141`. Replace with `shouldOpenSettings(code): boolean`. KISS.
- `src/lib/commandResult.ts:17` — stale doc comment still names removed `ShortcutBindingList`.
- `src/lib/constants.ts:173-188` `HOTKEY_OPTIONS` is kept "for backwards compatibility (used in tests)"; no production reference (only `constants.test.ts`). Either make tests use `getHotkeyOptions()` and delete it, or document it as part of the API. ~16 lines of dead export.
- Orphan i18n keys with zero references in `src/` (verified): `settings.localModels.actionFailed` (`en.json:126`), `settings.audioDevicesUnavailable` (`en.json:206`), `settings.unknownPreviewError` (`en.json:213`). Remove from both `en.json` and `ru.json` (parity test will confirm).
- Pre-existing, not introduced here (opportunistic): unused exports `setActiveLocalModel` (`src/lib/commands.ts`), `pointerOffsetFromTopLeft` (`src/overlay/resize.ts`), `seedPoints` (`src/theme-engine/renderers/cell/aquarium/seeds.ts`), `AsyncStateWithSetters`/`NumericCrudHookResult`/`StringCrudHookResult` (`src/hooks/types.ts`).
- `e2e/helpers/tauriMock.ts:31` unused `origSetup` (see #3).
- Components removed cleanly: no remaining imports of `OverlayBackendSelector`/`ShortcutBindingList` (only the stale comment above). Good.

### 8. UI pattern / test duplication
- `ConfirmDialog` is now shared by `HistoryPage`, `HistoryEntry`, `DictionaryEntry`, `LocalModelsPanel` — good DRY win. `HistoryPage.tsx:152` and `HistoryEntry.tsx:85` both instantiate it; **[verify]** the page-level one is not a duplicate of the entry-level confirm (e.g. a bulk/clear action) before settling.
- Pluralization is handled via i18next `_one/_few/_many/_other` keys, not hand-rolled — good.
- Test balloon: 49 test files touched; new/changed files include `SettingsPage.test.tsx` (+1398, 77 tests), `LocalModelsPanel.test.tsx` (+951, 58 tests), `a11y.test.tsx` (286, 15 tests), `e2e/local-models.spec.ts` (854, 6 E2E tests), `settings-snapshots.spec.ts` (258), plus four error test files (`errors.test.ts` 24, `errorLifecycle.test.ts` 4, `errorSurface.test.ts` 4, `localModelErrors.test.ts` 6).
  - E2E `local-models.spec.ts` largely re-walks flows covered by the 58 unit tests in `LocalModelsPanel.test.tsx` (install progress, cancel, verify, update, delete confirm, import errors). The one clearly E2E-only behavior is `"Leaving Settings during a download keeps progress in the global indicator and on return"` (line 774) plus the real IPC mock contract. Consider keeping 2–3 E2E tests and table-driving/removing the rest; alternatively table-drive the near-duplicate component tests.
  - `e2e/settings-save.spec.ts` has two near-identical tests (lines 131 and 162: "header updates hotkey after saving settings" / "when changing to F-key") — parameterize into one.
  - `setup/tests.rs`: 12 close-handshake tests (responsive/unresponsive × close/quit are symmetric) and 12 single-instance tests; several can be table-driven, and the helper-only tests disappear with #4.
  - `a11y.test.tsx` re-renders the whole SettingsPage for 15 checks; if it shares the same heavy mock harness as `SettingsPage.test.tsx`, extract the render/mock helper into `src/test/` (factories like `mockConfig` already exist in `src/test/mocks/tauri.ts`, but `LocalModelsPanel.test.tsx:111` defines its own `makeConfig` and `e2e/local-models.spec.ts:39` another).
  - Good: i18n parity test (`src/i18n/__tests__/parity.test.ts`) and error-code↔table parity tests are the right kind of cross-language guard; extend that pattern to validation ranges (#2).

### 9. `src/bindings.ts`
- +36 lines matches two new commands (`quit_app`, `onboarding_probe_capture`) and the optional `in_catalog` field plus doc comment. Generated, no churn issue.

### 10. Positive DRY/KISS notes (avoid regressing)
- Rust validation helpers (`validate_choice`/`validate_range`/`validate_max`/`validate_zero_or_range`) are clean.
- Shared `show_main_window` / `quit_app` / `report_tray_setup_result` remove prior duplication across tray, single-instance, Quit, no-tray close.
- `ConfirmDialog` consolidates destructive confirms in one component.
- `normalize_config` guards the retention wipe once at load.
- `addTauriMockEssentials` is a good idea; it just needs to be the base of one mock instead of one of four.

---

## Top actions (in order)
1. **Unify error handling**: one TS decoder (`parseAppError`), one translation resolver, one sanitizer rule set; replace `brokenReasonText` regexes with structured backend reason codes. (#1)
2. **Consolidate E2E Tauri mocks** into `e2e/fixtures/settingsMock.ts` with overrides; delete inline mocks in `settings.spec.ts`/`settings-save.spec.ts` and fold `local-models.spec.ts` base commands. (#3)
3. **De-duplicate single-instance paths**: one `instance_paths_in(...)` used by prod + tests, delete cfg(test) copies and wrapper; simplify PID fallback / unverifiable-owner outcome. (#4)
4. **Make validation ranges single-source** (Rust consts → TS fixture/parity test) and fix `retention_limit`/`min_recording_ms`/`learning_threshold` asymmetries + remove `4_000_000_000` heuristic. (#2)
5. **Cleanup pass**: orphan i18n keys (3), dead exports (`AppErrorCode`, `LocalModelErrorCode`, `HOTKEY_OPTIONS`, `errorAction`→bool), stale comment, unused `origSetup`, `SettingsDirtyState::shared`, duplicate `window.rs` match arms/listeners, trim redundant E2E tests. (#5–#8)

**Residual risk / limits**: this was a static read-only pass (~28 tool calls); no test suite or typecheck was run; items marked **[verify]** (page-level History ConfirmDialog purpose, DictionaryPage threshold bounds, locale boot source) need a quick confirmation before editing. The two heaviest refactors (#3 E2E mocks, #4 single-instance) are behavior-preserving but touch init-script ordering and startup race paths respectively — keep changes incremental and run the existing targeted tests after each step.
