# Round-6 FINAL UI/UX critic — real Voxis v0.3.1 Linux GUI (Arch container, xdotool + screenshots + OCR)

**Verdict: PASS with minor UI polish remaining** — release binary v0.3.1 was driven through
onboarding, first-run History, unconfigured Settings, Cloud/Local switching, Local models,
LLM card + prompts modal, Output/Overlay, History & Privacy, Advanced & About (update check),
and a full RU walk. The settings redesign and RU localization hold up; no blocking/critical
visual defects found. 4 Medium + 6 Low polish issues listed below, all with screenshots.

Environment: Arch Linux `linux/amd64` container, Xvfb 1280×900×24, release binary
`voxis-linux-x64-gui` (v0.3.1, sha from GitHub release), resources from
`Voxis_0.3.1_amd64.deb` (`silero_vad_v4.onnx`, `THIRD_PARTY_NOTICES.md`) in `/app/resources`,
no window manager / no tray host (Esc quits), `WEBKIT_DISABLE_COMPOSITING_MODE=1
LIBGL_ALWAYS_SOFTWARE=1 GDK_BACKEND=x11`. Screenshots in
`research/ui-audit/reviews/round5/ui-shots/` (prefix numbers below). Method: real xdotool
mousemove/click/key + ImageMagick root captures + Tesseract eng/rus tsv for coordinates.

---

## Findings (prioritized)

### Medium

**M1. Built-in LLM prompt templates stay English in the RU UI, and the prompt picker clips.**
- Evidence: `27-prompts-modal-ru.png`, `26-ru-llm-prompts.png`.
- Repro: RU → Settings → enable LLM post-processing → `Управление промптами…`. Modal chrome is
  RU (`Шаблоны промптов`, `Активный промпт:`, `Новый промпт`, `Удалить`), but every built-in
  template name/body is English: `Fix grammar` / `Fix grammar and punctuation in transcribed
  speech. Return ONLY the corrected text, no commentary.`, `Email tone`, `Bullet list`,
  `Summarize`. In RU a fresh user sees an entirely English prompt list inside an otherwise
  localized modal.
- Also in the LLM card: the `Промпт:` select shows `— Использовать прежний llm.prompt` clipped
  mid-word without ellipsis (`— Использовать прежний llm.prompt` + stray `.` at the right edge),
  and the active-prompt select in the modal shows `— Использовать п` clipped.
- Expected: built-in prompt names/bodies localized (or shown with their language tag and a
  localized hint); selects at least ellipsize instead of cutting mid-word.

**M2. Pressing Escape inside the prompts modal opens the page-level "Unsaved changes" dialog on top of it.**
- Evidence: `27-prompts-modal-ru.png` → `28-advanced-ru.png`.
- Repro: EN or RU → enable LLM post-processing (Settings is now dirty) → open `Manage prompts…`
  → press Escape. The prompt modal stays open and a second modal `Unsaved changes / Discard
  changes / Keep editing` is stacked over it; Escape never closes the prompt modal itself.
  (In `28` both overlays are visible at once.)
- Expected: Escape closes the topmost modal (prompts) first; unsaved guard only fires on page
  leave/close.
- Related observation (expected, not a bug): confirming "Discard changes" in this no-tray
  container quits the app (black screen, process gone) — that matches the documented no-tray
  Esc/close contract; note only that the black frame is jarring with no fade/message.

**M3. "Esc Hide" footer hint contradicts the no-tray behavior (Esc quits).**
- Evidence: `05-settings-unconf.png` (EN footer `c Copy  Esc Hide`), `16-ru-top.png` (RU footer
  `c Копировать  Esc Свернуть`), `43-adv-bottom3.png` (Advanced copy correctly says
  "В системах без трея закрытие завершает работу" / EN equivalent), app log
  `system tray unavailable (no StatusNotifier/AppIndicator host); close/Esc will quit`.
- Repro: launch in any session without a StatusNotifier host; look at the footer while the
  Advanced section itself states that closing quits in that case. Pressing Esc quits.
- Expected: footer hint (and status) should reflect the actual close action (Quit) or hide the
  hint when no tray host is present. This is the same class of "no-tray copy mismatch" the
  plan fixed for X/Esc in Rust, left in the footer string.

**M4. Content scrolls under the sticky Settings header and is visibly sliced at the top of the grid.**
- Evidence: `18-ru-local-panel.png` (top left: line `использовать эту настройку.` half-clipped
  in a border box above `Вывод`), `09-local-after-card.png` (top card title
  `whisper large-v3-turbo (multilingual, int8)` cut off at the very top), `43-adv-bottom3.png`
  (top right: `Экспортировать файл профиля` button sliced mid-label), `13-settings-reload.png`
  (thin empty card border sliver above `История и приватность`).
- Repro: Settings → scroll the grid down ~1 page in either column. The top row's content is
  cut mid-line by the scroll viewport while the sticky header/footer stay put; the visible
  sliver looks like a broken empty box in several scroll positions.
- Expected: add top padding/mask (or clip with an opaque scroll-edge/fade) so scrolled content
  never peeks above the grid under the header.

### Low

**L1. Theme action buttons wrap to two lines in RU and become uneven heights.**
- Evidence: `18-ru-local-panel.png`, `24-ru-llm.png` (`Предпросмотр` single line vs
  `Перезагрузить +\nпредпросмотр` and `Экспортировать для\nредактирования` two lines, all
  squeezed into one row; EN `12-output-bottom` equivalent is single-line).
- Repro: RU → Overlay/Theme buttons. Expected: allow the row to wrap as a group, shorten RU
  labels, or use icons+tooltip so button heights stay equal.

**L2. LLM provider "+" (add provider) target is tiny.**
- Evidence: `25-ru-llm-enabled.png` — `+` button next to `Groq` select is ~24×30 px, below the
  32px icon-button target accepted in Task 11. Repro: RU/EN → enable LLM → look at the `+`
  right of `Провайдер LLM`.

**L3. Read-only LLM API URL is clipped without ellipsis.**
- Evidence: `25-ru-llm-enabled.png` — `https://api.groq.com/openai/v1/chat/completion` is cut
  mid-URL (`completion` losing the final `s`) at the field edge. Expected: ellipsis or
  horizontal scroll/title tooltip on the read-only field.

**L4. Setup card and Local warning duplicate the same guidance.**
- Evidence: `17-ru-card-panel.png` — `Завершите настройку…` card and amber
  `Включена локальная транскрипция, но ни одна локальная модель не установлена…` banner are
  both shown when Local is selected with no model. Repro: fresh config → Settings →
  click `Установить локальную модель`. Acceptable but redundant; card could collapse to just
  the amber banner or hide its first paragraph.

**L5. Onboarding step 1 still tells Linux users the OS may ask for microphone permission.**
- Evidence: `01-first.png` — "Click below to test audio capture. Your OS may ask for microphone
  permission if it hasn't already." On Linux the actual failure copy (`02-testmic.png`) is
  correctly Linux-aware ("Could not list audio devices. Connect a microphone and try again.").
  Expected: platform-aware step-1 hint (Linux: "if no device is found, connect a microphone").

**L6. Update-check result is visually indistinguishable from a button.**
- Evidence: `45-update-result.png` — `У вас последняя версия (v0.3.1).` renders as a full-width
  bordered box identical in shape/border to the `Проверить обновления` button above it.
  Expected: status-row styling (muted text/icon, no button border).

---

## Claimed v0.3.1 UI-polish items — verified on the real binary

| Claim | Result | Evidence |
|---|---|---|
| 6 Settings sections + collapsed Advanced | Verified | `06`/`14`/`33`/`43` (Transcription, Recording & Hotkey, Output, Overlay, History & Privacy, Advanced & About collapsed with chevron; expands on row/chevron click — note a click on the chevron/right area took ~2 clicks on freshly expanded layout) |
| RU i18n of settings chrome | Verified except built-in prompt content (M1) | `16`,`17`,`18`,`24`,`25`,`26`,`30` — headings, labels, descriptions, hints, select options (`По умолчанию`, `Правый Ctrl`, `Удерживайте для диктовки`, `Выкл (не отправлять)`), status bar `Готов. Нажмите Правый Ctrl для записи`, footer nav, errors (`Не удалось получить список аудиоустройств…`), save footer (`Сохранить`, `Нет несохранённых изменений`) |
| Localized hotkey labels (Linux Ctrl/Super, RU «Правый Ctrl») | Verified for Ctrl (Right) | `06`/`16`/`17`; EN shows `Ctrl (Right)`, RU `Правый Ctrl`; status bar and onboarding Step 2/3 copies match |
| Actionable setup card (unconfigured) | Verified | `06` (EN) and `16`/`17` (RU) card with two actions; `07-addkey-click.png` — `Add Cloud API key` focuses the API Key field (blue focus ring) and scrolls it into view; `09-local-after-card.png` — `Install a Local model` switches to Local and scrolls to the Import/Models area, marks Unsaved changes (not persisted until Save) |
| Muted disabled Save | Verified | `34-ru-bottom.png`/`33` (`Нет несохранённых изменений`, Save grey/muted) vs `16`/`17`/`25` (Unsaved changes orange text, Save bright blue) |
| Cloud/Local toggling (pending until Save) | Verified | `14`/`17` Local selected with amber "no local model" warning + unsaved marker; `08`-`09` switch without persisting; fresh launch/relaunch stays on Cloud (`31-relaunch.png`) |
| Local models panel | Partially verified | `09`/`10` — catalog card `whisper large-v3-turbo (multilingual, int8)` with Not installed, 1036.0 MB, License MIT, Languages, English translation supported, Download primary; Import model input + `Choose folder…`/`Import` + Ctrl+L workaround tip; `Select an installed local model…` disabled hint. No installed fixture downloaded (offline budget); download/verify/delete not exercised live this round |
| LLM card collapsed under Output, enabled expands provider/model/URL/key + Prompt/Manage prompts | Verified | `10`/`24` (collapsed), `25` (enabled: Провайдер LLM, Модель LLM, URL API, API-ключ LLM + localized placeholder `Обязателен для LLM-постобработки` + hint, Промпт select, `Управление промптами…`) |
| Manage prompts modal | Works; RU chrome localized; defects M1/M2 | `27` |
| Overlay preview/theme buttons | Buttons localized; preview effect not observable headless | `10`/`18` (theme select `Metaballs 3D`, `Предпросмотр` / `Перезагрузить + предпросмотр` / `Экспортировать для редактирования`); Xvfb overlay transparency caveat — clicking Preview produced no visible overlay in root capture |
| History empty-state guidance + Open Settings link (EN/RU) | Verified | `05` (EN) and `31` (RU) — guidance copy localized, blue `Open Settings` / `Открыть настройки` link; 0 entries pluralized (`0 записей`) |
| Advanced/About: diagnostics, profile export, update check, version, Run onboarding again, Quit | Verified for version/update check/run-again/quit; diagnostics/profile export cards not clicked this round | `43` (VAD, timings, `Проверить обновления` + `Версия 0.3.1` + `Запустить онбординг снова` + `Выйти из Voxis`, tray explanation correct), `45` (up-to-date state `У вас последняя версия (v0.3.1).` after real GitHub API call), `49-onboard2.png` + log `save_config called, hotkey: ctrl_r` (clicking `Запустить онбординг снова` saved config unchanged and opened the RU onboarding: `Добро пожаловать в Voxis`, `Шаг 1 · Микрофон`, `Пропустить настройку`, `Далее →`). Export diagnostics/profile buttons visible in `40`/`43` but their success/error flows were not re-run here (covered by container-smoke evidence). Overlay idle/recording states were not exercised live: the container has no audio device (`Could not list audio devices`), so the hotkey cannot start a recording; preview click (`11-preview.png`) produced no visible overlay under Xvfb (documented compositor caveat)
| Onboarding honest copy + real capture probe | Verified | `01` Step 1, `02` real probe failure + `Continue anyway` + red Linux-aware error, `03` Step 2 hotkey (`Ctrl (Right)`), `04` Step 3 honest "add key or install Local model in Settings" copy with no impossible Try-it promise |
| Onboarding Skip/Close, focus, primary buttons | Visually clean | `01`–`04` centered card, active tab underline, 1 blue primary per step, Skip setup secondary |

## Notes / non-findings
- No clipping/horizontal overflow at 1280×900 in either locale; Save sits inside the content
  gutter right of the scrollbar and never collides with the footer.
- Contrast: body/description text and amber/red inline states are legible on the dark cards;
  blue primary and muted disabled Save are clearly distinguishable.
- No-tray quirk: `Esc` quits and the window disappears to a black root (documented contract);
  not counted as a defect.
- Run onboarding again works from RU Advanced: button click calls `save_config` (hotkey unchanged) and navigates to the localized onboarding card (`49-onboard2.png`). Two earlier clicks at y≈505/510 missed the button (hit the label/description text above it), so the hit area is exactly the button row, not the whole card.
- Native `<select>` popups were not screenshotted open (X11/GTK popup under Xvfb); keyboard
  Down+Return did not visibly change the Auto-submit select in `19`/`20` (value stayed
  `Выкл (не отправлять)`), likely popup not opening under Xvfb — worth a desktop check, not
  counted as a confirmed bug.
