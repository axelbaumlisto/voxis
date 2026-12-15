# План исполнения: локальные ASR-модели в Voxis (ado)

Источник дизайна: `research/local-asr/PLAN.md` (единственный источник требований; при
расхождении формулировок — PLAN.md главнее). Общие правила для всех шагов: SOLID, DRY,
KISS, TDD (сначала падающий тест); Rust-код в `voxis-core` — без Tauri-зависимостей; всё
локальное — под фичей `local-asr`; секретов в коде нет; стиль комментариев — как в
соседних модулях.

Окружение: macOS arm64, `cargo` 1.100.1, `bun` 1.4.5; docker/ssh в этой среде недоступны.

---

### Task G0: Спайк линковки ort + sherpa-onnx (go/no-go)
**Depends:** —
**Files:** research/local-asr/G0-report.md
**Steps:**
1. Временный Rust-бинарь **вне репозитория** (`/tmp/g0-spike`, не в `voxis`) с
   `ort = "=2.0.0-rc.12"` (как `vad-rs`) и `sherpa-onnx = "2.0.4"` (default `static`),
   Собрать и запустить на macOS arm64.
2. В одном процессе: Silero VAD через `ort` (файл `src-tauri/resources/silero_vad_v4.onnx`)
   и `sherpa-onnx` `OfflineRecognizer` на реальной модели (допустимо скачать
   `ai-sage`/sherpa-экспорт GigaAM-v4 из каталога PLAN §3 в `/tmp`); убедиться, что оба
   пути дают **корректный** результат (VAD — вероятности на speech/silence; ASR — текст
   на `fixtures/audio/` или TTS-wav из `/Users/ish/work/gigaam-eval/audio/tts/01.wav`).
3. Проверить компиляцией `fn assert_send_sync<T: Send + Sync>() {}` + вызов для
   `sherpa_onnx::OfflineRecognizer`; зафиксировать, `Send+Sync` или только `Send`.
4. Замерить размер получившегося бинаря. Если static-линковка/работа провалилась —
   попробовать `shared`-фичу `sherpa-onnx` (план B) и зафиксировать результат.
5. Записать отчёт `research/local-asr/G0-report.md`: платформа; вариант (A static /
   B shared / C); результаты VAD и ASR (текст/значения); размер бинаря; `Send+Sync`
   вывод; явный вердикт GO/NO-GO для плана A; ограничение «Linux/Windows здесь не
   проверить (нет docker/ssh) — CI-гейт».
**Acceptance:** отчёт содержит все пункты и вердикт; временный крейт не добавлен в
`voxis` (рабочее дерево содержит только отчёт).
**Verify:** `test -s research/local-asr/G0-report.md`

---

### Task G0b: int8-качество и каталожные sha256
**Depends:** Task G0
**Files:** research/local-asr/G0b-report.md, research/local-asr/catalog.json
**Steps:**
1. Скачать обе модели каталога (PLAN §3) анонимно с HF по закреплённым commit sha
   (`963201ca6ea635f0c37efa8b1d1ab62f9b47cdb1`, `2ca6ff69fc878651b770880507669577ac41c2ff`)
   во временный каталог; вычислить `sha256` и `size` каждого файла.
2. Используя спайк G0 (или отдельный бинарь в `/tmp`), прогнать обе int8-модели по
   корпусу `/Users/ish/work/gigaam-eval/audio/{tts,noisy}` (25 + 75 wav, эталоны
   `/Users/ish/work/gigaam-eval/sentences.txt`) — WER по условиям clean/SNR10/SNR5/SNR0,
   RTF, пик RSS. Для GigaAM обязательно `feature_dim = 64`.
3. Записать `research/local-asr/catalog.json` — JSON-массив из двух манифестов по схеме
   PLAN §4.5 (реальные `sha256`/`size`/`url` с 40-hex commit; `id`, `name`, `version`,
   `license`, `engine: "sherpa-onnx"`, `architecture`, `languages`, `capabilities`,
   `files`, `config`, `runtime` — у GigaAM `{"num_threads":4,"feature_dim":64}`).
4. В `research/local-asr/G0b-report.md`: таблица WER/SNR (int8 vs bf16-таблица PLAN §2),
   RTF/RSS обеих моделей, вывод go/no-go (GigaAM дефолтом?), замечание про скорость
   Whisper turbo int8.
**Acceptance:** `catalog.json` валидный JSON без плейсхолдеров `<64 hex>`; в отчёте есть
числа по всем 4 условиям и вердикт.
**Verify:** `python3 -c "import json;d=json.load(open('research/local-asr/catalog.json'));assert len(d)==2"` и `! grep -q "64 hex" research/local-asr/catalog.json`

---

### Task 1: Каркас — фича local-asr и зависимости
**Depends:** Task G0
**Files:** crates/voxis-core/Cargo.toml, src-tauri/Cargo.toml, Cargo.lock
**Steps:**
1. `voxis-core/Cargo.toml`: optional-зависимости `sherpa-onnx = { version = "2.0.4", optional = true }`, `rubato = { version = "...", optional = true }`, `tokio = { version = "1", features = ["rt", "time", "sync"], optional = true }`; фича
   `local-asr = ["dep:sherpa-onnx", "dep:rubato", "dep:tokio"]`. Версию `rubato` подобрать
   совместимую с профилем проекта (компилируется на rustc 1.100.1).
2. Комментарий у `rust-version`: с фичей `local-asr` эффективный MSRV выше (sherpa-onnx-sys
   тянет build-dep zip 9 → ≥1.88); сборка без фичи остаётся 1.77.2.
3. `src-tauri/Cargo.toml`: `voxis-core = { path = "../crates/voxis-core", features = ["rdev", "local-asr"] }`.
4. Прогнать проверки; при необходимости зафиксировать `Cargo.lock`.
**Acceptance:** обе проверки ниже зелёные.
**Verify:** `cargo check -p voxis-core` и `cargo check -p voxis-core --features local-asr`

---

### Task 2: manifest.rs + catalog.json
**Depends:** Task 1
**Files:** crates/voxis-core/src/transcription/local/mod.rs, crates/voxis-core/src/transcription/local/manifest.rs, crates/voxis-core/src/transcription/local/catalog.json, crates/voxis-core/src/transcription/mod.rs
**Steps:**
1. В `transcription/mod.rs` добавить `#[cfg(feature = "local-asr")] pub mod local;`.
2. `local/manifest.rs`: `LocalModelManifest` (+ `ModelFile`, `RuntimeConfig`), сериализация
   serde, валидация по PLAN §4.5 (schema==1, engine=="sherpa-onnx", architecture ∈
   {"nemo_transducer","whisper"}, `id` `^[a-z0-9][a-z0-9._-]{0,63}$` и не `.`/`..`,
   относительные пути без `..`/корней, sha256 64 hex, size>0, url https (в import может
   отсутствовать), config.* покрыт files[], languages непусты, runtime: num_threads>0
   default 4, provider=="cpu", feature_dim default 80, sample_rate default 16000).
   `LocalModelManifest::parse(&str) -> Result<Self, ManifestError>`.
3. Скопировать `research/local-asr/catalog.json` в `local/catalog.json`; функция
   `catalog() -> Vec<LocalModelManifest>` через `include_str!` + валидация.
4. Тесты (PLAN §5 строка 2) — сначала падающие.
**Acceptance:** все тесты manifest проходят; каталог парсится и обе записи валидны.
**Verify:** `cargo test -p voxis-core --features local-asr manifest`

---

### Task 3: store.rs + тесты
**Depends:** Task 2
**Files:** crates/voxis-core/src/transcription/local/store.rs, crates/voxis-core/src/transcription/local/mod.rs
**Steps:**
1. `store.rs` по PLAN §4.9/§4.2: `ModelStore { dir: PathBuf }`, `ModelStatus`
   (NotInstalled/Installed/Broken{reason}), `list()` (каталог + папки на диске),
   `install(id)` через `reqwest` (редиректы, `.tmp` → sha256 → atomic rename; sha mismatch
   и обрыв → чистка `.tmp`; precheck места; прогресс-колбэк), `install_cancel(id)` (флаг),
   `import_folder(path)` (авто-детект двух раскладок, слаг-id из имени папки, коллизия с
   каталогом/установленной → отказ, расчёт sha/size, запись manifest.json),
   `import_url(url)` (https-only), `remove(id)` + `unload_if`-хук (трейт/callback),
   `list` для catalog.json проверяет 40-hex commit в url.
2. Тесты (PLAN §5 строка 3) на mockito/tempfile, сначала падающие.
**Acceptance:** тесты store зелёные.
**Verify:** `cargo test -p voxis-core --features local-asr store`

---

### Task 4: audio.rs + тесты
**Depends:** Task 1
**Files:** crates/voxis-core/src/transcription/local/audio.rs, crates/voxis-core/src/transcription/local/mod.rs
**Steps:**
1. `audio.rs` по PLAN §4.4: WAV-байты → f32 mono 16k; PCM 8/16/24/32-bit и float32;
   stereo→mono; ресемпл через `rubato` (16k passthrough; 44.1k→16k; 8k→16k);
   пустой/короткий буфер → пустой PCM без паники.
2. Тесты (PLAN §5 строка 4) на сгенерированных в тесте WAV (синус), сначала падающие.
**Acceptance:** тесты audio зелёные.
**Verify:** `cargo test -p voxis-core --features local-asr audio`

---

### Task 5: engines (trait + registry + sherpa) + тесты
**Depends:** Task 2
**Files:** crates/voxis-core/src/transcription/local/engines/mod.rs, crates/voxis-core/src/transcription/local/engines/sherpa.rs, crates/voxis-core/src/transcription/local/mod.rs
**Steps:**
1. `engines/mod.rs`: trait `LocalAsrEngine` (Send+Sync), `EngineError`, `EngineRegistry`
   с `builtin()` ("nemo_transducer"/"whisper" → `sherpa::load`), `load(&self, m, dir)`,
   тестовый конструктор `with(...)`; `Builder = Arc<dyn Fn...>`.
2. `engines/sherpa.rs`: чистая `build_config(manifest, dir) -> OfflineRecognizerConfig`
   (nemo_transducer: encoder/decoder/joiner/tokens; whisper: encoder/decoder/tokens +
   task=translate при opts.translate; feat_config.feature_dim/sample_rate из runtime;
   num_threads; provider cpu) + `load`, реализующая `LocalAsrEngine::transcribe`
   (pcm 16k → sherpa recognize → text); ошибки в `EngineError`.
3. Тесты (PLAN §5 строка 5) — build_config без ONNX, неизвестная архитектура,
   отсутствующий файл, translate-mapping, num_threads, фейковый registry.
**Acceptance:** тесты engines зелёные.
**Verify:** `cargo test -p voxis-core --features local-asr engines`

---

### Task 6: host.rs + тесты
**Depends:** Task 3, Task 5
**Files:** crates/voxis-core/src/transcription/local/host.rs, crates/voxis-core/src/transcription/local/mod.rs
**Steps:**
1. `host.rs` по PLAN §4.6: `LocalModelHost` (models_dir, EngineRegistry, `Mutex<Option<Loaded>>`);
   `transcribe(pcm, opts)` — lazy load, клон `Arc<dyn LocalAsrEngine>`, отпустить mutex,
   `tokio::task::spawn_blocking`, `tokio::time::timeout(LOCAL_INFER_TIMEOUT=5мин)`;
   `unload_if(id)`; `set_active`/смена id; ошибки `ModelNotInstalled`/`Engine`;
   `LOCAL_MAX_AUDIO_SECS = 1800`.
2. Тесты (PLAN §5 строка 6) с фейковым движком через `EngineRegistry::with`:
   lazy-load 1 раз, смена id, switch-during-flight, ошибка load, вызов не на tokio
   worker-потоке, timeout (tokio::time::pause), unload_if, busy-ошибка удаления при
   held Arc.
**Acceptance:** тесты host зелёные.
**Verify:** `cargo test -p voxis-core --features local-asr host`

---

### Task 7: провайдер, ошибки, гейты пайплайна
**Depends:** Task 3, Task 4, Task 6
**Files:** crates/voxis-core/src/transcription/mod.rs, crates/voxis-core/src/transcription/cloud.rs, crates/voxis-core/src/transcription/local/mod.rs, crates/voxis-core/src/transcription/local/provider.rs, crates/voxis-core/src/config/consts.rs, src-tauri/src/orchestrator/transcription/client.rs, src-tauri/src/orchestrator/transcription/config.rs, src-tauri/src/orchestrator/transcription/pipeline.rs, src-tauri/src/commands/failed.rs, src-tauri/src/lib.rs
**Steps:** по PLAN §4.3/§4.6/§4.7/§4.8: `TranscriptionError` `#[non_exhaustive]` + варианты
local; `TranscriptionProvider` trait + `TranscribeOptions`/`Capabilities`; перенос
HTTP-клиента в `cloud.rs` + `CloudProvider`; `LocalProvider`; `resolve_provider(config,
local)`; `DEFAULT_LOCAL_BACKEND = "gigaam-v4-rnnt-int8"`; `run_transcription(..., local)`
+ 2 call site + managed state `LocalModelHost` + retry_inner; provider-aware
`validate_config` и 25МБ-гейт; `LOCAL_MAX_AUDIO_SECS`; метка `local:<id>` в
`save_failed_audio`; тесты PLAN §5 строка 7 (включая обновление существующих).
**Acceptance:** `cargo test -p voxis-core --features local-asr` и `cargo test -p voice`
(модульные) зелёные; `cargo check -p voxis-core` без фичи зелёный.
**Verify:** `cargo test -p voxis-core --features local-asr` и `cargo test -p voice --lib`

---

### Task 8: конфиг — тесты дефолтов и legacy
**Depends:** Task 7
**Files:** crates/voxis-core/src/config/mod.rs, crates/voxis-core/src/storage/config_sqlite.rs
**Steps:** тесты на дефолт `local_backend == "gigaam-v4-rnnt-int8"`, на legacy-конфиг
(`active_provider="local"`, `local_backend="faster-whisper"`) → загрузка + 
`ModelNotInstalled`-путь, round-trip существующих полей (без правок схемы).
**Acceptance:** тесты конфига зелёные.
**Verify:** `cargo test -p voxis-core config`

---

### Task 9: Tauri-команды и UI настроек
**Depends:** Task 7
**Files:** src-tauri/src/commands/local_models.rs, src-tauri/src/commands/mod.rs, src-tauri/src/lib.rs, src/lib/commands.ts, src/bindings.ts, src/components/settings/LocalModelsPanel.tsx, src/components/settings/__tests__/LocalModelsPanel.test.tsx, src/pages/SettingsPage.tsx, src/pages/settingsRenderers.tsx, src/lib/settingsRegistry.ts, src/i18n/locales/en.json, src/i18n/locales/ru.json, src/test/mocks/tauri.ts
**Steps:** команды `local_models_list`, `local_model_install`, `local_model_install_cancel`,
`local_model_import`, `local_model_remove`, `local_model_set_active` (регистрация в lib.rs);
событие прогресса; типы в commands.ts/bindings.ts; LocalModelsPanel (список, статусы,
Download/прогресс/Cancel/Select/Delete/Import, ошибки по типам, гашение translate/языков);
регистрация панели на SettingsPage; строки i18n en/ru; vitest-тесты (mockInvoke) по
PLAN §5 строка 9.
**Acceptance:** `bunx vitest run src/components/settings/__tests__/LocalModelsPanel.test.tsx`
зелёный; `cargo check -p voice` зелёный.
**Verify:** `bunx vitest run src/components/settings` и `cargo check -p voice`

---

### Task 10: golden e2e (gated)
**Depends:** Task 7
**Files:** crates/voxis-core/tests/local_asr_golden.rs
**Steps:** gated-тест (`#[ignore]` + env `VOXIS_LOCAL_MODEL_DIR`): если модели есть —
GigaAM и Whisper транскрибируют TTS-wav из `/Users/ish/work/gigaam-eval/audio/tts/01.wav`
в «Привет, это тест диктовки на русском языке.» (нормализованно); замер RTF.
**Acceptance:** `cargo test -p voxis-core --features local-asr --test local_asr_golden`
компилируется и (без моделей) проходит как ignored; при наличии моделей — прогон вручную
не обязателен в CI.
**Verify:** `cargo test -p voxis-core --features local-asr --test local_asr_golden`

---

### Task 11: документация и финальная проверка
**Depends:** Task 9, Task 10
**Files:** docs/LOCAL_MODELS.md, docs/SELF_HOSTED_TRANSCRIPTION.md, research/local-asr/ROUNDS.md
**Steps:** `docs/LOCAL_MODELS.md` (спека манифеста, каталог, импорт BYO, ограничения:
sha=целостность, feature_dim, нет resume, Apache-2.0 notice sherpa-onnx, лицензия
Whisper upstream, MSRV); правка `docs/SELF_HOSTED_TRANSCRIPTION.md` (новый локальный
путь); краткая запись в ROUNDS.md о fact-check `feature_dim=64`, `id`-валидации.
**Acceptance:** документы созданы/обновлены, ссылки корректны.
**Verify:** `test -s docs/LOCAL_MODELS.md`
