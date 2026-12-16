# Round-2 Product / Accessibility / Regression Critic — Voxis v0.2.2 Linux GUI

**Reviewer role:** product / accessibility / regression critic (fresh context, round 2).
**Subject:** `research/ui-audit/FIX_PLAN.md` vs the real v0.2.2 Linux GUI.
**Live environment:** own Arch container `prod-rev` (OrbStack, `archlinux:latest`, amd64), Xvfb `:99` 1280×900, real release binary `voxis-linux-x64-gui` (`/app/voice`), `silero_vad_v4.onnx` + `THIRD_PARTY_NOTICES.md` from `Voxis_0.2.2_amd64.deb`, WebKitGTK 2.54.x under Rosetta, no audio device, no compositor, no window manager.
**Method:** fresh profile → real onboarding clicks/Tab keys → Settings (Cloud + scroll + native selects + resize + locale switch) → Dictionary → seeded History (`history.db` via sqlite; 3 entries) → real Clear/Generate/learning-mode interactions. App source read-only; no source modified.
**Screenshots:** `research/ui-audit/reviews/round1/product-shots/` (index at end).

---

## 0. Verdict (short)

`FIX_PLAN.md` is directionally right and covers most audit findings, but **it mis-ranks several data-loss / state-integrity bugs as P2, hides first-class user journeys (self-hosted endpoint, LLM, first-run provider setup) inside "Advanced", and contains at least one internal contradiction and multiple untestable acceptance lines**. It also misses several real product/a11y regressions confirmed live in round 2:

- **History "Clear" wiped 3 entries with no visible confirmation** (`window.confirm` never surfaced; `window.confirm` is also used by Dictionary entry delete).
- **Typing into History search caused a full-window black/blank frame** (~1 s; captures only the idle overlay strip) before recovering.
- **Fresh-profile defaults drift from code defaults**: `config.db` gets `overlay_position=bottom_left`, `overlay_theme=default`, while `consts.rs` / config tests assert `bottom_center` + `metaballs3d` (F1.4 assumes the code defaults). Source clue: frontend tests also expect `position: "bottom_left"` (`src/lib/__tests__/config.test.ts:30`) and `crates/voxis-core/src/storage/fixtures/pre_t1/config_db.sql:42` seeds `overlay_position=bottom_left`; the first-run/legacy path (not backend defaults) wins.
- **Onboarding has no first-run provider outcome**: it ends with Cloud selected, no API key, no model — first dictation is guaranteed to fail. FIX_PLAN fixes the wording/mic test but not the outcome.
- **No keyboard-accessible exit/close story**: tray is the only Quit/Show surface, its labels are English-only dev-flavoured ("Demo Overlay"), and on Linux desktops without an AppIndicator host there is no tray at all.

Priorities need a small reshuffle (data-loss to F1; cut/defer scope from F1) and the Settings IA needs 4 concrete corrections before implementation (see §4).

---

## 1. Accessibility, keyboard, contrast, targets, native controls, window sizing

### 1.1 Verified live (new / refreshed evidence)

| Check | Result | Evidence |
|---|---|---|
| Onboarding keyboard reachability | Only **2 tab stops** on Step 1 (`Test microphone`, `Next →`). Step labels `1. Microphone / 2. Hotkey / 3. Try it` are inert spans (not focusable, not clickable). Focus ring appears but is a very subtle 1-px light border. Tab 3 shows **no visible focus indicator** (focus moves to a non-visible/scroll target). | `05-onboarding-focus-tabs.png` (Tab 1 → Test mic, Tab 2 → Next, Tab 3 → none) |
| Onboarding false mic success | Clicking **Test microphone** with zero audio devices yields `☑ Microphone access granted`; Settings → Recording later says `Could not list audio devices. Check microphone permission.` | `02-onboarding-mic-granted.png`, `07-settings-top.png` |
| Onboarding wrong hotkey | Step 2/3 copy: `By default you hold AltGr (right Alt)…` / `Hold AltGr in any text field…`; actual status bar `Press Ctrl (Right) to record`, config `hotkey=ctrl_r`, log `Hotkey listener started: ctrl_r`. Also duplicated in `ru.json` lines 317–319 and in Hold Threshold helper (`(e.g. AltGr+R)`). | `03-onboarding-hotkey-altgr.png`, `04-onboarding-try-it.png` |
| Onboarding "Try it" | Step 3 is prose only + `Back` / `Done — take me to the app`; no input field, no hotkey check, no live feedback. No Skip/Close anywhere (source `OnboardingPage.tsx` has no skip handler/button). | `04-onboarding-try-it.png` |
| Onboarding visual | Content is a ~400×250 cluster in the top-left of a 900×700 dark card; buttons are unstyled small system buttons; `Next`/`Done` have no primary accent. | `01-onboarding-step1.png`, `03/04` |
| Idle overlay | 2-px blue dashed strip visible at bottom-left on **every** page including onboarding and Settings; `overlay` X window mapped at idle. | bottom-left of `01`, `07`, `11`, `12`, `13`, `17`, `21` |
| Save button clipping | Save button's right edge is physically covered by the 8-px scrollbar rail (works in EN and RU "Сохранить"; worse in narrow windows). Save scrolls out of view; no sticky header/footer; no dirty/saved state. | `08-save-clipped.png` (zoom), `07-settings-top.png`, `11-settings-ru.png` |
| Native selects | Native `<select>` popups open **white with black text** on the dark app (Hotkey list, language list; same for Position/Theme/Learning mode per prior audits). This is system/WebKitGTK rendering, not app-styled. | `09-select-hotkey-light.png`, `10-select-lang-light.png`, `20-settings-mid.png` |
| Native confirms | History **Clear** deleted 3 entries immediately with **no dialog captured/visible** — `window.confirm()` in WebKitGTK/Tauri returned true silently. Same pattern in `DictionaryEntry.tsx:43`. | `19-history-cleared-no-confirm.png` |
| Min window size | App allows 500×400 and 350×250. At 500×400 cards clip mid-content, header controls collide/are under scrollbar, no scrollbar affordance visible. At 350×250 only tabs+footer+clipped header remain; body invisible. No `minWidth/minHeight` in `tauri.conf.json` (only overlay webview `min_width`). | `12-window-500x400.png`, `13-window-350x250.png` |
| Contrast failures (from prior measurements, confirmed visually) | Header error `#ff0000` on `#1e90ff` = 1.24:1; status error white on `#ff0000` = 4.0:1; inline error `#ff0000` on `#1c1c1c` = 4.26:1. In `15-dictionary-generate-error.png` the red error on dark grey is visibly low-contrast and 11–12 px. | `15-dictionary-generate-error.png`, area-c §10 |
| Tiny targets / tiny text | Switches 32×16 (10-px knob), checkboxes ~13–20 px, LLM `×` / `+ Add`, `Reset`, `Verify/Delete` controls ~28–31 px tall; 11-px metadata/error-adjacent text. No global touch/keyboard target rule. Source `.switch{width:32px;height:16px}`. | `20`, `21`; area-a #21 |
| Focus styles in source | `src/styles/index.css:144–152` has a `:focus-visible` ring, but controls that are non-semantic (step labels, switch markup if custom) and the invisible 3rd stop show coverage is incomplete. | source |
| Russian footer/status | Status bar: `Готов Нажмите Ctrl (Right) для записи` (missing punctuation/separator; hotkey name left English). `ready` key is literally `"Готов  Нажмите {{hotkey}} для записи"`. Footer labels translate, but `h` glyph is ambiguous next to Cyrillic (`ь История` visually) — check legibility. | `22-ru-status-zoom.png`, `23-ru-footer-zoom.png` |
| Keyboard shortcuts | `h` from History page worked; `s` while search input focused typed into the field (expected); shortcuts are not surfaced as clickable footer hints or documented beyond tiny footer text. | `26-history-keyboard-h.png` |
| Keyboard trap / focus after validation | Save validation errors are only rendered in the header far from the field (prior audits); no scroll-to-error/focus-first-invalid observed in plan or app. | area-a #8, area-b F02 |

### 1.2 What FIX_PLAN gets wrong or misses on a11y

1. **"Adapt at 500×400" is the wrong requirement.** Live 500×400 is still broken (clipped cards, header collision) and testing 350×250 proves the app has no min size. Enforce `minWidth: 860, minHeight: 600` (or ~840×600) in `tauri.conf.json`, reserve scrollbar gutter, make the header wrap at min width — and **cut** responsive redesign at 500×400 as over-scope.
2. **"Dark native selects/dialogs" is not achievable by CSS alone in WebKitGTK.** Native `<select>` popups and the GTK folder picker follow the system GTK theme. Plan must choose: (a) build a custom accessible combobox/listbox (keyboard + ARIA) for the handful of Settings selects, or (b) explicitly accept the native popup and document it as environment/GTK-theme dependent. Dialogs that *can* be fixed are in-app: replace `window.confirm` with an in-app destructive-confirm component (see §2.1).
3. **Contrast target is under-specified.** "≥ 4.5:1" must name every failing pair/token (header error, status-bar error, inline error, disabled Save vs enabled) and forbid red-on-accent header rendering (move error text out of the blue header into a dark content/status surface, or use dark text on accent). Also include 11-px labels/text size in the acceptance (raising metadata to ≥12 px or increasing contrast), not just colour.
4. **Focus & keyboard acceptance missing.** Add: visible focus ring on every interactive element (including custom switches/checkbox labels), no invisible tab stops, Tab/Shift-Tab through onboarding + Settings header + Save, Enter/Space activate, Escape closes in-app modals, focus moves to first invalid field on failed Save, step indicator is either non-interactive `<ol aria-current>` or a real tablist (currently inert spans looking like underlined tabs).
5. **Hit targets ≥32–44 px must include the actual controls** (switch hit area ≥40×24 with label click, checkbox label row, icon buttons `×`/`+ Add`/`Reset`, buttons ≥32 px), not just "buttons".
6. **Reduced motion / overlay a11y missing**: 3D metaballs / glow animations should honour `prefers-reduced-motion`; status must not rely on colour alone (REC/Transcribing already have glyph + text — keep that).
7. **Tray/keyboard exit**: there is no in-app quit and no keyboard exit path documented; on GNOME without AppIndicator there is no tray. Add File/Quit or Settings → About → Quit, and document close-to-tray behaviour; localize tray labels and remove dev-only "Demo Overlay" from production tray.

---

## 2. History / Dictionary / Onboarding polish (live verification)

### 2.1 History — two P0-class defects the plan ranks as P2

- **Silent destructive Clear**: clicking `Clear` on 3 seeded entries removed all 3 immediately; no confirmation dialog appeared (`19-history-cleared-no-confirm.png`). Source: `HistoryPage.tsx:23` uses `window.confirm(t("history.confirmClear"))`; `DictionaryEntry.tsx:43` does the same for deleting a dictionary entry. In this WebKitGTK/Tauri build the native JS confirm did not render (returned true). **This is data loss and must be F1, with in-app confirm for both History Clear and Dictionary delete + `vitest` test that confirm is required.**
- **Search blackout**: typing `zzz` into the History search box produced a complete black window (only the overlay strip rendered) for ~1 s before recovery (`18-history-search-black.png`). Likely software-GL/WebKit compositing (area-b F17 also saw a black frame in Settings), but two independent occurrences mean the plan must note it and add a manual verification step on a composited desktop rather than claiming search is fine.
- **Wrong empty state + unfiltered counter**: source confirms `HistoryPage.tsx` renders `FailedTranscriptionList` above the search input and passes `count: entries.length` (total, not filtered) to the header; `HistoryList` shows "No transcriptions yet" when `filteredEntries` is empty. With `zzz` it would say "No transcriptions yet" while header says `(3 entries)`.
- **No per-entry actions** other than Copy; timestamps are 12-hour locale (`12/16/2026, 1:42:50 PM`) while header clock is 24-hour (`13:43`). Confirmed `17-history-seeded.png`.
- **FIX_PLAN scope critique**: F3 asks for "per-entry edit/delete". **Cut per-entry edit** (new feature, not a regression; no backend need); keep per-entry **delete** with in-app confirm, or defer. Keep failed cards metadata/below search and filtered count/empty-state.

### 2.2 Dictionary

- Confirmed layout: Pending Suggestions + Learning mode + Add New Entry fill the first screen; the entry list is below the fold (0 entries state shown in `15`; prior audit B F06 shows clipped first row with entries). Add bottom padding and move/compact entries above the fold.
- Confirmed stale error: clicking **Generate from History** without API key shows `No Groq API key configured. Add your API key in Settings.` in low-contrast red; switching Learning mode to `Review first (I approve)` leaves the error on screen with `No pending suggestions` (`15`, `16`, `24-montage`). No dismiss control, no link/button to Settings → API key.
- English UI placeholder shows Russian example: `Source word (e.g., солид)` — i18n copy leak (minor).
- Plan misses: error needs a direct "Open Settings" action and must clear on mode/action change; also the Generate button should be disabled when no Cloud API key is set or explain pre-emptively.

### 2.3 Onboarding

- F1.1 items are all real (AltGr copy, false mic test, non-interactive Try it, no Skip, inert step tabs, weak visual hierarchy).
- **What the plan misses (product)**: onboarding never resolves the user's actual first-run setup. Default provider is Cloud (`active_provider=groq`) with empty API key and no local model; after "Done — take me to the app" the first dictation fails. Add either:
  - a provider choice step (Cloud → API key field / Local → model download or "later"), or
  - a minimal "Finish setup" checklist/banner after onboarding (API key or install local model) and a "Run setup again" entry in Settings → About.
- **Cut from F1.1**: a real dictation field with live hotkey detection in Step 3 is high-complexity/low-reliability (needs audio device + capture + paste). KISS: keep a short device check in Step 1, label the real hotkey everywhere via one helper, make Step 3 an honest summary + optional "Open Settings" / "Try in app" with Skip, and show the overlay preview. If a live try-it is wanted later, defer to P2.
- Decide step indicator semantics explicitly (plan currently says "non-clickable (or clickable)"): make it non-interactive progress with `aria-current="step"` and remove underline/tab styling.

---

## 3. Russian locale & copy

Verified in live RU switch (`11-settings-ru.png`, `22/23` zooms):
- Status bar `Готов Нажмите Ctrl (Right) для записи`: ungrammatical, no separator/punctuation; `ready` string uses double space and no period. Hotkey label `Ctrl (Right)` stays English inside Russian copy. Recommend separate strings: `Готов` + `Нажмите {{hotkey}}, чтобы начать запись` with localized hotkey names (`правый Ctrl`) or a neutral `Ctrl (справа)`.
- RU onboarding still hardcodes AltGr (`ru.json:317–319`), Hold Threshold helper too. Must come from the same formatted-hotkey helper in both locales.
- RU `Сохранить` Save button is also clipped by the scrollbar (same as EN).
- RU footer renders (`Словарь`, `Настройки`, `Копировать`, `Свернуть`); `h` hotkey glyph reads like `ь` next to Cyrillic in DejaVu Mono at 12 px — increase footer hint size/spacing or use keycaps.
- Pluralization `(1 entries)` is in EN history description; RU needs proper plural forms (`1 запись / 2 записи / 5 записей`). Plan mentions pluralization only in F2.3; add explicit i18n plural tests for both locales and for the new settings/error strings.
- Internal/config jargon leaks in UI copy: History retention description quotes `'preserve_limit'`; Custom Endpoint helper tells users to run `docker compose -f docker-compose.selfhost.yml up -d` in the GUI with no link; Audio Device error says "Check microphone permission" on Linux; `Hold (legacy)` label; Local model card `Translate to English: not supported` raw. Plan should include a copy pass (user-facing, no schema keys/commands) + a documented docs link for self-hosted.

---

## 4. Product review of F1/F2/F3 and Settings IA

### 4.1 Are the priorities right?

Broadly F1 trust/basic flow → F2 restyle → F3 polish is right. Corrections:

**Move to F1/P0:**
1. **`retention_limit=0` deletes the entire history** (`history_sqlite.rs:106-115`) — data loss, currently F3. Decide semantics (`0 = no limit` vs reject with inline error) + migration/load validation and test.
2. **Silent `window.confirm` deletes** (History Clear, Dictionary delete) — data loss, currently F3/unmentioned. In-app confirm + tests.
3. **Save-time validation trap** (`backend`, `history_days`, `overlay.size` validated on save but not load → a bad value in config.db blocks every save): F1/F2, not F3. Add load-time coercion/defaults + regression test with a corrupt/old config.
4. **First-run provider outcome** (onboarding ends with no working transcription path) — F1 product fix.
5. **Fresh-profile overlay defaults drift**: live `config.db` has `overlay_position=bottom_left`, `overlay_theme=default` while `consts.rs` and config tests say `bottom_center`/`metaballs3d`. F1.4 says "проверить default position/theme (bottom_center + metaballs3d в main)" — verify where first-run writes differ and enforce one source of truth; the onboarding "pill overlay" promise will still mismatch the default `default` bars theme if this isn't fixed.
6. **History/Dictionary search/render blackout**: at minimum add a P0/P1 verification item and note env caveat.

**Cut / defer from F1 to keep KISS:**
- Full overlay pill/orb redesign + transparency verification (env-dependent on Xvfb; default theme is a bars strip). F1 should do only: don't map/show overlay at idle (or a clean idle state), ensure REC/Transcribing show distinct text/colour and a clear pill/background in DOM, timebox compositor verification; defer theme visuals/transparency polish to F2/P2 with a documented env caveat.
- Overlay reinit duplicate-webview log: not user-visible; move to P2/backlog cleanup.
- Real interactive "Try it" dictation in onboarding (see §2.3).
- `vad` frame tuning, shortcut_bindings rework, LLM prompt manager polish, catalog update endpoint work: keep in Advanced/backlog; **hide** catalog button or show honest "not configured in this build" (already in F2.4, good).
- `overlay.audio_boost`: plan F2.2 omits it from removal list while F2.1 puts "boost" in Advanced. Decide: hide from UI (it's hardcoded 800) or wire one line; don't leave a dead select in Advanced.

### 4.2 Contradictions inside FIX_PLAN to fix before coding
- `always_on_microphone` is listed in F2.2 **remove from UI** and also in F2.1 **Advanced** list. Pick one (Advanced, disabled with "not supported on Linux" or hidden on Linux) and remove the other.
- F2.2 `vad.enabled`/`vad.backend` → "Ignore silence" toggle, but the app already has **silence auto-stop**; "Ignore silence" will be read as that. Name it `Voice activity filter (skip silence)` or keep only "Silence auto-stop" in main and put VAD in Advanced.
- F2.1 puts `overlay margin` in Advanced while Overlay section keeps position/theme — margin belongs with Position in Overlay (it directly controls placement); boost can go/hide.
- F2.1 puts `check_for_update` in **Privacy & History** — update checking is not privacy/history. Move to an "About & Updates" block in Advanced/About (or footer), and keep History retention alone under "History & Privacy".
- F2.1 hides **LLM post-processing** inside collapsed Advanced. LLM is a headline feature (own prompts, API key, models, post-processing toggle in tray). Either keep it top-level "AI / Post-processing" or nest it under Output with a clear visible header; don't bury it. Also the shortcut_bindings "fix" in F2.3 is layout-only; since the Combo column is inert (per synthesis: no rebind/validation), moving a dead control to Advanced is not a fix — hide it or label read-only, defer real rebinding.

### 4.3 Settings IA — verdict
The 6-section + collapsed Advanced proposal is a clear improvement over 47 cards and should ship. Recommended amendments:
1. **Transcription**: `Cloud / Local / Self-hosted (custom endpoint)` as a first-class three-way source (or at least Custom Endpoint URL visible in Cloud mode, not in Advanced), with a real docs link; Cloud fields directly under the toggle (no Local-models wall). Good: remove `cloud_provider` select.
2. **Recording & Hotkey**: hotkey, activation mode (rename `Hold (legacy)`), mic device (with a "Test microphone" action reusing the onboarding check), **Hold threshold** here; move Silence auto-stop/Max length to Advanced timings. `Ignore silence` = VAD toggle, clearly separated from silence auto-stop.
3. **Output**: auto_type, auto_submit_key, trailing space; Translate to English belongs to Transcription/Language, not Output (currently misfiled under Output).
4. **Overlay**: enabled, position (+ margin), theme; remove duplicate backend switch and stale restart note.
5. **History & Privacy**: retention period + limit (0 semantics fixed, no `preserve_limit` jargon, no Recent-limit mismatch); update check moved out.
6. **Advanced / About**: VAD frames, timings, shortcut bindings (hidden/read-only), LLM (or top-level), api_url_override only if not in Transcription, debug/diagnostics, always-on-mic (Linux-disabled), paste_shortcuts, profile share/import (OS-aware placeholder), update check / version / "Run onboarding again" / Quit.

### 4.4 What the plan misses (product/discoverability)
- **First-run success path** (above): provider choice/checklist, "Run setup again", and onboarding reachable from Settings/About.
- **Self-hosted / custom endpoint discoverability**: currently below Local models and two screens down in Cloud mode; plan moves `api_url_override` to Advanced, making it worse. It should be a visible option in Transcription with helper text + `docs/SELF_HOSTED_TRANSCRIPTION.md` link (not a docker command dumped in the GUI).
- **Tray / quit / show**: tray menu (`Show`, `Copy Last Message`, `Post-processing`, `Demo Overlay`, `Quit`) is English-only, includes dev "Demo Overlay", and is the only quit/show path. Add in-app Quit / close-behaviour documentation and localize tray; remove Demo Overlay from production.
- **Updates**: `check_for_update` exists; place it in About/Advanced with clear states; don't mix with Privacy & History.
- **Profiles**: `profile_share` is export/share-to-path only; plan should either keep it in Advanced with OS-aware example (`~/Desktop/…`, not `/Users/...` on Linux) or defer; no import flow was verified, so don't promise one.
- **Auto-type while Voxis focused** (area-c #17): unconfirmed scroll-jump/typing into own UI; plan has no item. Add a verification/guard item (ignore injected keys in own window) in F2/backlog.
- **Error-code i18n inventory**: plan says "backend already returns codes — check where raw leaks" but gives no deliverable. Add a concrete mapping table (error code → i18n key, no paths/double prefixes/raw serde) with tests for local broken model, cloud 401, missing model, import errors, catalog unavailable, and both locales.
- **Download/import indicator**: area-c #11 "Downloading Importing model 0%" wording; plan F2.4 mentions download layout shift but not the wrong "Downloading" wording for local folder import; add.
- **Catalog "Check updates"**: plan says hide or honest "not configured"; must also fix the misleading network-blaming error text.
- **Tray/app-level state**: local model card "Active" vs cloud mode and Select auto-persist vs Save is in F1.3; good — but define one rule: either every control requires Save (Select marks dirty, no silent provider switch) or instant-apply everything with a visible toast; do not mix. Prefer Save-everything for KISS, with an explicit "Use this model" action that persists and shows confirmation.
- **Broken warm engine**: plan covers invalidation; add list revalidation on Settings focus/remount (area-c #7) and test.
- **Window close/minimize behaviour on Linux** and **reduced motion** (above).

---

## 5. Acceptance criteria: testability & completeness

Current "Тесты/приёмка" is **not sufficient as written**: three bullets mix tools with no pass/fail thresholds, and mocked Playwright screenshots cannot detect most of the real regressions found here (native selects, unmapped/visible overlay, silent `window.confirm`, real audio/device error paths, window-manager min size, GTK dialogs, actual Save clipping, WebKit black frame).

Make acceptance per-fix and measurable:
- **Onboarding**: automated test asserts Step 2/3 + Hold Threshold copy uses formatted configured hotkey (EN/RU, change hotkey in config and re-render); test that "Test microphone" calls a real capture-probe and shows an explicit error when zero devices (inject mock command failure); Step 3 has no unkept "Hold …" promise or has a functional test; Skip/Close present; step indicator has `aria-current` and is not a fake tab (keyboard test).
- **Contrast/layout**: computed style/unit test or manual check list asserting ≥4.5:1 for every error surface (header, status bar, inline) and documenting tokens; screenshot at 900×700 and at enforced min size (860×600) showing Save fully visible (right edge > scrollbar gutter), header not overlapping title/clock, no horizontal clipping; assert `tauri.conf.json` minWidth/minHeight and try-resize test in real window manager/container (not only mocked).
- **State/error FSM**: unit tests for status precedence (recording/transcribing > error), error cleared on new recording/provider/model change, sanitizer unit tests for duplicated prefixes/paths/`!!`/serde strings → i18n codes, and i18n snapshot tests for EN/RU.
- **Save UX**: tests for dirty indicator, disabled reason, successful-save confirmation, sticky Save visible after scrolling, invalid numeric input blocked inline (no raw serde error), Save disabled until field error fixed, focus moves to first invalid field.
- **Persistence/data**: cargo tests for `retention_limit=0` policy and load-time validation/coercion with corrupt config; retention regression test; AppConfig compatibility test (old keys still load/save); local/cloud single-source semantics test (Select + Save; no silent persist; card not "Active" in cloud).
- **History/Dictionary**: test Clear and Dictionary delete require explicit in-app confirmation (no `window.confirm` in codebase — grep/test mock), filtered count and "No results" empty state, failed retry renders single in-card error, search doesn't crash; retention 0 test; Dictionary Generate error clears on learning-mode/action change and has Settings link; bottom padding/first-row visibility screenshot at default 900×700.
- **Russian**: snapshot/visual test for `ru` status bar ("Готов. Нажмите…" grammatical, localized hotkey or approved English label), pluralization `(1 entry)`/`(2 entries)`/RU forms, no AltGr literal in either locale; manual screenshot of Settings RU showing Сохранить not clipped.
- **Real Linux verification** must be a gate, not optional: onboarding, all sections EN/RU, native select popup captured, folder picker, local model download/import/verify/delete, broken-model warm-engine, cloud 401, overlay window idle/recording/transcribing, History Clear confirm, window resize below min. Document Xvfb/no-compositor/no-audio caveat and add a desktop-compositor check item for overlay transparency.
- **Playwright mocked screenshots**: useful for regression snapshots of sections/EN/RU, but explicitly cannot validate native widgets/dialogs/OS integration; don't list as sufficient acceptance for those.

---

## 6. Prioritized concrete corrections / additions to FIX_PLAN

| # | Prio | Correction / addition | Evidence (live) |
|---|---|---|---|
| 1 | P0 | Move History Clear + Dictionary delete silent confirmation (`window.confirm` not shown) to F1; replace with in-app confirm; add tests. | `19-history-cleared-no-confirm.png`; `HistoryPage.tsx:23`, `DictionaryEntry.tsx:43` |
| 2 | P0 | Move `retention_limit=0` wipes-all + load-time validation trap from F3 to F1/F2; pick semantics and test corrupt config. | synthesis; `config.db` schema |
| 3 | P0 | Onboarding must produce a working first-run path (provider/API key or local model or explicit "Finish setup" checklist + "Run setup again"); otherwise first dictation always fails. | fresh profile: `active_provider=groq`, no key/model; `07-settings-top.png` |
| 4 | P0 | Resolve fresh-profile overlay default drift (`overlay_position=bottom_left`, `overlay_theme=default` persisted vs `bottom_center`/`metaballs3d` in consts/tests; frontend test expects `bottom_left`, `pre_t1` fixture seeds it); align onboarding "pill" promise; then hide idle overlay. | `config.db` values; `/tmp/app.out` `returning: default`; `07`, `20`, `21`; `src/lib/__tests__/config.test.ts:30`; `pre_t1/config_db.sql:42` |
| 5 | P0/P1 | Enforce min window size (`minWidth/minHeight`, ~860×600), reserve scrollbar gutter so Save is never clipped, header wraps; **cut** 500×400 responsive redesign. | `08-save-clipped.png`, `12-window-500x400.png`, `13-window-350x250.png` |
| 6 | P1 | Decide native select approach: custom accessible combobox or documented native-popup acceptance; don't promise CSS-theming of GTK popups/file picker. | `09-select-hotkey-light.png`, `10-select-lang-light.png` |
| 7 | P1 | Move self-hosted/custom endpoint into Transcription as first-class option with docs link; remove docker command/GUI jargon. | `20-settings-mid.png` |
| 8 | P1 | Keep LLM post-processing out of collapsed Advanced (top-level or under Output); move `check_for_update` out of Privacy & History into About/Advanced; move overlay margin into Overlay; rename/merge "Ignore silence" vs silence auto-stop; fix `always_on_microphone` contradiction; decide `overlay.audio_boost` (hide). | FIX_PLAN F2.1/F2.2 contradictions; live Settings |
| 9 | P1 | Add error-code i18n mapping deliverable + sanitizer tests; include copy pass (remove `preserve_limit`, "Check microphone permission" on Linux, `Hold (legacy)`, macOS path examples, RU status punctuation + localized hotkey, EN placeholder `солид`, pluralization). | `15`, `22`, `23`; `ru.json:35`, `317–319`; `20`, `21` |
| 10 | P1 | Save UX: sticky header/footer, dirty + "Saved" feedback, inline numeric validation (block non-numeric), error summary near Save + scroll/focus first invalid; unit tests. | `07`, `08`, `12`; area-a #7/#8, area-b F02 |
| 11 | P1 | Add "Quit/Show" in-app + document close-to-tray; localize tray, remove "Demo Overlay" from production tray; note no-tray Linux desktops. | `src-tauri/src/tray/mod.rs` (English `Show`, `Copy Last Message`, `Post-processing`, `Demo Overlay`, `Quit`) |
| 12 | P2 | Cut from F3/plan: per-entry History **edit**, real interactive onboarding Try-it, full overlay pill/transparency redesign (timebox F1 to idle-hide + distinct REC/transcribing state; defer theme visuals), shortcut_bindings functional rework, overlay reinit log. | FIX_PLAN F1.1/F1.4/F2.3/F3; live `m_sb` |
| 13 | P2 | History/Dictionary polish: "No results" empty state + filtered count, failed cards metadata/below search, per-entry delete only, Dictionary entries above fold + bottom padding, sticky Generate error clears + Settings link, timestamps 24h consistent; add search-blackout verification note. | `17-history-seeded.png`, `18-history-search-black.png`, `15`, `16`, `24-montage` |
| 14 | P2 | Fix local models micro-UX wording ("Importing model…" vs "Downloading"), catalog error text, import placeholder width, OS-aware profile placeholder; verify auto-type-into-own-window guard. | `20`, `21`; area-c #11/#17 |
| 15 | P1 | Rewrite acceptance criteria per §5 (per-fix measurable assertions + real Linux container gate + env caveat). | FIX_PLAN "Тесты/приёмка" |

---

## 7. Screenshot index (`research/ui-audit/reviews/round1/product-shots/`)

| File | Shows |
|---|---|
| `01-onboarding-step1.png` | Fresh onboarding Step 1, small top-left cluster, idle overlay strip bottom-left |
| `02-onboarding-mic-granted.png` | Test microphone → "Microphone access granted" with zero audio devices |
| `03-onboarding-hotkey-altgr.png` | Step 2 claiming AltGr default |
| `04-onboarding-try-it.png` | Step 3 prose-only "Try it", no Skip |
| `05-onboarding-focus-tabs.png` | Tab 1 → Test mic ring, Tab 2 → Next ring, Tab 3 → no visible focus |
| `06-history-empty.png` | Empty History after onboarding |
| `07-settings-top.png` | Settings top: Cloud selected but Local models dominate; Save at scrollbar; overlay strip |
| `08-save-clipped.png` | 3× zoom: Save right edge clipped by scrollbar rail |
| `09-select-hotkey-light.png` | Native Hotkey select popup white-on-dark |
| `10-select-lang-light.png` | Native language select popup white-on-dark |
| `11-settings-ru.png` | Russian Settings: `Готов Нажмите Ctrl (Right) для записи`, clipped Сохранить |
| `12-window-500x400.png` | 500×400 window: clipped content/header, no scrollbar affordance |
| `13-window-350x250.png` | 350×250 window: body gone, only tabs/footer/clipped header |
| `15-dictionary-generate-error.png` | Dictionary: entries below fold; low-contrast sticky "No Groq API key" error |
| `16-dictionary-sticky-error.png` | After switching Learning mode to Review first, error still present |
| `17-history-seeded.png` | 3 seeded entries, 12h timestamps vs 24h clock, only Copy; `(3 entries)` |
| `18-history-search-black.png` | Full-window black frame after typing in History search |
| `19-history-cleared-no-confirm.png` | History wiped to 0 entries with no confirm dialog |
| `20-settings-mid.png` | Settings mid: Position Bottom Left, Audio Device error "Check microphone permission", self-hosted docker copy, dead Output controls |
| `21-settings-bottom.png` | Settings bottom: LLM clipped prompts, History retention `preserve_limit` jargon, dead Advanced controls |
| `22-ru-status-zoom.png` | RU status bar zoom |
| `23-ru-footer-zoom.png` | RU footer hotkey hints zoom |
| `24-montage-dictionary-history.png` | 2×2 montage: Generate error, sticky after mode, black search, cleared-without-confirm |
| `25-montage-settings-ru.png` | 2×2 montage: Settings mid/bottom + RU zooms |
| `26-history-keyboard-h.png` | `h` keyboard shortcut navigates to History |
| `m_dh.png`, `m_sb.png`, `settings_ru.png`, `win500.png`, `win350.png`, `save_zoom.png`, `sel_hotkey.png`, `sel_lang.png`, `settings_top.png`, `main_empty.png`, `m_focus.png` | Raw aliases used while building montages |
