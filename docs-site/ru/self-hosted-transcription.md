---
title: Self-Hosted транскрипция
layout: default
---

# Self-Hosted и альтернативные провайдеры транскрипции

> **Кратко — Voxis поддерживает стандартный OpenAI-совместимый протокол `/audio/transcriptions`. Укажите `api_url_override` на любой сервер с этим же контрактом (облачный или self-hosted), и всё будет работать. Код менять не нужно. Кроме того, в Voxis есть встроенная локальная транскрипция внутри процесса приложения (см. раздел [Встроенные локальные модели](#встроенные-локальные-модели-в-процессе-приложения) ниже и [docs/LOCAL_MODELS.md](https://github.com/axelbaumlisto/voxis/blob/main/docs/LOCAL_MODELS.md)); это дополнительная опция, которая не меняет этот контракт.**

Клиент транскрипции Voxis использует стандартный, совместимый с OpenAI
протокол `/audio/transcriptions`: multipart-форма (`file`, `model`,
`response_format=verbose_json`, опционально `language` и опционально
`task=translate`),
отправляемая с заголовком `Authorization: Bearer <api_key>`, и ожидает в
ответ JSON как минимум с полем `text`. Любой сервер, реализующий этот же
контракт — другой облачный провайдер или полностью self-hosted
Whisper-совместимый сервер — подключается указанием `api_url_override` в
конфигурации приложения. Изменения кода не требуются; облачный клиент
намеренно не поставляет отдельный SDK-адаптер под каждого провайдера или
платформенный (native) движок транскрипции, а встроенные локальные модели —
это отдельный путь внутри процесса приложения, описанный ниже.

Этот эндпоинт можно задать прямо в приложении: Настройки → Провайдер →
«Пользовательский URL эндпоинта (для продвинутых)» (хранится как
`api_url_override`) — поле проверяет корректность URL на стороне клиента и
предлагает кнопку быстрой подстановки для описанной ниже self-hosted-
конфигурации `speaches`. То же поле может задаваться и через тесты или
кастомную сборку. Полное описание, проверенные endpoint'ы и рабочие
примеры — в документе на английском языке, на который ссылается этот
раздел ниже.

## Встроенные локальные модели (в процессе приложения)

Voxis умеет запускать модели ASR *внутри процесса приложения* через
встроенный sherpa-onnx — без внешнего сервера и без Python. Выберите
**Настройки → Провайдер → Локально (на устройстве)**, скачайте модель из
каталога (например, GigaAM-v4 RNN-T int8 для русского/английского, ~247 МБ,
или Whisper large-v3-turbo для 99 языков, ~1,04 ГБ, медленно на CPU) или
импортируйте свою папку с моделью / HTTPS-манифест. В этом режиме аудио не
покидает машину.

Это отдельный дополнительный путь: `active_provider` выбирает между облаком и
локальной моделью, а контракт OpenAI-совместимого `api_url_override`, описанный
в этом документе, полностью поддерживается и не меняется. Подробности —
в [docs/LOCAL_MODELS.md](https://github.com/axelbaumlisto/voxis/blob/main/docs/LOCAL_MODELS.md)
(конфигурация, каталог, схема манифеста, импорт своих моделей, безопасность и
ограничения) и в разделе [Настройки](settings.md).

## Быстрый старт: self-host через Docker

Этот репозиторий содержит
[`docker-compose.selfhost.yml`](https://github.com/axelbaumlisto/voxis/blob/main/docker-compose.selfhost.yml)
в корне проекта — тонкую обёртку над образом
[`speaches`](https://github.com/speaches-ai/speaches) (совместимый с
OpenAI, на основе `faster-whisper`), с разумными локальными настройками по
умолчанию (привязка только к `127.0.0.1`, хранение загруженных моделей в
именованном volume).

```bash
docker compose -f docker-compose.selfhost.yml up -d
docker compose -f docker-compose.selfhost.yml exec speaches \
  curl -sX POST "http://localhost:8000/v1/models/Systran/faster-whisper-large-v3"
```

Затем в Настройках Voxis укажите:

- **API URL override**: `http://localhost:8000/v1/audio/transcriptions`
- **Model**: `Systran/faster-whisper-large-v3` (или другая загруженная модель)
- **API key**: любое непустое значение-плейсхолдер — сервер его не
  проверяет, но клиент Voxis всегда отправляет заголовок
  `Authorization: Bearer <key>`

Вариант `--profile gpu` включён для ускорения на NVIDIA GPU.

## Вариант для macOS: Apple SpeechAnalyzer

На Mac с Apple Silicon и macOS 26+ проекты сообщества (например,
[`ohr`](https://github.com/Arthur-Ficial/ohr)) оборачивают встроенный
on-device `SpeechAnalyzer`/`SpeechTranscriber` API в OpenAI-совместимый
HTTP-сервер, который подключается через `api_url_override` так же, как
любой другой self-hosted вариант. Он быстрый и лёгкий (проверенный рост
RSS ~10MB в вызывающем процессе, инференс выполняется вне процесса на
Neural Engine) и даёт хорошую точность для английского языка, **но
поддерживает всего 30 локалей и не поддерживает русский язык** (как и
большинство языков за пределами en/es/fr/de/it/ja/ko/pt/yue/zh) — для
неподдерживаемых языков используйте вариант Docker/`speaches` выше с
моделью `large-v3`.

## Полные детали

Смотрите **[docs/SELF_HOSTED_TRANSCRIPTION.md](https://github.com/axelbaumlisto/voxis/blob/main/docs/SELF_HOSTED_TRANSCRIPTION.md)**
в репозитории (на английском языке) для:

- Точной формы запроса/ответа протокола, который ожидает Voxis.
- Таблицы известных облачных endpoint'ов (Groq по умолчанию, OpenAI, Azure OpenAI).
- Других protocol-совместимых self-hosted вариантов (обёртки whisper.cpp, LocalAI).
- Проверенных результатов по памяти, точности и поддержке языков — как для
  `speaches`, так и для варианта macOS `SpeechAnalyzer`, измеренных на
  реальном коде клиента транскрипции этого проекта.
- Заметок о серверах без аутентификации (поле API-ключа всё равно нельзя
  оставить пустым).

См. также [Настройки](settings.md) и [Установка](installation.md#api-ключи).

---
<div style="text-align: right;">
  <a href="../self-hosted-transcription.html" style="text-decoration: none; font-weight: bold;">🇬🇧 Read in English</a>
</div>
