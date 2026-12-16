# Round-4 Closure Critic — settings-ui-fixes v3 vs round-2 critics

Reviewer: areview round-4 CLOSURE critic (fresh context). Read-only; project files not modified.
Targets: `.pi/plans/settings-ui-fixes.md` (v3, == `research/ui-audit/FIX_PLAN_TASKS.md`, 232 lines, 16 tasks) and `research/ui-audit/FIX_PLAN.md`.
Baseline: `research/ui-audit/reviews/round2/critic_{completeness,feasibility,product}.md`.

## Verdict: **NEEDS-MINOR-EDITS**

v3 closes the large majority of round-2 findings (all of completeness Top-10 #1–#10 in substance, all feasibility P0s, all product §1 decisions 1/2/4/5/7/8/9/10). No architectural regressions. Remaining items are small, mostly textual:
(A) stale contradictory statements in `FIX_PLAN.md` that v3 itself did not update (non-blocking: `FIX_PLAN.md:3` gives v3 precedence);
(B) a handful of still-open either/or acceptance lines and one underspecified decision (`history_enabled`);
(C) Task-15 file list / Task-12 parallel conflict and missing `validation.rs` in Task-2 files / diagnostics+profile backend files with no owner;
(D) shared-file parallelism conflicts introduced by the 16-task graph;
(E) minor verify-command precision (`local_models` filter, `cargo xwin`, Playwright command).

Nothing here blocks starting Task 1; all fixes are one-line text edits.

---

## 1. Closure matrix

Legend: CLOSED = v3 has the required decision + acceptance + files/verify; PARTIAL = named but incomplete/ambiguous/untested; OPEN = absent.

### 1.1 Completeness critic — numbered gaps C1–C20

| # | Round-2 gap | v3 task / acceptance quote | Status |
|---|---|---|---|
| C1 | `audio_feedback` has no home | T10.3 "Output: auto_type, auto_submit_key, append_trailing_space, Audio Feedback (Enable beeps + Volume, `AudioFeedback.tsx`)"; T10 Files "`src/components/settings/*` (вкл. `AudioFeedback.tsx`, …)" | CLOSED |
| C2 | Diagnostics export / crash notice no owner | T10.6 "Export Diagnostics + crash status (результат локализован, без сырого абсолютного пути — copy/reveal, путь в tooltip)"; T2 acceptance "typed mapping для: … diagnostics export" | CLOSED (but see M6: producer files `src-tauri/src/commands/diagnostics.rs` in no task Files) |
| C3 | Retention-0 contradiction + range validation | Decisions "retention: `preserve_limit` требует `limit ≥ 1`; `0` никогда не стирает историю; legacy `preserve_limit`+0 при load санитизируется в `never` (или no-op); `retention_limit` disabled/hidden…"; T1 "validate_config валидирует retention_period/retention_limit + диапазоны/энумы overlay.margin, hotkey_hold_ms, vad.* frames, paste_shortcuts, api_url_override"; T3 numerics list + "server-side parity из Task 1" | CLOSED (minor: "`never` (или no-op)" and T1 step 2 "guard `preserve_limit == 0`/safe" still either/or — M3) |
| C4 | VAD two-field write + prefill 2→6 | Decisions "VAD: один тумблер … пишет ОБА поля: off → `vad_backend=none`; on → `vad_enabled=true` + последний non-none backend (default silero…, иначе threshold); миграция/тест; placeholder `vad.prefill_frames` 2→6"; T10.2 "Voice activity filter (skip silence) — пишет оба VAD-поля по решению, с миграцией/тестом; `vad.prefill_frames` placeholder 2→6" | CLOSED |
| C5 | Verify commands don't compile `src-tauri` | T1 `cargo check -p voice`; T4 `cargo check -p voice + cargo test -p voice --lib onboarding`; T5 `… + cargo test -p voice --lib local_models`; T9 `cargo check -p voice + cargo test -p voice --lib tray`; T12 `… + cargo check -p voice`; T15 `cargo test -p voice --lib`; Verification "`cargo check -p voice` / `cargo test -p voice --lib` — везде, где менялся `src-tauri/**`" | CLOSED (minor: T15/T12 `local_models` filter matches by test name; T6 edits only frontend, fine; require named new tests in filters — M5) |
| C6 | Task 15 mis-sequenced, missing `settingsRegistry.ts` | T15 "Depends: Task 8, Task 10" (was Task 12); Files include `src/lib/settingsRegistry.ts`; Verify all three commands | CLOSED (minor: T15 Files still lists `src-tauri/src/commands/local_models.rs` and has no acceptance for it → conflict with T12, see M2b) |
| C7 | Onboarding first-run vague ("or warning") | Decisions "при выходе без ключа/модели — Settings → Transcription с non-modal setup-card …; History empty-state …; typed `missing-api-key`/`missing-local-model` error с действием «Open Settings»; Skip = Done …; «Run onboarding again» сбрасывает только `first_run_completed=false`…"; T4 acceptance "first-run outcome по решению (setup-card в Transcription, History guidance, typed unconfigured error + Open Settings); Skip = Done; «Run onboarding again» …: `first_run_completed=false`, конфиг сохраняется, открывает онбординг; Step 3 честная копия (без невыполнимого Try-it обещания)"; focus-visible/центрирование/primary; mic copy "Linux-aware" | CLOSED |
| C8 | shortcut_bindings contradiction T6 vs T10 | T6 "`shortcut_bindings` (совсем скрыт — не read-only)"; T10 "`shortcut_bindings` НЕ показывать"; T6 "`overlay.backend` слит с `overlay.enabled`: mapping on→`webview`, off→`none`, любой non-none читается как on; устаревшая пометка «Requires restart» удалена; осиротевшие i18n/testid удалены" | CLOSED |
| C9 | Overlay defaults ambiguous, fixtures omitted | Decisions "канонические `bottom_center`/`metaballs3d` … старые профили `bottom_left`/`default` остаются валидными … свежий профиль после онбординга обязан совпадать с `AppConfig::default()` … обновить `data_gate_golden.json`/`pre_t1`/`config.test.ts` … онбординг-копия не обещает «pill»"; T1 Files include golden/pre_t1/config.test.ts; T8 acceptance "fresh profile == `AppConfig::default()` (регресс-тест) … onboarding-копия согласована (не обещает pill, если bars); doc-rot в `state.rs:74` исправлен" | CLOSED |
| C10 | Self-hosted docs link/URL validation + profile share OS-aware scope | Decisions "self-hosted = Cloud + `api_url_override`"; T10.1 "в Cloud виден Custom Endpoint URL (без docker-compose команды; реальная ссылка на `docs/SELF_HOSTED_TRANSCRIPTION.md`; URL validation parity)"; T10.6 "profiles export-only OS-aware placeholder + localized validation/error" | PARTIAL: no task Files include `src-tauri/src/profile_share/**` or `src-tauri/src/commands/profile_share.rs`; backend validation/error for profile export has no owner (frontend-only task list). |
| C11 | Config-validation error i18n file/owner | T2 acceptance "typed mapping для: … config validation errors …"; T1 Files have `crates/voxis-core/src/config/validation.rs`; T2 Files do NOT list `validation.rs` | PARTIAL: acceptance covered, but T2 (the i18n layer) lacks the file; T1 only does ranges. Add `crates/voxis-core/src/config/validation.rs` to T2 Files (T2 depends on T1, no conflict). |
| C12 | Error-surface under-specified (Linux copy, contrast, text, clearing) | T2 acceptance "контраст ≥4.5:1 для всех пар (header `#ff0000`/`#1e90ff` 1.24:1, white на red 4.0:1, inline red на `#1c1c1c` 4.26:1 → токены), текст ≥12px … ошибка сбрасывается при новой записи/смене провайдера/модели/роута/навигации/reopen; Linux no-device copy («could not list audio devices», не «check microphone permission»); unit-тесты маппера/приоритета/очистки" | CLOSED |
| C13 | Local-models micro-UX (busy guards, F15 clipping, duplicate bars, repair) | T12 acceptance "прогресс без layout shift, без дублирующего global bar; busy → Verify/Delete disabled; delete через ConfirmDialog; язык списка свернуть до 3 + «+N»; broken card repair/re-download или clear scope; empty state; один primary на карточку; тесты" | PARTIAL: (a) F15 "local card content clipped mid-line" is not restated ("first line not clipped" exists only in T14 for Dictionary); (b) "repair/re-download **или** clear scope" still leaves the scope choice open (T12 step 2 doesn't say which). |
| C14 | LLM prompt manager clipping (A#19) | T11 "LLM disabled collapsed, при enabled — компактные provider/model/key rows + `Prompt: [..] · Manage prompts…` (нормальные кнопки, не обрезанные `+ Add`/`×`, readonly URL не выглядит кликабельным)"; T10 Files include `LlmPromptManager.tsx` | CLOSED |
| C15 | Tray behavioral acceptance + drop T6 dep | T9 "tooltip/click; `Copy Last Message` скрыт/disabled без сообщения; `Post-processing` синхронизирован с `llm.enabled`, toggle persist+event; demo убран/оставлен debug-only; … тест no-tray + xdotool Esc/relaunch"; Depends Task 1, Task 2 (T6 dropped) | CLOSED |
| C16 | B F17/F18 unmapped | T3 "никаких raw serde ошибок и select-all-all при фокусе"; T13 "env-заметка про blackout (проверить на composited desktop, не считать auto-fixed)"; Verification desktop-compositor bullet | PARTIAL: History-search blackout and select-all covered; the **Margin-field black-frame repro (F17)** is not named in T3 acceptance, T13, or the Verification compositor bullet (which lists only "overlay transparency, click-through hit-testing, drag grip, folder picker/native select caveat"). |
| C17 | A#15 folder picker accepted as "documented decision" | T11 "folder picker Ctrl+L путь: fix или explicit wont-fix с workaround" | PARTIAL: still either/or and drops round-2's "with documented workaround **and test/manual evidence**"; add evidence requirement (and ideally pick fix — it is a functional bug). |
| C18 | A11y targets not enumerated / no method | T11 "хит-таргеты: switch row ≥44×24 с label-click, icon buttons ≥32px, checkbox ≥20px; metadata/error text ≥12px; focus rings/порядок/aria на custom controls, reduced-motion" | PARTIAL: targets/text size now explicit; no named test mechanism (T11 Verify only `bun run test:run`; T11 Steps "тесты и ручная проверка EN/RU"). Add `src/components/settings/__tests__`/Playwright assertions or a manual checklist item. |
| C19 | Undecided working/hidden fields (`history_enabled`, UI language, `min_recording_ms`, …) | T10 "Matrix из SETTINGS_INVENTORY.md: каждый рабочий контрол сохранён/размещён; явные решения: `history_enabled`, `min_recording_ms`, `llm.provider`/custom providers, `crash_diagnostics_status`, header UI-language переименован в «Interface language»" | PARTIAL: the list is named but the **decisions themselves are not stated** — `history_enabled` appears in none of the 6 sections and no keep/place/hide value is written; `llm.provider`/custom providers decision is likewise absent. Write "`history_enabled` → hide (out of scope, field kept)" etc. |
| C20 | UX copy checklist | T11 "копия: `preserve_limit`, `Hold (legacy)`, `солид` EN, «check microphone permission» Linux, `/Users/...` в профилях, «Готов. Нажмите…», RU плюрализация (0/1/2/5) EN+RU, OS-aware пути; тесты EN/RU"; decisions parity test mandatory | CLOSED (minor: "Translate to English: not supported" raw note not named — Low) |

### 1.2 Feasibility critic — P0/P1/P2 corrections

| # | Round-2 correction | v3 evidence | Status |
|---|---|---|---|
| F1 (P0-1) | Task 2 missing `status.ts`, `status.test.ts`, `error.rs`; wire shape; useRecording clearing | T2 Files include `src-tauri/src/error.rs`, `src/lib/status.ts`, `src/lib/__tests__/status.test.ts`, `src/hooks/useRecording.ts`; acceptance "единый structured payload `{code, detail}` (Tauri error event + command rejections) … одна no-reflow поверхность ошибки (убрать дубль в Layout header+status)"; Steps 1–3 | CLOSED |
| F2 (P0-2) | Task 1 retention contradiction, `validate_config` missing retention, exact normalization point, drop inert save validation | Decisions retention; T1 acceptance "`validate_config` валидирует `retention_period`/`retention_limit` + диапазоны/энумы … `normalize_config` вызывается в конце `ConfigSqliteStorage::load()` (не только setup); save больше не отклоняет инертные/скрытые поля (`backend`, `history_days`, `overlay.size`, `typing_delay`)" | CLOSED (residual wording "или no-op"/"/safe" — M3) |
| F3 (P0-3) | Task 5 warm-engine unload path, Select semantics, Cloud fields ordering | T5 "verify/list принимают `ModelUnloader`/host и выгружают тёплый движок при broken/deleted; `local_model_set_active` решает/документирует выгрузку старой модели; список ревалидируется"; decisions "Model Select = dirty+Save … убрать instant-persist из `useLocalModels`; e2e `local-models.spec.ts` обновить"; T5 "неактивная панель скрыта, Cloud-поля (включая Custom Endpoint URL) сразу видны" | PARTIAL: `local_model_set_active` still "решает/документирует" (either/or decision left in acceptance); rest CLOSED. |
| F4 (P0-4) | Task 8 defaults already single-sourced (test only), hide window, `set_ignore_cursor_events`, preview/grip, verify filter | T8 Files include `consts.rs`, `backend.rs`; acceptance "idle: OS-окно реально скрывается (`w.hide()`, не только Idle event) + `set_ignore_cursor_events(true)` …; preview/theme-preview и drag/resize grip работают (спец-кейс: grip доступен когда окно видно; описать поведение в draggable режиме); … тесты с префиксом `test_overlay_`"; Verify `cargo test -p voice --lib` | CLOSED |
| F5 (P0-5) | Task 15 auto-type guard in Rust output, suggestions confirmed, reinit verify | T15 Files include `src-tauri/src/output/mod.rs`, `src-tauri/src/orchestrator/transcription/output.rs`; acceptance "auto-type guard в Rust output … если фокус в окне Voxis — не печатать (clipboard-only/без потери текста), тест; suggestions honor `llm.api_url`/`llm.model` …; overlay reinit: verify existing `init_lock`/destroy + регресс-тест, не переписывать" | CLOSED |
| F6 (P1-6) | Task 3 missing `settingsRenderers.tsx`/`settingsRegistry.ts`; drop `setup/window.rs`; numeric `convertToTypedValue` | T3 Files include both; acceptance "`convertToTypedValue` не пропускает строки в numeric"; "`setup/window.rs` не трогать" (only `tauri.conf.json`) | CLOSED |
| F7 (P1-7) | Task 4 entry-point files, hotkey helper, probe backend, settingsRegistry | T4 Files include `src/lib/status.ts`, `src/hooks/useHotkeyDisplay.ts`, `src/lib/settingsRegistry.ts`, `src/pages/SettingsPage.tsx`, `src-tauri/src/commands/onboarding.rs`, `src-tauri/src/orchestrator/recording.rs`; acceptance "реальный capture-probe (cpal open default input → typed error при нуле устройств…) + Continue anyway" | CLOSED |
| F8 (P1-8) | Task 9 non-fatal tray (`setup/mod.rs`), rebuild on locale change, demo already debug-only, CloseRequested | T9 Files include `src-tauri/src/setup/mod.rs`, `setup/window.rs`, `lib.rs`, `Cargo.toml`; acceptance "tray setup non-fatal …; меню локализовано EN/RU, rebuild при смене языка; … demo убран/оставлен debug-only; close/hide contract: X/Esc hide только при tray, иначе quit; unsaved guard; single-instance re-show" | CLOSED |
| F9 (P1-9) | No snapshot infra; wrong CSS claim; broken SETTINGS_INVENTORY ref; registry tests; parity | T16 new (mocked Playwright EN/RU snapshots + container smoke; Depends T10, T11); T11 "`.settings-grid` получает `align-items: start`"; T10 references `research/settings-redesign/SETTINGS_INVENTORY.md` (file exists); T6/T10 "registry/render tests обновлены" | CLOSED (minor: T16 Verify/Playwright command not exact, and T10/T11 still don't reference T16 for snapshots — acceptable) |
| F10 (P1-10) | Catalog messaging ok, folder import distinct mode | T12 "«Check catalog updates» скрыт/«not configured in this build» (refresh UI/remote merge не удалять) + без network-blaming; для folder import — «Importing…» без 0% бара" | CLOSED |
| F11 (P1-11) | Tasks 13/14 wire existing `delete_history_entry` | T13 "per-entry delete через `delete_history_entry` (команда уже есть) + `useHistory` + ConfirmDialog" | CLOSED |
| F12 (P1-12) | Valid verify commands only; existing tests to update | Verification lists `bun run test:run`, `cargo test -p voxis-core --features local-asr`, `cargo check -p voice` / `cargo test -p voice --lib`, `e2e/…`; existing tests named in Verification | PARTIAL: Verification still contains "`cargo xwin check -p voice` — при Windows-чувствительных правках" though feasibility noted cargo-xwin is not used anywhere in-repo; T15 Verify `cargo test -p voice --lib` (no test name filter) is fine; T4/T5/T9 filters may match 0 tests if no test name contains onboarding/local_models/tray → require named tests (C5). |

### 1.3 Product critic — §1 decision table P1–P10 + §5 acceptance fixes

| # | Round-2 decision / fix | v3 evidence | Status |
|---|---|---|---|
| P1 | Provider two-way | Decisions "Провайдер — два режима: Cloud (… `Custom Endpoint URL` … self-hosted = Cloud + `api_url_override`) и Local. Третий persisted-режим не вводить"; T10.1 "Cloud/Local (2-way)" | CLOSED in v3; **contradicted by `FIX_PLAN.md:76` "three-way выбор"** (M1a) |
| P2 | Model Select = dirty+Save | Decisions + T5; e2e update | CLOSED |
| P3 | `always_on_microphone` one rule | Decisions "одно место — Advanced, platform-aware disabled/hidden там, где не работает (Linux/Windows); из списка «удалить» убрать"; T6/T10 consistent | CLOSED (minor: "disabled/hidden" still either/or; product asked explicitly disabled on Linux — M4) |
| P4 | Overlay defaults / old profiles / `default` theme | Decisions + T1/T8 (see C9) | CLOSED |
| P5 | `check_for_update` explicit states | Decisions "явно в Advanced/About, состояния idle/checking/up-to-date/available/error, без авточека на старте"; T10.6 "check_for_update явно (состояния)"; `UpdateNotice.tsx` | CLOSED |
| P6 | Native selects/GTK caveat pick | Decisions "документированный caveat (не обещать кастомизацию GTK); но folder picker Ctrl+L flow … починить или явно wont-fix с workaround и ручным evidence"; T11 same | CLOSED (minor: T11 drops "ручным evidence" — M7) |
| P7 | Close/hide/tray contract + single-instance | Decisions "Close/hide/tray: X/Esc скрывают только если tray доступен …, иначе quit; unsaved guard; single-instance re-show вместо второго процесса; одноразовая подсказка «Voxis всё ещё в трее»; in-app Show не нужен … Quit + описание поведения в Advanced/About; tray setup non-fatal; локализация меню + rebuild при смене языка; `Copy Last Message` скрыт/disabled без сообщения; `Post-processing` синхронизирован с `llm.enabled`; demo уже debug-only"; T9 mirrors all | CLOSED |
| P8 | Onboarding first-run outcome | Decisions + T4 (see C7) | CLOSED |
| P9 | VAD naming/toggle placement | T10.2 Recording & Hotkey "Voice activity filter (skip silence)"; T10.6 Advanced "VAD frames/backend" | CLOSED |
| P10 | Task 15 deps | T15 "Depends: Task 8, Task 10" | CLOSED |
| §5a | Container gate needs null-sink + fixture WAV; separate compositor item | T16 "Arch/Debian + Xvfb + PulseAudio null-sink + TTS fixture WAV + xdotool"; Verification "Реальный Linux-контейнер (обязательный гейт, `scripts/container-smoke.sh`) … record (PulseAudio null-sink + fixture WAV) → overlay visible state, idle overlay hidden"; separate "Desktop-compositor check (отдельно)" | CLOSED |
| §5b | Automated tests for listed behaviors | Verification + T4 "Run-again spec + тесты", T9 "тест no-tray + xdotool", T11 "RU плюрализация (0/1/2/5) EN+RU", T13/T14 confirm, T12 ConfirmDialog | CLOSED mostly; T4 unconfigured-first-run **automated test** not explicitly named in T4 acceptance/Steps (only "setup-card/History guidance/unconfigured error; Run-again spec + тесты" — Step 4 implies tests; acceptable, Minor) |

---

## 2. New inconsistencies / open items in v3 (real gaps only)

### M1 — `FIX_PLAN.md` still contains v2 text that v3 reversed (Medium; non-blocking because FIX_PLAN line 3 documents v3 precedence)
`FIX_PLAN.md:3` states "при расхождениях приоритет у v3", so this is stale-text cleanup, not a gate. Still worth fixing because it is part of the target and round-2 critics quoted these lines:
- `FIX_PLAN.md:76` "three-way выбор (Custom Endpoint URL виден в Cloud-режиме, НЕ в Advanced)" vs v3 "два режима … Третий persisted-режим не вводить".
- `FIX_PLAN.md:42` "`retention_limit=0`: семантика `0 = без лимита` (не удалять)" vs v3 "`preserve_limit` требует `limit ≥ 1`; `0` никогда не стирает … legacy … в `never`". (Both say "not deleted", but `0 = без лимита` reads as valid while v3 treats 0 under `preserve_limit` as invalid; "без лимита" is also the opposite of limit semantics.)
- `FIX_PLAN.md:89` "`shortcut_bindings` (скрыт/read-only)" vs v3 "НЕ показывать / совсем скрыт".
**Proposed edits:** replace `FIX_PLAN.md:76` with "two-way: Cloud (+ optional Custom Endpoint URL in Cloud) / Local; self-hosted = Cloud + `api_url_override`; no third persisted mode"; replace line 42 with "`0` never wipes; `preserve_limit` requires `limit ≥ 1`; legacy `preserve_limit`+0 sanitized to `never` on load"; line 89 replace "(скрыт/read-only)" with "(скрыт полностью)"; line ~65 "единая семантика Select: либо dirty+Save, либо явный Use this model" → "dirty+Save". Mark FIX_PLAN sections superseded by v3 where they overlap.

### M2 — Remaining either/or acceptance & file-list conflicts
(a) **T10 LLM placement still either/or:** "LLM post-processing видимый (top-level или под Output, prompts управляемо)". Pick one. Proposal: "LLM post-processing — top-level section between Overlay and History & Privacy (disabled → collapsed single row with Enable toggle); prompts via `Manage prompts…` in that section". Keep T11's LLM compact rows consistent (T11 says "при enabled").
(b) **T15 Files list `src-tauri/src/commands/local_models.rs` with no acceptance item** and T15 does not depend on T12, while T12 also edits that file (both can run parallel after T10). Edit: remove `src-tauri/src/commands/local_models.rs` from T15 Files (or add "Depends: Task 12" if any local_models change is intended).
(c) **F3 residual:** T5 "`local_model_set_active` решает/документирует выгрузку старой модели" → "`local_model_set_active` выгружает ранее прогретую модель (`ModelUnloader`/host) перед переключением; тест".
(d) **C10 residual:** add `src-tauri/src/profile_share/**`, `src-tauri/src/commands/profile_share.rs` (validation/localized error) to T10/T11 Files or name a task; add `src-tauri/src/commands/diagnostics.rs` to T2 Files (diagnostics export typed error/detail).
(e) **C13 residual:** add "local model card text wraps without mid-line clipping (F15)" to T12 acceptance; replace "repair/re-download **или** clear scope" with a decision (proposal: "broken card offers `Re-download` in-app; if impossible for imported/custom folder models, show `Re-import…` + reason, no dead primary").

### M3 — Retention wording precision (Low)
Decisions "`never` (или no-op)"; T1 Step 2 "guard `preserve_limit == 0`/safe". Pick: "legacy `preserve_limit`+0 is sanitized to `never` on load (never no-op); cleanup guard also treats `limit == 0` as no-op as defense in depth". One sentence, testable.

### M4 — `always_on_microphone` disabled vs hidden (Low)
Decisions/T6/T10: "platform-aware disabled/hidden". Proposal: "Advanced → disabled row with helper 'Not supported on this platform' on Linux/Windows; hidden only if the underlying capability is compiled out". Product §1 row 3 asked explicitly disabled.

### M5 — Verify-command precision (Low)
- T4 `cargo test -p voice --lib onboarding`, T5 `… local_models`, T9 `… tray` filters match only test names; cargo exits 0 with 0 tests. Add "new tests named `test_onboarding_*`, `test_local_models_*`, `test_tray_*`" (T8 already does this via `test_overlay_`).
- T16 Verify "запуск `e2e/settings-snapshots.spec.ts` (playwright)" → `bunx playwright test e2e/settings-snapshots.spec.ts`.
- Verification "`cargo xwin check -p voice` — при Windows-чувствительных правках": feasibility critic confirmed no repo script/CI uses cargo-xwin; mark "optional/off-host (requires cargo-xwin), not a gate", or drop.
- T2 Verify "`cargo test -p voice --lib status` (или именованные тесты)" → name the tests.

### M6 — Decision content for C19 still missing (Medium)
T10 acceptance names `history_enabled`, `min_recording_ms`, `llm.provider`/custom providers, `crash_diagnostics_status` but states only that "явные решения" exist. `history_enabled` has no home in any of the 6 sections; `llm.provider` custom providers has no home either. Proposal exact text: "Явные решения: `history_enabled` — скрыть (поле сохраняется, out-of-scope); `min_recording_ms` — Advanced → timings (`min`); `llm.provider`/custom providers — hide in this build (registry matrix row 'hide', backlog); `crash_diagnostics_status` — Advanced/About; header UI-language select переименован в 'Interface language'." (Only then is the matrix assertion testable.)

### M7 — F17 Margin-field black frame & folder-picker evidence (Low)
- T3 acceptance add: "нет transient black-frame при вводе в `overlay.margin` (проверить на composited desktop; Xvfb/software-GL caveat в Verification)".
- Verification desktop-compositor bullet add "…, black-frame repro (Margin field, History search)".
- T11 "folder picker Ctrl+L путь: fix или explicit wont-fix с workaround" → append "с ручным evidence (скриншот) в Verification; предпочтителен fix".

### M8 — A11y test method (Low)
T11 acceptance add: "a11y-инварианты проверяются тестами (`src/components/settings/__tests__/a11y.test.tsx` или Playwright): размеры целей, ≥12px, focus-visible/порядок, aria на custom controls" (currently only "тесты EN/RU" + ручная проверка).

### M9 — Parallelism / file-ownership matrix (Medium, new with 16 tasks)
Dependencies alone still allow simultaneous edits to the same files:
- T3 (dep T1) ∥ T6 (dep T1): both edit `settingsRegistry.ts`, `SettingsPage.tsx`, `i18n/locales/{en,ru}.json`.
- T4 (dep T2) ∥ T3/T5/T6/T9: T4 edits `SettingsPage.tsx`, `settingsRegistry.ts`, `HistoryPage.tsx`; T7 (dep —) also edits `HistoryPage.tsx`, `components/settings/LocalModelsPanel.tsx`.
- T11 (dep T10) ∥ T12 (dep T10,T7): both edit `src/styles/settings.css`, `i18n/locales/{en,ru}.json`, `components/settings/*` (`LocalModelsPanel.tsx`).
- T15 (dep T8,T10) ∥ T12 (dep T10,T7): `local_models.rs` (see M2b).
**Proposal:** either state "Tasks sharing a file must be serialized" with a one-line file-ownership matrix, or tighten deps: T4 → add Task 3; T6 → add Task 3; T7 → add Task 4? (better: T4 after T7/T3 or T7 after T4 — since T4 edits HistoryPage, make T7 depend on T4? No: T4 depends T2, T7 no deps; simplest: T4 "Depends: Task 2, Task 3, Task 7"; T6 "Depends: Task 1, Task 3"; T9 "Depends: Task 1, Task 2, Task 4"; T12 "Depends: Task 10, Task 7, Task 11" (or T11 after T12); T15 add "Task 12" or drop local_models.rs). Add to Verification: "параллельно выполнять только задачи с непересекающимися Files (см. Depends)".

### M10 — Snapshot harness ownership gap between T10/T11 and T16 (Low)
T10/T11 acceptance says "parity EN↔RU тест; registry/render tests обновлены" and T16 says mocked Playwright screenshots; T11 acceptance doesn't mention screenshots even though round-2 gap 14 asked "tests + screenshot". T10 acceptance doesn't reference T16. Proposal: T10/T11 acceptance append "скриншот-регрессия покрывается Task 16 (`e2e/settings-snapshots.spec.ts`)"; T16 Depends T10, T11 already correct.

---

## 3. Residual contradictions table (v3 internal)

| Item | Where | Consistent? |
|---|---|---|
| Provider modes | decisions two-way; T10.1 two-way; FIX_PLAN:76 three-way (stale, precedence note at FIX_PLAN:3) | v3 internal YES; cross-doc stale → M1 |
| Model Select | decisions dirty+Save; T5 dirty+Save; e2e update | YES |
| retention 0 | decisions "never (или no-op)"; T1 "guard preserve_limit==0/safe"; FIX_PLAN:42 "0 = без лимита" | v3 internal partial → M3; cross-doc NO → M1 |
| VAD | decisions two-field; T10.2 two-field; T6 VAD-test; T10.6 backend/frames Advanced | YES |
| always_on_microphone | decisions Advanced platform-aware; T6 Advanced; T10 Advanced; FIX_PLAN:30 consistent | YES (wording disabled/hidden → M4) |
| shortcut_bindings | decisions hidden; T6 "совсем скрыт"; T10 "НЕ показывать"; FIX_PLAN:89 "скрыт/read-only" (stale) | v3 YES; cross-doc stale → M1 |
| overlay defaults | decisions bottom_center/metaballs3d, old valid; T1 fixtures; T8 regression; T1 also owns fixtures | YES (duplicate acceptance T1∩T8, harmless) |
| overlay backend mapping | T6 on→webview/off→none/non-none→on; decisions "overlay.backend merged with overlay.enabled" | YES |
| tray/close/single-instance | decisions + T9 full; deps T1,T2 | YES |
| check_for_update | decisions idle/checking/up-to-date/available/error; T10.6 "состояния" | YES |
| LLM placement | decisions "top-level или под Output"; T10.6 same either/or; T11 "LLM disabled collapsed" | NO → M2a |
| audio_feedback | decisions none; T10.3 Output + AudioFeedback.tsx; not in matrix list explicitly | CLOSED (matrix passes it by section placement) |
| diagnostics | decisions none; T10.6 + T2; producer file unowned | PARTIAL → M2d |
| profiles | T10.6 export-only OS-aware; rust files unowned | PARTIAL → M2d |
| snapshot harness | T16 exists; T10/T11 don't reference it | Minor → M10 |
| verify commands | per-task + Verification; T12/T15 filters; cargo xwin | Minor → M5 |
| task deps | graph valid; shared-file conflicts | NO → M9 |
| `history_enabled` decision | T10 names it, no keep/place/hide stated, no section home | NO → M6 |
| F15 clipping | T14 only (Dictionary); T12 (local card) absent | NO → M2e |
| F17 Margin black frame | T13 History blackout only; T3/Verification don't name Margin | NO → M7 |
| folder picker | T11 either/or, evidence dropped | PARTIAL → M7 |
| a11y test method | T11 no method | PARTIAL → M8 |

## 4. Remaining top items (priority for a v4 edit, ~15–20 minutes)

1. M2a/M6: write explicit decisions for LLM placement (top-level vs under Output) and for `history_enabled`/`llm.provider` (keep/place/hide value), not just names. These are the only genuinely open acceptance choices left.
2. M9: add file-ownership conflict notes or tighten Depends (T3→T4, T3→T6, T4/T7, T11/T12, T15/T12) — prevents parallel-edit rework across shared frontend files.
3. M2b/M2d: fix T15 Files (`local_models.rs` orphan), add `commands/diagnostics.rs` to T2 Files and profile_share files to T10/T11 Files (or explicit "frontend-only, no backend change" statement).
4. M2e/M7/M3/M4/M5/M8/M10: small acceptance wording edits (local card clipping, folder-picker evidence, retention no-op wording, always_on_microphone disabled rule, named test filters + Playwright command + cargo-xwin note, a11y test path, T16 reference).
5. M1: cleanup of stale FIX_PLAN.md lines (three-way/retention-0/shortcut_bindings; v3 precedence already documented).

## 5. What is genuinely closed (no further work needed)

- All completeness High gaps C1–C9 (audio_feedback, diagnostics UX, retention semantics, VAD two-field+prefill, verify src-tauri, T15 ordering/settingsRegistry, onboarding outcome/honesty, shortcut_bindings/backend mapping, overlay defaults+fixtures).
- All feasibility P0 items F1–F5, P1 F6–F11, snapshot infra T16.
- All product §1 decisions P1–P10 (except FIX_PLAN cross-doc staleness) and the container compositor/null-sink gate.
- Error surface: single surface, contrast tokens, 12px, Linux copy, stale clearing with tests; typed `{code,detail}` wire shape; missing-api-key/missing-local-model + Open Settings.
- ConfirmDialog reused for History clear, Dictionary delete, per-entry History delete, Local model delete; `window.confirm` grep test.
- Onboarding: real cpal probe, hotkey helper, Skip/Close/aria/focus/centering, Run-again spec, honest Step 3.
- Tray/close/hide/single-instance contract fully specified and tested (no-tray, xdotool Esc/relaunch).

## 6. Limits of this review

Read-only document review (no container, no app run). Source-level claims from round-2 critics are accepted as-is; no new live verification performed. `FIX_PLAN.md` lines quoted from grep (`:30,42,76,89,128,133,137`); full file read of other sections not repeated.
