# План: доводка UI локальных моделей (ado, раунд 2)

Источник: `research/local-asr/PLAN.md` + список UX-долгов из ревью UI (прогресс не
переживает remount, отмена как ошибка, импорт без выбора папки, невидимая проверка
целостности, нативный confirm, ошибки не привязаны к карточке, нет суммарного размера).
Правила: SOLID/DRY/KISS/TDD, только перечисленные файлы, без изменений поведения cloud.

---

### Task U1: Бэкенд — Downloading-статус, отмена как результат, verify-команда
**Depends:** —
**Files:** crates/voxis-core/src/transcription/local/store.rs, crates/voxis-core/src/transcription/local/mod.rs, src-tauri/src/commands/local_models.rs, src-tauri/src/setup/mod.rs, src-tauri/src/lib.rs, src/bindings.ts
**Steps:**
1. `voxis-core::store`: `pub fn verify(&self, id: &str) -> Result<(), StoreError>` —
   читает `<dir>/<id>/manifest.json`, валидирует, проверяет size+sha256 всех files[]
   (spawn_blocking на стороне команды); ошибка → `StoreError::Broken`/`VerifyFailed(reason)`
   (existing variants reuse, add typed variant if missing).
2. `LocalModelDownloads` (бывший `LocalModelCancels`): хранит per-id `{ flag: Arc<AtomicBool>,
   bytes: AtomicU64, total: AtomicU64 }`; progress-closure обновляет bytes/total перед
   эмитом события; `list_in_progress() -> Vec<(id, bytes, total)>`.
3. `LocalModelStatus` + `Downloading { bytes: u64, total: u64 }` (serde snake_case);
   `list_models(paths, config, downloads)` подставляет Downloading для активных закачек
   (приоритет над on-disk статусом); `local_models_list` принимает State<LocalModelDownloads>.
4. `local_model_install` возвращает `LocalModelInstallOutcome` (serde tag "outcome":
   `installed { model }` | `cancelled { id }`); отмена (`StoreError::Cancelled`) — НЕ Err,
   а `cancelled`. Прочие ошибки — Err как раньше.
5. Регистрация: lib.rs collect_commands + Builder::manage (переименованный state) +
   setup/mod.rs generate_handler (добавить `local_model_verify`); перегенерировать
   bindings.ts (`cargo test -p voice --lib bindings_export_tests::exports_typescript_bindings`).
6. Тесты: store verify (ok, sha mismatch → ошибка, missing manifest); local_models tests:
   list показывает Downloading во время install (через `run_install_with` хук/предзаполненный
   state), cancel outcome → cancelled (не Err), verify command успех/ошибка.
**Acceptance:** `cargo test -p voxis-core --features local-asr store`, `cargo test -p voice --lib local_models`, `cargo check -p voice` зелёные.
**Verify:** `cargo test -p voice --lib local_models` и `cargo test -p voxis-core --features local-asr local::store`

### Task U2: Фронтенд — прогресс после remount, отмена без ошибки, verify-бейдж, per-card ошибки, inline confirm, размер на диске
**Depends:** Task U1
**Files:** src/lib/commands.ts, src/components/settings/LocalModelsPanel.tsx, src/components/settings/__tests__/LocalModelsPanel.test.tsx, src/i18n/locales/en.json, src/i18n/locales/ru.json, src/test/mocks/tauri.ts, src/styles/settings.css
**Steps:**
1. `commands.ts`: тип `LocalModelStatus` + `downloading`, `LocalModelInstallOutcome`,
   `verifyLocalModel(id)`; обновить существующие врапперы под новую форму install.
2. Панель:
   - при mount/refresh: для моделей со статусом `downloading` восстанавливать
     `installing/progress` (прогресс-бар появляется сразу);
   - Cancel: локальный флаг `cancelling` → кнопка «Cancelling…» (disabled), прогресс-бар
     остаётся; после ответа outcome `cancelled` — нейтральное info-сообщение (не красный
     alert), refresh списка;
   - ошибки — per-card (`errors: Record<id, string>` в карточке, красным), импорт — своя
     строка ошибки; общий loadError оставить;
   - Verify: кнопка «Verify» на Installed-карточках → `verifyLocalModel`, состояние
     «Checking…», успех → бейдж «Verified ✓» (зелёный/акцент), ошибка → сообщение в карточке;
     после успешного install бейдж Verified ✓ сразу;
   - удаление: убрать `window.confirm`, inline-подтверждение в карточке («Delete?» → «Yes» /
     «No»), кнопка Delete с destructive-стилем (класс из settings.css);
   - суммарный размер установленных: строка «On disk: X MB» над списком;
   - заблокировать Select/Delete/Verify других действий на карточке во время install.
3. i18n en/ru для всех новых строк (паритет ключей).
4. settings.css: классы для panel/card/progress/destructive/info/verified (убрать
   критичные inline-стили хотя бы у новых элементов; допустимо оставить существующие).
5. Mocks: обновить `src/test/mocks/tauri.ts` под новые ответы команд.
6. Тесты в LocalModelsPanel.test.tsx: восстановление Downloading при mount; cancelling->
   cancelled info-no-error; verify success/error; per-card error; inline confirm delete
   (Yes вызывает remove, No — нет); суммарный размер; disable во время install.
**Acceptance:** `bunx vitest run src/components/settings` и `bunx vitest run src/lib/__tests__/settingsRegistry.test.ts` зелёные.
**Verify:** `timeout 240 bunx vitest run src/components/settings src/lib/__tests__/settingsRegistry.test.ts`

### Task U3: Folder picker — tauri-plugin-dialog + кнопка «Choose folder…»
**Depends:** Task U2
**Files:** src-tauri/Cargo.toml, Cargo.lock, src-tauri/src/lib.rs, src-tauri/capabilities/default.json, package.json, bun.lock, src/components/settings/LocalModelsPanel.tsx, src/components/settings/__tests__/LocalModelsPanel.test.tsx, src/i18n/locales/en.json, src/i18n/locales/ru.json, src/test/mocks/tauri.ts
**Steps:**
1. Добавить `tauri-plugin-dialog = "2"` в src-tauri/Cargo.toml, `.plugin(tauri_plugin_dialog::init())`
   в lib.rs, permission `"dialog:allow-open"` в capabilities/default.json; `bun add @tauri-apps/plugin-dialog`.
2. В LocalModelsPanel рядом с import-полем — кнопка «Choose folder…»: вызывает
   `open({ directory: true, multiple: false })` из `@tauri-apps/plugin-dialog` (безопасно:
   ошибка/не-tauri окружение → показать per-import ошибку/игнор), выбранный путь
   подставляется в importSource (не запускает импорт автоматически).
3. Тесты (mock `@tauri-apps/plugin-dialog`): кнопка возвращает папку → значение в поле;
   отмена (null) → поле не меняется; ошибка → сообщение.
4. `cargo check -p voice` и vitest зелёные.
**Acceptance:** `cargo check -p voice`, `bunx vitest run src/components/settings/__tests__/LocalModelsPanel.test.tsx`.
**Verify:** `timeout 150 cargo check -p voice` и `timeout 180 bunx vitest run src/components/settings/__tests__/LocalModelsPanel.test.tsx`

### Task U4: Документация
**Depends:** Task U3
**Files:** docs/LOCAL_MODELS.md, research/local-asr/ROUNDS.md
**Steps:** обновить раздел UI в docs/LOCAL_MODELS.md (выбор папки, verify, статусы скачивания,
отмена, подтверждение удаления, размер на диске); строка в ROUNDS.md.
**Verify:** `test -s docs/LOCAL_MODELS.md`
