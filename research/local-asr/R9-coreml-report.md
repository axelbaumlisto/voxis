# R9: CoreML execution provider — quick benchmark / verification

Дата: 2026-12-15
Статус: **проверено на M5 Max (macOS arm64)**. `runtime.provider = "coreml"`
принимается манифестом и кодом, но с поставляемыми prebuilt-библиотеками
`sherpa-onnx` **CoreML EP не активен**: sherpa-onnx внутри откатывается на CPU
и пишет в stderr `CoreML is for Apple only since onnxruntime>=1.15. Fallback to
cpu!`. Ускорения нет (RTF и RSS идентичны CPU). Дефолт остаётся `cpu`.

## 1. Окружение и модель

- Репозиторий: `0f9d867` (v0.2.2), feature `local-asr`.
- Машина: macOS 27.2.1 (Darwin arm64, Apple M5 Max), rustc 1.100.1
  (Homebrew), сборка тестов — debug-профиль (инференс идёт в prebuilt C++
  static-библиотеках sherpa-onnx; по R8 debug и release отличаются на ~1–2 мс).
- Модель: GigaAM-v4 RNN-T int8 из `/tmp/g0b-models` (raw-layout `gigaam/`:
  `encoder.int8.onnx`, `decoder.onnx`, `joiner.onnx`, `tokens.txt`).
  Тест стейджит временный models-root с symlink'ами и `manifest.json` из
  `local::catalog()`; `runtime.provider` переопределяется в стейдже
  (`num_threads=4`, `feature_dim=64`, `sample_rate=16000`), оригинальный
  `/tmp/g0b-models` не изменяется.
- Фикстура: `/Users/ish/work/gigaam-eval/audio/tts/01.wav`, 16 кГц mono,
  **3.101 с**, эталон «Привет, это тест диктовки на русском языке.»
  (нормализовано: `привет это тест диктовки на русском языке`).
- Сборка тестов: `cargo test -p voxis-core --features local-asr --test
  local_asr_coreml -- --ignored --nocapture` (warm-итераций: 5, берётся
  среднее и минимум).

## 2. Тест: `crates/voxis-core/tests/local_asr_coreml.rs`

Новый opt-in `#[ignore]`-тест (тот же env-контракт, что у
`local_asr_golden.rs`; файл компилируется только под
`all(feature = "local-asr", target_os = "macos")`):

1. **Прямой probe без фолбэка voxis.** Собирает `OfflineRecognizerConfig`
   вручную (как `sherpa::build_config_for`) с `provider = "coreml"`, вызывает
   `sherpa_onnx::OfflineRecognizer::create` + `decode`, перехватывая fd 2
   (C/C++ stderr sherpa-onnx/ORT) в temp-файл. Печатает `create_ok`,
   длительность create/decode, RTF, сырой текст и строку stderr с маркером
   фолбэка.
2. **Путь voxis-движка с `provider = "coreml"`** (через `LocalModelHost` +
   `EngineRegistry::builtin`, где сработал бы
   `create_with_provider_fallback`): cold/warm замеры, проверка
   нормализованного текста на эталон, RSS (`ps -o rss=`), пик RSS
   (`getrusage`), перехват C-stderr на cold-вызове.
3. **CPU-базлайн** тем же путём с `provider = "cpu"`.
4. Опциональный `VOXIS_R9_PROVIDER=coreml|cpu` запускает только один вариант
   в свежем процессе (изолированный пик RSS, без direct-probe).

Текст в обоих вариантах (и в direct-probe) совпадает с эталоном; тест
проходит и при фолбэке (проверяет текст и печатает диагностику фолбэка, а не
требует активного CoreML).

## 3. Результаты

### 3.1 Прямой probe CoreML EP

| Параметр | Значение |
|---|---|
| `OfflineRecognizer::create(provider="coreml")` | **Some (успех)**, 385.5 мс (включая загрузку модели) |
| Декод direct-probe | 102.3 мс, RTF **0.033** |
| Текст | `Привет, это тест диктовки на русском языке.` (эталон) |
| C stderr перехвачен | `…/sherpa-onnx/csrc/session.cc:GetSessionOptionsImpl:712 CoreML is for Apple only since onnxruntime>=1.15. Fallback to cpu!` |
| Реально исполнялся EP | **CPU** (sherpa-onnx откатился внутри до создания сессии ORT) |

### 3.2 Почему CoreML не активен (бинарные доказательства)

Prebuilt-архив, который скачивает `sherpa-onnx-sys` 2.0.4 для osx-arm64:
`target/sherpa-onnx-prebuilt/sherpa-onnx-v2.0.4-osx-arm64-static-lib/lib/`.

- `libonnxruntime.a` (~72 МБ): `nm -gU | grep
  OrtSessionOptionsAppendExecutionProvider_` находит `_CPU` (1 шт.) и **0**
  символов `_CoreML`; `ar t libonnxruntime.a | grep -i coreml` — **0**
  объектных файлов (есть только `apple_log_sink.mm.o`). В строках
  `CoreMLExecutionProvider` встречается лишь как имя провайдера в реестре,
  фабрики/EP нет.
- `libsherpa-onnx-core.a` содержит строку
  `CoreML is for Apple only since onnxruntime>=1.15. Fallback to cpu!` —
  ветку сборки sherpa-onnx **без** `SHERPA_ONNX_ENABLE_COREML`; в
  `GetSessionOptionsImpl` провайдер `coreml` подменяется на `cpu` до создания
  ORT-сессии.

Следствия:

- `OfflineRecognizer::create` с `"coreml"` **не падает** — возвращает рабочий
  CPU-рекогнайзер. Поэтому внешний Rust-фолбэк
  `sherpa::create_with_provider_fallback` (ветка `Err` → повтор с `"cpu"` и
  `tracing::warn!`) в этом сценарии **не срабатывает**; наблюдается только
  C++-строка в stderr (Rust `tracing`-варнинга нет). Это не баг, а следствие
  того, что sherpa-onnx сам «успешно» создаёт CPU-сессию.
- `effective_provider("coreml", true)` возвращает `"coreml"` (как и
  задумано); на не-macOS — warn + `"cpu"` (покрыто unit-тестами).
- Внешний фолбэк остаётся defense-in-depth на случай сборки sherpa-onnx с
  реальным CoreML EP, когда создание сессии с CoreML может упасть на
  неподдерживаемых операх; его логика покрыта unit-тестами
  (`coreml_create_failure_falls_back_to_cpu` и др.).

### 3.3 Voxis-движок: coreml vs cpu (GigaAM-v4 int8, 3.101 с)

Полный прогон (direct-probe + оба варианта в одном процессе):

| Вариант | Cold | Cold RTF | Warm avg (5 итераций) | Warm RTF (avg / min) | RSS после | Peak RSS |
|---|---:|---:|---:|---:|---:|---:|
| `provider="coreml"` (внутр. CPU) | 0.460 с | 0.148 | 0.102 с | **0.033 / 0.033** | 434.6 МБ | 434.6 МБ |
| `provider="cpu"` | 0.450 с | 0.145 | 0.102 с | **0.033 / 0.033** | 438.0 МБ | 438.0 МБ |

Изолированные прогоны в свежих процессах (для чистого RSS; `VOXIS_R9_PROVIDER`,
до загрузки модели ~10.7 МБ):

| Вариант | Прогон | Cold | Cold RTF | Warm avg | Warm RTF (avg / min) | RSS после / peak |
|---|---|---:|---:|---:|---:|---:|
| `coreml` | 1 | 0.506 с | 0.163 | 0.108 с | 0.035 / 0.033 | 429.0 МБ |
| `coreml` | 2 | 0.477 с | 0.154 | 0.102 с | 0.033 / 0.033 | 428.1 МБ |
| `cpu` | 1 | 0.473 с | 0.152 | 0.102 с | 0.033 / 0.033 | 428.4 МБ |
| `cpu` | 2 | 0.473 с | 0.152 | 0.102 с | 0.033 / 0.033 | 429.7 МБ |

CPU-базлайн через существующий golden-тест (для сверки):
cold 0.552 с (RTF 0.178), warm 0.113 с (RTF 0.037), текст эталонный
(прогон шёл параллельно с другими cargo-процессами; разница в пределах
шума). G0b/R8 ориентир: warm RTF ≈ 0.032–0.037.

Вывод по цифрам: **coreml-вариант статистически неотличим от cpu** по
латентности (warm RTF 0.033 vs 0.033, min 0.0327 vs 0.0327) и памяти
(~428–430 МБ peak в обоих случаях) — что подтверждает фактическое исполнение
на CPU. Дополнительной памяти CoreML-рантайм не добавляет, т.к. не
используется.

Тексты (оба варианта и direct-probe):
`raw="Привет, это тест диктовки на русском языке."`,
`normalized="привет это тест диктовки на русском языке"` — совпадает с
golden.

## 4. Тесты / команды

```bash
# Основной прогон (direct probe + coreml + cpu):
VOXIS_LOCAL_MODEL_DIR=/tmp/g0b-models timeout 300 \
  cargo test -p voxis-core --features local-asr --test local_asr_coreml \
  -- --ignored --nocapture
# → 1 passed; 0 failed

# Изолированные прогоны по провайдеру (для RSS):
VOXIS_R9_PROVIDER=coreml VOXIS_LOCAL_MODEL_DIR=/tmp/g0b-models \
  cargo test -p voxis-core --features local-asr --test local_asr_coreml \
  -- --ignored --nocapture
VOXIS_R9_PROVIDER=cpu VOXIS_LOCAL_MODEL_DIR=/tmp/g0b-models \
  cargo test -p voxis-core --features local-asr --test local_asr_coreml \
  -- --ignored --nocapture

# CPU-базлайн golden:
VOXIS_LOCAL_MODEL_DIR=/tmp/g0b-models \
  cargo test -p voxis-core --features local-asr --test local_asr_golden \
  -- --ignored --nocapture gigaam
# → 1 passed; 0 failed

# Unit-тесты движка (без изменений):
cargo test -p voxis-core --features local-asr local::engines
# → 23 passed; 0 failed

# Сборка без фичи (iOS-purity путь; новый тест = пустой крейт):
cargo check -p voxis-core
# → ok
```

## 5. Вердикт и рекомендации

**Вердикт:** держим дефолт `cpu`. `runtime.provider = "coreml"` **не даёт
ускорения** на поставляемой сборке: конфиг принимается, `OfflineRecognizer`
создаётся, но ONNX Runtime в prebuilt-архиве собран без CoreML EP, и
sherpa-onnx молча (с C++-логом в stderr) исполняет модель на CPU. Считать
CoreML «рабочим» сейчас нельзя — корректная формулировка: *opt-in
принимается и безопасно откатывается на CPU, но CoreML EP в поставляемом
рантайме отсутствует*.

Рекомендации:

1. **Оставить дефолт `cpu`** и не позиционировать `coreml` в UI/доках как
   ускорение; текущая реализация (`effective_provider` +
   `create_with_provider_fallback`) безопасна и корректна, менять
   `sherpa.rs` не требуется.
2. **Доки:** исправлены неверные утверждения в `docs/LOCAL_MODELS.md`
   («prebuilt macOS static archives already contain the CoreML EP» →
   CPU-only + фактический фолбэк и цифры R9). В `crates/voxis-core/Cargo.toml`
   комментарий к `sherpa-onnx` содержит ту же неточность
   («prebuilt macOS static libs already include the ONNX Runtime CoreML
   EP») — orchestrator может поправить отдельно (файл не входил в
   разрешённые для этой задачи).
3. **Если CoreML-ускорение реально нужно:** потребуется собственная сборка
   `sherpa-onnx` с `SHERPA_ONNX_ENABLE_COREML=ON` и CoreML-enabled ONNX
   Runtime (либо shared-вариант с таким ORT), после чего повторить R9-бенч.
   Учесть, что RNN-T (transducer) — последовательность мелких операций с
   динамическими формами; выигрыш CoreML/ANE для GigaAM не гарантирован,
   надо перемерять WER/RTF/память. До этого момента `coreml` в манифесте —
   экспериментальный no-op с предупреждением в stderr.
4. **Диагностика фолбэка:** внешний Rust-фолбэк (`tracing::warn!`) не видит
   внутренний sherpa-onnx-фолбэк; если нужна наблюдаемость в приложении,
   можно логировать факт `provider == "coreml"` на macOS как «запрошен
   CoreML (может быть откатан рантаймом)» — но это отдельное изменение, не
   требуется для R9.

## 6. Изменённые файлы

- `crates/voxis-core/tests/local_asr_coreml.rs` — новый opt-in тест R9.
- `research/local-asr/R9-coreml-report.md` — этот отчёт.
- `docs/LOCAL_MODELS.md` — исправлены утверждения о CoreML EP в prebuilt
  архивах и секция R9 приведена к фактам.
