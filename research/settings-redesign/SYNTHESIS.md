# Settings redesign — areview synthesis (3 critics)

Источники: `SETTINGS_INVENTORY.md`, `SCREENSHOTS.md`, `screenshots/*.png`,
`reviews/critic_ux.md`, `reviews/critic_code.md`, `reviews/critic_product.md`.
Вердикт всех трёх: текущая страница — 47 карточек в 8 секциях (full-page 3416 px)
как «дамп схемы AppConfig»; нужна чистка (убрать мёртвое/дубли) + restructure
(5–6 секций + Advanced ~15 карточек в основном виде).

## 1. Потеряли смысл / мертвы (verified по коду)

| Поле / контрол | Статус | Действие |
|---|---|---|
| `cloud_provider` | informational label only (метка для failed-audio/debug) | убрать из UI; поле оставить для совместимости |
| `overlay.size` | не читается webview-оверлеем («stored for compatibility») | убрать из UI/формы; поле оставить |
| `overlay.audio_boost` | не подключён: `level.rs:86` использует захардкоженные 800.0, `set_audio_boost` без вызовов | либо подключить одной строкой (`setup/state.rs:134` + сохранение), либо убрать из UI |
| `auto_enter` | ноль потребителей (заменён `auto_submit_key`); авто-миграцию не делать | убрать из UI (поле оставить) |
| `typing_delay` | ноль потребителей (OutputHandler хардкодит 12) | убрать из UI |
| `notifications` | ноль потребителей (плагин только инициализируется) | убрать из UI или реализовать |
| `backend` (display server) | только валидируется, нигде не читается | убрать из UI / в Advanced |
| `history_days` | ноль потребителей (retention имеет свои поля) | убрать из UI |
| `text_processing` | ноль потребителей (словарь применяется всегда) | убрать из UI |
| `always_on_microphone` | на macOS тёплый захват и так; Linux/Windows TODO | в Advanced / убрать |
| `dictionary.path` | ноль потребителей | убрать из UI |
| `overlay.backend` | legacy-строки, в UI «on/off» дублирует `overlay.enabled`; пометка «Requires restart» устарела (reinit читает fresh) | слить с `overlay.enabled`, подчистить copy |
| `local_backend` | legacy `mlx`/`faster-whisper`/`whisper_cpp` | не показывать как отдельную настройку — auto-derived из Local-панели |

## 2. Дубли / вводят в заблуждение

- `hotkey` vs `shortcut_bindings` — два редактора клавиш с противоречивыми дефолтами;
  `shortcut_bindings` Combo-колонка инертна (`update_shortcut_binding` только пишет строку,
  нет rebind/валидации/config-changed; Save может затереть правки). Слушатель реально
  регистрирует один `hotkey`.
- `auto_enter` vs `auto_submit_key` (первый мёртв).
- `vad.enabled=true` (скрыт) при `vad.backend=none` — путаница → один переключатель
  «Ignore silence».
- `overlay.enabled` + `overlay.backend` — два переключателя одного.
- `llm.*` полностью развёрнуты при `enabled=false`; `llm.api_key` плейсхолдер врёт про
  fallback на основной ключ (fallback только в suggestions); suggestions игнорируют
  `llm.api_url`/`llm.model` (хардкод Groq).
- `vad.prefill_frames` placeholder «2» при дефолте 6; `shortcut_bindings` док «empty by
  default» при дефолте 2 бинда.
- `retention_limit = 0` с preserve_limit удаляет **всю** историю (`history_sqlite.rs:106-115`),
  не валидируется.
- Save-time validation trap: `backend`, `history_days`, `overlay.size` валидируются на save,
  но не на load → битое значение в config.db блокирует все сохранения.
- UX: auto-flow 3-колоночная сетка ломает порядок/пустоты; Cloud-настройки утоплены под
  Local-панелью; нет первых шагов/поиска/сброса дефолтов; «сырые» мс/кадры без единиц.

## 3. Целевая структура (консенсус UX+product)

Верхний уровень (~15 карточек, 5–6 секций):
1. **Transcription** — Cloud/Local (первая), api_key, model, language, translate;
2. **Recording & Hotkey** — hotkey, hold/toggle, mic device, «Ignore silence» (простой VAD);
3. **Output** — auto_type, auto_submit_key, append_trailing_space;
4. **Overlay** — enabled, position, theme, (margin);
5. **Privacy & History** — retention_period (retention_limit inline), check_for_update;
6. **Advanced** (collapsed) — VAD frames, timings (silence/max/hold), shortcut_bindings,
   LLM post-processing, api_url_override, overlay margin/boost, backend, diagnostics
   (debug/export/crash), always_on_microphone, paste_shortcuts, profile_share.

## 4. План работ

**Phase A (zero-risk UI):** убрать из registry/UI `cloud_provider`, `overlay.size`,
`auto_enter`, `typing_delay`, `notifications`, `text_processing`, `history_days`,
`always_on_microphone`, `dictionary.path` (поля AppConfig не удалять — совместимость),
слить overlay.backend/enabled, перенести экспертные в Advanced, перестроить секции,
починить плейсхолдеры/описания.
**Phase B (fix mismatches):** подключить или убрать `overlay.audio_boost`; починить
`shortcut_bindings` (rebind/валидация/синхронизация) или спрятать в Advanced как есть;
`retention_limit` валидация + fix 0; `llm.api_key` fallback/копия; suggestions honor
llm.api_url/model; validation on load; удалить устаревшую пометку restart.
**Phase C (optional schema cleanup):** удаление полей с миграцией — низкая ценность,
только после A+B.
