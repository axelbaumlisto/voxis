# G0: Спайк линковки `ort` + `sherpa-onnx` (go/no-go)

Дата: 2026-12-15
Статус: **GO для плана A (на macOS arm64)**. Linux/Windows здесь не проверялись — CI-гейт (см. ниже).

## 1. Платформа и окружение

- ОС: macOS 27.2.1 (Darwin 27.2.0, arm64)
- `rustc 1.100.1 (20ddd0171 2026-11-25)` (Homebrew), `cargo 1.100.1`
- Спайк: временный крейт **вне репозитория** `/tmp/g0-spike` (в `voxis` не добавлен)
- Зависимости спайка (как в плане):
  - `ort = "=2.0.0-rc.12"` (default features: prebuilt ONNX Runtime 1.24.2, `download-binaries`, `copy-dylibs`, `api-24`)
  - `sherpa-onnx = "2.0.4"` (default feature `static` → `sherpa-onnx-sys 2.0.4` `static`)
  - `hound = "3.5"`, `ndarray = "0.17"` (для чтения WAV и тензоров Silero)

## 2. Вариант линковки

- **Вариант A (static) — УСПЕШНО.** `sherpa-onnx` собран с дефолтной фичей `static`:
  `sherpa-onnx-sys` скачал `sherpa-onnx-v2.0.4-osx-arm64-static-lib.tar.bz2` с GitHub Releases
  (анонимно) и слинковал статические архивы, включая свой `libonnxruntime.a`.
- `ort-sys` скачал prebuilt-архив с `cdn.pyke.io` (`aarch64-apple-darwin`, ONNX Runtime 1.24.2)
  и слинковал **статически** (`cargo:rustc-link-lib=static=onnxruntime`).
- Итоговый бинарь `otool -L`: только системные `/usr/lib/libc++.1.dylib`, `libSystem.dylib`,
  `Foundation`, `CoreFoundation` — **никаких внешних `onnxruntime*.dylib`**.
- **Два ONNX Runtime в одном бинаре:** в архиве `ort-sys` ORT **1.24.2**, в архиве
  `sherpa-onnx-sys` ORT **1.28.2**. Оба архива экспортируют `_OrtGetApiBase`; в слинкованном
  бинаре символ `_OrtGetApiBase` ровно один, а строк в бинаре только `1.28.2` (1.24.2
  отсутствует). То есть линкер разрешил общий C-API-символ в пользу ORT 1.28.2 из
  sherpa-onnx, и оба пути (VAD через `ort` и ASR через `sherpa-onnx`) работают на одном
  рантайме 1.28.2. Opaque-указатели и версионируемый `OrtApi` это допускают, но выбор
  реализации зависит от порядка линковки архивов — на других платформах/линкерах это надо
  перепроверять (см. риски).
- **Вариант B (shared) не понадобился** — static слинковался и работает.
- **Вариант C не понадобился.**

## 3. VAD (Silero через `ort`)

Модель: `src-tauri/resources/silero_vad_v4.onnx` (1 807 522 Б).
Сессия создана как в `vad-rs`: `GraphOptimizationLevel::Level3`, intra/inter threads = 1,
входы `input` (1×N f32), `sr` (i64), `h`/`c` (2×1×64), выходы `output`, `hn`, `cn`.
Кадры по 480 сэмплов (30 мс, 16 кГц моно). Файлы — 16 кГц, 16-bit PCM, mono.

| WAV | mean prob | min prob | max prob | доля кадров > 0.5 | время |
|---|---:|---:|---:|---:|---:|
| `fixtures/audio/silence.wav` (17.0 с) | 0.0121 | 0.0049 | 0.1410 | 0.0000 | ~50–85 мс |
| `fixtures/audio/speech.wav` (9.39 с) | 0.9184 | 0.0012 | 0.9994 | 0.9423 | ~25 мс |
| `/Users/ish/work/gigaam-eval/audio/tts/01.wav` (3.10 с) | 0.7182 | 0.0001 | 0.9987 | 0.7573 | ~13 мс |

Вывод: VAD корректен — на тишине вероятности ~0 (max 0.14), на речи ~0.92 в среднем
(94% кадров > 0.5); на TTS-фразе с паузами — 76% кадров > 0.5.

## 4. ASR (`sherpa-onnx::OfflineRecognizer`, GigaAM-v4 int8)

Модель: `csukuangfj/sherpa-onnx-nemo-transducer-punct-giga-am-v4-ru-en-2026-11-28`,
rev `963201ca6ea635f0c37efa8b1d1ab62f9b47cdb1` (скачана анонимно в `/tmp/g0-spike/models`):

- `encoder.int8.onnx` — 240 077 125 Б
- `decoder.onnx` — 4 600 143 Б
- `joiner.onnx` — 2 712 927 Б
- `tokens.txt` — 9 982 Б

Конфиг: `OfflineTransducerModelConfig` (encoder/decoder/joiner), `tokens`,
`model_type = "nemo_transducer"`, `num_threads = 4`,
`feat_config = { sample_rate: 16000, feature_dim: 64 }`.

Вход: `/Users/ish/work/gigaam-eval/audio/tts/01.wav` (3.10 с, 16 кГц mono).

Результат (`text`):

```
"Привет, это тест диктовки на русском языке."
```

- Латентность одного цикла `create recognizer + decode` (включая загрузку модели): ~470 мс;
  повторный запуск в том же процессе (recognizer создаётся заново) — ~465 мс. В обоих
  прогонах загрузка 240 МБ модели входит в замер (page cache тёплый); RTF/RSS меряется
  отдельно в G0b.
- Оба прогона `VAD` и `ASR` выполнены **в одном процессе** (один бинарь), оба дали
  корректный результат; повторный вызов пересоздания recognizer не падает.

## 5. `Send + Sync` для `sherpa_onnx::OfflineRecognizer`

Компиляция прошла с:

```rust
fn assert_send_sync<T: Send + Sync>() {}
assert_send_sync::<sherpa_onnx::OfflineRecognizer>();
```

**Вердикт: `OfflineRecognizer` реализует и `Send`, и `Sync`** (в исходниках `sherpa-onnx 2.0.4`,
`src/offline_asr.rs:750-751`, явно объявлены `unsafe impl Send` и `unsafe impl Sync`).
`Mutex<Recognizer>` внутри движка не обязателен по трейт-требованиям, но может остаться для
сериализации вызовов, если это нужно по архитектуре.

## 6. Размер бинаря

| Сборка | Размер |
|---|---:|
| `cargo build --release` (профиль по умолчанию: opt-level=3, без LTO) | 29 026 160 Б (~27.7 МиБ) |
| То же, `strip` (полный) | 20 060 240 Б (~19.1 МиБ) |
| Профиль как у `voxis` (`lto=true`, `opt-level="s"`, `codegen-units=1`, `panic="abort"`, `strip="debuginfo"`) | 28 687 504 Б (~27.4 МиБ) |

Прирост к текущему `voice` — порядка +20–29 МБ (основная часть — статический
`libonnxruntime.a` 1.28.2 и ядра sherpa/kaldi/fst). Это ожидаемо и приемлемо для desktop-сборки;
для iOS/мобильных сборок фича `local-asr` не включается.

## 7. Вердикт

**GO для плана A (static `sherpa-onnx` + `ort` в одном бинаре)** — на macOS arm64
подтверждено: сборка, линковка, запуск, корректные VAD-вероятности, корректный текст ASR,
`Send + Sync` есть, размер известен.

**Ограничение:** Linux и Windows в этой среде проверить нельзя (нет docker/ssh) —
**CI-гейт**. В частности, на Linux/Windows обязательно проверить:
1. линковку static-архивов (и что не остаётся неразрешённых/дублирующихся символов ORT);
2. smoke VAD + ASR в одном процессе (не «не упало», а корректный вывод — возможна тихая
   подмена символов при конфликте версий ORT);
3. Windows `cargo-xwin`/`lld-link` + NSIS и CRT `/MT` (архив sherpa) vs `/MD` (Rust);
4. какой именно `OrtGetApiBase` выбирает линкер на каждой платформе (в этом спайке выбран
   ORT 1.28.2 из sherpa-onnx; на Windows/Linux порядок/поведение линкера может отличаться).
   Если на какой-то платформе победит ORT 1.24.2 из `ort-sys`, возможны отказы вызовов
   sherpa к API новее 1.24 — тогда переходить к плану B (shared) или C.

## 8. Воспроизведение

```bash
# спайк вне репозитория
/tmp/g0-spike/Cargo.toml   # ort = "=2.0.0-rc.12", sherpa-onnx = "2.0.4", hound, ndarray
/tmp/g0-spike/src/main.rs  # VAD (ort) + ASR (sherpa) + assert_send_sync
cd /tmp/g0-spike && cargo build --release && ./target/release/g0-spike
```

Рабочее дерево `voxis` содержит только этот отчёт; `Cargo.toml`/`Cargo.lock` репозитория
не изменялись.
