# План: локальные ASR-модели в Voxis (in-process, generic, пользовательские модели)

Область: `voxis` (Tauri v2 + React + Rust), десктоп macOS / Windows / Linux.
Цель: пользователь выбирает локальную модель распознавания речи из каталога или
подключает свою; всё работает внутри процесса Voxis, без отдельного сервиса и без
Python. Требования: SOLID, DRY, KISS, TDD.

Это сознательный пересмотр решения из `docs/SELF_HOSTED_TRANSCRIPTION.md` («не добавлять
встроенный движок, расширяться через `api_url_override`»). Причина пересмотра: GigaAM-v4
на шумной русской речи кратно лучше Whisper (см. §2), а внешний сервер (speaches+Docker)
неприемлем как UX для диктовки. Цена: нативная линковка sherpa-onnx по платформам,
сетевой build.rs. Документ `docs/SELF_HOSTED_TRANSCRIPTION.md` обновляется вместе с кодом.

**Статус и продолжение:**
- Базовый план выполнен (G0, G0b, шаги 1–11) — `TASKS.md`, лог ревью `ROUNDS.md`.
- UI-доводка (прогресс/отмена/verify/удаление/folder picker) — `TASKS-UI.md` (U1–U4, P1, P2).
- Открытые хвосты и их исправление — `PLAN-REMAINING.md` (R0–R10).

---

## 1. Контекст сегодняшнего кода

- Транскрипция — HTTP-клиент к OpenAI-совместимому `POST /audio/transcriptions`:
  `crates/voxis-core/src/transcription/mod.rs` (`TranscriptionClient`), лимит 25 МБ,
  таймаут 30 с, `api_key` обязателен (`NoApiKey` при пустом).
- Вызов: `src-tauri/src/orchestrator/transcription/client.rs::run_transcription(config, audio_data)`
  — выбирает URL по `config.api_url_override`, иначе Groq. Функция вызывается на каждую
  запись (`pipeline.rs:81`, `commands/failed.rs:48`) и сейчас stateless.
- До входа в `run_transcription` стоят два гейта в `orchestrator/transcription/pipeline.rs`:
  - 25-МБ лимит (`exceeds_size_limit`, строки ~50–67) — до выбора провайдера;
  - `validate_config(&config)` (`orchestrator/transcription/config.rs:4-8`) — требует
    непустой `api_key`.
  Оба должны стать провайдер-зависимыми (§4.8).
- Конфиг: `crates/voxis-core/src/config/mod.rs` (`AppConfig`). В нём **уже есть** поле
  «cloud vs local»: `active_provider` (default `"groq"`, doc в `profile/mod.rs:108`
  называет его desktop-переключателем cloud-vs-local-whisper), `cloud_provider`
  (default `"groq"`), `local_backend` (default `"mlx"`). В `config_sqlite.rs`,
  `config_ini.rs`, `src/lib/commands.ts`, `src/bindings.ts`, тестовых моках они
  присутствуют, но в рантайме транскрипции не используются. Новых полей в `AppConfig`
  не добавляем — переиспользуем эти три (§4.7).
- `AppConfig` защищён compile-time тестом `every_app_config_field_round_trips_through_sqlite`
  (`config_sqlite.rs:1382-1430`, деструктуризация без `..`), поэтому любое новое поле =
  правки в 5+ местах. Переиспользование существующих полей = 0 правок схемы.
- В проекте уже есть ONNX Runtime: `vad-rs = 0.1.6` (git) → `ort = "=2.0.0-rc.12"`
  (default features: prebuilt ONNX Runtime, download-binaries) для Silero VAD
  (`resources/silero_vad_v4.onnx` в `bundle.resources`).
- Аудио: рекордер даунсэмплит до 16 кГц (`TRANSCRIPTION_SAMPLE_RATE`), в `run_transcription`
  приходят WAV-байты (`Vec<u8>`). `hound` уже в `voxis-core`; ресемплера в зависимостях
  нет (см. §4.4 audio.rs).
- `voxis-core/Cargo.toml` заявляет себя как «buildable for iOS with no Tauri/desktop deps»;
  desktop-only зависимости там оформляются optional-фичами (пример — `rdev`).
- Windows-сборка в проекте идёт не через `tauri.conf.json bundle.targets` (`["app","dmg","deb","rpm"]`),
  а через `Dockerfile.windows-gui` (`cargo-xwin`/`lld-link` + NSIS-скрипт; в нём уже
  есть обходной путь под case-sensitivity бага `cargo-xwin` для `DirectML.lib`/`PathCch.lib`,
  вызванного зависимостью `ort`).
- `docs/SELF_HOSTED_TRANSCRIPTION.md` описывает контракт `api_url_override`. Он остаётся
  рабочим и не ломается; локальный движок — новый, второй путь.
- Очередь транскрипции (`orchestrator/dispatch.rs`) — один последовательный воркер:
  две транскрипции одновременно не выполняются. Единственная реальная гонка — переключение
  активной модели из UI во время одной in-flight транскрипции (§4.6).
- MSRV: `voxis-core` заявляет `rust-version = "1.77.2"`; `sherpa-onnx-sys` тянет build-dep
  `zip 9` (требует rustc ≥ 1.88), `rubato` — проверить. Фича `local-asr` поднимает
  эффективный MSRV desktop-сборки; сборка `voxis-core` без фичи (включая iOS) остаётся на
  1.77.2. Комментарий в `Cargo.toml` обновляется, в CI — гейт `cargo +1.77.2 check -p
  voxis-core` (без фичи).

## 2. Замеры GigaAM-v4 (обоснование каталога)

Локальный прогон PyTorch-версии `ai-sage/GigaAM-v4` (RNN-T, bf16, MPS, M5 Max) против
Whisper large-v3-turbo (Groq API) на 25 русских TTS-фразах (Milena) и белом шуме:

| Условие | GigaAM-v4 | Whisper turbo |
|---|---:|---:|
| Чистая речь (WER) | 4.9% (все — формат чисел) | 4.8% |
| SNR 10 дБ | 5.7% | 9.9% |
| SNR 5 дБ | 6.1% | 18.2% |
| SNR 0 дБ | 10.3% | 35.3% |

Скорость GigaAM-v4: RTF 0.033–0.059, ~0.12 с на фразу 3–4.5 с, загрузка 1.3 с,
пик RSS 1.8 ГБ (torch), веса 469 МБ bf16.

**Оговорка:** эти числа получены на bf16/MPS-чекпоинте, а поставляться будет int8-ONNX
(sherpa-onnx, CPU). Поэтому до начала UI-работ (шаг G0 в §5) WER/SNR-таблица повторяется
на реальном int8-артефакте через sherpa-onnx, и результат — go/no-go для выбора GigaAM
дефолтом. Если int8 деградирует на шуме существенно — пересматриваем (fp32-экспорт или
другой дефолт).

## 3. Каталог моделей (2 записи)

| id | architecture | файлы (HF: csukuangfj/…) | размер | лицензия | языки |
|---|---|---|---:|---|---|
| `gigaam-v4-rnnt-int8` | `nemo_transducer` | `sherpa-onnx-nemo-transducer-punct-giga-am-v4-ru-en-2026-11-28` (rev `963201ca…`): encoder.int8.onnx 240 077 125 Б, decoder.onnx 4 600 143 Б, joiner.onnx 2 712 927 Б, tokens.txt 9 982 Б | 247 МБ | MIT | ru, en |
| `whisper-large-v3-turbo-int8` | `whisper` | `sherpa-onnx-whisper-turbo` (rev `2ca6ff69…`): turbo-encoder.int8.onnx 674 716 297 Б, turbo-decoder.int8.onnx 361 080 764 Б, turbo-tokens.txt 816 730 Б | 1.04 ГБ | MIT | 99 (вкл. ru, en) |

- Export GigaAM-v4 в sherpa-onnx — PR #4344 (автор Freaction, мейнтейнер csukuangfj
  хостит экспорт на HF); шрифт-раскладка и размеры файлов проверены через HF API.
- Скачивание без токена: HF `resolve/<commit>/<file>` отдаёт 302→CDN→200 анонимно;
  `sha256` + `size` в манифесте и 40-hex commit в URL фиксируют содержимое.
- Лицензия `whisper-large-v3-turbo-int8` — upstream `openai/whisper` MIT (HF-репозиторий
  csukuangfj — перехост без LICENSE/README, это отмечается в `docs/LOCAL_MODELS.md`).
- Реальные `sha256` всех файлов каталога вычисляются на шаге G0b (после скачивания) и
  вписываются в `catalog.json` — плейсхолдер `<64 hex>` не должен попасть в код.
- Qwen3-ASR в каталог не входит. Parakeet TDT 0.6B v3 может быть добавлен позже как
  ещё одна запись каталога (та же architecture `nemo_transducer`).
- `sherpa-onnx`/`sherpa-onnx-sys` — Apache-2.0: в `docs/LOCAL_MODELS.md` (и NOTICE-раздел
  дистрибутива) добавляется атрибуция.

## 4. Архитектура

### 4.1 Движок и линковка

- Встраиваемый рантайм: Rust-крейт `sherpa-onnx` 2.0.4 (static; `sherpa-onnx-sys` тянет
  prebuilt-архивы из GitHub Releases анонимно). Покрывает `nemo_transducer` и `whisper`.
- **Два ONNX Runtime в одном бинаре.** `ort` (через `vad-rs`) и `sherpa-onnx-sys` (static)
  оба линкуют нативную библиотеку с именем `onnxruntime` из разных сборок — риск
  дублирования символов/тихой подмены. Это проверяется спайком **G0** (реальная линковка
  бинаря `voice` + прогон VAD и sherpa-транскрипции) до любых работ. `cargo check` на
  `voxis-core` линковку не проверяет.
  - План A: `sherpa-onnx` static — если фаза G0 линкуется и оба пути работают.
  - План B: `sherpa-onnx` feature `shared` (dylib, `copy_unix_runtime_libs` кладёт
    рантайм-либы рядом) + бандл доп. файлов; проверить на macOS/Windows/Linux; на macOS
    дополнительные dylib'ы входят в подпись/нотаризацию бандла.
  - Windows: `sherpa-onnx-sys` static-архив собран с MSVC `/MT` (static CRT), Rust — `/MD`;
    в G0 на Windows обязателен не только успешный линк под `cargo-xwin`/`lld-link`, но и
    smoke-транскрипция (риск кросс-CRT).
  - План C (если оба варианта конфликтуют): вынести sherpa в отдельный crate-модуль,
    собираемый только для desktop-фичи, и/или заменить VAD `ort`-путь на тот же
    onnxruntime-sys, что у sherpa. Выбор фиксируется в `docs/LOCAL_MODELS.md`.
- Feature-gating: модуль `transcription::local` живёт в `voxis-core` под optional-фичей
  `local-asr` (dep: `sherpa-onnx`, `rubato`; `reqwest`/`hound`/`sha2` уже в `voxis-core`). `voice` (src-tauri) включает
  `local-asr`; iOS-сборка `voxis-core` без фичи остаётся чистой (проверка — тест-джоба).

### 4.2 Дерево модулей

```
crates/voxis-core/src/transcription/
  mod.rs                 TranscriptionProvider trait, Capabilities, TranscribeOptions, TranscriptionError
  cloud.rs               нынешний HTTP-клиент (перенос кода без смены поведения)
  local/                 (всё под cfg(feature = "local-asr"))
    mod.rs               LocalProvider: impl TranscriptionProvider
    manifest.rs          LocalModelManifest + валидация
    store.rs             ModelStore: каталог (include_str! catalog.json), list,
                         install (download+sha), import (папка: авто-манифест; URL: манифест+sha),
                         remove (с выгрузкой активной модели), статусы
    audio.rs             wav → f32 16k mono + ресемпл
    host.rs              LocalModelHost: долгоживущий владелец сессий движка
    engines/
      mod.rs             trait LocalAsrEngine + EngineRegistry (передаётся явно, не глобал)
      sherpa.rs          манифест → конфиг OfflineRecognizer (nemo_transducer | whisper)
    catalog.json         встроенный каталог (данные)
```

Зависимости: `sherpa-onnx` (optional, под фичей), `rubato` (ресемплер, под фичей);
`reqwest`, `hound`, `sha2` уже в `voxis-core` (sha2 — с profile-крипто).

### 4.3 Контракты

```rust
// transcription/mod.rs
#[non_exhaustive]
#[derive(Debug, Error)]
pub enum TranscriptionError {
    #[error("API key not configured")]              NoApiKey,
    #[error("HTTP error: {0}")]                     HttpError(String),
    #[error("API error: {0}")]                      ApiError(String),
    #[error("Invalid response: {0}")]               ParseError(String),
    #[error("Audio too large: {0} bytes exceeds 25MB limit. Record shorter segments.")] AudioTooLarge(usize),
    #[error("Local model not installed: {0}")]      ModelNotInstalled(String),
    #[error("Local engine error: {0}")]             Engine(String),
}

#[async_trait]
pub trait TranscriptionProvider: Send + Sync {
    async fn transcribe(&self, wav: &[u8], opts: &TranscribeOptions)
        -> Result<TranscriptionResult, TranscriptionError>;
    fn capabilities(&self) -> Capabilities;
}
pub struct TranscribeOptions { pub language: Option<String>, pub translate: bool }
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Capabilities { pub languages: Vec<String>, pub translate: bool }

// transcription/local/engines/mod.rs
pub trait LocalAsrEngine: Send + Sync {
    fn transcribe(&self, pcm16k: &[f32], opts: &TranscribeOptions)
        -> Result<TranscriptionResult, EngineError>;
    fn capabilities(&self) -> Capabilities;
}
pub type Builder = Arc<dyn Fn(&LocalModelManifest, &Path) -> Result<Box<dyn LocalAsrEngine>, EngineError>
                           + Send + Sync>;
pub struct EngineRegistry { builders: HashMap<String, Builder> }
impl EngineRegistry {
    pub fn builtin() -> Self;                    // "nemo_transducer" → sherpa::load, "whisper" → sherpa::load
    #[cfg(test)] pub fn with(...) -> Self;       // тестовые фейки с состоянием (счётчик load)
    pub fn load(&self, m: &LocalModelManifest, dir: &Path) -> Result<Box<dyn LocalAsrEngine>, EngineError>;
}
```
- `LocalAsrEngine::capabilities()` не содержит `streaming` — стриминг вне рамок (§8).
- Ошибки: `EngineError` — внутренний (`Io`, `InvalidManifest`, `UnsupportedArchitecture`,
  `Load`, `Infer`), конвертируется в `TranscriptionError::Engine(String)` на границе
  провайдера; отсутствующая модель → `TranscriptionError::ModelNotInstalled(id)`.
  Существующий `TranscriptionError` становится `#[non_exhaustive]`, тест `test_error_display`
  обновляется.

### 4.4 `audio.rs`

- WAV (hound) → f32 моно: 8/16/24/32-bit PCM и float WAV; stereo→mono; sample rate ≠ 16k →
  ресемпл до 16k. Выбор ресемплера: `rubato` (полифазный, без алиасинга при децимации)
  в `voxis-core`; тест на 44.1k и 8k синусе (частота сохраняется).
- В приложении аудио уже 16k моно — ресемпл только для импортированных/тестовых файлов
  и как защита от регрессий.

### 4.5 Манифест модели (`manifest.json`)

```json
{
  "schema": 1,
  "id": "gigaam-v4-rnnt-int8",
  "name": "GigaAM-v4 RNN-T (RU/EN, int8)",
  "version": "2026-11-28",
  "license": "MIT",
  "engine": "sherpa-onnx",
  "architecture": "nemo_transducer",
  "languages": ["ru", "en"],
  "capabilities": { "translate": false },
  "files": [
    { "path": "encoder.int8.onnx", "size": 240077125, "sha256": "<64 hex>",
      "url": "https://huggingface.co/csukuangfj/sherpa-onnx-nemo-transducer-punct-giga-am-v4-ru-en-2026-11-28/resolve/963201ca6ea635f0c37efa8b1d1ab62f9b47cdb1/encoder.int8.onnx" },
    { "path": "decoder.onnx", "size": 4600143, "sha256": "<64 hex>", "url": "…" },
    { "path": "joiner.onnx",  "size": 2712927, "sha256": "<64 hex>", "url": "…" },
    { "path": "tokens.txt",   "size": 9982,    "sha256": "<64 hex>", "url": "…" }
  ],
  "config": { "encoder": "encoder.int8.onnx", "decoder": "decoder.onnx",
              "joiner": "joiner.onnx", "tokens": "tokens.txt" },
  "runtime": { "num_threads": 4, "feature_dim": 64 }
}
```

Правила валидации:
- `schema == 1`; `engine == "sherpa-onnx"`; `architecture` ∈ `EngineRegistry::builtin()`.
- `id` — `^[a-z0-9][a-z0-9._-]{0,63}$`, не `.`/`..` (используется как имя каталога —
  для BYO URL/папки это недоверенный вход, path-escape запрещён);
- все `path`, `config.*`, `runtime.*`-пути — относительные, без `..` и абсолютных корней;
- `sha256` — 64 hex; `size > 0`; `url` — `https://` (для `import` из папки `url` может
  отсутствовать — файлы уже на диске, sha сверяется с ними);
- **каждый** путь из `config.*` обязан присутствовать в `files[]` (и наоборот: `files[]`
  может быть шире конфига);
- `runtime`: опциональный объект (`num_threads` > 0, default 4; `provider` только `"cpu"`
  в этой итерации; `feature_dim` default 80 — **у GigaAM-v4 обязательно 64** (мел-бины
  энкодера фиксированы, PR #4344); `sample_rate` default 16000, `decoding_method` default
  — прокидываются в конфиг sherpa). Известное ограничение BYO: модель с feature_dim ≠ 80
  требует ручного `runtime.feature_dim` в манифесте (ошибка shape от onnxruntime
  пробрасывается пользователю как есть + подсказка в docs);
- `languages` непустой список; `capabilities.translate` → в sherpa whisper `task=translate`.

Раскладка на диске: `<app data>/models/<id>/manifest.json` + файлы. `Store` строит список
из папок `<app data>/models/*` (манифесты на диске — это вход пользователя, доверяем
только как «целостность», не аутентичность; все URL — только https, тело — из manifest).
`catalog.json` — массив манифестов той же схемы, встроен `include_str!`; для записей
каталога тест проверяет, что `url` содержит 40-hex commit.

### 4.6 `LocalModelHost` и жизненный цикл (ключевое)

- `LocalModelHost` — долгоживущий синглтон: создаётся один раз при старте приложения
  (`src-tauri` setup, `app.manage(LocalModels)` — как остальные state-структуры проекта),
  владеет `models_dir`, `EngineRegistry` и `Mutex<Option<Loaded>>`, где
  `Loaded { id: String, engine: Arc<dyn LocalAsrEngine> }`.
- `run_transcription` получает ссылку на host (сигнатура меняется):
  ```rust
  pub async fn run_transcription(
      config: &AppConfig,
      audio_data: Vec<u8>,
      local: Option<&Arc<LocalModelHost>>,   // None в тестах/CLI без локального движка
  ) -> Result<TranscriptionResult, String>
  ```
  call sites: `pipeline.rs` (ctx получает `Arc<LocalModelHost>` из managed state),
  `commands/failed.rs:48`. Никакой сборки host внутри `resolve_provider` — только
  `resolve_provider(config, local) -> Arc<dyn TranscriptionProvider>`.
- `LocalProvider::transcribe`: декодирует WAV в PCM, зовёт `host.transcribe(pcm, opts)`.
- `host.transcribe`: под mutex — взять `Loaded` (если id совпадает) или создать/загрузить
  новую модель; **склонировать `Arc<dyn LocalAsrEngine>` и отпустить mutex**; затем
  `tokio::task::spawn_blocking(move || engine.transcribe(&pcm, &opts))` с
  `tokio::time::timeout(LOCAL_INFER_TIMEOUT = 5 мин)` вокруг join. In-flight запрос
  держит свой `Arc` — смена активной модели его не ломает; следующий вызов видит новый id.
- `host.unload_if(id)` вызывается и перед `remove`, и перед `install`/переустановкой
  существующей модели (Windows: файлы открыты ONNX-сессией); `remove` активной модели
  дополнительно переключает `active_provider = "groq"` (cloud) — документировано, тест.
  Ограничение: `unload_if` снимает только слот; если in-flight задача ещё держит
  `Arc<dyn LocalAsrEngine>`, удаление на Windows может не пройти — вернуть ошибку
  «модель используется, повторите после записи» (UI показывает), тест на этот путь.
- `spawn_blocking` не отменяем: после `LOCAL_INFER_TIMEOUT` задача-ошибка возвращается
  пользователю, а поток с `Arc` доживает инференс (документировано, не утечка).
- Сигнатуры retry-пути: `commands/failed.rs::retry_inner(paths, id, config, local)` —
  `local: Option<&Arc<LocalModelHost>>` пробрасывается из команды `retry_transcription`
  (managed state), тест «повтор failed-*локальной* транскрипции» входит в шаг 7.

### 4.7 Конфиг (переиспользуем существующие поля)

Новых полей нет. Семантика:
```
active_provider = "groq" | "openai" | "local"   # default "groq" (как сейчас)
cloud_provider  = "groq" | "openai"             # как сейчас
local_backend   = "<id локальной модели>"       # default-константа "gigaam-v4-rnnt-int8"
```
- `DEFAULT_LOCAL_BACKEND` меняется на явную константу `"gigaam-v4-rnnt-int8"` (не
  «первая запись каталога»). Старые значения (`"mlx"`, `"faster-whisper"`, `"whisper_cpp"`)
  остаются в существующих конфигах → `resolve_provider` при `active_provider == "local"`
  возвращает `ModelNotInstalled(<id>)` с подсказкой выбрать/установить модель; UI
  показывает это в настройках.
- `active_provider == "local"` → `LocalProvider` с `local_backend` как `model_id`;
  иначе — `CloudProvider` (поведение идентично сегодняшнему).
- `profile/mod.rs`: без изменений (`active_provider`/`local_backend` уже desktop-only,
  `cloud_provider` уже синкается).

### 4.8 Провайдер-зависимые гейты в пайплайне

- `validate_config(config)`: при `active_provider == "local"` не требовать `api_key`;
  при cloud — как сейчас. Тесты на обе ветки.
- 25-МБ гейт в `pipeline.rs`: применять только для cloud (`active_provider != "local"`).
  Для local — без лимита (или потолок `max_recording_ms` уже ограничивает запись).
  Сообщение про 25 МБ остаётся только в cloud-ветке. Тесты на обе ветки.
- `resolve_provider(config, local)` — единственная точка ветвления. Второй
  `crate::config::validate_config` (Vec-of-errors, используется `commands/config.rs` и
  `profile`) не трогаем — меняется только orchestrator-версия.
- Локальный PCM: байтовый потолок `LOCAL_MAX_AUDIO_SECS = 1800` (30 мин, ~115 МБ f32 в
  памяти) — сверх него ошибка до декодирования/инференса; запись и так ограничена
  `max_recording_ms`, потолок страхует retry/импорт.
- `save_failed_audio` для local-ошибок пишет метку провайдера `local:<id>` вместо
  `config.cloud_provider`.
- `language`: `"auto"` → `None`; `"ru"`/`"en"` → подсказка (для GigaAM ru/en).
  Если `config.language` не входит в `capabilities.languages` активной модели — опция
  игнорируется (best-effort), UI гасит недоступные языки.
- `translate_to_english`: поддержан только при `capabilities.translate` (whisper);
  для `nemo_transducer` игнорируется, UI гасит.

### 4.9 Импорт своей модели (BYO)

- `local_model_import(path)`: папка без `manifest.json` → авто-детект раскладки:
  - `encoder*.onnx` + `decoder*.onnx` + `joiner*.onnx` + `tokens.txt` → `nemo_transducer`
  - `*encoder*.onnx` + `*decoder*.onnx` + `*tokens*.txt` → `whisper`
  → считает `size`/`sha256` всех файлов, пишет `manifest.json` в папку, копирует/регистрирует
  в `<app data>/models/<id>/`; неизвестная раскладка → ошибка «неизвестная архитектура»
  с описанием ожидаемых файлов (показывается в UI).
- `local_model_import(url)`: `https`-URL на `manifest.json` → скачать манифест, затем
  файлы по `files[].url` с проверкой sha256.
- `local_model_install(id)`: скачать файлы каталога в `<models>/<id>.tmp/` → sha256 →
  атомарный rename в `<models>/<id>/`; при ошибке `.tmp` удаляется; перед стартом —
  проверка свободного места на диске (>= суммарный size); прогресс-событие
  `local-model-progress {id, bytes, total}` (троттлинг ~10 Гц); отмена —
  `local_model_install_cancel(id)` (аборт + чистка).
- `local_model_remove(id)`: `host.unload_if(id)` → удалить папку → если модель была
  активной — `active_provider = "groq"`.
- `local_model_install(id)` для уже установленной модели: `host.unload_if(id)` → `.tmp/` →
  sha → rename.
- Резюма скачивания нет (247 МБ–1.04 ГБ): обрыв = чистка `.tmp` и повтор с нуля —
  осознанное ограничение v1 (Range-докачка — вне рамок).
- `id` при импорте папки без манифеста: слаг из имени папки (`[a-z0-9-]`, транслит/усечение
  до 64); коллизия с `id` каталога или уже установленной моделью → отказ с сообщением
  «id уже занят» (затенение каталога запрещено; переименуйте папку). Для manifest-URL `id`
  проверяется тем же правилом.

### 4.10 Tauri-команды и UI

- Команды: `local_models_list`, `local_model_install(id)`, `local_model_install_cancel(id)`,
  `local_model_import(path_or_url)`, `local_model_remove(id)`, `local_model_set_active(id)`.
- `local_models_list` → `Vec<LocalModelInfo>` (`id, name, size_bytes, license, languages,
  capabilities, status: NotInstalled | Installed | Broken{reason}, is_active, is_builtin`).
- Settings → Provider: переключатель Cloud / Local (`active_provider`);
  - cloud-панель — как сейчас (`cloud_provider`, `api_key`, `model`, `api_url_override`);
  - local-панель: список моделей (каталог + импортированные), размер, лицензия, статус,
    кнопки «Скачать» (с прогрессом и «Отмена»), «Выбрать», «Удалить», «Импортировать модель…»;
  - Translate/языки гасятся по `capabilities` активной модели.

## 5. TDD-план (тесты пишутся до реализации; red → green)

| # | Модуль | Тесты (сначала падающие) |
|---|---|---|
| G0 | линковка | спайк: реальный бинарь `voice` с `ort`+`sherpa-onnx` static на macOS, Linux, Windows (`cargo-xwin`/NSIS); в одном процессе **корректные** результаты VAD и sherpa-транскрипции (не только «не упало» — на Linux возможна тихая подстановка символов); Windows smoke-транскрипция (CRT `/MT` vs `/MD`); замер размера бинаря; проверить, что `OfflineRecognizer` sherpa `Send + Sync` (если только `Send` — движок держит `Mutex<Recognizer>` внутри, без изменения трейта). Fail → план B/C из §4.1 |
| G0b | качество + каталог | WER/SNR на 100 TTS/noise-файлах для int8-ONNX обеих моделей через sherpa (CPU, `feature_dim=64` у GigaAM); go/no-go для GigaAM дефолтом; RTF/RSS; вычислить и вписать реальные sha256/size каталога |
| 1 | build/iOS/MSRV | `cargo check -p voxis-core` без фичи `local-asr` (в т.ч. iOS-таргет) на rustc 1.77.2 — проходит; с фичей — линкуется в `voice`; Linux/Windows джобы (cargo-xwin/NSIS) собирают `voice` с фичей |
| 2 | `manifest.rs` | round-trip JSON; reject: schema != 1, неизвестный architecture, `../a`, абсолютный путь, sha не 64 hex, size 0, url не https, `config.*` не покрыт `files[]`, пустой languages; `id` = `../evil`, `a/b`, `..`, `""`, `UPPER`, длиннее 64 — reject; runtime-поле `num_threads=0` reject; import-манифест без url проходит |
| 3 | `store.rs` | install через mockito (200 + 302-редирект → CDN → 200, sha ok → Installed); sha mismatch → ошибка, `.tmp` удалён; 404; обрыв соединения → `.tmp` удалён; переустановка активной модели вызывает `unload_if`; id-escape (`../evil`, `a/b`) в manifest/URL/folder → отказ; import папки (авто-детект двух раскладок → Installed; слаг-id из имени папки; коллизия с каталогом/установленной → отказ; неизвестная раскладка → ошибка с перечнем ожидаемых файлов; битый sha → ошибка); import URL; remove (в т.ч. активной → `active_provider=="groq"`; при held Arc in-flight → ошибка «занята»); list статусы; catalog.json парсится, все записи валидны, sha не плейсхолдер, каждый `url` содержит 40-hex commit; нехватка места → ошибка до скачивания |
| 4 | `audio.rs` | 16k mono passthrough; stereo→mono; PCM 8/16/24-bit и float32; 44.1k→16k и 8k→16k синус (частота сохраняется); пустой/короткий буфер → пустой PCM без паники |
| 5 | `engines/` | `EngineRegistry::builtin().load(nemo_transducer)` и `.load(whisper)` строят конфиг с путями из `config` (чистая функция `build_config` без загрузки ONNX); неизвестная architecture → UnsupportedArchitecture; отсутствующий файл → ошибка с путём; whisper + translate → `task=translate` в конфиге sherpa; `runtime.num_threads` прокинут; тестовый реестр с фейком (счётчик load) |
| 6 | `host.rs` | фейковый `LocalAsrEngine` через тестовый `EngineRegistry`: lazy load ровно 1 раз на серию вызовов; смена id перезагружает; switch-during-flight (фейк сигналит «in transcribe», set_active, старый завершается, новый вызов на новом движке); ошибка load → `Engine(..)` без паники; вызов идёт НЕ на tokio worker-потоке (фейк проверяет `tokio::runtime::Handle::try_current()` / имя потока) — без wall-clock; timeout: фейк спит дольше → timeout-ошибка (с `tokio::time::pause()`); unload_if выгружает |
| 7 | `transcription/mod.rs` + `cloud.rs` + `client.rs` + `pipeline` + `failed.rs` | `resolve_provider`: `active_provider=="groq"` → cloud (как сейчас); `"local"` + установленная модель → local; `"local"` без модели / с legacy-значением `"mlx"` → `ModelNotInstalled` с id; local без `api_key` проходит `validate_config`; cloud с пустым `api_key` — нет; 25-МБ гейт: cloud → ошибка, local → пропуск (тесты обеих веток); `LOCAL_MAX_AUDIO_SECS` → отказ; capabilities из манифеста; существующие cloud-тесты (`TranscriptionClient`, `build_form_text_params`, `test_error_display`) обновлены/проходят; `translate_to_english` на whisper → task=translate, на nemo_transducer → игнор; local-ошибки доходят до `handle_transcription_error` с текстом про модель; retry_inner с local-host (failed-локальная перетранскрипция) — тест; `save_failed_audio` метка `local:<id>` |
| 8 | `config` | `active_provider`/`local_backend` round-trip как раньше; default `local_backend == "gigaam-v4-rnnt-int8"`; legacy-конфиг (`active_provider="local"`, `local_backend="faster-whisper"`) грузится и даёт `ModelNotInstalled`; `every_app_config_field_round_trips_through_sqlite` проходит без правок (полей не добавлено) |
| 9 | UI (vitest, mockInvoke) | Settings→Provider: переключение Cloud/Local; список моделей; Download → прогресс → Installed; Cancel; Delete (и сброс на cloud для активной); Select; Import: ошибки «неизвестная архитектура», «sha mismatch», «нет места» показывают конкретный текст; Translate/языки гасятся по capabilities; legacy `local_backend` → баннер «выберите модель» |
| 10 | golden e2e (`#[ignore]` / env `VOXIS_LOCAL_MODEL_DIR`, конвенция env-ов проекта) | TTS-фикстуры → точный текст для GigaAM и Whisper; WER на шуме (дубль G0b на финальной интеграции); замер RTF/RSS в отчёт |
| 11 | ручная приёмка | `bun run tauri dev`: хоткей → локальная транскрипция → вставка/клипборд; сборки dmg/deb/rpm + `Dockerfile.windows-gui` (проверить линковку sherpa под `cargo-xwin`/`lld-link`); `docs/LOCAL_MODELS.md` + обновлённый `docs/SELF_HOSTED_TRANSCRIPTION.md` |

## 6. Порядок работ и оценка

0. **G0 спайк линковки (3 платформы) + G0b замер int8-качества и sha каталога** — 1.5–2 дня (go/no-go гейт)
1. Каркас (feature `local-asr`), манифест, стор (шаги 1–3) — 2 дня
2. audio + движок + host (4–6) — 2 дня
3. провайдер + конфиг + пайплайн-гейты (7–8) — 1.5 дня
4. команды + UI (9) — 1.5–2 дня
5. golden e2e, замеры, сборки всех платформ, документация (10–11) — 1.5–2 дня

Итого: 9–11 дней (включая буфер на спайк линковки и BYO-импорт).

## 7. Риски и открытые вопросы

- **ONNX Runtime ×2** (см. §4.1) — решается спайком G0; при конфликте — план B (shared)
  или C (вынос/унификация). На Windows-сборке (`cargo-xwin`/`lld-link`) проверить
  отдельно: там уже был workaround под `ort`/`DirectML.lib`.
- **int8 vs bf16 качество** — G0b; если деградация на шуме > 2× относительно Whisper —
  пересмотр каталога (fp32-экспорт ~0.9 ГБ, другой дефолт).
- **Скорость Whisper large-v3-turbo int8 на CPU** — измерить в G0b; если RTF > 1,
  оставить в каталоге с пометкой «медленно на CPU».
- **Анонимные лимиты HF и GitHub Releases** (build.rs качает нативные архивы на каждой
  чистой сборке) — закреплённый commit в URL + sha256, ретраи с backoff; сборки CI уже
  требуют сеть.
- **Windows**: удаление загруженной модели (mmap) — `unload_if` перед удалением; имя
  файла/линковка sherpa в `cargo-xwin`.
- **Импорт своей модели** — целостность (sha256) проверяется, аутентичность нет; в
  `docs/LOCAL_MODELS.md` написано прямо.
- **iOS/мобильный плагин** локальные модели не получает (фича `local-asr` не включена;
  cloud без изменений).
- **Built-time анонимные загрузки**: `ort` (download-binaries), `sherpa-onnx-sys` (GitHub
  Releases) — на каждой чистой сборке, пин по версии крейта; офлайн-сборка требует
  прогретого кэша.
- **Удаление активной модели во время инференса** (Windows, held Arc) → ошибка «занята»;
  **нет Range-докачки** (обрыв = с нуля); **BYO feature_dim ≠ 80** — ручной параметр;
  **sha-проверка импорта = целостность, не аутентичность**.
- **`translate_to_english`** для `nemo_transducer` не поддерживается — гасится в UI.

## 8. Вне рамок

- Стриминг/частичные результаты, диаризация, автообновление моделей, зеркала HF,
  подпись манифестов ключами (кроме sha256), локальные LLM (пост-обработка),
  не-CPU execution providers (coreml/cuda/directml).
