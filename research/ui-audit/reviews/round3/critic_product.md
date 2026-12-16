# Round-4 Product / KISS & Executability Critic — Plan v3 (16 tasks)

Reviewer: fresh-context product/KISS & executability critic (round 4).
Target: `.pi/plans/settings-ui-fixes.md` v3, `research/ui-audit/FIX_PLAN.md`,
`research/ui-audit/reviews/round2/critic_{completeness,feasibility,product}.md`.
Read-only review; no project files modified.

## Verdict: **NEEDS-MINOR-EDITS**

v3 is now directionally executable and resolves every *major* round-3 product decision
(provider 2-way, Model Select dirty+Save, retention, VAD, always_on_microphone, overlay
defaults/compat, check_for_update placement, native selects caveat, close/hide/tray/
single-instance, onboarding outcome, llm.api_key direction, overlay reinit verify). Scope
is right and KISS-sane; cuts are mostly explicit.

What still blocks clean `/ado` execution is **not new scope** — it is:
1. **Five "either/or" decisions still left inside Acceptance text** (llm.api_key in T15,
   LLM placement in T10, always_on_microphone disabled-vs-hidden, VAD "last non-none
   backend" that is unimplementable as written, retention legacy `never` vs no-op) plus
   **four undecided working fields** listed as "явные решения" in T10 without stating the
   decision (`history_enabled`, `min_recording_ms`, `llm.provider`, `crash_diagnostics_status`).
2. **Dependency bugs / duplicated ownership** across Tasks 4, 9, 10, 11, 12, 13, 15, 16
   (setup-card cannot mount in "Transcription" before T10 creates it; T10 consumes T4/T9
   output without depending on them; T12 edits `LocalModelsPanel` after T11 polishes it;
   T16's smoke gate covers T12–T15 but only depends on T10/11; T9 uses T3's unsaved guard).
3. **Verification is close but not yet a gate**: stale `cargo ... status` filter, existing
   e2e specs that will break (`tray-menu`, `settings`, `settings-save`, overlay specs) are
   not listed, `bun run lint` missing, desktop-compositor check has no owner/evidence,
   container gate omits VAD migration / unconfigured-run-again / auto-type guard /
   diagnostics-export states.

None are architectural; ~20 small exact text edits below make it **READY-TO-EXECUTE**.

---

## 1. Product decisions: resolved vs still ambiguous

| Decision | v3 status | Still open / issue | Fix |
|---|---|---|---|
| Provider 2-way (Cloud + optional endpoint / Local) | Resolved | — | none |
| Model Select dirty+Save | Resolved (T5, e2e updated) | — | none |
| Retention semantics | Mostly | Decisions say legacy `preserve_limit`+0 sanitized to `never` **"или no-op"**; T1 says "retention-семантика из решений" | Pick **load-normalize `preserve_limit` + `limit=0` → `retention_period=never`**; cleanup guard `preserve_limit && limit==0 → skip`; save rejects 0 under preserve_limit with localized error |
| VAD single toggle | Mostly | "on → последний non-none backend" is **unimplementable** if off writes `backend=none` (last non-none is lost unless a new persisted field is added); live DB legacy state `vad_enabled=true, vad_backend=none` read mapping unstated | On → `enabled=true` and `backend = silero` if silero model installed else `threshold`; OFF read mapping = `enabled==false OR backend==none`; add load/test for legacy `true/none` |
| always_on_microphone | Partial | "disabled/hidden" still either/or | **Disabled with reason "Not supported on this platform" on Linux/Windows; enabled on macOS** (matches disabled-with-reason pattern) |
| Overlay defaults / old profiles | Resolved | Duplicate test ownership T1 vs T8 (fresh profile == default) | T1 owns regression test/fixtures; T8 references it; T4 owns onboarding copy (no "pill" promise) with T8 just noting theme |
| check_for_update | Resolved placement + states | T10 acceptance says only "(состояния)" | Enumerate idle/checking/up-to-date/available/error + no auto-check on start in T10 acceptance |
| Native selects / folder picker | Resolved caveat | Folder picker still "fix **или** explicit wont-fix with workaround" | Accept either, but require the chosen outcome be recorded in the task's Verify/Notes with manual evidence (container/desktop) — no silent skip |
| Close/hide/tray/single-instance | Resolved | T9 consumes T3 unsaved guard but Depends only T1,T2 | Add T3 to T9 Depends; T3 owns guard hook, T9 only wires it |
| Onboarding outcome | Resolved | Setup-card/History guidance/Run-again duplicated T4/T10/T13 without ownership; T4 cannot mount "Settings → Transcription" before T10 creates that section | T4 = component + state + History guidance + Run-again action; T10 = mount/relocate in Transcription + Advanced entry; T13 = preserve History guidance |
| llm.api_key | Contradictory | Decisions say "fix copy, no behavior change"; T15 acceptance reopens "либо поддержать, либо честная copy" | Fix decision: **no behavior change**; live pipeline still requires `llm.api_key`; suggestions-only fallback documented; fix placeholder in `settingsRegistry.ts:485` + docs + registry test |
| LLM placement | Open | T10: "top-level **или** под Output"; T11 assumes under-Output rows | Pick **visible card under Output** (matching T11) and remove either/or |
| overlay reinit | Resolved | T15 Files still includes unrelated `src-tauri/src/commands/local_models.rs` | Remove from T15 Files |
| `history_enabled`, `min_recording_ms`, `llm.provider` custom providers, `crash_diagnostics_status` | **Open** | T10 says "явные решения:" but never states them; `min_recording_ms` contradicts itself (Advanced bullet includes `min`) | State exact dispositions (see edit for T10 below) |
| Broken local-model card | Open-ish | T12: "repair/re-download **или** clear scope" | Pick: broken card offers **Delete + Re-download** (when catalog has id), else Delete only; remove "or clear scope" |
| Footer hints / P2 polish | Not mentioned | FIX_PLAN P2 footer clickability/`w` hint neither planned nor cut | Add to explicit cut list ("footer shortcut hints — cut") |

Everything else in the round-2 list (RU pluralization, a11y targets, dark selects,
tray localization, diagnostics, audio_feedback, first-run unconfigured typed error,
History/Dictionary polish) is now concretely covered in T4/T9/T10/T11/T12/T13/T14.

---

## 2. Ordering / dependencies / scope

Sequential 1→16 mostly works, but these declarations are wrong or incomplete:

- **T4 → T10**: T4 acceptance puts setup-card in "Settings → Transcription", which does not
  exist until T10 restructures IA. Today's sections are Provider/Recording/Output/Overlay/
  VAD/LLM/History/Advanced. Make T4 build the component (mount temporarily in current
  Provider section or register via a flag) and T10 own final placement; T10 must depend on
  T4 (Run-again, setup-card) and T9 (Quit description, Post-processing toggle).
- **T10 Depends** is `5,6,8`; must be `4,5,6,8,9` (T10 places T4's setup-card/Run-again and
  T9's in-app Quit/Post-processing control; T10 also consumes T4 onboarding copy).
- **T9 Depends** is `1,2`; must add `3` (unsaved guard on Esc/hide/close is T3's mechanism).
- **T12 Depends** is `7,10`; must add `11` (both edit `LocalModelsPanel.tsx` and settings
  copy/a11y; T11 runs first, T12 must reuse its tokens/hit-target rules, not regress them).
  Alternatively remove `LocalModelsPanel.tsx` from T11 Files and scope it to T12 only —
  pick one; adding `11` is KISS.
- **T13 Depends** `7` — add note/Depends T4 to preserve the History setup guidance added in
  T4 (T13 already rewrites `HistoryPage.tsx` empty state).
- **T15** remove `src-tauri/src/commands/local_models.rs` from Files; it is not touched by
  any T15 acceptance item.
- **T16 Depends** `10,11` is wrong for a final gate: its smoke script asserts behaviors from
  T1–T9 and T12–T15. Make it `Depends: Task 12, Task 13, Task 14, Task 15 (выполнять
  последней; smoke охватывает T1–T15)`.
- **Duplicates to de-own**:
  - T1 vs T8 fresh-profile/default regression test → T1 only; T8 says "reuse test from T1".
  - T2 vs T4 missing-api-key emission/UI → T2 owns code + mapping + "Open Settings" action
    in error surface; T4 owns emitting the typed unconfigured error on hotkey/no setup + copy.
  - T4 vs T8 onboarding "pill" copy → T4 owns text, T8 owns theme/position facts.
  - T3 vs T9 unsaved guard → T3 owns hook, T9 consumes.
  - T10 vs T13 History empty state + setup card → T4 creates; T10 mounts in Settings;
    T13 preserves History variant.
- **Task size**: T10 is the largest (registry rewrite + 10 components + i18n + tests). It is
  still coherent as one task because all edits are in the same registry/section model; do
  not split, but add a Step ordering: registry skeleton → components → i18n/tests. T16 is
  also large but acceptable as final harness task; its container script should be authored
  earlier if possible (optional note).

---

## 3. User-visible completeness vs audits (gaps worth adding, small)

1. **Async result states for T10 surfaces** — diagnostics export success/failure + copy/
   reveal (no raw absolute path), profile export success/failure + OS-aware destination
   placeholder, update-check states, hotkey apply/reset confirmation. Currently only
   "localized validation/error" is stated for profiles; add success/failure/loading to
   T10 acceptance.
2. **`history_enabled`** — decide explicitly (recommended: toggle in History & Privacy,
   label "Save transcription history", since `output.rs` consumes it; if not desired,
   state "hidden, keep default true").
3. **`llm.provider` / custom providers** — decide: in LLM card under Output, show provider
   row + existing add/remove custom-provider controls at normal button sizes (T11 already
   says "provider/model/key rows"); state whether add/remove provider is in scope (it is
   currently only in T11's prompt-manager sentence).
4. **`crash_diagnostics_status`** — place runtime-conditional notice in Advanced/About
   (localized, no raw path), hidden when empty.
5. **`min_recording_ms`** — listed as undecided but Advanced timings already says
   "silence/max/hold/min"; make it T10 Advanced timings, remove from "явные решения".
6. **First-run/unconfigured**: T4's "unconfigured dictation gives typed error + Open
   Settings" is good; ensure History empty state guidance is in T13 acceptance text (it is
   only in T4 now; Task 13 rewrites History empty state and could drop it).
7. **Onboarding Step 1** copy matches Settings no-device Linux copy (T4 says matches
   Settings, good). No change.
8. **Cut list**: FIX_PLAN cut list has no footer hint mention; add "footer hint bar
   clickability / `w` key relabel — cut (P2)" or implement it; otherwise final audit will
   flag it unmapped.
9. **Existing e2e specs at risk** (see Verification): `tray-menu.spec.ts`,
   `settings.spec.ts`, `settings-save.spec.ts`, `overlay*.spec.ts` (idle-hide changes),
   `local-models.spec.ts` (dirty+Save). Plan only names `local-models.spec.ts`,
   `history.spec.ts`, `dictionary.spec.ts`.

No missing P0/P1 feature work beyond the above; do not add new scope.

---

## 4. Verification section: measurable? missing/overlapping

Positives: real-container gate is explicit, includes PulseAudio null-sink + fixture WAV,
fresh-launch provider==config.db, retention 0, corrupt config save, min-size clamp,
overlay idle hidden / REC visible, confirms, tray no-host, single-instance, RU copy,
separate desktop-compositor item. Good.

Gaps:
- **T2 Verify** `cargo test -p voice --lib status` — Rust has no `status` test module
  (status is frontend `src/lib/status.ts`); replace with actual named tests or
  `cargo test -p voice --lib` + `bunx vitest run src/lib/__tests__/status.test.ts`.
- **Existing e2e updates missing**: add `e2e/tray-menu.spec.ts`, `e2e/settings.spec.ts`,
  `e2e/settings-save.spec.ts`, overlay specs (`overlay*.spec.ts`) to the e2e verification
  line (or explicitly mark updated/skipped with reason).
- **`bun run lint`** missing from final gates (many files touched).
- **`cargo xwin check -p voice`** is not an established repo command/CI tool; mark
  "если доступно/для Windows-чувствительных правок" or drop.
- **Desktop-compositor check has no owner/evidence**: assign in T16 acceptance: checklist
  (overlay transparency, click-through hit-testing, drag grip, folder picker Ctrl+L, native
  select popup, History-search blackout and Margin-field black-frame repro) + evidence
  path + Xvfb/software-GL caveat.
- **Container gate missing checks** for: VAD migration live (`vad_enabled=true,
  vad_backend=none` shows off and toggling on selects silero/threshold), `Run onboarding
  again` preserves config and reopens onboarding, `llm.api_key` placeholder copy,
  suggestions using `llm.api_url`/`llm.model` (or automated test suffices),
  auto-type own-window guard (clipboard-only, no typing into Voxis), diagnostics/profile
  export success + failure, update check states, unconfigured dictation typed error +
  Open Settings (currently only "no-device hotkey" listed), `history_enabled` behavior if
  placed.
- **Overlap**: T16 acceptance duplicates the whole final Verification list; keep T16 as
  script author/executor and final Verification as the gate (fine, but make T16 say "script
  covers the Verification container items" to avoid drift).
- **Per-task verify**: T3 edits `tauri.conf.json` and e2e specs but Verify lacks e2e; at
  minimum add `cargo check -p voice` already present; real clamp lives in container gate —
  fine. T4 edits `src-tauri/**` and Verify has `cargo check` + onboarding tests — good.
  T5 good. T8 good. T9 fine. T10/11 no Rust. T12 good. T13/14 frontend only. T15 good.

---

## 5. Prioritized exact text edits (copy-paste ready)

### P0 — resolve open decisions (blocks deterministic coding/tests)

1. **Decisions, retention bullet** — replace "legacy `preserve_limit`+0 при load
   санитизируется в `never` (или no-op)" with:
   > legacy `preserve_limit`+0 при load нормализуется в `retention_period=never` (limit
   > сохраняется, UI скрывает); `cleanup_by_retention` при `preserve_limit` и `limit==0`
   > — no-op; save с `preserve_limit`+0 отклоняется локализованной ошибкой.

   **T1 Acceptance** replace "retention-семантика из решений" with:
   > retention: `preserve_limit` требует `limit ≥ 1`; `0` никогда не стирает историю
   > (cleanup guard + load normalize `preserve_limit`+0 → `never`); save отклоняет 0 под
   > `preserve_limit`; тесты load/save/cleanup со stored 0 и 3 записями.

2. **Decisions, VAD bullet** — replace "последний non-none backend (default silero, если
   модель есть, иначе threshold)" with:
   > on → `vad_enabled=true` + `vad_backend = silero` если silero-модель установлена,
   > иначе `threshold`; off → `vad_enabled=false` + `vad_backend=none`. Чтение: OFF если
   > `!vad_enabled || vad_backend==none` (legacy `true/none` = off). Тест миграции/чтения
   > legacy `true/none`.

   **T10 Acceptance** VAD clause: replace "пишет оба VAD-поля по решению, с миграцией/
   тестом" with the same mapping + "legacy `vad_enabled=true, vad_backend=none`
   отображается как off".

3. **T15 Acceptance** replace "`llm.api_key` placeholder/копия исправлены под фактическое
   поведение (fallback только в suggestions; решить документированно, live pipeline либо
   поддержать, либо честная copy) + registry test" with:
   > Решение зафиксировано: поведение не меняем — live pipeline требует `llm.api_key`,
   > fallback на основной ключ работает только в suggestions. Placeholder/копия в
   > `settingsRegistry.ts` (сейчас "Leave empty to use main API key") и docs честно
   > описывают это; registry-тест на текст/ключ.

   **T15 Files**: remove `src-tauri/src/commands/local_models.rs`; add
   `src/lib/__tests__/settingsRegistry.test.ts`.

4. **T10 Acceptance** replace "LLM post-processing видимый (top-level или под Output,
   prompts управляемо)" with:
   > LLM post-processing — видимая карточка под Output (не в Advanced): при disabled
   > collapsed, при enabled — provider/model/key rows + `Prompt: [..] · Manage prompts…`
   > (нормальные кнопки); custom providers add/remove в этой же карточке (или явно
   > скрыть, если вне скоупа — указать в notes).

5. **T10 Acceptance** replace "явные решения: `history_enabled`, `min_recording_ms`,
   `llm.provider`/custom providers, `crash_diagnostics_status`" with explicit list:
   > Явные решения: `history_enabled` — toggle «Save transcription history» в History &
   > Privacy (иначе скрыт, default true — выбрать и записать); `min_recording_ms` —
   > Advanced timings (silence/max/hold/min); `llm.provider`/custom providers — строки в
   > LLM-карточке + add/remove; `crash_diagnostics_status` — runtime-уведомление в
   > Advanced/About (скрыто, если пусто).

6. **T6/Decisions always_on_microphone** — replace "disabled/hidden там, где не работает
   (Linux/Windows)" with:
   > одно место — Advanced; на macOS enabled; на Linux/Windows disabled с причиной
   > «Not supported on this platform» (не hidden).

   **T6 Acceptance** update "`always_on_microphone` — Advanced, disabled/hidden по
   платформе" to "Advanced; disabled с причиной на Linux/Windows; enabled на macOS".

7. **T12 Acceptance** replace "broken card repair/re-download или clear scope" with:
   > broken card: кнопки Delete + Re-download (если catalog-id есть в каталоге), иначе
   > только Delete; без одновременного прогресса.

8. **Cut list** (FIX_PLAN "Сознательно НЕ делаем" / plan Context) add:
   > footer shortcut hints (кликабельность/`w`) — cut (P2).

### P0 — dependency/ownership fixes

9. **T4 Depends:** `Task 2` → `Task 2, Task 3`; add to T4 Acceptance/Steps:
   > Setup-card и History guidance — компонент/состояние создаются здесь; монтирование в
   > Settings (сначала в текущую секцию Provider, финально — в Transcription в Task 10).
   > Run-again действие и `first_run_completed=false` реализуются здесь; entry-кнопка в
   > Advanced/About — Task 10.

10. **T9 Depends:** `Task 1, Task 2` → `Task 1, Task 2, Task 3`; T9 Acceptance
    "unsaved guard" → "unsaved guard из Task 3 вызывается в close/hide handler".

11. **T10 Depends:** `Task 5, Task 6, Task 8` → `Task 4, Task 5, Task 6, Task 8, Task 9`.
    T10 Steps add: "0. Перенести setup-card/History guidance и Run-again entry (Task 4),
    in-app Quit/описание и Post-processing toggle (Task 9) в новую IA, не дублировать."

12. **T12 Depends:** `Task 10, Task 7` → `Task 7, Task 10, Task 11`; add Step 0:
    "reuse hit-target/CSS tokens из Task 11; не регрессировать a11y/копию".

13. **T13 Depends:** `Task 7` → `Task 7, Task 4`; T13 Acceptance add:
    > History empty-state guidance из Task 4 сохранён (No transcriptions yet — finish
    > setup…) + ссылка в Settings; при настроенном провайдере — обычный empty state.

14. **T16 Depends:** `Task 10, Task 11` → `Task 12, Task 13, Task 14, Task 15
    (выполнять последней; smoke покрывает T1–T15)`; Acceptance add:
    > Desktop-compositor checklist выполняется/фиксируется как отдельный manual
    > sign-off (overlay transparency, click-through hit-testing, drag grip, folder
    > picker Ctrl+L, native select popup, History-search blackout / Margin-field
    > black-frame repro) с путём к evidence и Xvfb/software-GL caveat.

15. **T8 Acceptance** duplicates T1 fresh-profile regression — replace "fresh profile ==
    `AppConfig::default()` (регресс-тест)" with "fresh profile == `AppConfig::default()`
    (регресс-тест из Task 1; здесь не дублировать)".

### P1 — verification / acceptance tightenings

16. **T2 Verify:** `cargo test -p voice --lib status` → `cargo test -p voice --lib` +
    `bunx vitest run src/lib/__tests__/status.test.ts` (или именованные Rust-тесты
    `error`/`status`, если появятся).

17. **T10 Acceptance** "check_for_update явно (состояния)" →:
    > `check_for_update` в Advanced/About (не в History & Privacy): состояния idle /
    > checking / up-to-date / available / error, без авточека при старте; ошибки
    > локализованы, без network-blaming.

18. **T10 Acceptance** diagnostics/profiles/update states — add:
    > Export Diagnostics и Share profile: loading/success/error состояния, результат
    > локализован без сырого абсолютного пути (copy/reveal, путь в tooltip); профили —
    > export-only, OS-aware placeholder, локализованная валидация/ошибка.

19. **T11 Acceptance** folder-picker clause — replace "fix или explicit wont-fix с
    workaround" with:
    > folder picker Ctrl+L flow: fix (usable path entry, Open enabled) ИЛИ explicit
    > wont-fix с documented workaround; выбранное решение и ручное evidence (контейнер/
    > desktop) записываются в отчёт задачи.

20. **T11 Acceptance** native-select decision — replace "нативные select/GTK —
    документированный caveat" with:
    > решение зафиксировано: native `<select>` popups и GTK folder dialog остаются
    > OS-themed — documented caveat в docs/README + скриншот в отчёте; custom combobox не
    > делаем.

21. **Verification, e2e line** replace with:
    > `e2e/settings-snapshots.spec.ts` + обновлённые существующие `e2e/local-models.spec.ts`,
    > `history.spec.ts`, `dictionary.spec.ts`, `settings.spec.ts`, `settings-save.spec.ts`,
    > `tray-menu.spec.ts` и затронутые `overlay*.spec.ts` — зелёные (или явно
    > задокументированный skip с причиной).

22. **Verification, add gates**:
    > - [ ] `bun run lint` — зелёный.
    > - [ ] `cargo xwin check -p voice` — опционально, только если доступно в окружении
    >   (Windows-чувствительных правок нет / перечислить).
    > - [ ] Container gate add: VAD legacy `true/none` → off + toggle → silero/threshold;
    >   `Run onboarding again` сохраняет конфиг и открывает онбординг; unconfigured
    >   hotkey → typed missing-api-key + Open Settings; diagnostics/profile export
    >   success+failure; update check states; `llm.api_key` placeholder; auto-type в
    >   собственное окно не печатает (clipboard-only); `history_enabled` (если размещён).

23. **T3 Acceptance** "unsaved guard на навигации/Esc/hide/close" — clarify ownership:
    > T3 реализует guard hook/API (dirty check + confirm); T9 подключает его в close/hide.
    **T3 Verify** add `bun run test:run` only (no Rust) — fine; T3 Files include
    `e2e/*settings*.spec.ts`, note in Steps "обновить `e2e/settings*.spec.ts` под новую
    раскладку Save/header".

---

## 6. Bottom line

No new features needed. Apply the ~23 text edits above (4 decision/contradiction fixes,
~7 dependency/ownership edits, ~10 verification/acceptance tightenings) and v3 is
**READY-TO-EXECUTE** for sequential `/ado` runs. The only genuinely risky items left are
product choices, all cheap to decide now: VAD "last non-none backend" (replace with
silero-else-threshold), LLM placement (under Output), always_on_microphone (disabled+
reason), and the four `T10` working-field dispositions (`history_enabled`,
`min_recording_ms`, `llm.provider`, `crash_diagnostics_status`).

Residual risks after edits: container smoke still cannot validate native GTK selects/
folder picker or real click-through (desktop-compositor manual sign-off required); snapshot
spec is layout regression only; Linux tray behavior testable only as no-host non-fatal.
