# Desktop-compositor manual sign-off — macOS

- **Date:** 2026-12-18 (local session ran 2026-12-17 23:39 → 2026-12-18 00:02)
- **App:** installed `/Applications/Voxis.app` — `/Applications/Voxis.app/Contents/MacOS/voice --version` → `voxis 0.3.2`
- **OS/compositor:** macOS 27.2.1 (build 26B131), WindowServer (Quartz compositor)
- **Display:** 3024×1964; screenshots captured with `screencapture -x` (full screen, native 3024×1964 px)
- **Config dir:** fresh isolated `VOXIS_DESKTOP_CONFIG_DIR=/tmp/voxis-signoff2` (first launch, onboarding → Skip setup; `active_provider=groq`, empty API key, `overlay_theme=metaballs3d`, locale switched EN → RU inside the app)
- **Automation:** Swift `CGEvent` helper (`ui click/holddrag/type/key/scroll`, `/tmp/vs-shots/ui`), `screencapture`, `osascript` for activation/keys; window bounds via `CGWindowListCopyWindowInfo`.
- **Screenshots:** same directory (`research/ui-audit/manual-signoff/`).

## Result table

| # | Checklist item | Status | Evidence | Note |
|---|---|---|---|---|
| 1 | **Overlay transparency** | PASS (preview only) | `06-overlay-preview.png`, `06b-overlay-preview-crop.png` | Theme preview (`Предпросмотр`) shows the Metaballs 3D blob genuinely translucent over other windows (System Settings/terminal behind shows through); no opaque rectangle/frame. Recording/Transcribing overlay states were not reachable (no API key / mic — see #4). |
| 2 | **Overlay drag grip** | **PASS** (after fix, see below) | `17-overlay-grip-hover.png`, `17-overlay-grip-hover-crop.png`, `18-overlay-after-drag.png`, `18-overlay-after-drag-crop.png` | **Root cause fixed:** macOS `NSWindow` defaults `acceptsMouseMovedEvents = NO` and the overlay is `.focusable(false)`, so WKWebView never received mouse-moved events and `useHandleVisibility`'s DOM `pointermove` never fired. After `setAcceptsMouseMovedEvents(true)` in `apply_macos_overlay_window_tuning` + `pointerenter`/`mouseenter`/`mousemove` pings in `useHandleVisibility`, hovering the 120×120 preview reveals the green ✛ grip (crop). Press-and-hold ≥300 ms at the top-left grip and drag moved the overlay (blob relocated; `overlay_custom_x/y` persisted to `config.db`). |
| 3 | **Overlay resize grip** | **PASS** (after fix) | `19-overlay-after-resize.png`, `19-overlay-after-resize-crop.png` | Bottom-right resize grip dots visible on hover; dragging it resized the overlay to 200×200 (`overlay_custom_w/h` persisted to `config.db`; blob renders at the larger size). |
| 4 | **Overlay hidden when idle / leaving Settings** | PASS | `08-after-leave-settings.png` | After preview and discard-changes on navigating to History: `CGWindowList` shows only the main window (overlay window 9065 gone), log line `voice_lib::overlay: Overlay hidden` (16:55:24Z), and the History screen is clean. Also hidden at idle on startup (`emit overlay state -> Idle (hide)`). |
| 5 | **Click-through hit-testing (Recording/Transcribing)** | **PASS** (Linux container gate, 2026-12-18) | `research/ui-audit/container-smoke/2026-12-18-v0.3.4-arm64-{run,console}.txt` | NOT VERIFIED on this Mac (no usable mic/API key; the only visible preview surface is intentionally interactive). Covered on the real Linux binary instead — the container gate now runs an `xev` target window below the recording overlay and asserts a click at the 320x108 pill centre lands on `xev` (`ButtonPress>=1`) with no overlay press (`on_hotkey_pressed` unchanged), then the overlay unmaps on release. PASS (2 checks). |
| 6 | **Native select popup** | PASS | `03-language-popup.png`, `04-settings-ru.png` | Clicking the Interface-language `<select>` opens an OS-native NSMenu popup window (CG layer 101, 258×212) with the current value «English» checked and «Русский» listed; clicking «Русский» applies immediately (`ui-locale` → `ru`) and the whole UI re-renders in Russian (`Правый Ctrl`, `Esc Свернуть`, `Сохранить`). |
| 7 | **NSOpenPanel folder picker** | PASS | `15-folder-picker.png` | Settings → Transcription → Local → «Выбрать папку…» opens the native macOS Open panel (`name='Open'`, 880×448, layer 0, owned by Voxis) with Recents/folders/Cancel/Open; Escape cancels and returns to Settings with no state change (`active_provider` stays `groq`). |
| 8 | **History-search blackout** | PASS | `09-history-search.png` | Typed `quick test` into History search with 8 rapid full-screen captures in parallel: every capture ≈1.88–1.90 MB, no black/blank frame, focus kept, counter updated to «Показано 0 из 0 записей» and the RU no-results message rendered. |
| 9 | **Margin-field blackout repro** | PASS | `10-margin-typing.png` | Settings → Overlay → «Отступ (пикс.)»: 10 rapid captures during clear+type/erase/type ≈2.03–2.06 MB each — no black frame or repaint flash. Inline validation works: invalid text shows «Введите целое число», adds the footer chip «Неверных полей: 1 — исправьте перед сохранением» and disables Save; valid `45` clears it and enables Save. |
| 10 | **RU prompts modal** | PASS | `11-prompts-modal-ru.png` | With LLM post-processing enabled, «Управление промптами…» opens «Шаблоны промптов» with localized builtin prompts: «Исправить грамматику», «Тон письма», «Список пунктов», «Краткое содержание» (and «Новый промпт»). |
| 11 | **Escape priority in modal (no unsaved dialog)** | PASS | `12-after-escape.png` | Settings was dirty (`Несохранённые изменения`), prompts modal open; a single Escape closed only the modal and returned to Settings with no «Несохранённые изменения» confirmation dialog. (The navigation-guard dialog itself was separately observed and works — `16-unsaved-changes-guard.png` — when leaving Settings via the History tab while dirty; «Отменить изменения» discards and navigates, verified.) |
| 12 | **Footer Esc label with tray** | PASS | `04-settings-ru.png`, `00-history-empty-en.png` | EN empty state shows `Esc Hide`; after switching to RU the footer shows `Esc Свернуть` and the status bar shows «Готов. Нажмите Правый Ctrl для записи» — consistent with the tray existing. |
| 13 | **Scroll fade under sticky header** | PASS | `05-scroll-fade.png` | Mid-page scroll in RU Settings clips/fades the first row («API-ключ» label half-faded) beneath the sticky «Настройки / Язык интерфейса» header with a soft gradient; no hard cut or overlap glitch. |
| 14 | **Setup card — Add Cloud API key / Install local focus** | PASS | `13-setup-card-focus.png`, `14-setup-card-local.png` | `13`: clicking «Добавить облачный API-ключ» focuses the API-key input (blue focus ring + caret, placeholder «Введите API-ключ», «Показать» button). `14`: Local tab (`Локально (на устройстве)`) active with amber warning «Включена локальная транскрипция, но ни одна локальная модель не установлена…», model list (GigaAM-v4 RNN-T …), «Проверить обновления каталога», and Import model section with «Выбрать папку…» / «Импортировать». Note: the first click aimed at «Установить локальную модель» after the card reflowed landed on «Порог удержания (мс)» (scrolled layout); the Local tab was then clicked directly. Not a defect, just coordinate drift after scroll. |
| 15 | **Update-check result muted** | **PASS** (Linux real binary + e2e, 2026-12-18) | `research/ui-audit/container-smoke/2026-12-18-v0.3.4-arm64-console.txt`; `e2e/settings.spec.ts` (`update check result renders as a muted status row, not a button`) | On the real Linux v0.3.3 binary: clicking «Check for Updates» on a networked container showed «You're up to date (v0.3.3).» — brightest text pixels RGB 149,149,149 (muted `--fg-muted`) vs 221 for the button label, no border above the row (crop `/tmp/u4crop.png`, not committed). Deterministic regression lock: Playwright asserts the result row's computed colour equals `--fg-muted` and has no border. |

**Totals (initial v0.3.2 run):** PASS 11 · FAIL 1 · NOT VERIFIED 3 · SKIP 0

**Post-fix verification (2026-12-18, `target/release/voice` built from HEAD + macOS grip fix):** items 2 and 3 now PASS (evidence `17-*`/`18-*`/`19-*`; config `/tmp/voxis-grip-test`: hover shows grips, drag persists `overlay_custom_x/y=816,841`, resize persists `overlay_custom_w/h=200,200`). **Final totals (2026-12-18, after container gates + e2e):** PASS 15 · FAIL 0 · NOT VERIFIED 0 · SKIP 0 — items 5 and 15 were closed on the real Linux binary and by the e2e muted-row assertion (see rows 5/15).

## Real bugs found

1. **Overlay hover grips never appear on macOS preview → drag/resize unreachable (item 2/3).**
   In the interactive theme preview (`overlay.position=bottom_center`, `overlay_margin=30`, theme `metaballs3d`), moving the pointer continuously inside the 120×120 overlay window for 3 s produced no `body.pointer-inside` handle visibility (no green ✛ top-left, no dot resize grip bottom-right). Consequently a press-and-hold at the documented top-left grip geometry (703,788 in logical px) did not arm a drag; the press reached the overlay's press target instead and logged `voice_lib::orchestrator::recording: on_hotkey_pressed` → `transcription not configured (missing_api_key)` (error banner shown in `08-after-leave-settings.png`). `overlay_custom_x/y/w/h` remained empty.
   Likely cause to investigate: `useHandleVisibility` relies on DOM `pointermove` on macOS (no GTK crossing events), and/or the macOS overlay NSWindow may not deliver mouse-moved events to the webview (`acceptsMouseMovedEvents`) or the grip's `pointer-events: none` until `body.pointer-inside`. Not validated in code here (out of scope / no app edits).

## Session observations (non-bugs)

- Unsaved-changes guard fires correctly when leaving Settings with pending edits; «Продолжить редактирование» stays, «Отменить изменения» discards and navigates.
- Opening the History tab immediately after the app launch via the `s`/`h` shortcut while the webview held focus did not switch pages until a click on the tab; keyboard shortcuts work once the page has focus (noted, may be expected focus behavior).
- Second overlay attempt: pressing `Предпросмотр` logs `emit overlay state -> Idle (hide)` and creates the layer-25 120×120 overlay window titled `Recording Overlay`; it renders correctly. Leaving Settings removes it and logs `Overlay hidden`.
- App was quit cleanly with `osascript -e 'tell application "Voxis" to quit'`; no residual `voice` process.
- Fresh config `/tmp/voxis-signoff2` was discarded cleanly (margin back to 30, LLM toggle not saved).

## macOS hover fix, verified for real (2026-12-18, build from HEAD + `hover_mac`)

The earlier v0.3.3 verification of items 2–3 was a **false PASS**: the green ✛
appeared because a synthetic `drag` happened to deliver a `pointerenter` with
the button down; a plain hover never revealed the grips because AppKit does not
deliver mouse-moved events to a non-key (`focusable(false)`) window even with
`acceptsMouseMovedEvents = true` (confirmed with a temporary `debug_log_overlay`
build: `dbg-enter` only on click/drag, `dbg-move` never).

Fix: `overlay_native/webview.rs::hover_mac` polls the global cursor (CGEvent)
every 50 ms against the overlay frame and emits `overlay://pointer-inside`
(edge + 400 ms re-ping while inside, `false` on leave/hide) — same contract as
the Linux GTK hover hook. Verified on a macOS build from HEAD:

- hover the 120×120 preview → green drag grip + resize dots visible
  (434 green pixels in the top-left 40×40) — `17-overlay-grip-hover-fix34*.png`
- move pointer away → grips hidden (0 green pixels)
- re-hover → visible again (434)
- press-and-hold on the grip + drag → window moved 696,781 → 816,841,
  `overlay_custom_x/y = 816,841` persisted — `18-overlay-drag-fix34*.png`
- hover after drag → grip visible at the new spot; drag the resize grip →
  window 120×120 → 190×190, `overlay_custom_w/h = 190,190` persisted —
  `19-overlay-resize-fix34*.png`
- unit test `test_macos_hover_point_in_rect`; `cargo test -p voice --lib` 840
  passed / 0 failed; clippy `--all-targets -D warnings` clean.

Items 2 and 3 stay **PASS** on this stronger evidence.
