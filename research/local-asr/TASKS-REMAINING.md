# План доводки до идеала (ado, раунд 3) — из PLAN-REMAINING.md

Правила: SOLID/DRY/KISS/TDD; меняем только перечисленные файлы; cloud-путь и старые
ключи не ломать; guard cargo `timeout`, НЕ гонять `cargo test -p voice --lib` без фильтра.

### Task R2: DownloadsRegistry + HTTP Range resume + глобальный индикатор + URL-import через реестр
**Files:** crates/voxis-core/src/transcription/local/downloads.rs(new), store.rs, mod.rs, src-tauri/src/commands/local_models.rs, src-tauri/src/commands/mod.rs, src-tauri/src/lib.rs, src-tauri/src/setup/mod.rs, src/hooks/useLocalModels.ts(new), src/components/settings/LocalModelsPanel.tsx, src/components/settings/__tests__/LocalModelsPanel.test.tsx, src/components/LocalModelsIndicator.tsx(new), src/App.tsx, src/i18n/locales/en.json, src/i18n/locales/ru.json, src/test/mocks/tauri.ts, src/bindings.ts, e2e/local-models.spec.ts
**Steps:** единый `DownloadsRegistry` в voxis-core (begin/progress/cancel/finish/snapshot; kind Install|UrlImport; cancel flag per id); `LocalModelStatus::Downloading{bytes,total}` из него; store: Range-докачка файлов >8MB через `<file>.part`+meta (etag/last-modified), 206 resume, 200 restart, sha после complete, чистка `.part`; URL-import идёт через тот же реестр (прогресс+отмена, запрет параллельного импорта того же id — F2); Tauri-команды тонкие; фронт: `useLocalModelsService` (контекст в App: models+downloads+actions) переиспользуется панелью и новым `LocalModelsIndicator` в Layout (виден вне Settings: «Downloading … % [Cancel]»), по завершении — уведомление через существующий notification (или info-тост). Тесты: Range-resume 206/200/ошибки, реестр, URL-import cancel/progress, vitest хука/индикатора/панели, e2e «уйти из Settings во время загрузки → прогресс на месте».

### Task R3: Verified как состояние + set_active verify + F6/F7/F9
**Files:** crates/voxis-core/src/transcription/local/{store.rs,mod.rs,manifest.rs}, src-tauri/src/commands/local_models.rs, src/components/settings/LocalModelsPanel.tsx, src/components/settings/__tests__/LocalModelsPanel.test.tsx, src/lib/commands.ts, src/test/mocks/tauri.ts, src/i18n/locales/{en,ru}.json, src/bindings.ts, docs/LOCAL_MODELS.md
**Steps:** маркер `<models>/<id>/.verified` (JSON: sha256 манифеста + timestamp); пишется при успешном install/import/verify; `ModelStatus::Installed{verified:bool}`/`LocalModelStatus`; `local_model_set_active` сначала verify (async spawn_blocking), ошибка → отказ активации; F6 `catalog()` без panic (Result/filter_map + tracing::error, тест через catalog_from_str); F7 stale `.old` при ошибке удаления → rename `.old-<ts>` и продолжить (тест); F9 задокументировать/защитить (тест transcribe во время swap). UI: бейдж Verified по флагу из списка (переживает remount), кнопка Verify обновляет.

### Task R4: Коды ошибок + i18n
**Files:** crates/voxis-core/src/transcription/local/{store.rs,manifest.rs,host.rs,engines/mod.rs}, src-tauri/src/commands/local_models.rs, src/lib/localModelErrors.ts(new), src/components/settings/LocalModelsPanel.tsx, src/components/settings/__tests__/LocalModelsPanel.test.tsx, src/i18n/locales/{en,ru}.json, src/bindings.ts, src/test/mocks/tauri.ts
**Steps:** `StoreError::code()->&'static str` (+ manifest/host коды); DTO `LocalModelError{code,message}` для local_model_* команд (specta); фронт `localModelErrorText(t, err)` по `settings.localModels.errors.<code>` с фолбэком на message; тест паритета ключей en/ru по таблице кодов; обновить тесты команд/панели.

### Task R5: BYO — автодетект feature_dim, понятные ошибки, URL-import UX
**Files:** crates/voxis-core/src/transcription/local/{manifest.rs,engines/mod.rs,engines/sherpa.rs,store.rs}, crates/voxis-core/Cargo.toml, Cargo.lock, src/components/settings/LocalModelsPanel.tsx, src/components/settings/__tests__/LocalModelsPanel.test.tsx, src/i18n/locales/{en,ru}.json, docs/LOCAL_MODELS.md
**Steps:** `RuntimeConfig.feature_dim: Option<u32>` (None=авто; дефолт 80 при отсутствии и не-autodetect); в sherpa loader для nemo_transducer читать входную размерность энкодера через `ort` metadata (добавить ort = "=2.0.0-rc.12"? НЕТ — ort нельзя (второй ORT)! читать размерность из ONNX protobuf без ort — простой парсер/или через sherpa ошибку; KISS: разобрать ONNX ModelProto минимально (prost? без новых тяжёлых зависимостей — можно wire-парсер или искать в байтах input shape? предпочтительно добавить `onnx-protobuf`? — воркер выбирает минимальный способ, без второго ORT). При успехе — подставить 64/80, иначе ошибка `feature_dim_mismatch` с подсказкой; тесты на catalog GigaAM и фикстуре; манифест GigaAM может остаться с явным 64. Import авто-манифест определяет architecture/feature_dim.

### Task R6: Удалённый каталог без релиза (CatalogSource)
**Files:** crates/voxis-core/src/transcription/local/{catalog.rs(new),manifest.rs,mod.rs}, crates/voxis-core/src/config/consts.rs, src-tauri/src/commands/local_models.rs, src-tauri/src/lib.rs, src-tauri/src/setup/mod.rs, src/components/settings/LocalModelsPanel.tsx, src/components/settings/__tests__/LocalModelsPanel.test.tsx, src/i18n/locales/{en,ru}.json, src/lib/commands.ts, src/test/mocks/tauri.ts, src/bindings.ts, docs/LOCAL_MODELS.md
**Steps:** `CatalogSource` Builtin + Remote (URL+sha256 в consts; файл `<app data>/catalog.remote.json`); merge: remote с тем же id и `version` новее → `update_available`; чужие id добавляются как remote-записи; id-конфликт с builtin без версии — игнор. Команда `local_catalog_refresh` (https only, sha) + кнопка «Check catalog updates» в панели; статус update_available; тесты merge/sha mismatch/offline.

### Task R7: DRY-долги
**Files:** crates/voxis-core/src/transcription/local/{manifest.rs,store.rs,host.rs}, src/lib/commands.ts, src/lib/__tests__/localModelTypes.test.ts(new)
**Steps:** `manifest::is_valid_id` → `pub(crate)` и переиспользовать в store/host (один валидатор); vitest typecheck-тест (`expectTypeOf`) на совпадение ручных типов `commands.ts` с `bindings.ts` (LocalModelInfo/Status/Capabilities/Outcome/Progress).

### Task R9: CoreML EP opt-in (macOS)
**Files:** crates/voxis-core/src/transcription/local/{manifest.rs,engines/sherpa.rs}, crates/voxis-core/Cargo.toml, Cargo.lock, src/components/settings/LocalModelsPanel.tsx, docs/LOCAL_MODELS.md
**Steps:** `RuntimeConfig.provider: "cpu"|"coreml"` (default cpu); sherpa-onnx feature `coreml` под фичей local-asr? (влияет на все платформы?) — проверить сборку на Linux/Windows; если нельзя — только macOS cfg-target feature. Бенч RTF не обязателен в CI; тест: manifest принимает coreml, build_config прокидывает provider; фолбэк на cpu при ошибке create.

### Task R10: профиль — перенос local-настройки
**Files:** crates/voxis-core/src/profile/mod.rs, crates/voxis-core/src/profile/tests.rs, src-tauri/src/commands/profile_share.rs (если нужно), docs/LOCAL_MODELS.md
**Steps:** при синхронизации/импорте профиля с другого устройства: если `active_provider=="local"` и `local_backend` не установлен — не падать: после импорта баннер в Settings (уже есть) + запись в профиль `local_backend` (сейчас desktop-only — переносить id модели, но не active_provider? решение: переносить оба, при отсутствии модели UI покажет существующий баннер); тесты.

### Task R0-tail: полная Windows-сборка + smoke в OrbStack
**Steps:** `Dockerfile.windows-gui` полная сборка (NSIS installer) в OrbStack (linux/amd64 emulation или cargo-xwin arm64 + nsis), запуск под wine? best-effort; если wine недоступен — зафиксировать. Обновить report.
