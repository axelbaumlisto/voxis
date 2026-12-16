# UI/UX audit on Arch Linux — synthesis (real v0.2.2 Linux GUI, Xvfb)

Три аудитора в Arch-контейнерах (OrbStack, webkit2gtk 2.54.5, release `voxis-linux-x64-gui`),
клики xdotool + OCR, реальные ассеты/модель GigaAM/PulseAudio null-sink:
`area-a/report.md` (онбординг + Settings; 22 находки: 9 major, 13 minor),
`area-b/report.md` (Dictionary/History/Overlay/окно; 18: 3 high, 5 med, 10 low),
`area-c/report.md` (диктовка + ошибки; 17: 3 high, 7 med, 7 low).
Итого ~57 находок, много перекрытий → сведено к 7 корневым группам.

## P0 — ломает доверие / базовый сценарий

1. **Онбординг учит неверному хоткею**: тексты шагов 2–3 говорят «AltGr (right Alt)»,
   реальный дефолт — `ctrl_r` (Right Ctrl). (A#1, C#1)
2. **Onboarding «Test microphone» — false positive**: «Microphone access granted» при
   нуле аудиоустройств; в Settings при этом «Could not list audio devices». (A#2)
3. **Ошибки в шапке нечитаемы**: `#ff0000` на `#1e90ff` (контраст 1.24:1), налезают на
   `Voxis`/часы, длинные ошибки ломают статус-бар и реflow страницы. Плюс Save-кнопка
   обрезана скроллбаром в любом состоянии/локали. (C#2, B F01, C#12)
4. **Залипшие/сырые ошибки**: ошибка перекрывает живой `REC`/`Transcribing` и живёт после
   смены провайдера/модели; пользователю показываются `local engine error: local engine
   error:`, абсолютные пути, `!!`, сырой serde-текст `invalid args 'config' ... invalid
   type: string "abc", expected i32`. (C#4, C#5, B F02)
5. **Оверлей невидим/сломан**: в покое виден ~2px синий strip внизу слева; при записи/
   транскрипции только мелкие синие бары — нет pill/orb/цвета/текста (противоречит
   описанию). На Xvfb/software GL оверлей — непрозрачный чёрный прямоугольник поверх футера.
   (C#3, B F03; прозрачность частично env-caveat, но idle-strip и отсутствие pill — нет)
6. **Local/Cloud state inconsistency**: локальная модель показывает **Active** при активном
   Cloud; **Select** авто-переключает на Local и сохраняет сразу, а тумблер Cloud/Local
   требует Save и теряется при рестарте. Сломанная модель продолжает диктовать тёплым
   кэшированным движком, пока UI пишет «no active model». (A#11, C#7)

## P1 — Settings UX/рестайлинг (совпадает с areview `research/settings-redesign/`)

7. **Сетка карточек**: `align-items: stretch` растягивает короткие карточки в огромные
   пустые бордеры (Recording/Overlay/VAD/History), ломает порядок чтения. (A#6, C#13)
8. **Cloud-настройки утоплены** под Local-панелью (~2 экрана до API Key/Model) в Cloud-режиме.
   (A#9)
9. **Save UX**: header/Save уезжают при скролле; нет dirty-индикатора и подтверждения
   сохранения; disabled Save почти неотличим; ошибки валидации далеко от полей и от Save;
   числовые поля принимают `abc` (Margin/typing_delay), нет inline-валидации. (A#7, A#8,
   B F02, B F07, C#12)
10. **Мёртвые/дублирующие контролы**: `cloud_provider` (informational only), два
    overlay-тумблера (`overlay.enabled` + legacy `overlay.backend`) со вставкой «Requires
    restart to take effect.» посреди описания, typing delay, notifications, auto-enter,
    overlay size, display backend, text processing, ungated VAD frames, always-on-mic с
    пометкой «has no effect»; shortcut bindings сжаты в по слову на строку; LLM-раздел
    развёрнут при disabled; import input узкий (обрезан placeholder). (A#10, A#17–19, C#8,
    C#14 + settings-redesign SYNTHESIS)
11. **Локальные модели микро-UX**: повторный импорт catalog-id → неверное «id already
    exists»; несуществующий путь → generic «disk error»; Broken + прогресс одновременно;
    «On disk 0.0 MB» при ~247 MB; легаси-баннер «download one» при установленной модели;
    «Check catalog updates» всегда падает из-за пустых remote URL/SHA; download-индикатор
    даёт layout shift; raw JSON parser error. (A#12–16, C#6, C#9, C#11, C#15)
12. **Прочее Settings**: нет минимального размера окна (350×250 ломает вёрстку, 500×400
    mis-size); светлые нативные select/диалоги на тёмном UI; очень мелкие хит-таргеты;
    русская локаль: неграмотная строка статус-бара, переносы; оверлей-реинит после первого
    Save логирует duplicate webview. (B F08, F09, F10, F16, C#10)

## P2 — History / Dictionary / Onboarding-полировка

13. **History**: поиск без результатов показывает «No transcriptions yet», счётчик в
    заголовке не фильтруется; retry failed-entry рисует лишнюю красную строку вне карточки;
    failed-карточки без timestamp/language/duration и стоят выше поиска; нет per-entry
    edit/delete, bulk Clear через нативный `window.confirm`; `(1 entries)`, 12h vs 24h.
    (B F04, F05, F12, F13, C#16)
14. **Dictionary**: список записей (главный контент) ниже фолда и первая строка обрезана
    на границе скролла; «Generate from History» ошибка залипает и не исчезает после смены
    learning mode; нет нижнего padding. (B F06, F11, F14)
15. **Onboarding**: шаг 3 «Try it» — просто текст без реальной попытки; нет Skip/Close;
    шаги-подписи выглядят кликабельными, но инертны; контент кучкой в большом окне,
    кнопки без primary-стиля. (A#3–5)

## Что работает (проверено вживую)
Локальная диктовка GigaAM выдала точные фразы (01/02.wav + реальный TTS), переключение
моделей, настоящая загрузка 247MB/Verify/Select/Delete-confirm, импорт валидный/невалидный,
cloud 401, онбординг завершается и конфиг сохраняется, трей/темы/позиции оверлея,
история/словарь CRUD, ru/en локали рендерятся без потери глифов.

## Предлагаемый порядок фиксов
- **F1 (P0):** онбординг (hotkey, mic test, try-it/skip), ошибки/статус-бар (цвет/контраст/
  layout, очистка stale error, санитизация текстов ошибок), Save-кнопка (sticky header,
  dirty + сохранено, inline-валидация чисел, ошибки рядом с полем), local/cloud state
  consistency + broken warm engine, overlay pill/idle/прозрачность.
- **F2 (P1):** рестайлинг Settings из `research/settings-redesign/SYNTHESIS.md` (секции,
  Advanced, удаление мёртвых/дублей, grid, Cloud/Local раскладка, import/verify/delete
  микро-UX, каталог-чек заглушка, min window size, нативные контролы, ru-копия).
- **F3 (P2):** History/Dictionary/Onboarding-полировка.
