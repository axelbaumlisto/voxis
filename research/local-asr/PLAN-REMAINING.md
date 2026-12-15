# План исправления оставшихся неидеальностей (SOLID / DRY / KISS)

Основание: `research/local-asr/PLAN.md`, `TASKS.md`, `TASKS-UI.md`, финальный areview
(`/tmp/ado-ui.x62xD1/final_review_{1..3}.md`) и список открытых хвостов. Принципы:
- **SRP**: состояние загрузок, верификация, каталог, движок — отдельные владельцы.
- **OCP**: новые архитектуры — через `EngineRegistry`; новые источники каталога — через
  `CatalogSource`; новые ошибки — через таблицу кодов.
- **DIP**: провайдер/движок уже за трейтами; новые места не знают о sherpa/store напрямую.
- **DRY**: один владелец списка/прогресса моделей на фронте (`useLocalModelsService`),
  один валидатор id, один набор типов (compile-time assert против `bindings.ts`).
- **KISS**: без новых стейт-менеджеров и «плагинных» систем; расширяем существующие
  структуры минимально; HTTP Range — только для `.part`, без сложных менеджеров блоков.

Приоритеты: **P0** — гейты проверки (без них нет права говорить «готово»); **P1** —
функциональные пробелы, которые чувствует пользователь; **P2** — крупные фичи/платформа.

---

## P0 — гейты проверки

### Task R0: CI-прогон и Windows/Linux линковка
**Files:** `.forgejo/workflows/ci.yml`, `Dockerfile.ci`, `Dockerfile.windows-gui`, `docs/LOCAL_MODELS.md`
**Steps:**
1. CI-джобы: `cargo clippy --all-targets -- -D warnings` уже есть — убедиться, что новый код
   проходит (локально `voxis-core --features local-asr` чисто); добавить `cargo clippy -p voice`.
2. Добавить в CI шаг `cargo +1.77.2 check -p voxis-core` (без фичи) и
   `cargo check -p voxis-core --features local-asr` + `cargo check --target aarch64-linux-android`
   без фичи (Android-джоба уже есть).
3. Windows: прогнать `Dockerfile.windows-gui`/`cargo-xwin` линковку `voice` с фичей
   `local-asr` и smoke-транскрипцию (G0 только macOS): проверить один `_OrtGetApiBase`,
   CRT `/MT` vs `/MD`, `.tmp/.old` rename.
4. Linux: собрать `voice` в `Dockerfile.gui-linux`, smoke-транскрипция на GigaAM-int8
   (проверка flat-symbol подмены ORT 1.28.2/1.24.2).
5. Зафиксировать результаты в `docs/LOCAL_MODELS.md` (матрица платформ).
**Tests:** CI зелёный; smoke-лог с текстом «Привет…» на обеих ОС.
**Acceptance:** сборки и smoke на Linux/Windows зелёные, iOS/Android check без фичи зелёный.

### Task R1: Живой прогон и реальная речь (WER/RTF)
**Files:** `research/local-asr/REAL-SPEECH.md`, `scripts/bench-local-asr.sh` (new), `crates/voxis-core/tests/local_asr_golden.rs` (WAV-путь уже переопределяем через env)
**Steps:**
1. Скрипт бенча: гоняет `cargo test --features local-asr --test local_asr_golden -- --ignored`
   по каталогу WAV+`refs.tsv`, печатает WER/RTF/RSS.
2. Собрать 30–50 реальных записей (2–3 голоса, микрофон/встроенный, фон, IT-термины,
   числа/имена) — вне репо; прогнать GigaAM-int8 и Whisper-int8, сравнить с Whisper-Groq.
3. Проверить живое приложение: `bun run tauri dev` → хоткей → локальная транскрипция →
   вставка, смена модели, удаление активной, busy-удаление во время записи.
4. Записать в `REAL-SPEECH.md`: WER по реальной речи, RTF/RSS на M5, известные дефекты;
   при деградации GigaAM на реальной речи — триггер пересмотра дефолта (fp32/другая модель).
**Acceptance:** отчёт с числами и вердиктом; живой прогон подписан чек-листом.

---

## P1 — то, что чувствует пользователь

### Task R2: Менеджер загрузок (фон, восстановление, докачка, уведомление)
Единый владелец скачиваний в `voxis-core` (SRP), UI — один сервис-хук (DRY).
**Files:** `crates/voxis-core/src/transcription/local/downloads.rs` (new, из `LocalModelDownloads`), `crates/voxis-core/src/transcription/local/store.rs`, `crates/voxis-core/src/transcription/local/mod.rs`, `src-tauri/src/commands/local_models.rs`, `src-tauri/src/commands/mod.rs`, `src-tauri/src/lib.rs`, `src-tauri/src/setup/mod.rs`, `src/hooks/useLocalModels.ts` (new), `src/components/settings/LocalModelsPanel.tsx`, `src/components/LocalModelsIndicator.tsx` (new), `src/components/Layout.tsx`, `src/App.tsx` (mount), `src/i18n/locales/{en,ru}.json`, `src/bindings.ts`, тесты.
**Steps:**
1. `DownloadsRegistry` (в voxis-core): `begin(id, kind: Install|UrlImport, total)`,
   `progress(id, bytes, total)`, `cancel(id)`, `finish(id)`, `snapshot() -> Vec<DownloadProgress>`.
   `LocalModelStatus::Downloading { bytes, total, kind }`. Tauri-команды — тонкие адаптеры.
2. HTTP Range-докачка в `store::install`: файлы больше 8 МБ пишутся в `<file>.part` + мета
   (`etag`/`last_modified`/`url`, JSON); при повторе `Range: bytes=N-` + `If-Range`; сервер
   ответил 200 (не 206) — начинаем файл заново; sha256 — после `complete`.
3. Прогресс эмитится из `DownloadsRegistry` (единая точка, троттлинг ~10 Гц) — и при
   установке из каталога, и при URL-импорте (F2: тот же `begin/cancel/progress`, плюс
   запрет параллельного импорта того же id через `begin`).
4. UI: `useLocalModelsService()` (контекст на уровне `App`) — единственный владелец
   `models + downloads + actions`; `LocalModelsPanel` и новый компактный
   `LocalModelsIndicator` в Layout (`Downloading … 42% [Cancel]`, виден на любой странице;
   по завершении — notification плагином и обновление списка).
5. Тесты: Range-resume (mockito: 206 + обрыв → продолжение; 200 → рестарт; `.part` чистка
   при ошибке sha); реестр (start/progress/cancel/finish/дубликат); vitest сервиса +
   индикатора (прогресс вне Settings, восстановление после remount, cancel); e2e-сценарий
   «уйти из Settings во время загрузки → вернуться → прогресс на месте».
**Acceptance:** загрузка переживает навигацию и повтор после обрыва; один владелец
состояния; тесты/e2e зелёные.

### Task R3: Верификация как состояние (F8) + F6/F7/F9
**Files:** `crates/voxis-core/src/transcription/local/store.rs`, `crates/voxis-core/src/transcription/local/mod.rs`, `crates/voxis-core/src/transcription/local/manifest.rs`, `src-tauri/src/commands/local_models.rs`, `src/components/settings/LocalModelsPanel.tsx`, `src/components/settings/__tests__/LocalModelsPanel.test.tsx`, `src/i18n/locales/{en,ru}.json`, `src/lib/commands.ts`, `src/test/mocks/tauri.ts`, `src/bindings.ts`
**Steps:**
1. Маркер `<models>/<id>/.verified` (JSON: sha256 манифеста + timestamp). Пишется после
   успешного install/import/verify; `ModelStatus::Installed { verified: bool }`; `list`
   отдаёт `verified`. UI: бейдж «Verified ✓» по флагу из списка (переживает remount).
2. `local_model_set_active`: перед активацией — `verify` (async spawn_blocking; 1 ГБ ≈ 2–3 с);
   не прошёл → понятная ошибка, активации нет (закрывает F8).
3. F6: `catalog()` больше не паникует — `Result`/`filter_map` с `tracing::error`, битая
   запись скрыта (тест: подмена каталога в unit-тесте через `catalog_from_str`).
4. F7: stale `.old` не блокирует установку — при ошибке `remove_dir_all` переименовываем в
   `.old-<timestamp>` (best-effort) и продолжаем; тест.
5. F9: транзиентное окно переустановки — во время swap `host` не сбрасывает текущий
   `Loaded`, если файлы старого каталога уже переименованы; документированный retry
   (тест: `transcribe` во время swap возвращает модель после восстановления).
**Acceptance:** verified-бейдж persistent; `set_active` не активирует битую модель; F6/F7/F9
закрыты тестами.

### Task R4: Коды ошибок + i18n (DRY)
**Files:** `crates/voxis-core/src/transcription/local/{store.rs,manifest.rs,host.rs,engines/mod.rs}`, `src-tauri/src/commands/local_models.rs`, `src/lib/localModelErrors.ts` (new), `src/components/settings/LocalModelsPanel.tsx`, `src/i18n/locales/{en,ru}.json`, `src/bindings.ts`, тесты.
**Steps:**
1. `StoreError::code(&self) -> &'static str` (таблица: `id_taken`, `sha_mismatch`, `busy`,
   `not_enough_space`, `insecure_url`, `unsupported_architecture`, `download_cancelled`, …) —
   один матч, `Display` остаётся для логов.
2. DTO ошибок команд: `LocalModelError { code: String, message: String }` (specta), вместо
   `String`; фронт `localModelErrorText(t, err)`: `t("settings.localModels.errors."+code)` с
   откатом на `message`.
3. Все `data-testid` ошибок не меняются; тесты: каждый код имеет ключ в en и ru (vitest
   обходит таблицу кодов), бэкенд-тесты на стабильные коды.
**Acceptance:** ошибки локализованы, таблица кодов покрыта тестом на паритет ключей.

### Task R5: BYO-модели — автодетект и UX
**Files:** `crates/voxis-core/src/transcription/local/{manifest.rs,engines/mod.rs,engines/sherpa.rs,store.rs}`, `src/components/settings/LocalModelsPanel.tsx`, `src/components/settings/__tests__/LocalModelsPanel.test.tsx`, `src/i18n/locales/{en,ru}.json`, `docs/LOCAL_MODELS.md`
**Steps:**
1. `RuntimeConfig.feature_dim: Option<u32>` (None = авто): при загрузке `nemo_transducer`
   движок читает входную размерность энкодера (`ort` metadata, тот же крейт что у vad-rs)
   и подставляет 64/80; явное значение в манифесте — приоритет; тест на catalog GigaAM.
2. Авто-манифест при импорте папки: определять `feature_dim` и `architecture` по файлам;
   неизвестная ONNX-раскладка → код `unsupported_architecture` + список ожидаемых файлов.
3. Ошибка shape от onnxruntime → `code: "feature_dim_mismatch"` с подсказкой «укажите
   runtime.feature_dim».
4. URL-импорт: прогресс/отмена через R2-реестр (единый путь), запрет параллельного импорта
   того же id (закрывает F2).
**Acceptance:** импорт GigaAM-подобной модели без ручного `feature_dim` работает; тесты/e2e.

### Task R6: Каталог без релиза приложения (OCP: CatalogSource)
**Files:** `crates/voxis-core/src/transcription/local/{catalog.rs(new),manifest.rs,mod.rs}`, `crates/voxis-core/src/config/consts.rs`, `src-tauri/src/commands/local_models.rs`, `src-tauri/src/lib.rs`, `src-tauri/src/setup/mod.rs`, `src/components/settings/LocalModelsPanel.tsx`, `src/i18n/locales/{en,ru}.json`, `src/bindings.ts`, `docs/LOCAL_MODELS.md`, тесты.
**Steps:**
1. `CatalogSource`: `Builtin` (include_str!) + `Remote` (URL + sha256, файл
   `<app data>/catalog.remote.json`); слияние: remote-запись с тем же id и `version` новее →
   «Update available»; id-конфликт — remote не затирает builtin молча (только при совпадении id).
2. Команда `local_catalog_refresh` (https only, sha обязательный), кнопка «Check catalog
   updates» в панели, статус `update_available` у модели (`LocalModelInfo.update_available`).
3. Pin URL+sha в `consts.rs`; тесты: merge builtin+remote, подмена sha → ошибка, remote
   не ломает список при недоступности.
**Acceptance:** обновление каталога без релиза; тесты зелёные.

### Task R7: Мелкие DRY-долги
**Files:** `crates/voxis-core/src/transcription/local/{manifest.rs,store.rs,host.rs}`, `src/lib/commands.ts`, `src/lib/__tests__/localModelTypes.test-d.ts` (new), тесты.
**Steps:**
1. `manifest::is_valid_id` → `pub(crate)`, store/host переиспользуют (один валидатор).
2. Compile-time assert (vitest typecheck / `expectTypeOf`): ручные типы `commands.ts`
   совпадают с `bindings.ts` (`LocalModelInfo/Status/Capabilities/Outcome/Progress`).
3. `.forgejo/workflows/ci.yml`: гейт `cargo +1.77.2 check -p voxis-core` (R0) уже покрывает MSRV.
**Acceptance:** один валидатор, типы связаны compile-time тестом.

---

## P2 — крупные фичи (отдельными планами после P0/P1)

### Task R8: Стриминг / частичные результаты (GigaAM-v4 160/320/640 мс)
- Спайк: sherpa-onnx online/streaming конфиг для GigaAM-v4 экспорта; замер задержки/качества.
- `StreamingAsrEngine` (новый трейт, отдельно от batch `LocalAsrEngine`); сессия стрима в
  `LocalModelHost`; оверлей/VAD-интеграция (частичный текст в оверлее, финал — как сейчас).
- Требует продуктового решения по UX (показ частичного текста, отмена).

### Task R9: Ускорение — CoreML EP / GPU
- `runtime.provider: "cpu" | "coreml"` в манифесте; sherpa-onnx feature `coreml`;
  бенч RTF/RSS на M5; фолбэк на CPU при ошибке инициализации; дефолт по-прежнему CPU.

### Task R10: mobile/профиль
- `VoxisProfile`: перенос `active_provider`/`local_backend` (desktop-only сейчас) —
  при импорте на другой машине подсказка «модель X не установлена, скачать?».
- Плагин/iOS: local пока вне рамок, зафиксировать в docs.

---

## Порядок и оценка
1. R0 + R1 — 2–3 дня (внешние CI-прогоны — узкое место)
2. R2 — 2–3 дня (самый крупный из P1)
3. R3 + R4 + R7 — 2–3 дня
4. R5 + R6 — 2–3 дня
5. R8/R9/R10 — отдельные планы, 4–8 дней суммарно

**KPI готовности:** CI зелёный на Linux/Windows/macOS + Android/iOS-check; реальный WER
на записях в пределах +10% к TTS-бенчу; загрузка переживает обрыв и навигацию; 0
английских ошибок в ru-локали; бейдж Verified переживает перезапуск; `set_active`
невозможен на битой модели; BYO без ручного feature_dim.
