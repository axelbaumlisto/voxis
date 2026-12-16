# Settings redesign + UI/UX fixes (F0/F1/F2) — v4 (areview r4: READY-TO-EXECUTE)

## Context

Аудиты v0.2.2 (Arch-контейнеры, живые клики): ~57 UI/UX-находок, 3 критика по 47
настройкам, areview r2 (P0 подтверждены), areview r3 (`research/ui-audit/reviews/round2/`), areview r4 (закрытие/повторная проверка кода/
продукт: `research/ui-audit/reviews/round3/critic_{closure,feasibility,product}.md`).
Доказательства: `research/ui-audit/FIX_PLAN.md`, `UI_AUDIT_SYNTHESIS.md`,
`area-{a,b,c}/report.md`, `research/settings-redesign/{SYNTHESIS.md,SETTINGS_INVENTORY.md,reviews/*}.md`,
`research/ui-audit/reviews/round1/critic_{ux,code,product}.md`.

### Решённые противоречия (v3)
- **Провайдер — два режима:** Cloud (с видимым опциональным `Custom Endpoint URL`; пусто =
  Groq; self-hosted = Cloud + `api_url_override`) и Local. Третий persisted-режим не вводить;
  `active_provider` = `groq`/local; смена endpoint сохраняет Cloud и чистит stale-ошибки.
- **Model Select = dirty+Save** для всего; убрать instant-persist из `useLocalModels`;
  e2e `local-models.spec.ts` обновить.
- **retention:** `preserve_limit` требует `limit ≥ 1`; `0` никогда не стирает историю.
  Legacy `preserve_limit`+0 при load нормализуется в `retention_period=never` (limit
  сохраняется, UI скрывает); `cleanup_by_retention` при `preserve_limit && limit==0` — no-op
  (defense in depth); `save_config` отклоняет 0 под `preserve_limit` локализованной ошибкой;
  `retention_limit` disabled/hidden при политике ≠ `preserve_limit`. Тесты load/save/cleanup.
- **VAD:** один тумблер `Voice activity filter (skip silence)` пишет ОБА поля: ON →
  `vad_enabled=true` + `vad_backend = silero` если silero-модель установлена, иначе
  `threshold`; OFF → `vad_enabled=false` + `vad_backend=none`. Чтение: OFF если
  `!vad_enabled || vad_backend==none` (legacy `true/none` = off). Тест миграции/чтения
  legacy `true/none`; placeholder `vad.prefill_frames` 2→6.
- **always_on_microphone:** одно место — Advanced: macOS enabled; Linux/Windows —
  disabled с причиной «Not supported on this platform» (не hidden); из списка «удалить» убрать.
- **Overlay defaults:** канонические `bottom_center`/`metaballs3d` (main, `consts.rs`),
  старые профили с `bottom_left`/`default` остаются валидными (не мигрировать насильно);
  свежий профиль после онбординга обязан совпадать с `AppConfig::default()` — регресс-тест
  и фикстуры (`data_gate_golden.json`/`pre_t1`/`config.test.ts`, если пиннят старое) —
  владелец **Task 1**; Task 8 только ссылается; онбординг-копия (владелец Task 4) не
  обещает «pill», если тема — полосы; `default` тема остаётся валидной.
- **check_for_update:** явно в Advanced/About, состояния idle/checking/up-to-date/available/
  error, без авточека на старте, ошибки локализованы без network-blaming.
- **LLM:** видимая карточка **под Output** (не в Advanced); при disabled collapsed, при
  enabled — provider/model/key rows + `Prompt: [..] · Manage prompts…`, custom providers
  add/remove в этой же карточке.
- **Рабочие поля с решениями:** `history_enabled` — toggle «Save transcription history» в
  History & Privacy; `min_recording_ms` — Advanced timings (silence/max/hold/min);
  `llm.provider`/custom providers — строки в LLM-карточке + add/remove;
  `crash_diagnostics_status` — runtime-уведомление в Advanced/About (скрыто, если пусто).
- **Broken local model:** кнопки Delete + Re-download (если catalog-id есть в каталоге),
  иначе только Delete; без одновременного прогресса.
- **Overlay reinit:** на main есть только destroy-before-rebuild (`webview.rs:186-191`),
  `init_lock` НЕ существует; startup init (`setup/overlay.rs:8-19`) не проверяет
  `is_overlay_running` (в отличие от focus-init) — добавить single-flight guard при
  необходимости + регресс-тест.
- **Порядок/параллелизм:** из-за общих файлов (`i18n/locales/*.json`,
  `settingsRegistry.ts`, `SettingsPage.tsx`, `settings.css`, `LocalModelsPanel.tsx`)
  выполнять план последовательно (`/ado --sequential`); параллелить можно только задачи
  с непересекающимися Files.
- **Нативные select/GTK-диалоги:** документированный caveat (не обещать кастомизацию GTK);
  но folder picker Ctrl+L flow (пустой список + Open disabled) — функциональный баг:
  починить или явно wont-fix с workaround и ручным evidence.
- **Close/hide/tray:** X/Esc скрывают только если tray доступен (StatusNotifier/AppIndicator),
  иначе quit; unsaved guard; single-instance re-show вместо второго процесса; одноразовая
  подсказка «Voxis всё ещё в трее»; in-app Show не нужен (окно и так видно) — Quit +
  описание поведения в Advanced/About; tray setup non-fatal; локализация меню + rebuild
  при смене языка; `Copy Last Message` скрыт/disabled без сообщения; `Post-processing`
  синхронизирован с `llm.enabled`; demo уже debug-only — оставить/убрать.
- **Онбординг outcome:** при выходе без ключа/модели — Settings → Transcription с
  non-modal setup-card сверху («Choose how Voxis transcribes: add a Cloud API key or
  install a Local model»), исчезает после настройки; History empty-state повторяет
  guidance + ссылка; диктовка без настройки даёт typed `missing-api-key`/`missing-local-model`
  error с действием «Open Settings»; Skip = Done (чеклист остаётся); «Run onboarding again»
  сбрасывает только `first_run_completed=false`, конфиг не трогает, открывает онбординг.
- **llm.api_key:** поведение не меняем — live pipeline требует `llm.api_key`; fallback на
  основной ключ работает только в suggestions (batch). Placeholder/копия в
  `settingsRegistry.ts` (сейчас «Leave empty to use main API key») и docs честно описывают
  это; suggestions honor `llm.api_url`/`llm.model`.
- **Cut list P2:** footer shortcut hints (кликабельность/`w`) — cut.
- **Дизайн-токены/локаль:** parity-тест EN↔RU (`src/i18n/__tests__/parity.test.ts`)
  обязателен для всех новых ключей.

## Tasks

### Task 1: Data-safety + config load sanitization + validation parity
**Files:** `crates/voxis-core/src/config/validation.rs`, `crates/voxis-core/src/config/mod.rs`, `crates/voxis-core/src/storage/config_sqlite.rs`, `crates/voxis-core/src/storage/history_sqlite.rs`, `src-tauri/src/setup/mod.rs`, `src-tauri/src/commands/config.rs`, `crates/voxis-core/src/storage/data_gate_golden.json`, `crates/voxis-core/src/storage/fixtures/pre_t1/config_db.sql`, `src/lib/__tests__/config.test.ts`
**Acceptance:** retention: `preserve_limit` требует `limit ≥ 1`; `0` никогда не стирает историю (cleanup guard + load normalize `preserve_limit`+0 → `retention_period=never`, limit сохраняется); save `save_config` (`commands/config.rs:47`) отклоняет 0 под `preserve_limit` локализованной ошибкой; тесты load/save/cleanup со stored 0 и 3 записями. `validate_config` (`config/validation.rs:102`) валидирует `retention_period`/`retention_limit` + диапазоны/энумы `overlay.margin`, `hotkey_hold_ms`, `vad.*` frames, `paste_shortcuts`, `api_url_override`; НЕ трогать одноимённый `validate_config` в `orchestrator/transcription/config.rs`. `normalize_config` вызывается в конце `ConfigSqliteStorage::load()` (не только setup); `save_config` больше не отклоняет инертные/скрытые поля (`backend`, `history_days`, `overlay.size`, `typing_delay`) — битый config.db не блокирует Save. Старые overlay-значения валидны; свежий профиль == `AppConfig::default()` — регресс-тест + фикстуры (T1 владелец). Обновлены тесты validation/contract/golden.
**Depends:** —
**Verify:** `cargo test -p voxis-core --features local-asr` + `cargo check -p voice`
**Steps:**
1. Падающие тесты: retention 0 + 3 rows, load corrupt config, save после corrupt, fresh default == consts, validation ranges.
2. `cleanup_by_retention`: guard `preserve_limit == 0` → no-op; политика `never`; cross-field validation; load normalize `preserve_limit`+0 → `never`.
3. `normalize_config(&mut AppConfig)` + вызов в конце `ConfigSqliteStorage::load()`; убрать save-валидацию инертных полей из `save_config`; обновить validation tests.
4. Проверить/обновить golden/pre_t1/config.test.ts; прогнать оба verify.

### Task 2: Structured errors, sanitization, single error surface, stale clearing
**Files:** `src-tauri/src/error.rs`, `src-tauri/src/commands/diagnostics.rs`, `crates/voxis-core/src/config/validation.rs`, `src-tauri/src/orchestrator/transcription/error.rs`, `src-tauri/src/orchestrator/state.rs`, `src-tauri/src/orchestrator/recording.rs`, `src-tauri/src/commands/local_models.rs`, `src-tauri/src/commands/recording.rs`, `src-tauri/src/commands/config.rs`, `crates/voxis-core/src/transcription/local/host.rs`, `src/lib/errors.ts`, `src/lib/localModelErrors.ts`, `src/lib/status.ts`, `src/lib/__tests__/status.test.ts`, `src/lib/__tests__/error*.test.ts`, `src/hooks/useRecording.ts`, `src/components/Layout.tsx`, `src/styles/index.css`, `src/i18n/locales/{en,ru}.json`
**Acceptance:** единый structured payload `{code, detail}` (Tauri error event + command rejections); typed mapping для: local broken model, cloud 401, missing model, no audio device, missing-api-key/missing-local-model (с действием «Open Settings»), config validation errors, import/catalog errors, diagnostics export; нет сырых OS/serde строк, абсолютных путей, дублей префиксов, `! !`; одна no-reflow поверхность ошибки (убрать дубль в Layout header+status), контраст ≥4.5:1 для всех пар (header `#ff0000`/`#1e90ff` 1.24:1, white на red 4.0:1, inline red на `#1c1c1c` 4.26:1 → токены), текст ≥12px; длинные ошибки не ломают статус-бар; приоритет Recording/Transcribing > error (обновить `status.ts`/`status.test.ts`, убрать `"! "`; синхронизировать `Layout.tsx:174` `error ? "error" : state` для SpectrumVisualizer); T2 владеет code mapping/маппингом config-validation ошибок и действием «Open Settings» в error surface; emit typed unconfigured error на hotkey — T4; ошибка сбрасывается при новой записи/смене провайдера/модели/роута/навигации/reopen; Linux no-device copy («could not list audio devices», не «check microphone permission»); unit-тесты маппера/приоритета/очистки.
**Depends:** Task 1
**Verify:** `bun run test:run` + `bunx vitest run src/lib/__tests__/status.test.ts` + `cargo test -p voxis-core --features local-asr` + `cargo check -p voice` + `cargo test -p voice --lib` (именованные новые тесты `test_error_*`/`test_status_*`)
**Steps:**
1. Ввести wire shape в `error.rs`/`cmd_err`, обновить producers; тесты маппинга.
2. i18n ключи EN/RU + санитайзер; убрать `! ` префикс, обновить `status.test.ts` на приоритет REC/Transcribing.
3. Переделать Layout в одну поверхность ошибки; фикс контраста/переноса/рефлоу; обработчики очистки в `useRecording`.
4. Тесты + ручной клик no-device/corrupt config в контейнере.

### Task 3: Save UX, header pinned, numeric/range validation, min window size
**Files:** `src/pages/SettingsPage.tsx`, `src/pages/settingsRenderers.tsx`, `src/hooks/useSettings.ts`, `src/lib/settingsRegistry.ts`, `src/components/settings/InputField.tsx`, `src/components/settings/FieldWrapper.tsx`, `src/lib/validation.ts`, `src/styles/settings.css`, `src/i18n/locales/{en,ru}.json`, `src-tauri/tauri.conf.json`, `src/pages/__tests__/*`, `e2e/*settings*.spec.ts`
**Acceptance:** Save в контентном желобе (не обрезан скроллбаром), sticky header/footer; dirty-индикатор, «Saved» подтверждение, saving/failure states, disabled с причиной, unsaved guard hook/API (dirty check + confirm; T3 реализует, T9 подключает в close/hide) на навигации/Esc/hide/close; числовые fields (`overlay.margin`, `hotkey_hold_ms`, `silence_timeout_ms`, `max_recording_ms`, `vad.*`, `retention_limit`) отклоняют нечисловой ввод, clamp/validate on blur+save, inline ошибка + summary/focus первого невалидного; `convertToTypedValue` не пропускает строки в numeric; `retention_limit` hidden/disabled при политике ≠ preserve_limit; server-side parity из Task 1; никаких raw serde ошибок и select-all-all при фокусе; `minWidth/minHeight` (~860×600, camelCase) только в `tauri.conf.json` (Tauri сам клампит окно; app-level resize listener не нужен); `setup/window.rs` не трогать; нет transient black-frame при вводе в `overlay.margin` (проверить на composited desktop, Xvfb caveat в Verification).
**Depends:** Task 1
**Verify:** `bun run test:run` + `cargo check -p voice`
**Steps:**
1. Тесты dirty/disabled/reason/Saved/failure/numeric/range/select-all.
2. Sticky header/Save gutter, состояние сохранения, unsaved guard (навигация/Esc/hide), focus invalid.
3. Numeric widget в `settingsRenderers`/registry + inline/summary ошибки.
4. `minWidth/minHeight` в tauri.conf; обновить `e2e/settings*.spec.ts` под новую раскладку Save/header; проверить clamp.

### Task 4: Onboarding correctness + concrete first-run outcome
**Files:** `src/pages/OnboardingPage.tsx`, `src/lib/status.ts`, `src/hooks/useHotkeyDisplay.ts`, `src/hooks/useAudioDevices.ts`, `src/lib/settingsRegistry.ts`, `src/pages/SettingsPage.tsx`, `src/pages/HistoryPage.tsx`, `src-tauri/src/commands/onboarding.rs`, `src-tauri/src/commands/recording.rs`, `src-tauri/src/orchestrator/recording.rs`, `src-tauri/src/lib.rs`, `src/bindings.ts` (если tracked), `src/i18n/locales/{en,ru}.json`, `src/styles/index.css`
**Acceptance:** копия шагов 2–3/Hold Threshold использует `formatHotkey*` из `status.ts`/`useHotkeyDisplay` (не хардкод AltGr; тест EN/RU при смене hotkey); реальный capture-probe (cpal open default input → typed error при нуле устройств, копия совпадает с Settings, Linux-aware) + Continue anyway; Skip/Close, шаги не фейковые табы (`aria-current`, keyboard), focus-visible на всех контролах, primary-кнопки, центрирование; first-run outcome по решению (setup-card в Transcription, History guidance, typed unconfigured error + Open Settings); Skip = Done; «Run onboarding again» в About/Advanced: `first_run_completed=false`, конфиг сохраняется, открывает онбординг; Step 3 честная копия (без невыполнимого Try-it обещания).
**Depends:** Task 2, Task 3
**Verify:** `bun run test:run` + `cargo check -p voice` + `cargo test -p voice --lib onboarding` (новые тесты с именами `test_onboarding_*`)
**Steps:**
1. Hotkey-хелпер в копии; тесты EN/RU; Step 3 copy fix (владелец onboarding-копии; T8 даёт факты темы).
2. Новый probe-command (зарегистрировать в `collect_commands!` в `lib.rs`, перегенерировать `bindings.ts`) + typed error; mock-фейл тест; Continue anyway.
3. Skip/Close, aria-current, focus-visible, primary/центрирование.
4. Setup-card/History guidance — компонент/состояние создаются здесь (mount временно в текущую Provider-секцию, финально в Transcription — Task 10); Run-again действие (`first_run_completed=false`, конфиг сохраняется, открывает онбординг); unconfigured hotkey emit typed error (mapping/Open Settings action — T2); тесты, включая unconfigured first-run state.

### Task 5: Provider state-of-truth + local model runtime correctness
**Files:** `src/pages/SettingsPage.tsx`, `src/hooks/useSettings.ts`, `src/hooks/useLocalModels.ts`, `src/components/settings/LocalModelsPanel.tsx`, `src/lib/settingsRegistry.ts`, `src-tauri/src/setup/state.rs`, `src-tauri/src/orchestrator/**`, `src-tauri/src/commands/local_models.rs`, `crates/voxis-core/src/transcription/local/**`, `e2e/local-models.spec.ts`, `src/components/settings/__tests__/LocalModelsPanel.test.tsx`
**Acceptance:** рендер из persisted `active_provider` (fresh config groq не открывает Local); Cloud/Local pending до Save; Select модели только dirty+Save (убрать instant persist: фронтовые `setActive`/`setActiveLocalModel` из `handleSelect`, не `run_set_active`; e2e `local-models.spec.ts` обновлён); local card не «Active» при Cloud (учитывать существующий `list_models_ignores_active_flag_when_provider_is_cloud`, UI рендерит из `active_provider`); неактивная панель скрыта, Cloud-поля (включая Custom Endpoint URL) сразу видны; смена endpoint сохраняет Cloud и чистит stale ошибки; verify/list получают `ModelUnloader`/host и выгружают тёплый движок при broken/deleted; `run_set_active`/`local_model_set_active` выгружает ранее прогретую модель (`ModelUnloader`/host) перед переключением + тест; список ревалидируется при фокусе/ремонте; тесты load-consistency/Select/Save/engine.
**Depends:** Task 2, Task 3
**Verify:** `bun run test:run` + `cargo check -p voice` + `cargo test -p voice --lib local_models` (новые тесты `test_local_models_*`)
**Steps:**
1. Инвариант в состоянии; тесты load-consistency/Select/Save; правка useLocalModels/LocalModelsPanel.
2. Скрыть неактивную панель, перестроить порядок Cloud-полей; endpoint test.
3. Unload path в verify/list/set_active; ревалидация списка; проверить в контейнере.

### Task 6: Hide dead/duplicate controls + overlay toggle merge
**Files:** `src/lib/settingsRegistry.ts`, `src/pages/SettingsPage.tsx`, `src/components/settings/OverlayBackendSelector.tsx`, `src/components/settings/AlwaysOnMicrophone.tsx`, `src/components/settings/ShortcutBindingList.tsx`, `src/i18n/locales/{en,ru}.json`, `src/lib/__tests__/settingsRegistry.test.ts`
**Acceptance:** из UI скрыты: `cloud_provider`, `overlay.size`, `auto_enter`, `typing_delay`, `notifications`, `text_processing`, `overlay.audio_boost`, `shortcut_bindings` (совсем скрыт — не read-only), `dictionary.path`/`history_days` (уже без UI); `always_on_microphone` — Advanced: macOS enabled, Linux/Windows disabled с причиной «Not supported on this platform»; `overlay.enabled` — каноническое поле, `overlay.backend` синхронизируется при save: on→`webview`, off→`none`, любой non-none читается как on; устаревшая пометка «Requires restart» удалена + doc-rot `config/mod.rs:170` («auto» default) исправлен; осиротевшие i18n/testid удалены; AppConfig-поля сохранены; registry-тесты обновлены (секции/VAD-тест, gating).
**Depends:** Task 1, Task 3
**Verify:** `bun run test:run`
**Steps:**
1. Registry/компоненты: скрыть/слить; canonical `enabled` + mapping/sync backend; platform-aware `always_on_microphone`.
2. Почистить i18n/testid и stale doc; обновить тесты gating/sections.

### Task 7: In-app confirm for all destructive actions
**Files:** `src/components/ConfirmDialog.tsx` (new), `src/pages/HistoryPage.tsx`, `src/components/dictionary/DictionaryEntry.tsx`, `src/components/settings/LocalModelsPanel.tsx`, `src/styles/index.css`, `src/i18n/locales/{en,ru}.json`, `src/pages/__tests__/*`, `src/components/dictionary/__tests__/*`
**Acceptance:** History Clear (`HistoryPage.tsx:23`), Dictionary delete (`DictionaryEntry.tsx:43`) и Local model delete (заменить существующий inline-confirm `LocalModelsPanel.tsx:617-641`) используют общий in-app `ConfirmDialog` (явные Cancel/Delete, focus trap/return, Escape); `window.confirm` отсутствует в коде (grep+тест; обновить `DictionaryEntry.test.tsx:184`); действия только после подтверждения. Per-entry History delete — в Task 13 (его ещё нет: ни wrapper в `commands.ts`, ни delete в `HistoryEntry`/`useHistory`).
**Depends:** Task 4
**Verify:** `bun run test:run`
**Steps:**
1. ConfirmDialog accessible (focus trap/return, Escape, aria).
2. Заменить History Clear, Dictionary delete, Local model inline-confirm; обновить тесты.

### Task 8: Overlay idle-hide, click-through, state surface, defaults regression
**Files:** `src-tauri/src/overlay_native/webview.rs`, `src-tauri/src/overlay_native/backend.rs`, `src-tauri/src/overlay_native/mod.rs`, `src-tauri/src/setup/overlay.rs`, `src-tauri/src/overlay/**`, `src-tauri/src/commands/overlay.rs`, `src/hooks/useOverlayState.ts`, `src/theme-engine/**`, `src-tauri/src/setup/state.rs` (doc rot), `crates/voxis-core/src/config/consts.rs` (если нужен doc-фикс), `src/i18n/locales/{en,ru}.json`
**Acceptance:** idle: OS-окно реально скрывается (`w.hide()`, не только Idle event) + `set_ignore_cursor_events(true)` при показе/клике (Linux/X11/Wayland: документировать caveat/no-op fallback, проверка на composited desktop); preview/theme-preview работает (Idle-превью не должно ломаться от скрытия; спец-кейс); drag/resize grip существует/работает только когда окно видно (REC/Transcribing/preview); REC/Transcribing — видимая surface с текстом/иконкой+цветом (не только цвет), reduced-motion (`prefers-reduced-motion`) применяется и к анимации оверлея; дефолты: канон `bottom_center`/`metaballs3d`, fresh profile == `AppConfig::default()` (регресс-тест из Task 1, здесь не дублировать), старые профили `bottom_left`/`default` валидны; onboarding-копия согласована (не обещает pill, если bars; текст — Task 4); doc-rot в `state.rs:74` исправлен; тесты с префиксом `test_overlay_`; не утверждать, что double-init уже невозможен (startup+focus race в `setup/overlay.rs` проверить; single-flight guard — T15).
**Depends:** Task 1, Task 2
**Verify:** `bun run test:run` + `cargo test -p voice --lib` (новые `test_overlay_*`) + `cargo test -p voxis-core --features local-asr`
**Steps:**
1. Скрыть окно в idle, показывать в REC/Transcribing; ignore cursor events; спец-кейс preview/grip.
2. State-индикатор (текст/иконка/цвет), reduced-motion.
3. Регресс-тест дефолтов/fresh profile; копия онбординга; doc fix; тесты.

### Task 9: Tray/close/hide contract + localization
**Files:** `src-tauri/src/tray/mod.rs`, `src-tauri/src/setup/mod.rs`, `src-tauri/src/setup/window.rs`, `src-tauri/src/lib.rs`, `src/pages/SettingsPage.tsx`, `src/lib/settingsRegistry.ts`, `src/i18n/locales/{en,ru}.json`, `src-tauri/tauri.conf.json`, `src-tauri/Cargo.toml`, `Cargo.lock`
**Acceptance:** tray setup non-fatal (`setup/mod.rs:81`: `tracing::warn!` + continue, чтобы `setup_configure_exit` выполнился; без StatusNotifier приложение стартует, без диалогов/log spam); меню локализовано EN/RU, rebuild при смене языка (сохранить stable tray `.id()`/handle — сейчас `let _tray` теряется); `Copy Last Message` скрыт/disabled без сообщения; `Post-processing` синхронизирован с `llm.enabled`, toggle persist+event (сейчас только log); tooltip/click; demo уже debug-only — оставить; close/hide contract: X/Esc hide только при tray, иначе quit; unsaved guard из Task 3 вызывается в close/hide handler; single-instance re-show (не второй процесс): `tauri-plugin-single-instance` отсутствует в `Cargo.lock`/кэше — prefetch/vendor или offline app-level fallback (lockfile+socket/signal), зафиксировать в отчёте; одноразовая подсказка; in-app Quit + описание в Advanced/About; тест no-tray + xdotool Esc/relaunch (новые тесты `test_tray_*`).
**Depends:** Task 1, Task 2, Task 3
**Verify:** `bun run test:run` + `cargo check -p voice` + `cargo test -p voice --lib tray` (новые тесты `test_tray_*`)
**Steps:**
1. Non-fatal setup_tray; stable tray id/handle + rebuild on locale change; локализация пунктов/tooltip; demo оставить debug-only.
2. CloseRequested/Esc contract + unsaved guard hook (T3) + single-instance (prefetch/vendor plugin или offline fallback) + hint.
3. In-app Quit/описание (монтирование в Advanced/About — T10); тесты/контейнер.

### Task 10: Settings IA restructure (6 sections + Advanced)
**Files:** `src/lib/settingsRegistry.ts`, `src/pages/SettingsPage.tsx`, `src/pages/settingsRenderers.tsx`, `src/components/settings/*` (вкл. `AudioFeedback.tsx`, `CrashDiagnosticsStatus.tsx`, `ExportDiagnostics.tsx`, `ProfileShare.tsx`, `UpdateNotice.tsx`, `LlmPromptManager.tsx`, `LocalModelsPanel.tsx`), `src-tauri/src/commands/profile_share.rs`, `src-tauri/src/profile_share/**`, `src/lib/__tests__/settingsRegistry.test.ts`, `src/i18n/locales/{en,ru}.json`, `src/styles/settings.css`, `e2e/settings*.spec.ts`
**Acceptance:** 6 секций + collapsed Advanced по решённой IA:
1. Transcription: Cloud/Local (2-way), `api_key`, `model`, `language`, Translate to English; в Cloud виден Custom Endpoint URL (без docker-compose команды; реальная ссылка на `docs/SELF_HOSTED_TRANSCRIPTION.md`; URL validation parity); setup-card при unconfigured;
2. Recording & Hotkey: hotkey (+reset to default, применяется после Save, статус-бар/онбординг обновляются), Hold to talk, mic (+Test microphone), Hold threshold, Voice activity filter (skip silence) — ON → `vad_enabled=true` + `vad_backend=silero` если silero-модель установлена иначе `threshold`; OFF → `vad_enabled=false` + `vad_backend=none`; чтение OFF = `!vad_enabled || backend==none` (legacy `true/none` = off), миграционный тест; `vad.prefill_frames` placeholder 2→6;
3. Output: auto_type, auto_submit_key, append_trailing_space, Audio Feedback (Enable beeps + Volume, `AudioFeedback.tsx`), LLM post-processing — видимая карточка **под Output** (не в Advanced): при disabled collapsed, при enabled — provider/model/key rows + `Prompt: [..] · Manage prompts…` (нормальные кнопки), custom providers add/remove в этой же карточке;
4. Overlay: enabled, position (+margin), theme;
5. History & Privacy: retention_period + limit (семантика из решений, без preserve_limit-жаргона), toggle «Save transcription history» (`history_enabled`);
6. Advanced/About: VAD frames/backend, timings (silence/max/hold/min), debug, Export Diagnostics + crash status (loading/success/error; результат локализован, без сырого абсолютного пути — copy/reveal, путь в tooltip), paste_shortcuts, always_on_microphone (Advanced; macOS enabled, Linux/Windows disabled с причиной «Not supported on this platform»), profiles export-only OS-aware placeholder + localized validation/error + loading/success/error, check_for_update в Advanced/About (не в History & Privacy): состояния idle/checking/up-to-date/available/error, без авточека на старте, ошибки локализованы без network-blaming, version, Run onboarding again, Quit; `shortcut_bindings` НЕ показывать.
Matrix из `research/settings-redesign/SETTINGS_INVENTORY.md`: каждый рабочий контрол сохранён/размещён; явные решения: `history_enabled` — toggle в History & Privacy; `min_recording_ms` — Advanced timings; `llm.provider`/custom providers — строки в LLM-карточке + add/remove; `crash_diagnostics_status` — Advanced/About runtime-уведомление (скрыто, если пусто); header UI-language переименован в "Interface language"; setup-card/History guidance/Run-again action (T4) и in-app Quit/Post-processing toggle (T9) перенесены в новую IA, не дублировать; parity EN↔RU тест; registry/render tests обновлены; скриншот-регрессия покрывается Task 16.
**Depends:** Task 4, Task 5, Task 6, Task 8, Task 9
**Verify:** `bun run test:run` + `cargo check -p voice`
**Steps:**
0. Перенести setup-card/History guidance (T4), Run-again entry, in-app Quit/описание и Post-processing toggle (T9) в новую IA; не дублировать.
1. Registry: секции/порядок/gating/Advanced/скрытые; VAD two-field toggle; placeholder; явные решения по полям; удалённые ключи.
2. Рендереры/компоненты: provider 2-way, setup-card, audio_feedback, LLM card (под Output), diagnostics, profiles, update, prompts, Run-again, Quit; порядок полей; состояния loading/success/error.
3. i18n EN/RU + parity; registry/render тесты.

### Task 11: Settings layout/components/a11y/ru copy/LLM prompt UI
**Files:** `src/styles/settings.css`, `src/pages/SettingsPage.tsx`, `src/pages/settingsRenderers.tsx`, `src/components/settings/*`, `src/i18n/locales/{en,ru}.json`, `src/i18n/__tests__/parity.test.ts`
**Acceptance:** `.settings-grid` получает `align-items: start` (сейчас stretch по умолчанию, не explicit); нет пустых бордеров; LLM disabled collapsed, при enabled — компактные provider/model/key rows + `Prompt: [..] · Manage prompts…` (нормальные кнопки, не обрезанные `+ Add`/`×`, readonly URL не выглядит кликабельным); import input достаточной ширины; хит-таргеты: switch row ≥44×24 с label-click, icon buttons ≥32px, checkbox ≥20px; metadata/error text ≥12px; focus rings/порядок/aria на custom controls, reduced-motion; решение зафиксировано: native `<select>` popups и GTK folder dialog остаются OS-themed — documented caveat + скриншот в отчёте (custom combobox не делаем); folder picker (`LocalModelsPanel.tsx:251`) Ctrl+L путь: fix (usable path entry, Open enabled) ИЛИ explicit wont-fix с documented workaround; выбранное решение и ручное evidence (контейнер/desktop) записываются в отчёт; a11y-инварианты проверяются тестами (`src/components/settings/__tests__/a11y.test.tsx` или Playwright): размеры целей, ≥12px, focus-visible/порядок, aria; копия: `preserve_limit`, `Hold (legacy)`, `солид` EN, «check microphone permission» Linux, `Translate to English: not supported`, `/Users/...` в профилях, «Готов. Нажмите…», RU плюрализация (0/1/2/5) EN+RU, OS-aware пути; тесты EN/RU; скриншот-регрессия покрывается Task 16.
**Depends:** Task 10
**Verify:** `bun run test:run`
**Steps:**
1. Layout grid/components/a11y/focus/размеры; folder picker fix/wont-fix + evidence.
2. LLM prompt manager layout; копия/локали/плюрализация; parity.
3. Тесты (вкл. a11y) и ручная проверка EN/RU.

### Task 12: Local models micro-UX
**Files:** `src/components/settings/LocalModelsPanel.tsx`, `src/components/settings/__tests__/LocalModelsPanel.test.tsx`, `src/hooks/useLocalModels.ts`, `src/lib/localModelErrors.ts`, `src-tauri/src/commands/local_models.rs`, `crates/voxis-core/src/transcription/local/**`, `src/i18n/locales/{en,ru}.json`, `src/styles/settings.css`
**Acceptance:** повторный импорт catalog-id → reinstall flow/внятная ошибка; несуществующий путь → конкретная ошибка; raw JSON → human copy; Broken без одновременного прогресса; «On disk» реальный размер; легаси-баннер по факту установленных; «Check catalog updates» скрыт/«not configured in this build» (refresh UI/remote merge не удалять) + без network-blaming; для folder import — «Importing…» без 0% бара; прогресс без layout shift, без дублирующего global bar; busy → Verify/Delete disabled; delete через ConfirmDialog; язык списка свернуть до 3 + «+N»; broken card: кнопки Delete + Re-download (если catalog-id есть в каталоге), иначе только Delete; текст карточки переносится без обрезки посреди строки (F15); empty state («no models installed»); один primary на карточку; тесты (`LocalModelsPanel.test.tsx`).
**Depends:** Task 7, Task 10, Task 11
**Verify:** `bun run test:run` + `cargo test -p voxis-core --features local-asr` + `cargo check -p voice`
**Steps:**
0. Reuse CSS/hit-target токены из Task 11; не регрессировать a11y/копию.
1. Backend сообщения/состояния импорта/каталога/размера; тесты.
2. UI состояния/прогресс/баннер/язык/кнопки/ConfirmDialog/broken actions; i18n.
3. Тесты и контейнерная проверка.

### Task 13: History polish
**Files:** `src/pages/HistoryPage.tsx`, `src/components/history/{HistoryEntry.tsx,HistoryList.tsx,FailedTranscriptionList.tsx}`, `src/hooks/useHistory.ts`, `src/hooks/useFailedTranscriptions.ts`, `src/lib/commands.ts`, `src/lib/__tests__/commands.test.ts`, `src/i18n/locales/{en,ru}.json`, `src/styles/history.css`, tests
**Acceptance:** поиск без результатов → «No results» + фильтрованный счётчик; retry failed — одна in-card ошибка без лишней строки; failed-карточки с метаданными (timestamp/language/duration) и ниже поиска; per-entry delete: TS wrapper `deleteHistoryEntry` в `commands.ts` → `delete_history_entry`, `useHistory.deleteEntry`, кнопка в `HistoryEntry`, ConfirmDialog; 24h формат, RU/EN плюрализация; loading/error states; History empty-state guidance из Task 4 сохранён (No transcriptions yet — finish setup… + ссылка в Settings; при настроенном провайдере — обычный empty state); env-заметка про blackout (проверить на composited desktop, не считать auto-fixed).
**Depends:** Task 7, Task 4
**Verify:** `bun run test:run`
**Steps:**
1. Пустые состояния/счётчик/ошибка retry; loading/error; сохранить setup guidance.
2. Метаданные/порядок failed; per-entry delete (commands.ts/useHistory/HistoryEntry/ConfirmDialog); формат/плюрализация; тесты.

### Task 14: Dictionary polish
**Files:** `src/pages/DictionaryPage.tsx`, `src/components/dictionary/*`, `src/hooks/useDictionary.ts`, `src/i18n/locales/{en,ru}.json`, `src/styles/dictionary.css`, tests
**Acceptance:** список записей виден/достижим выше фолда (сейчас в 900×700 недостижим), первая строка не обрезана, нижний padding; delete через ConfirmDialog; sticky-ошибка «Generate from History» сбрасывается при смене learning mode/действии + ссылка в Settings; loading/error/empty state.
**Depends:** Task 7
**Verify:** `bun run test:run`
**Steps:**
1. Layout/padding/скролл/empty.
2. Сброс ошибки Generate + ссылка; тесты.

### Task 15: Backlog correctness fixes (LLM/suggestions/auto-type/reinit)
**Files:** `src-tauri/src/commands/suggestions.rs`, `crates/voxis-core/src/llm/provider/mod.rs`, `src-tauri/src/output/mod.rs`, `src-tauri/src/orchestrator/transcription/output.rs`, `src/lib/settingsRegistry.ts`, `src/lib/__tests__/settingsRegistry.test.ts`, `src-tauri/src/overlay_native/webview.rs`, `src-tauri/src/setup/overlay.rs`, `src/i18n/locales/{en,ru}.json`
**Acceptance:** suggestions honor `llm.api_url`/`llm.model` (не хардкод Groq), тест; `llm.api_key`: поведение не меняем — live pipeline требует `llm.api_key`, fallback на основной ключ только в suggestions; placeholder/копия в `settingsRegistry.ts` (сейчас «Leave empty to use main API key») и docs честно описывают это + registry test; auto-type guard в Rust output (`output/mod.rs`/`orchestrator/transcription/output.rs`): если фокус в окне Voxis — не печатать (clipboard-only/без потери текста), тест; overlay reinit: verify destroy-before-rebuild (`webview.rs:186-191`), проверить/добавить single-flight guard против startup+focus race (`setup/overlay.rs:8-37`) + регресс-тест (не переписывать существующую защиту).
**Depends:** Task 8, Task 10
**Verify:** `cargo test -p voxis-core --features local-asr` + `cargo test -p voice --lib` + `bun run test:run`
**Steps:**
1. Suggestions URL/model + api_key copy/fallback; тесты.
2. Own-window guard в output (Tauri focused check, clipboard-only); тест.
3. Overlay реinit: destroy-before-rebuild + single-flight startup/focus guard при необходимости; регресс-тест.

### Task 16: Test harness — mocked Settings screenshots EN/RU + container smoke script
**Files:** `e2e/settings-snapshots.spec.ts` (new), `e2e/fixtures/*` (mock IPC/config), `scripts/container-smoke.sh` (new, опционально `research/ui-audit/scripts/`), `research/ui-audit/README.md` (new/update)
**Acceptance:** воспроизводимый mocked-Playwright спек (`e2e/helpers/tauriMock.ts`) снимает все секции Settings EN/RU (+ключевые состояния provider/local) как layout-regression (native widgets не покрывает); документированный `scripts/container-smoke.sh`: Arch/Debian + Xvfb + PulseAudio null-sink + TTS fixture WAV + xdotool, покрывает контейнерные пункты Verification (fresh launch provider==config.db, overlay idle hidden / REC visible, retention 0 не стирает, corrupt config save, min-size clamp, onboarding EN/RU, VAD legacy true/none→off+toggle silero/threshold, Run onboarding again, unconfigured hotkey typed error+Open Settings, diagnostics/profile export success+failure, update check states, llm.api_key placeholder, auto-type own-window guard clipboard-only, history_enabled если размещён); desktop-compositor manual sign-off (overlay transparency, click-through hit-testing, drag grip, folder picker Ctrl+L, native select popup, History-search blackout / Margin-field black-frame repro) с путём к evidence и Xvfb/software-GL caveat.
**Depends:** Task 12, Task 13, Task 14, Task 15 (выполнять последней; smoke охватывает T1–T15)
**Verify:** `bun run test:run` + `bunx playwright test e2e/settings-snapshots.spec.ts` + `scripts/container-smoke.sh`
**Steps:**
1. Mock IPC/config harness + скриншот-спек EN/RU секций.
2. Написать/прогнать container smoke script с фикстурами; задокументировать caveat.

## Verification

- [ ] `bun run test:run` — зелёный (обновлены `status.test.ts`, registry/section/VAD тесты, parity EN↔RU, localModelErrors, confirm-тесты, a11y-тесты).
- [ ] `bun run lint` — зелёный.
- [ ] `cargo test -p voxis-core --features local-asr` — retention/validation/golden/local/suggestions.
- [ ] `cargo check -p voice` / `cargo test -p voice --lib` — везде, где менялся `src-tauri/**`; новые тесты именовать `test_overlay_*`/`test_onboarding_*`/`test_local_models_*`/`test_tray_*`/`test_error_*`, чтобы фильтры матчили; `cargo test -p voxis-core --features local-asr`.
- [ ] `e2e/settings-snapshots.spec.ts` + обновлённые существующие `e2e/local-models.spec.ts`, `history.spec.ts`, `dictionary.spec.ts`, `settings.spec.ts`, `settings-save.spec.ts`, `tray-menu.spec.ts` и затронутые `overlay*.spec.ts` — зелёные (или явно задокументированный skip с причиной).
- [ ] Реальный Linux-контейнер (обязательный гейт, `scripts/container-smoke.sh`): fresh launch → Provider mode == `config.db.active_provider`; no-device hotkey → одна поверхность ошибки без рефлоу; unconfigured hotkey → typed missing-api-key/local-model + Open Settings; retention_limit=0 + 3 записи не затёрто; corrupt config → Save работает; resize ниже min → clamp; record (PulseAudio null-sink + fixture WAV) → overlay visible state, idle overlay hidden; onboarding EN/RU; VAD legacy `true/none` → off + toggle → silero/threshold; Run onboarding again сохраняет конфиг и открывает онбординг; все секции; local download/import/verify/delete; broken warm-engine; cloud 401; auto-type в собственное окно не печатает (clipboard-only); diagnostics/profile export success+failure; update check states; llm.api_key placeholder; History Clear/Dictionary delete/History entry delete/Local model delete in-app confirm; ru-копия/плюрализация; tray no-host не падает; Esc/X hide-or-quit + single-instance; `history_enabled` (если размещён).
- [ ] Desktop-compositor manual sign-off (отдельно, evidence-путь в отчёте Task 16): overlay transparency, click-through hit-testing, drag grip, folder picker Ctrl+L, native select popup, History-search blackout / Margin-field black-frame repro; Xvfb/software-GL caveat.
- [ ] Параллелить только задачи с непересекающимися Files; из-за общих `i18n/locales/*.json`, `settingsRegistry.ts`, `SettingsPage.tsx`, `settings.css` — последовательный прогон `/ado --sequential`.
- [ ] `cargo xwin check -p voice` — опционально, только если доступно в окружении (не обязательный гейт; Windows-чувствительных правок нет — перечислить, если появятся).
