# Settings redesign + UI/UX fixes (F0/F1/F2)

## Context

Реальные аудиты Voxis v0.2.2 (Arch-контейнеры, живые клики): ~57 UI/UX-находок,
3 критика по 47 настройкам, areview r2 подтвердил P0-дефекты (data-loss, ошибки,
provider state, overlay, онбординг). Сводки и доказательства:
`research/ui-audit/FIX_PLAN.md` (v2), `research/ui-audit/UI_AUDIT_SYNTHESIS.md`,
`research/ui-audit/area-{a,b,c}/report.md`, `research/settings-redesign/SYNTHESIS.md`,
`research/ui-audit/reviews/round1/critic_{ux,code,product}.md`.

Ключевые инварианты:
- Поля `AppConfig` при удалении контролов из UI **не удалять** (совместимость profiles/INI).
- Ошибки — только типизированные коды → i18n (EN/RU), без путей/префиксов/`!!`/serde.
- Рендер Settings — из persisted config; переключения pending до Save (кроме явных
  instant-apply действий с подтверждением).
- Никаких нативных `window.confirm` (в контейнере молча возвращает true).

## Tasks

### Task 1: Data-safety + config load sanitization
**Files:** `crates/voxis-core/src/config/validation.rs`, `crates/voxis-core/src/config/mod.rs`, `crates/voxis-core/src/storage/config_sqlite.rs`, `crates/voxis-core/src/storage/history_sqlite.rs`, `src-tauri/src/setup/mod.rs`, `src-tauri/src/commands/config.rs`
**Acceptance:** `retention_limit=0` с `preserve_limit` не удаляет историю (семантика `0 = без лимита`), SQL guard `LIMIT 0` устранён; cross-field validation `preserve_limit ⇒ limit ≥ 1`; load-time санитизация/coercion для `backend`, `history_days`, `overlay.size` и прочих инертных полей — битый config.db не блокирует Save; AppConfig compat старых ключей; cargo-тесты (retention, corrupt config, миграция нулей).
**Depends:** —
**Verify:** `cargo test -p voxis-core --features local-asr`
**Steps:**
1. Написать падающие тесты на retention_limit=0 и corrupt config (backend=bogus/history_days=0/overlay.size=bad).
2. Починить `cleanup_by_retention` (guard + семантика 0), добавить cross-field validation.
3. Добавить load-time sanitization/normalization в загрузке конфига; убрать save-валидацию инертных полей/полей без UI.
4. Прогнать тесты; проверить save после загрузки битого config.

### Task 2: Error codes, sanitization, single error surface, stale clearing
**Files:** `crates/voxis-core/src/transcription/local/host.rs`, `crates/voxis-core/src/transcription/**`, `src-tauri/src/orchestrator/**`, `src-tauri/src/commands/local_models.rs`, `src-tauri/src/commands/recording.rs`, `src/lib/errors.ts`, `src/lib/localModelErrors.ts`, `src/hooks/useRecording.ts`, `src/components/Layout.tsx`, `src/styles/index.css`, `src/i18n/locales/en.json`, `src/i18n/locales/ru.json`
**Acceptance:** типизированные error-коды (local broken model, cloud 401, missing model, no audio device, import errors, catalog unavailable) + маппинг EN/RU; нет сырых OS/serde строк, абсолютных путей, дублей префиксов, `! !`; одна no-reflow поверхность ошибки, контраст ≥ 4.5:1, не налезает на title/clock; длинные ошибки не ломают статус-бар; ошибка сбрасывается при новой записи/смене провайдера/модели/роута; Recording/Transcribing приоритетнее error; unit-тесты маппера/санитайзера/приоритета.
**Depends:** —
**Verify:** `bun run test:run` + `cargo test -p voxis-core --features local-asr`
**Steps:**
1. Инвентаризовать все места, где бэкенд отдаёт строки ошибок (device, local host, cloud, import, catalog); ввести код-поле/enum и сериализацию код+detail.
2. Добавить i18n ключи EN/RU + fallback; санитайзер на фронте убрать дубли, пути, `!!`.
3. Переделать Layout/статус-бар в единственную поверхность ошибки; фикс контраста/переноса/рефлоу; `useRecording` очищает ошибку на события.
4. Тесты (Rust маппер, vitest приоритет/очистка, ручной клик no-device в контейнере).

### Task 3: Save UX, header pinned, numeric validation, min window size
**Files:** `src/pages/SettingsPage.tsx`, `src/hooks/useSettings.ts`, `src/components/settings/InputField.tsx`, `src/components/settings/FieldWrapper.tsx`, `src/lib/validation.ts`, `src/styles/settings.css`, `src/i18n/locales/en.json`, `src/i18n/locales/ru.json`, `src-tauri/tauri.conf.json`, `src-tauri/src/setup/window.rs`
**Acceptance:** Save в контентном желобе (не обрезан скроллбаром), sticky header/footer; dirty-индикатор, «Saved» подтверждение, disabled с причиной, unsaved guard; числовые поля блокируют нечисловой ввод + inline-ошибка у поля + summary/focus первого невалидного; ошибки валидации рядом с Save; minWidth/minHeight (~860×600) работает и клампится в реальном окне; никаких raw serde ошибок.
**Depends:** Task 1
**Verify:** `bun run test:run`
**Steps:**
1. Тесты на dirty/disabled/reason/Saved/numeric validation.
2. Переделать header/Save (sticky, gutter), состояние сохранения, focus invalid.
3. Заменить свободные числовые поля на валидируемый input; inline ошибки + summary.
4. `minWidth/minHeight` в tauri.conf и проверка clamp; vitest.

### Task 4: Onboarding correctness + first-run outcome
**Files:** `src/pages/OnboardingPage.tsx`, `src/hooks/useAudioDevices.ts`, `src-tauri/src/commands/onboarding.rs`, `src-tauri/src/commands/recording.rs`, `src/i18n/locales/en.json`, `src/i18n/locales/ru.json`, `src/styles/index.css`
**Acceptance:** копия шагов 2–3/Hold Threshold использует фактический/текущий хоткей (не хардкод AltGr; EN/RU, тест); «Test microphone» реально пробует capture-устройство и показывает явную ошибку при нуле устройств + Continue anyway; Skip/Close; шаги-подписи не фейковые табы (`aria-current`, клавиатура); primary-кнопки Next/Done; онбординг даёт рабочий first-run outcome (чеклист: Cloud+ключ или скачать Local-модель, либо явный warning) + «Run onboarding again» доступен из About/Advanced.
**Depends:** Task 2
**Verify:** `bun run test:run`
**Steps:**
1. Добавить hotkey helper/форматирование в i18n-копию; тесты EN/RU.
2. Реальный probe микрофона в бэкенде, ошибка/continue-anyway в UI; тест с mock-фейлом.
3. Skip/Close, aria-current, primary стили, центрирование.
4. First-run setup-чеклист/«Run setup again» (точка входа в Settings About/Advanced).

### Task 5: Provider state-of-truth + local model runtime correctness
**Files:** `src/pages/SettingsPage.tsx`, `src/hooks/useSettings.ts`, `src/hooks/useLocalModels.ts`, `src/components/settings/LocalModelsPanel.tsx`, `src/lib/settingsRegistry.ts`, `src-tauri/src/setup/state.rs`, `src-tauri/src/orchestrator/**`, `src-tauri/src/commands/local_models.rs`, `crates/voxis-core/src/transcription/local/**`
**Acceptance:** рендер из persisted `active_provider` (fresh config не открывается в Local при groq); Cloud/Local переключение pending до Save; Select модели не меняет провайдера; local card не «Active» при Cloud; единая семантика Select (dirty+Save или явный «Use this model» с подтверждением); неактивная панель провайдера скрыта (Cloud-поля сразу видны, Local-стена не мешает); broken/deleted модель инвалидирует тёплый движок (не диктует) и список моделей перепроверяется при фокусе/ремонте Settings; тесты.
**Depends:** Task 2, Task 3
**Verify:** `bun run test:run` + cargo tests
**Steps:**
1. Зафиксировать инвариант в состоянии UI/форме; тесты load-consistency и Select/Save.
2. Скрыть неактивную панель, перестроить порядок Cloud-полей.
3. Инвалидация engine при смене/поломке модели; ревалидация списка; проверить в контейнере.

### Task 6: Hide dead/duplicate controls + overlay toggle merge
**Files:** `src/lib/settingsRegistry.ts`, `src/pages/SettingsPage.tsx`, `src/components/settings/OverlayBackendSelector.tsx`, `src/components/settings/AlwaysOnMicrophone.tsx`, `src/components/settings/ShortcutBindingList.tsx`, `src/i18n/locales/en.json`, `src/i18n/locales/ru.json`, `src/lib/__tests__/settingsRegistry.test.ts`
**Acceptance:** из UI скрыты `cloud_provider` (Provider select), `overlay.size`, `auto_enter`, `typing_delay`, `notifications`, `text_processing`, `overlay.audio_boost` (не подключён), `always_on_microphone` (Advanced, disabled/скрыт на Linux), `shortcut_bindings` (скрыт: Combo инертна/Save затирает); `overlay.backend` слит с `overlay.enabled`; убрана устаревшая пометка «Requires restart to take effect»; поля AppConfig сохранены; registry-тесты gating.
**Depends:** Task 1
**Verify:** `bun run test:run`
**Steps:**
1. Убрать/скрыть перечисленные записи в registry и связанные компоненты.
2. Слить overlay-переключатели; проверить `visibleWhen/disabledWhen`.
3. Обновить i18n и тесты registry.

### Task 7: Replace window.confirm with in-app confirm
**Files:** `src/pages/HistoryPage.tsx`, `src/components/dictionary/DictionaryEntry.tsx`, `src/components/ConfirmDialog.tsx` (new), `src/styles/index.css`, `src/i18n/locales/en.json`, `src/i18n/locales/ru.json`, `src/pages/__tests__/*`, `src/components/dictionary/__tests__/*`
**Acceptance:** History Clear и Dictionary delete используют in-app confirm с явными кнопками Cancel/Delete; нативный `window.confirm` отсутствует в коде (grep + тесты); действия выполняются только после подтверждения.
**Depends:** —
**Verify:** `bun run test:run`
**Steps:**
1. Общий ConfirmDialog (accessible, фокус, Escape).
2. Заменить вызовы, обновить тесты (убрать зависимость от mock window.confirm).

### Task 8: Overlay idle-hide, click-through, state surface, defaults check
**Files:** `src-tauri/src/overlay_native/webview.rs`, `src-tauri/src/setup/overlay.rs`, `src-tauri/src/overlay/**`, `src-tauri/src/commands/overlay.rs`, `src/hooks/useOverlayState.ts`, `src/theme-engine/**`, `src/i18n/locales/en.json`, `src/i18n/locales/ru.json`
**Acceptance:** окно оверлея скрыто в idle (нет strip/пунктира), click-through и корректный z-order при показе; Recording/Transcribing — отличимая видимая поверхность (pill/цвет/текст состояния); проверен единый источник дефолтов `bottom_center`/`metaballs3d` (v0.2.2 писал bottom_left/default; main после 5329984) + тест; редизайн тем/прозрачности не входит.
**Depends:** —
**Verify:** `bun run test:run` + `cargo test -p voice --lib overlay` (фильтр)
**Steps:**
1. Скрывать окно по окончании записи/idle, показывать только в REC/Transcribing; click-through.
2. Добавить различимый state-индикатор (текст/цвет/форма) в дефолтную тему.
3. Тест дефолтов и проверка в контейнере (idle/rec/transcribing).

### Task 9: Tray localization/cleanup + in-app Quit/Show
**Files:** `src-tauri/src/tray/mod.rs`, `src-tauri/src/lib.rs`/app entry, `src/pages/SettingsPage.tsx`, `src/i18n/locales/en.json`, `src/i18n/locales/ru.json`, `src-tauri/tauri.conf.json`
**Acceptance:** tray локализован (EN/RU); dev «Demo Overlay» убран из прод-меню; в приложении есть Quit/Show/Close-to-tray поведение и документация; корректно при отсутствии tray (Linux без StatusNotifier).
**Depends:** Task 6
**Verify:** `cargo check -p voice` + `bun run test:run`
**Steps:**
1. Локализовать пункты tray, убрать demo.
2. Добавить in-app Quit/Show и описать поведение закрытия окна.
3. Проверить сборку.

### Task 10: Settings IA restructure (6 sections + Advanced)
**Files:** `src/lib/settingsRegistry.ts`, `src/pages/SettingsPage.tsx`, `src/pages/settingsRenderers.tsx`, `src/components/settings/*`, `src/i18n/locales/en.json`, `src/i18n/locales/ru.json`, `src/styles/settings.css`, `src/lib/__tests__/*`
**Acceptance:** 6 секций + collapsed Advanced: Transcription (Cloud/Local/Self-hosted как first-class, custom endpoint URL виден в Cloud; api_key/model/language/translate), Recording & Hotkey, Output (LLM видимый — top-level или под Output), Overlay (enabled, position+margin, theme), History & Privacy (retention, без check_for_update), Advanced/About (VAD frames, timings, debug, paste_shortcuts, profiles, update/version, Run onboarding again, Quit); VAD-тумблер «Voice activity filter (skip silence)» отделён от silence auto-stop; `Hold (legacy)`→Hold to talk; ни один рабочий контрол не потерян (матрица из SETTINGS_INVENTORY); snapshot EN/RU.
**Depends:** Task 5, Task 6, Task 8
**Verify:** `bun run test:run`
**Steps:**
1. Переписать registry: секции/порядок/gating/Advanced, скрытые экспертные поля.
2. Обновить рендереры и SettingsPage (collapsed Advanced, провайдер-панели, переносы полей).
3. i18n EN/RU + тесты registry и скриншоты.

### Task 11: Settings layout/components/a11y/ru copy
**Files:** `src/styles/settings.css`, `src/pages/SettingsPage.tsx`, `src/components/settings/*`, `src/pages/DictionaryPage.tsx`, `src/i18n/locales/en.json`, `src/i18n/locales/ru.json`
**Acceptance:** убран `align-items: stretch` (нет пустых бордеров); shortcut-bindings таблица скрыта; LLM collapsed при disabled; import input достаточной ширины (placeholder не обрезан); хит-таргеты ≥ 32–44px; focus rings/порядок, reduced-motion; решение по нативным select/GTK-диалогам задокументировано (custom combobox или caveat); ru-копия: статус-бар «Готов. Нажмите…», плюрализация `(1 entry)`, EN-плейсхолдер `солид`, OS-aware пути, локализованный hotkey.
**Depends:** Task 10
**Verify:** `bun run test:run`
**Steps:**
1. Фикс grid/раскладки/размеров, доступности, focus.
2. Копия/локали/плюрализация/ошибки.
3. Snapshot и ручная проверка EN/RU в контейнере.

### Task 12: Local models micro-UX
**Files:** `src/components/settings/LocalModelsPanel.tsx`, `src/hooks/useLocalModels.ts`, `src/lib/localModelErrors.ts`, `src-tauri/src/commands/local_models.rs`, `crates/voxis-core/src/transcription/local/**`, `src/i18n/locales/en.json`, `src/i18n/locales/ru.json`, `src/styles/settings.css`
**Acceptance:** повторный импорт catalog-id → корректный reinstall flow или внятная ошибка; несуществующий путь → конкретная ошибка; raw JSON → human copy; Broken без одновременного прогресса; «On disk» реальный размер; легаси-баннер по факту установленных моделей; «Check catalog updates» скрыт/«not configured in this build» + убран network-blaming текст; «Downloading Importing model 0%» → «Importing…» для папки; прогресс без layout shift.
**Depends:** Task 10
**Verify:** `bun run test:run` + `cargo test -p voxis-core --features local-asr`
**Steps:**
1. Починить сообщения/состояния импорта и каталога в бэкенде.
2. UI-состояния/прогресс/баннер/размер; i18n.
3. Тесты и контейнерная проверка.

### Task 13: History polish
**Files:** `src/pages/HistoryPage.tsx`, `src/components/history/*`, `src/hooks/useHistory.ts`, `src/hooks/useFailedTranscriptions.ts`, `src/i18n/locales/en.json`, `src/i18n/locales/ru.json`, `src/styles/history.css`
**Acceptance:** при поиске без результатов «No results» (не «No transcriptions yet»), счётчик фильтрованный; retry failed — одна in-card ошибка без лишней строки; failed-карточки с метаданными (timestamp/language/duration) и ниже поиска; per-entry delete; 24h формат/плюрализация.
**Depends:** Task 7
**Verify:** `bun run test:run`
**Steps:**
1. Пустые состояния/счётчик/ошибка retry.
2. Метаданные и порядок failed; per-entry delete; формат/плюрализация.
3. Тесты.

### Task 14: Dictionary polish
**Files:** `src/pages/DictionaryPage.tsx`, `src/components/dictionary/*`, `src/hooks/useDictionary.ts`, `src/i18n/locales/en.json`, `src/i18n/locales/ru.json`, `src/styles/dictionary.css`
**Acceptance:** список записей виден выше фолда, первая строка не обрезана, нижний padding; sticky-ошибка «Generate from History» сбрасывается при смене learning mode/действии + ссылка в Settings.
**Depends:** Task 7
**Verify:** `bun run test:run`
**Steps:**
1. Layout/padding/скролл.
2. Сброс ошибки Generate, ссылка в Settings; тесты.

### Task 15: Backlog correctness fixes
**Files:** `src-tauri/src/commands/suggestions.rs`, `crates/voxis-core/src/llm/provider/mod.rs`, `src/hooks/useRecording.ts`, `src-tauri/src/overlay_native/webview.rs`, `src/i18n/locales/en.json`, `src/i18n/locales/ru.json`
**Acceptance:** suggestions honor `llm.api_url`/`llm.model` (не хардкод Groq); `llm.api_key` fallback: либо реально поддержан, либо копия/плейсхолдер исправлены; auto-type-into-own-window guard (не вставляет/не скроллит Settings при фокусе Voxis); overlay reinit duplicate-webview failure устранена.
**Depends:** Task 12
**Verify:** `cargo test -p voxis-core --features local-asr` + `bun run test:run`
**Steps:**
1. Починить suggestions URL/model + llm key copy/fallback.
2. Guard автопечати при фокусе окна Voxis.
3. Убрать duplicate-webview лог/ошибку реинициализации; тесты.

## Verification

- [ ] `bun run test:run` — всё зелёное (включая новые тесты registry/validation/error/confirm).
- [ ] `cargo test -p voxis-core --features local-asr` — retention/validation/suggestions/local.
- [ ] `cargo check -p voice` (и `cargo xwin check -p voice` при Windows-чувствительных правках).
- [ ] Реальный Linux-контейнер (обязательный гейт): fresh launch → provider mode == config.db; no-device hotkey → одна поверхность ошибки без рефлоу; retention_limit=0 + 3 записи не затёрто; corrupt config → Save работает; resize ниже min → clamp; record → overlay pill/текст, idle overlay скрыт; onboarding EN/RU; все секции; local download/import/verify/delete; broken warm-engine; cloud 401; History Clear/Dictionary delete in-app confirm; ru-копия.
- [ ] Playwright mocked snapshots секций EN/RU (layout regression; нативные виджеты не покрывает).
