# План исправлений — Voxis Settings redesign + UI/UX audit (F1/F2/F3)

Fuentes: `research/settings-redesign/SYNTHESIS.md` (47 настроек, 3 критика),
`research/ui-audit/UI_AUDIT_SYNTHESIS.md` (Arch-аудит A/B/C, ~57 находок, скрины).

## F1 — P0: доверие и базовый сценарий

### F1.1 Онбординг
- Hotkey copy: заменить захардкоженный «AltGr (right Alt)» на фактический дефолт/текущий
  хоткей (helper как в статус-баре; default `ctrl_r`). Шаги 2 и 3, Recording→Hold Threshold.
- «Test microphone»: реально открывать capture-устройство и проверять наличие/данные;
  при отсутствии устройств — понятная ошибка, не «access granted».
- Шаг 3 «Try it»: реальное поле ввода + попытка диктовки/проверка хоткея, либо честный
  заголовок без обещания; добавить Skip/Close; шаги-подписи сделать не-кликабельными
  (или кликабельными — навигация).
- Визуал: primary-кнопки Next/Done, контент по центру/не кучкой.

### F1.2 Статус-бар / ошибки / шапка
- Цвета ошибки: контраст ≥ 4.5:1, не налезать на title/clock (flex с truncate/wrap без
  реflow); длинные ошибки — тултип/детали.
- Stale error: очищать при старте новой записи/смене провайдера/модели; живой
  `REC`/`Transcribing` приоритетнее ошибки.
- Санитизация ошибок: убрать дубли префиксов (`local engine error: local engine error:`),
  абсолютные пути, двойные `!`; маппить в i18n-коды (backend уже отдаёт коды — проверить
  где сырое протекает).
- Save UX: sticky/pinned header (или Save внизу+toolbar), dirty-индикатор, «Saved»
  подтверждение, disabled с тултипом причины; ошибки валидации — inline у поля + summary
  рядом с Save; числовые инпуты отклоняют нечисловой ввод; inline-валидация.
- Save-кнопка не должна обрезаться скроллбаром.
- Минимальный размер окна (`minWidth/minHeight`) + адаптивность на 500×400.

### F1.3 Local/Cloud state consistency
- Local model card не показывает `Active`, пока active_provider=cloud (показывать
  Installed/Selected+inactive).
- Единая семантика: Select/переключение режима либо сохраняет сразу (с уведомлением),
  либо только помечает dirty — не смешивать.
- Broken/invalid model: не использовать тёплый кэшированный движок; инвалидировать engine
  при смене/поломке модели; UI и рантайм согласованы.
- Overlay reinit: убрать лог duplicate webview failure.

### F1.4 Overlay
- Idle: не показывать 2px strip (скрывать window или корректный idle-вид).
- Recording/transcribing: pill/orb с состоянием (цвет/иконка/текст), как обещает описание;
  проверить прозрачность на Linux (Xvfb/software GL — по возможности, отметить env-caveat).
- Проверить default position/theme (`bottom_center` + `metaballs3d` в main).

## F2 — P1: рестайлинг Settings (settings-redesign SYNTHESIS)

### F2.1 Информационная архитектура
- 6 секций верхнего уровня + collapsed Advanced:
  Transcription (Provider Cloud/Local первой, api_key, model, language, translate) →
  Recording & Hotkey (hotkey, mode, mic, «Ignore silence») → Output (auto_type,
  auto_submit_key, trailing space) → Overlay (enabled, position, theme) →
  Privacy & History (retention_period(+limit), check_for_update) → Advanced.
- Advanced: VAD frames, timings (silence/max/hold/min), shortcut_bindings, LLM, api_url_override,
  overlay margin/boost, backend, diagnostics, always_on_microphone, paste_shortcuts, profile_share.
- Cloud-режим: Cloud-поля сверху, Local-панель не доминирует; Local-режим: наоборот.

### F2.2 Удалить из UI (поля AppConfig не удалять — совместимость)
`cloud_provider`, `overlay.size`, `auto_enter`, `typing_delay`, `notifications`,
`text_processing`, `history_days`, `always_on_microphone`, `dictionary.path`;
слить `overlay.backend` с `overlay.enabled`, убрать устаревшую пометку «Requires restart»;
`local_backend` не показывать отдельной настройкой (auto-derived).
`vad.enabled`/`vad.backend` → один переключатель «Ignore silence» (Advanced: frames).
- Исправить плейсхолдеры/описания: `vad.prefill_frames` 6, `llm.api_key` fallback-текст,
  `shortcut_bindings` doc.

### F2.3 Layout/компоненты
- Убрать `align-items: stretch` растяжение карточек; masonry/колонки без пустых бордеров.
- Убрать/переработать shortcut-bindings таблицу (не сжимать в по слову), LLM collapsed при
  disabled, import input достаточной ширины.
- Тёмные нативные контролы (select/диалоги) в стиле приложения; хит-таргеты ≥ 32–44px.
- ru-копия: статус-бар, переносы; `(1 entry)` pluralization.

### F2.4 Local models микро-UX
- Повторный импорт catalog-id: корректный flow (reinstall/overwrite confirm или понятная
  ошибка с id); несуществующий путь — конкретная ошибка; Broken без прогресса; размер
  «On disk» реальный; легаси-баннер по факту установленных моделей; catalog update — скрыть
  кнопку/честное «not configured» при пустых remote URL/SHA; raw JSON ошибки →
  человекочитаемые; download-индикатор без layout shift.

## F3 — P2: History / Dictionary

- History: empty-state при поиске («No results»), фильтрованный счётчик; retry failed —
  без дублирующей строки; failed-карточки с метаданными и ниже поиска; per-entry edit/delete;
  Clear без нативного `window.confirm` (in-app confirm); нормальный формат времени.
- Dictionary: список выше/не обрезан, нижний padding; stale-ошибка Generate сбрасывается
  при смене learning mode/действия.
- `retention_limit=0` bug: валидация (0 нельзя с preserve_limit? или семантика 0=без лимита,
  а не «удалить всё») + проверка на load (save-time validation trap).

## Тесты/приёмка
- vitest для registry gating/новых секций + Playwright mocked-скриншоты всех секций (EN/RU);
- cargo test voxis-core (config validate/retention/shortcut) + voice lib фильтры;
- реальный прогон в Arch-контейнере: онбординг, все секции, локальная диктовка, overlay.
