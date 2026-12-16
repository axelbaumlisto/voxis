# План исправлений v2 — Voxis Settings redesign + UI/UX audit (после areview r2)

> Уточнения и решённые противоречия v3 (areview round 3) — в `FIX_PLAN_TASKS.md` / `.pi/plans/settings-ui-fixes.md`; при расхождениях приоритет у v3.

Источники: `research/settings-redesign/SYNTHESIS.md`, `research/ui-audit/UI_AUDIT_SYNTHESIS.md`,
Arch-аудит A/B/C, **areview round 2 с реальными кликами в контейнерах**:
`research/ui-audit/reviews/round1/critic_{ux,code,product}.md` (+ их скриншоты).
Правки v2 учтены по отчётам критиков.

## F0 — Quick wins (маленький дифф, максимальный рост доверия, делать первым)

1. **Ошибки/статус-бар (P0):**
   - Типизированные Rust error-коды + маппинг в i18n (EN/RU) для: local broken model,
     cloud 401, missing model, no audio device, import errors, catalog unavailable; убрать
     сырые OS/serde строки, абсолютные пути, дубли префиксов, `! !`; unit-тесты маппера.
   - Одна no-reflow поверхность ошибки (не дублировать баннер + красный текст в шапке),
     контраст ≥ 4.5:1, не налезает на title/clock; длинные ошибки — компактно/детали.
   - Stale error сбрасывается при новой записи, смене провайдера/модели, смене роута;
     приоритет статусов: Recording/Transcribing > error.
   - Действие для no-device ошибки: понятная подсказка (не «check microphone permission» на Linux).
2. **Save UX / шапка:**
   - Save в контентном желобе (не под скроллбаром), sticky header/footer; disabled с причиной;
     dirty-индикатор + «Saved» подтверждение; unsaved guard при уходе.
   - Inline-валидация числовых полей (блокировать нечисловой ввод), ошибка у поля +
     summary/focus первого невалидного поля; никаких raw serde-ошибок.
3. **Мёртвые/дубли контролы скрыть сразу через registry gating:** `cloud_provider` (Provider
   select), `overlay.size`, `auto_enter`, `typing_delay`, `notifications`, `text_processing`,
   `history_days` (уже без UI), `dictionary.path` (уже без UI), `overlay.audio_boost`
   (не подключён; либо hide, либо одна строка проводки — решить, по умолчанию hide),
   `always_on_microphone` (в Advanced, disabled/скрыт на Linux), `shortcut_bindings`
   (скрыть из UI: Combo-колонка инертна и Save затирает правки; реальный ребинд — backlog).
4. **Provider state-of-truth:**
   - Инвариант: рендер из persisted `active_provider`; Cloud/Local переключение — pending до
     Save; model Select не меняет провайдера.
   - Скрывать неактивную панель провайдера: Cloud-режим → Cloud-поля сразу (без Local-стены);
     Local-режим → модели/импорт без 30-язычного блоба.
   - Local model card не «Active» при cloud; единая семантика Select: dirty+Save (без
     instant persist) — решение v3.
   - Broken/удалённая модель: инвалидировать тёплый движок (не диктовать), перепроверять
     список моделей при фокусе/ремонте Settings.
5. **Data-loss P0 (перенесено из F3):**
   - `retention_limit=0`: `0` никогда не стирает; `preserve_limit` требует `limit ≥ 1`;
     legacy `preserve_limit`+0 на load нормализуется в `never`; cleanup guard + тест
     (решение v3).
   - History Clear и Dictionary delete: заменить нативный `window.confirm` (в контейнере
     молча возвращает true → удаление без подтверждения) на in-app confirm; тесты.
   - Load-time validation sanitization: `backend`, `history_days`, `overlay.size` (и прочие
     валидируемые-но-не-читаемые поля) не должны блокировать все Save при битом значении в
     `config.db`; нормализовать на load, убрать валидацию инертных полей; тест с corrupt config.
6. **Онбординг:**
   - Копия хоткея — из конфига/дефолта (не хардкод AltGr; EN/RU, тест при смене hotkey).
   - «Test microphone» реально пробует capture-устройство; при нуле устройств — явная
     ошибка + «continue anyway»; тест с mock-фейлом.
   - Skip/Close; шаги-подписи не фейковые табы (`aria-current`, клавиатура); primary-кнопки.
   - **First-run outcome:** онбординг не должен заканчиваться «Cloud без ключа/модели» без
     предупреждения — чеклист/setup-шаг (выбрать Cloud+ключ или скачать Local-модель) и
     «Run onboarding again» в About/Advanced.
7. **Overlay (минимум в F0/F1, без редизайна тем):**
   - Скрывать окно оверлея в idle (не показывать strip/пунктир), click-through/z-order.
   - Recording/Transcribing: отличимая видимая поверхность (pill/цвет/текст по состоянию).
   - Проверить дрейф дефолтов: в v0.2.2 свежий профиль писал `bottom_left`/`default`;
     в main после `5329984` дефолты `bottom_center`/`metaballs3d` — проверить в новом
     билде единый источник истины + тест; onboarding-обещание «pill» согласовать.
8. **Окно/контролы:**
   - `minWidth/minHeight` (~860×600, проверить в реальном WM/контейнере); отказ от
     адаптива под 500×400/350×250.
   - Светлые нативные `<select>`/GTK-диалоги: решить (custom accessible combobox или
     документированный caveat); хит-таргеты ≥ 32–44px, focus rings/порядок, reduced-motion.
9. **Tray/quit:** локализовать tray (EN-only сейчас), убрать dev «Demo Overlay» из
   прод-меню, добавить in-app Quit/Show и описать close-to-tray; отметить no-tray Linux.

## F1 — P0/P1: структура Settings (было F2)

### F1.1 IA: 6 секций + collapsed Advanced
1. **Transcription:** два режима: `Cloud` (+ видимый `Custom Endpoint URL` в Cloud;
   self-hosted = Cloud + `api_url_override`, без третьего persisted-режима) / `Local`, затем
   api_key/model/language/translate (Translate to English перенести сюда из Output).
2. **Recording & Hotkey:** hotkey, режим (переименовать `Hold (legacy)`), mic device
   (+ «Test microphone»), Hold threshold. Silence auto-stop / max length → в Advanced timings.
   VAD-тумблер назвать «Voice activity filter (skip silence)» и явно отделить от
   «Silence auto-stop» (сейчас «Ignore silence» путается).
3. **Output:** auto_type, auto_submit_key, append_trailing_space, Audio Feedback; LLM
   post-processing — видимая карточка под Output (не в collapsed Advanced) — решение v3.
4. **Overlay:** enabled, position (+ **margin** здесь же — управляет позицией), theme.
   `overlay.audio_boost` — hide (hardcoded 800).
5. **History & Privacy:** retention_period + limit (без `preserve_limit`-жаргона, семантика
   0 исправлена). `check_for_update` сюда НЕ класть.
6. **Advanced / About:** VAD frames, timings (silence/max/hold/min), shortcut_bindings
   (скрыт полностью), debug/diagnostics, paste_shortcuts, always_on_microphone
   (Advanced; Linux/Windows disabled с причиной, macOS enabled), profiles (export-only,
   OS-aware placeholder), check_for_update/version, «Run onboarding again», Quit.
   `api_url_override` — в Transcription (self-hosted), не здесь (решения v3).

### F1.2 Layout/компоненты
- Убрать `align-items: stretch` (пустые бордеры), нормальные masonry/секции.
- Убрать/скрыть shortcut-bindings таблицу (по слову на строку, инертна).
- LLM collapsed при disabled; import input достаточной ширины (placeholder не обрезан).
- Тёмные контролы где возможно; `aria`/focus; ru-копия (статус-бар «Готов. Нажмите…»,
  плюрализация `(1 entry)`, EN-плейсхолдер `солид`, OS-aware пути, локализовать hotkey).

### F1.3 Local models микро-UX
- Повторный импорт catalog-id → корректный flow (reinstall/confirm) или внятная ошибка.
- Несуществующий путь → конкретная ошибка (не generic «disk error»); raw JSON → human copy.
- Broken без одновременного прогресса; «On disk» реальный размер (не 0.0 MB при 247 MB).
- Легаси-баннер по факту установленных моделей; «Check catalog updates» скрыть/честное
  «not configured in this build» + убрать network-blaming текст.
- «Downloading Importing model 0%» → «Importing…» для локальной папки; прогресс без layout shift.

## F2 — P2: History / Dictionary / полировка (было F3)

- History: «No results» при поиске + фильтрованный счётчик; retry failed — одна in-card
  ошибка без лишней строки; failed-карточки с метаданными (timestamp/language/duration) и
  ниже поиска; per-entry **delete** (edit — отложен); 24h формат/плюрализация; вёрстка.
- Dictionary: список записей выше фолда и не обрезан (нижний padding); sticky-ошибка
  «Generate from History» сбрасывается при смене learning mode/действии + ссылка в Settings.
- Backlog/cleanup: overlay reinit duplicate-webview лог; auto-type-into-own-window guard
  (проверить/исправить scroll-jump); LLM suggestions honor `llm.api_url`/`llm.model`;
  `llm.api_key` fallback решение (док/копия); shortcut_bindings реальный ребинд.

## Сознательно НЕ делаем сейчас (cut/defer, KISS)
- Интерактивный «Try it» диктант в онбординге (только честный текст/результат).
- Редизайн визуалов/прозрачности тем оверлея (только idle-hide + состояние REC/Transcribing;
  transparency — проверка на десктопном композиторе, Xvfb caveat).
- History per-entry edit; Settings search/reset-to-defaults; 500×400 адаптив; schema
  removal полей (остаются для совместимости).

## Приёмка (переписана, измеримая)
- **Rust unit:** error→code→i18n маппинг (нет путей/префиксов/`!`), load-time sanitization
  corrupt config (`backend=bogus`, `history_days=0`, `overlay.size`), retention_limit=0 не
  удаляет и `preserve_limit ⇒ limit ≥ 1`, AppConfig compat старых ключей.
- **Frontend unit:** registry gating/новые секции; dirty/Saved/disabled reason; inline numeric
  validation; status precedence + error clear on provider/route change; ru-плюрализация и
  отсутствие AltGr; `window.confirm` отсутствует в коде (grep/mock).
- **Playwright mocked:** snapshots секций EN/RU (layout regression) — недостаточно для
  нативных виджетов.
- **Реальный Linux-контейнер (обязательный гейт):** fresh launch → provider mode ==
  `config.db.active_provider`; no-device hotkey → ровно одна поверхность ошибки, header y не
  меняется; `retention_limit=0` + 3 записи → не затёрто; corrupt config → Save работает;
  resize ниже min → клампится; record → overlay имеет pill/текст, idle overlay hidden;
  onboarding EN/RU, все секции, local download/import/verify/delete, broken warm-engine,
  cloud 401, History Clear in-app confirm, Directory delete in-app confirm. Документировать
  env-caveat (Xvfb/no compositor/no audio) + отдельный пункт compositor-overlay.
