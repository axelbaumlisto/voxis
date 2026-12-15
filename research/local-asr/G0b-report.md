# G0b: int8-качество (WER/SNR), RTF/RSS и sha256 каталога

Дата: 2026-12-15
Статус: **GO — GigaAM-v4 RNN-T int8 остаётся дефолтом**. Whisper large-v3-turbo int8
остаётся в каталоге как вторая модель (multilingual + translate) с пометкой «медленно на CPU».

## 1. Окружение и артефакты

- Платформа: macOS arm64 (Darwin 27.2.0), `cargo 1.100.1`, CPU (4 потока), без GPU/MPS.
- Спайк-бинарь: `/tmp/g0-spike/src/bin/bench.rs` (крейт `/tmp/g0-spike`, вне репозитория;
  `sherpa-onnx = "2.0.4"` static, `ort = "=2.0.0-rc.12"`, `hound`, `libc`).
- Модели скачаны анонимно с HF по закреплённым commit (в `/tmp/g0b-models/`):
  - **GigaAM-v4** (`csukuangfj/sherpa-onnx-nemo-transducer-punct-giga-am-v4-ru-en-2026-11-28`,
    rev `963201ca6ea635f0c37efa8b1d1ab62f9b47cdb1`): `encoder.int8.onnx` 240 077 125 Б,
    `decoder.onnx` 4 600 143 Б, `joiner.onnx` 2 712 927 Б, `tokens.txt` 9 982 Б
    (итого 247 400 177 Б ≈ 236 МиБ).
  - **Whisper large-v3-turbo** (`csukuangfj/sherpa-onnx-whisper-turbo`,
    rev `2ca6ff69fc878651b770880507669577ac41c2ff`): `turbo-encoder.int8.onnx` 674 716 297 Б,
    `turbo-decoder.int8.onnx` 361 080 764 Б, `turbo-tokens.txt` 816 730 Б
    (итого 1 036 613 791 Б ≈ 989 МиБ).
- `sha256` всех файлов вычислены локально (`shasum -a 256`) и внесены в
  `research/local-asr/catalog.json` (там же `size` и `url` с 40-hex commit).
- Корпус: `/Users/ish/work/gigaam-eval/audio/` — 25 `tts/*.wav` (clean) + 75
  `noisy/*_snr{10,5,0}.wav` (по 25 на SNR); эталоны — `sentences.txt` (25 фраз),
  общая длительность 378.36 с (94.59 с на условие), все 16 кГц mono PCM_16.

## 2. Методика

- Конфиг как в PLAN §4.5 (CPU, `num_threads = 4`, `sample_rate = 16000`):
  - **GigaAM**: `nemo_transducer` (encoder/decoder/joiner + tokens), `feature_dim = 64`.
  - **Whisper**: `OfflineWhisperModelConfig` (`turbo-encoder.int8.onnx`,
    `turbo-decoder.int8.onnx`, `turbo-tokens.txt`), `language = "ru"`,
    `task = "transcribe"`, `tail_paddings = -1` (1 с хвоста), `feature_dim = 80`.
- Каждая модель — отдельный процесс: recognizer создаётся один раз (замер `load`),
  затем последовательно декодируются все 100 файлов.
- RTF = сумма `decode` по файлам / сумма длительности аудио (время загрузки модели не
  входит); длительность файла — из WAV. Пик RSS — `getrusage(RUSAGE_SELF).ru_maxrss`
  (peak за весь процесс, включая загрузку модели; на macOS в байтах).
- WER — та же нормализация, что в `eval_noisy.py`/`eval_v4.py`: lowercase, `ё → е`,
  пунктуация → пробел, схлопывание пробелов, WER = расстояние Левенштейна по словам /
  число слов эталона, усреднение по 25 фразам. Числа цифрами («26», «7», «2 кг», «3»,
  «8», «10») считаются несовпадением с эталоном, записанным словами — как и в замерах
  PLAN §2 (это единственный источник ошибок GigaAM на чистой речи).

## 3. WER по условиям: int8-ONNX (sherpa) vs bf16/torch и Groq

| Условие | GigaAM int8 (sherpa, CPU) | GigaAM bf16 (PLAN §2, MPS) | Whisper turbo int8 (sherpa, CPU) | Whisper turbo Groq (PLAN §2) |
|---|---:|---:|---:|---:|
| Чистая речь (clean) | **4.9%** | 4.9% | 5.2% | 4.8% |
| SNR 10 дБ | **5.3%** | 5.7% | 9.9% | 9.9% |
| SNR 5 дБ | **6.1%** | 6.1% | 23.0% | 18.2% |
| SNR 0 дБ | **12.6%** | 10.3% | 47.9% | 35.3% |
| Среднее по 100 файлам | 7.2% | — | 21.5% | — |

Детали:
- **GigaAM int8** практически воспроизводит bf16: clean и snr5 совпадают, snr10 даже
  чуть лучше (5.3 vs 5.7); на snr0 деградация +2.3 п.п. (12.6 vs 10.3), но это всё ещё
  в 3.8× лучше Whisper turbo на том же шуме. На clean все ошибки — только формат чисел
  (`26 ноября 2026 года`, `7 часов`, `2 кг`, `3 часа`, `8 человек`, `10 утра`).
- **Whisper int8** на clean/snr10 совпадает с Groq (5.2 vs 4.8; 9.9 vs 9.9), на
  snr5/snr0 хуже Groq API (23.0 vs 18.2; 47.9 vs 35.3). Вероятная причина — жадный
  декодинг sherpa-onnx без temperature-fallback + int8-квантование энкодера/декодера;
  на snr0 whisper-гипотезы — типичные подстановки/потери слов, не обрезка по лимиту
  токенов (см. §5, предупреждений `token limit` в прогоне нет).

## 4. Скорость и память (CPU, 4 потока, 100 файлов, 378.36 с аудио)

| Модель | Load | Σ decode | RTF (общий) | RTF clean / 10 / 5 / 0 | Пик RSS | Размер на диске |
|---|---:|---:|---:|---|---:|---:|
| GigaAM-v4 int8 | 0.40 с | 11.93 с | **0.0315** | 0.0316 / 0.0315 / 0.0316 / 0.0315 | **438 МиБ** (459 538 432 Б) | 247 МБ |
| Whisper turbo int8 | 0.58 с | 209.25 с | **0.553** | 0.553 / 0.558 / 0.553 / 0.548 | **2223 МиБ** (2 330 542 080 Б) | 1.04 ГБ |

- GigaAM: ~0.12 с на фразу 3.8 с, загрузка 0.40 с, пик RSS 438 МиБ (против 1.8 ГБ у
  torch bf16) — быстрее и легче, чем bf16/MPS-вариант из PLAN §2 (RTF 0.033–0.059).
- **Whisper turbo int8 на CPU медленный**: RTF ≈ 0.55, т.е. ~2.0–2.3 с на фразу
  3.2–4.9 с (≈17× медленнее GigaAM), пик RSS 2.2 ГиБ (≈5× GigaAM), 1.04 ГБ весов.
  Это всё ещё быстрее реального времени (RTF < 1), но для диктовки даёт заметную
  задержку ~2 с на короткую фразу и требует больше памяти; в UI/доках — пометка
  «медленно на CPU» (Whisper остаётся ради `translate` и 99 языков).

## 5. Важная находка для реализации (Whisper, sherpa-onnx)

При дефолтном `max_tokens_per_second` sherpa-whisper (`6` токенов/с) русская речь
обрезается: на прогоне с дефолтом sherpa печатал предупреждения
`decode stopped at the token limit (19–22 tokens for 3.2–3.8 s of audio)` и терял
последние слова даже на clean (например, «…до конца рабочей» вместо «…рабочей недели»).
WER с дефолтным лимитом: clean 7.6%, snr10 12.3%, snr5 25.9%, snr0 48.1%.
С `stream.set_option("max_tokens_per_second", "12")` (использовано в таблице §3)
предупреждений нет, clean 5.2%. В `engines/sherpa.rs` (Task 5) перед `decode` для
whisper нужно выставлять per-stream опцию `max_tokens_per_second` (≥12, например 12) и
`tail_paddings = -1` (дефолт Rust-структуры `OfflineWhisperModelConfig` — 0, что тоже
может резать хвост; в sherpa C++ дефолт -1).

## 6. Вердикт (go/no-go)

- **GO: GigaAM-v4 RNN-T int8 — дефолтная локальная модель (`gigaam-v4-rnnt-int8`)**.
  int8 не деградировал существенно относительно bf16 (clean 4.9%, snr10 5.3%, snr5 6.1%,
  snr0 12.6% — на snr0 +2.3 п.п., но в 3–4× лучше Whisper на шуме), RTF 0.032, RSS 438 МиБ.
  Критерий пересмотра из PLAN §7 («деградация на шуме > 2× относительно Whisper») не
  сработал: GigaAM int8 лучше Whisper int8 на всех условиях (на snr0 — 12.6% vs 47.9%).
- **Whisper large-v3-turbo int8 — оставить в каталоге** как вторую модель (translate,
  99 языков), с пометкой о низкой скорости на CPU (RTF 0.55, RSS 2.2 ГиБ). При
  реализации учесть `max_tokens_per_second` и `tail_paddings` (§5).
- Каталог `research/local-asr/catalog.json` заполнен реальными sha256/size/url
  (без плейсхолдеров); обе записи соответствуют схеме PLAN §4.5.

## 7. Воспроизведение

```bash
# модели (анонимно, pinned commit) — в /tmp/g0b-models/{gigaam,whisper}
# GigaAM и Whisper скачаны с HF resolve/<commit>/<file> (см. url в catalog.json)

cd /tmp/g0-spike
cargo build --release --bin bench
./target/release/bench gigaam  /tmp/g0b-results/gigaam.jsonl
MAX_TPS=12 ./target/release/bench whisper /tmp/g0b-results/whisper_tps12.jsonl
# WER/RTF: /Users/ish/work/gigaam-eval/.venv/bin/python /tmp/g0b-results/wer.py <jsonl...>
```

Сырые результаты прогона: `/tmp/g0b-results/{gigaam,whisper,whisper_tps12}.jsonl` +
`.summary`; логи — рядом. Рабочее дерево `voxis` содержит только
`research/local-asr/G0b-report.md` и `research/local-asr/catalog.json`.
