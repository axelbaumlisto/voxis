# Round-6 FINAL critic — SOLID / DRY / KISS + consistency (v0.3.1, `8dceb1f` + docs `01e3c3d`)

Reviewer: fresh read-only critic (no source modified). Scope: final state of `6b2d568..HEAD` (33 commits) + real launch of the **shipped v0.3.1 release binary** in an Arch container.
Method: re-check of every round-4/round-5 finding against HEAD, grep sweeps (hardcoded copy, dead exports, i18n parity/orphans, TODO/FIXME, docs claims), `cargo clippy -p voxis-core --features local-asr -- -D warnings`, `cargo clippy --all-targets -- -D warnings` (in `src-tauri`), `bunx tsc --noEmit`, `bun run lint`, targeted vitest (errors/localModelErrors/parity — 42 passed), and a container smoke: `archlinux:latest` + Xvfb :99 + release binary `voxis-linux-x64-gui` from the v0.3.1 GitHub release, resources from `Voxis_0.3.1_amd64.deb`, fresh config (`/tmp/cfg`).
Screenshots: `research/ui-audit/reviews/round5/code-shots/` (`01-launch.png`, `02-main.png`, `03-settings-en.png`, `03b-lang-open.png`, `04-settings-ru.png`, `05-settings-ru-scroll.png`).

---

## Verdict: **MINOR-CLEANUP** (no blockers; no refactor required; a handful of low-severity leftovers)

Round-4/5 High/Medium findings are **actually resolved** in HEAD, verified in code and at runtime. What remains is cosmetic/low: one English-string leak in the overlay grip, one dead legacy type/union, a handful of honest-but-stale doc/CHANGELOG lines, and a two-file (TS/Rust) event-name literal list. None of these justify another refactor round before/after shipping v0.3.1.

---

## Round-4/5 findings — re-verified at HEAD

| Prior finding | Status at HEAD | Evidence |
|---|---|---|
| H1 unsaved-guard hand-rolled modal | **Fixed** | `SettingsPage.tsx:1057` uses `ConfirmDialog` (`confirmLabel={t("settings.discardChanges")}`); guard extracted to `src/hooks/useUnsavedChangesGuard.ts` (181 lines); `useSettings.ts` back to 201 lines. |
| H1 8 raw event strings | **Partially fixed (TS only)** | `src/lib/events.ts` `APP_EVENTS` centralizes all 8 names; **Rust still spells literals** in `setup/window.rs:275,289,297,305,316,323,368` and `tray/mod.rs:455`. See M4. |
| H1 Escape-replay handshake | **Kept (by design)** | `useUnsavedChangesGuard.ts:140-168` still replays `Escape` and `window.rs` keeps the ack/timeout handshake. This was the "optional, medium-risk" item in round-4 — acceptable, but it is the one remaining non-KISS protocol; unit-tested on both sides. |
| H1 `RequestDecision` unreachable arms | **Still present** | `window.rs:279` `ForceQuit \| ForceClose`, `window.rs:373` same; kept as defensive match. Low. |
| H2 dual error localization funnel | **Fixed** | `localModelErrorText` (`localModelErrors.ts:59`) is now a 1-line alias of `describeError`; single funnel. |
| H2 English-prose regex for broken models | **Fixed** | Rust emits `ModelStatus::Broken { reason_code, reason }` (`crates/voxis-core/src/transcription/local/store.rs:41-90`, `BrokenReason::from(ManifestError)`); `brokenReasonText(t, code, reason)` is a table lookup with sanitized-detail fallback — no regex. |
| H2 sanitizer parity | **Fixed** | TS `errors.ts:37-60` mirrors Rust token rules (`isAbsolutePath`, `looksSecret`, `api_key=/token=/password=/secret=`), **no lookbehind** (WebKit portability). |
| H2 `normalizeError` / string union | **Not done** | `useRecording.ts:9` still `RecordingError = string \| AppErrorPayload \| null`; `normalizeError` still exported and called in `useRecording.ts:84,116,125`, `useAudioDevices.ts:24`. Low (deliberate compat shim; see L1). |
| H2 dead JSON fallback in `error.rs` | **Fixed** | `error.rs:173-176` is `serde_json::to_string(self).expect(...)` only. |
| H3 clippy `-D warnings` | **Fixed** | `cargo clippy -p voxis-core --features local-asr -- -D warnings` → exit 0; `cd src-tauri && cargo clippy --all-targets -- -D warnings` → exit 0 (only pre-existing `block 0.1.6` future-incompat note). |
| M1 `lib/` → `components/` inversion | **Fixed** | `src/lib/platform.ts` exists; zero `platformUtils` references; `_resetPlatformCache` gone from `src`/`e2e`. |
| M2 `renderSettingField` special cases + router shim | **Fixed** | `quit-app`/`run-onboarding-again` now live in `settingsRenderers.tsx:332,340` `renderCustomWidget`; no `RouterOnboardingAgain`/`windowNavigate` in `SettingsPage.tsx`. |
| M3 `LocalModelsPanel` 914 lines | **Fixed** | Split into `LocalModelsPanel.tsx` (621) + `LocalModelCard.tsx` (342). |
| M4 E2E mock duplication | **Fixed** | The shared installer lives in `e2e/helpers/tauriMock.ts` (`installTauriMock`, `makeSettingsConfig`); `e2e/fixtures/settingsMock.ts` re-exports `makeSettingsConfig` (line 13) and `settings.spec.ts:2`, `settings-save.spec.ts:2`, `local-models.spec.ts:2`, `settings-snapshots.spec.ts` all import from it; unused `origSetup` gone. |
| M5 status/error dual path | **Fixed** | `Layout.tsx:130-135` passes `errorText: errorInfo?.text` into `getStatusText`; `status.ts:51` returns it before falling back to `describeError`/`getErrorMessage`. |
| Setup single-instance path duplication | **Fixed** | `setup/mod.rs` 793 → 582 lines; no `cfg(test)` path copies / `handoff_with_paths` wrapper found; `SettingsDirtyState::shared()` removed. |
| L1 two URL validators | **Kept (intentional parity)** | Documented as Rust-parity; low. |
| L2 `ConfirmDialog` unused `variant` | **Fixed** | No `variant` prop in `ConfirmDialog.tsx`. |
| L3 `in_catalog ?? is_builtin` shim | **Still present** | `LocalModelCard.tsx:70`. Harmless fixture-compat; Low. |
| L5 orphan i18n keys | **Fixed** | `audioDevicesUnavailable`, `localModels.actionFailed`, `unknownPreviewError` removed from both locales (0 refs in code, 0 in JSON); `backendDesc` only referenced by the removal-parity test. |
| L7 `commands/app.rs` | **Kept** | Fine, matches `commands/<domain>.rs`. |
| Hardcoded English in settings controls (T31) | **Fixed** | `ThemeSelect`, `AutoSubmitSelector`, `AlwaysOnMicrophone`, `ProviderFormBase`, `LlmPromptManager`, `OptionDropdown`, `AudioFeedback`, `ProfileShare`, `UpdateNotice` all use `t()`; audio-device `Default`/`(current)` via `t("settings.options.audioDeviceDefault")`/`audioDeviceCurrent`; API-key placeholders via `placeholderKey` → `t()` (`SettingsPage.tsx:747`). |
| Hotkey label single source | **Fixed** | `HOTKEY_VALUES` private in `constants.ts:91`; `getHotkeyOptions()` builds `label` + `labelKey` from `formatHotkey`/`hotkeyLabelKey` (`status.ts:92-110`, shared with status bar/onboarding). Runtime RU screenshot shows `Правый Ctrl` in the select and `Нажмите Правый Ctrl` in the status bar. |

---

## Runtime check — shipped v0.3.1 Linux binary (fresh config, Arch + Xvfb)

- Launch: onboarding "Welcome to Voxis" rendered EN; `Skip setup` → main window (History / Dictionary / Settings, footer shortcuts). Log: tray unavailable (no StatusNotifier) → "close/Esc will quit"; overlay initialized `metaballs3d` 120x120; single-instance socket `/tmp/voxis-<hash>.sock`; no panic.
- Settings EN (`03-settings-en.png`): "Finish setup to start dictating" setup card with **Add Cloud API key** / **Install a Local model** buttons; Cloud/Local segmented; "Could not list audio devices. Connect a microphone and try again." localized error (container has no mic) — single error surface, no reflow.
- Switched language via the header select to Русский → entire shell and page re-rendered RU (`04-settings-ru.png`): sidebar `История/Словарь/Настройки`, status `Готов. Нажмите Правый Ctrl для записи`, headings `Настройки / Транскрипция / Запись и горячая клавиша`, hotkey `Правый Ctrl` (display + select), audio device `По умолчанию` + RU error `Не удалось получить список аудиоустройств…`, footer `История/Словарь/Настройки/Копировать/Свернуть`, button `Сохранить`, state `Нет несохранённых изменений`. **No English leaks** in visible Settings chrome.
- Scroll (`05-settings-ru-scroll.png`): Output card (`Включить сигналы`, `Громкость 60%`), `LLM-постобработка`, `История и приватность` (`Сохранять историю транскрипций`, `Хранение истории`), `Дополнительно и о программе` collapsed. Section header row shows preview/export controls truncated (`…предпросмотр` / `…редактирования`) because the narrow 900px window clips the right column header buttons — cosmetic, pre-existing layout at this width, not an i18n leak (Med→Low visual note; screenshot 05).
- Caveat: spot-check only (Settings top/mid + scroll); Advanced expanded, local-model and prompts flows were not re-driven in-container this round (covered by round-5 behavior/container-smoke evidence). No mic/PulseAudio in this container, so recording could not be exercised here.

---

## Remaining findings (all Low; prioritized)

### L1. Overlay drag/resize grip `aria-label`/`title` are still hardcoded English (user-visible on hover/screen reader)
`src/overlay.tsx:100-101` ("Move overlay (hold to drag, double-click to reset)", "Hold to drag · double-click to reset") and `src/overlay.tsx:153` ("Drag to resize · double-click to reset"). The overlay entry (`src/overlay.tsx`) does **not** import i18n (`grep i18n src/overlay.tsx` → empty) while the main bundle and tray are fully localized. In a RU session, hovering the overlay grip shows English.
- Minimal KISS fix: either accept as a documented caveat (overlay is a tiny chrome-less surface; 3 strings) or add `overlay.dragGrip`/`overlay.resizeGrip` keys to `en/ru.json` and initialize i18next in `overlay.tsx` (it already shares `useOverlayState` and the theme bundle). Scope: small. **No code change made.**

### L2. `RecordingError` legacy union + `normalizeError` still alive
`src/hooks/useRecording.ts:9` (`string | AppErrorPayload | null`), `src/lib/errors.ts` `normalizeError` used by `useRecording.ts:84,116,125` and `useAudioDevices.ts:24`. Both consumers already funnel through `describeError`/`getErrorMessage` (which accept `unknown`), so the union adds a branch without value. Carry-over from round-4 H2 item 3; explicitly optional there. Minimal fix: type `RecordingError = AppErrorPayload | null` and keep `normalizeError` only if a test depends on it; otherwise drop. Low, no behavior change.

### L3. `in_catalog ?? is_builtin` fixture-compat shim
`src/components/settings/LocalModelCard.tsx:70`. `in_catalog` is a required field on the wire type after the bindings regen; the `?? is_builtin` fallback exists only for old test fixtures. Drop when fixtures are non-optional. Low.

### L4. Event names centralized on TS side only
`src/lib/events.ts` (`APP_EVENTS`) is the single source in the frontend, but Rust emits/listens with raw string literals in `src-tauri/src/setup/window.rs` (7 sites) and `tray/mod.rs:455`. A typo on either side silently breaks the Close/Quit guard (the tests cover the happy path, not string drift). Minimal fix: `pub mod events { pub const CLOSE_REQUESTED: &str = "app://close-requested"; … }` in `setup/window.rs` (or `setup/events.rs`) and swap the 8 literals; a tiny Rust test can assert each constant equals the TS-side string by parsing `src/lib/events.ts`, mirroring the existing i18n parity test. Low; **not required for v0.3.1** (already shipped and the strings match today).

### L5. Doc / CHANGELOG honesty (provenance)
- `CHANGELOG.md:12,15` under **v0.3.1**: "version mock and snapshots refreshed to 0.3.0 baseline" and "Homebrew formula synced to released 0.3.0 artifacts" — while `01e3c3d` on main now syncs the formula to **v0.3.1** and the app version is 0.3.1. The CHANGELOG text is accurate for the v0.3.1 release commit `8dceb1f` (formula sync happened after), but reads as a stale version in the shipped changelog. Consider a one-line "formula synced to 0.3.1" note or a post-release changelog tweak; Low.
- Container-smoke provenance (`research/ui-audit/README.md:223-232`): evidence is honestly labelled as binary = base `c71909c` + the two local fixes (GTK-realize + `core:window:allow-close`), sha256 recorded; the Release binary v0.3.1 was NOT the binary smoked (it was built after those fixes were committed). The README says so explicitly, which is honest, but a reader may expect "smoke = shipped artifact". Recommend one explicit sentence in `README.md` / release notes: "the shipped v0.3.1 Linux binary is functionally identical to the smoked build (same tree + the two fixes); it was re-launched and spot-checked for this review (see `reviews/round5/critic_code.md`)". Note: my own container run above launched the **actual shipped v0.3.1 release binary** (sha256 of downloaded file not recorded — could be added).
- `docs-site/settings.md` / `docs-site/ru/settings.md` (92 lines each) reviewed for claims: VAD two-field toggle, Export profile states, Run onboarding again, tray hide/quit contract, 6 sections — all match the code (`settingsRegistry.ts`, `settingsRenderers.tsx`, `window.rs`, `tray/mod.rs`). No drift found in the checked claims. README/`docs/LOCAL_MODELS.md`/`docs/SELF_HOSTED_TRANSCRIPTION.md` version references: no stale 0.3.0 claims found beyond CHANGELOG above.

### L6. `placeholderKey` / `placeholder` dual field on registry
`settingsRegistry.ts:127-129` keeps both `placeholder` (English fallback string, still present on `apiKey`, `llm.api_key` e.g. `"Enter API key"`, `"Required for LLM post-processing"`) and `placeholderKey`; `SettingsPage.tsx:747` prefers `placeholderKey`. That is intentional (registry tests assert `placeholder` for defaults/prefilling), but the English `placeholder` strings on the two localized fields are now dead in the UI and can drift from the i18n table. Low; either mark them `@deprecated` or use the `placeholder` value only as an EN fallback derived from `t(key, { defaultValue })`. `placeholderKey` has no direct unit test yet (only indirect via render tests) — add one registry assertion that every non-numeric input with English copy has a `placeholderKey`.

### L7. `window.rs` duplicated listener boilerplate (`handle.try_state` × 7)
`setup/window.rs:285-345` repeats `let handle = app.handle().clone(); app.listen(...) { if let Some(state) = handle.try_state::<SettingsDirtyState>() { … } }` five times. A `listen_with_state(app, event, |state, payload| …)` helper halves it; plus the cross-action `ForceQuit | ForceClose` arms at `:279` and `:373` are unreachable per `PendingExit`. Carry-over from round-5 DRY #5; Low, no behavior impact.

### L8. `SettingsPage.tsx` still 1070 lines; `LocalModelsPanel.tsx` 621 lines
Improved from the round-4 baseline (914-line panel split, guard hook extracted), and well-tested. No further split needed for v0.3.1; note for future edits (`LocalModelCard` already extracted).

---

## Checks performed (all clean unless noted)

- `cargo clippy -p voxis-core --features local-asr -- -D warnings` → exit 0.
- `cd src-tauri && cargo clippy --all-targets -- -D warnings` → exit 0 (only pre-existing `block 0.1.6` future-incompat notice).
- `bunx tsc --noEmit` → exit 0.
- `bun run lint` → exit 0.
- `bunx vitest run errors/localModelErrors/parity` → 42/42 passed.
- i18n parity: en/ru 468 keys each, no only-en/only-ru; RU values identical to EN are only intentional (product names `Voxis`, `Wayland`, `macOS`, `Windows`, `Enter`, `Cmd+Enter`, placeholders). No orphan keys in either locale (excluding dynamic `errors.*`/plural stems).
- TODO/FIXME scan over `src`, `src-tauri/src`, `crates/voxis-core/src`, `e2e`: only two pre-existing doc comments (`bindings.ts:1191`, `config/mod.rs:428`) — no TODO/FIXME introduced by the diff.
- Hardcoded-English sweep of JSX text / `title` / `placeholder` / `aria-label` over `src/**/*.tsx` (excluding tests): only `src/harness/HarnessApp.tsx` (dev-only theme harness, not shipped) and `src/overlay.tsx:100-101,153` (L1).
- Dead exports: `setActiveLocalModel` and `AsyncStateWithSetters` → 0 references; `pointerOffsetFromTopLeft` / `seedPoints` only self-defined (pre-existing, opportunistic); `AppErrorCode`/`LocalModelErrorCode` types no longer exported (`grep` empty) — `APP_ERROR_CODES`/`LOCAL_MODEL_ERROR_CODES` now referenced by their parity tests only (intentional, documented in-file).
- `APP_EVENTS` / error funnel / `platform.ts` / `renderWidget` / `ConfirmDialog` / `HOTKEY_VALUES` / placeholder localization / audio-device labels verified as listed in the table above.

---

## Top actions (in order, all optional post-release polish)

1. (L1) Localize the three overlay-grip strings or record a documented caveat in `docs-site/settings.md`.
2. (L5) Add the one-line provenance note that the shipped v0.3.1 Linux binary was launched in-container (this report) and consider syncing CHANGELOG's "0.3.0" formula/baseline line.
3. (L4) Mirror `APP_EVENTS` as Rust constants + a tiny parity test (prevents silent close/quit guard drift).
4. (L2/L3) Drop `RecordingError` string union + `normalizeError`; remove `?? is_builtin` once fixtures are non-optional.
5. (L6) Deprecate or derive the English `placeholder` on the two localized registry fields; assert `placeholderKey` coverage in `settingsRegistry.test.ts`.

**Verdict: MINOR-CLEANUP** — final state is materially cleaner than round-4 (error funnel unified, broken-reason codes structured, clippy gates green, ConfirmDialog reused, platform layering fixed, dispatch unified, validation parity, dead exports/orphan keys removed, shipped v0.3.1 verified at runtime in-container). No blockers, no refactor required. Residual risks: overlay grip micro-copy English; event-name drift between TS `APP_EVENTS` and Rust literals; container-smoke evidence predates the shipped binary (honest but needs a one-line note); this review exercised only a spot-check of the released binary (no mic/recording in container).
