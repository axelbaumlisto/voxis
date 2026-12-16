# Round-3 Product/UX Completeness Critic — 15-task plan vs real Voxis v0.2.2 Linux GUI

**Reviewer role:** product / UX completeness critic (fresh context, round 3).
**Review target:** `.pi/plans/settings-ui-fixes.md` (15 tasks), `research/ui-audit/FIX_PLAN.md` v2, `UI_AUDIT_SYNTHESIS.md`, area A/B/C reports, round-1 critics.
**Live environment:** own Arch container `prod2-rev` (OrbStack, `archlinux:latest` amd64, removed after run), Xvfb `:99` 1280×900, real release binary `v0.2.2` (`voxis-linux-x64-gui` → `/app/voice`), `silero_vad_v4.onnx` + notices from `Voxis_0.2.2_amd64.deb`, WebKitGTK 4.1, no audio device, no compositor, no window manager, no StatusNotifier host.
**Method:** fresh profile → real onboarding clicks (Test microphone / Next / Done) → post-onboarding landing page → Settings scroll EN and RU → Dictionary add/generate → seeded History + Clear → resize below min → Esc/hide + relaunch. App source read-only; no source modified.
**Screenshots:** `research/ui-audit/reviews/round2/product-shots/` (index in §6).

---

## 0. Verdict: **NEEDS-EDITS**

The 15 tasks cover the audit findings well and are mostly scoped correctly (P0 data-loss, onboarding copy/mic, error surface, Save UX, provider state, overlay idle-hide, IA restructure, History/Dictionary polish). **But as written the plan is not yet executable end-to-end on the user journeys it under-specifies, and it leaves several product decisions open between "either/or" acceptance lines.**

After all 15 tasks a real user would still hit:

1. **No coherent first-run success path**: Task 4 adds "a checklist" but no task says *where it lives*, who renders it, what happens when the user ignores it, or what the home screen shows if provider is unconfigured. Live v0.2.2: after "Done — take me to the app" the user lands on **History / 0 entries / "Ready — Press Ctrl (Right) to record"** with `active_provider=groq`, `api_key=""`, no local model and zero guidance — first dictation is guaranteed to fail. The plan fixes onboarding copy but not the landing/empty/working state.
2. **Hide/close trap with no tray** (Task 9): live, `Esc` hides the window; with no tray host (Xvfb / GNOME without AppIndicator) only "Recording Overlay" remains; the only recovery is launching the binary again, which starts a **second full instance** (two processes, two tray icons, two hotkey listeners, no single-instance). Task 9 says "add in-app Quit/Show" and "handle correctly without tray" — in-app Show is unreachable when the window is hidden, and no task defines close-to-tray vs quit, unsaved-guard on close, or single-instance behavior. Must be a concrete rule.
3. **Undecided semantics that implementers will improvise** (see §1): 3-way vs 2-way provider model; `Use this model` vs dirty+Save; `always_on_microphone`; dark selects custom vs caveat; overlay default value/migration; what happens to old `default` theme (`overlay_theme=default` persisted in v0.2.2) when defaults become `metaballs3d`; update-check states.
4. **Verification gate partly unexecutable**: "record → overlay pill/текст, idle overlay скрыт" requires audio/recording in a container that has no audio device and no PulseAudio in the recipe; the plan's own hotkey listener does not fire under this Xvfb setup (live ctrl_r produced no log/error). Specify a null-sink/fixture or an injected overlay-state test, and keep the compositor/transparency check as a separate desktop item.
5. **Task-15 dependency is wrong**: it edits `overlay_native/webview.rs` (reinit) which Task 8 rewrites, yet depends on Task 12 (local models) instead of Task 8/10. Task 9 also depends on Task 6 (hidden controls) although tray/quit has no real dependency on registry gating (can stay, but note parallel Safer order 8→15, 10→9).
6. **A few small user-facing pieces are missing/polish-only** (docs link for self-hosted, diagnostics/profile UX, hotkey reset/default, focus/reduced-motion scope, loading/error states for async actions, RU pluralization/grammar beyond the status bar).

---

## 1. Contradictions and open decisions in the task list (must resolve before coding)

| # | Item | Where it conflicts / is open | Recommendation (KISS) |
|---|---|---|---|
| 1 | **Provider modes** | FIX_PLAN F1.1: "Cloud / Local / Self-hosted (custom endpoint) как first-class three-way"; Task 10 acceptance: "Cloud/Local/Self-hosted как first-class, custom endpoint URL виден в Cloud"; Task 5/6 model only two-way Cloud↔Local pending state; Task 10 files include `api_url_override`? It is not in any explicit task file list except registry (Task 6/10). | Pick **two-way**: Cloud (with "Custom Endpoint URL" visible as an optional field, empty = default Groq) + Local. Persist `active_provider` = `groq`/local; treat "self-hosted" as Cloud with `api_url_override` set. Add one test that changing endpoint keeps Cloud provider and clears stale errors. Don't add a third persisted provider value. |
| 2 | **Model Select semantics** | Task 5 acceptance: "dirty+Save **или** явный «Use this model» с подтверждением" — either/or is not executable. | **Dirty+Save** for everything (matches plan invariant "render from persisted config; switches pending until Save"). Remove the instant-persist path in `useLocalModels`; test that Select does not persist until Save and card "Active" follows persisted provider/model. |
| 3 | **`always_on_microphone`** | FIX_PLAN F2.2 says remove from UI; F1.1/Task 6 say Advanced, disabled/hidden on Linux; Task 10 lists it in Advanced. | One rule: **Advanced, disabled with "not supported on this platform" on Linux** (and hidden if it does nothing on Windows too — verify). Delete the "remove" wording from FIX_PLAN. |
| 4 | **Overlay defaults / old profiles** | Task 8: v0.2.2 persisted `overlay_position=bottom_left`, `overlay_theme=default` (confirmed live); main default is `bottom_center`/`metaballs3d`. Acceptance only says "проверен единый источник дефолтов + тест", doesn't say what existing users get or whether `default` theme stays valid. Frontend test `config.test.ts` and `pre_t1` fixture seed `bottom_left`; `consts.rs:16` still has a `"bottom_left"` literal. | State explicitly: fresh profile + old profiles with `default` → chosen default; either keep `default` as alias of `metaballs3d`/fallback, or migrate `default`→`metaballs3d` on load in Task 1 sanitization; add a test for old-profile values and a check that onboarding's "pill overlay" copy matches the actual chosen theme (the `default` theme is a thin strip, not a pill). |
| 5 | **`check_for_update`** | Task 10 acceptance has "update/version" but not `check_for_update`; Task 10 body says History without it and Advanced/About "update/version". | Explicitly name `check_for_update` in Advanced/About; specify states (idle / checking / up-to-date / update available / network error) + no auto-check on launch. Keep it out of History & Privacy. |
| 6 | **Dark native selects / file pickers** | Task 11 acceptance: "решение ... задокументировано (custom combobox **или** caveat)". | Pick **documented caveat** for KISS (native `<select>` popups and GTK folder picker stay OS-themed; screenshot in acceptance); revisit only if time allows one custom combobox. |
| 7 | **Close / hide / tray** | Task 9: "in-app Quit/Show и описать поведение закрытия окна", "корректно при отсутствии tray". No decision on X button, Esc, close-to-tray, unsaved changes, or single-instance. | Define behavior: (a) X/Esc hide only if tray is available (StatusNotifier/AppIndicator detected), otherwise quit (or show non-blocking "hiding unavailable" and keep window); (b) if hidden on close and unsaved Settings changes exist → in-app confirm; (c) single-instance re-show existing window instead of spawning a second process; (d) first close shows one-time "Voxis is still running in the tray" notice; (e) in-app `Show` is redundant when window visible — instead put `Quit` + close-behavior description in Advanced/About and tray menu; tray stays the restore path. |
| 8 | **Onboarding first-run outcome** | Task 4 adds "чеклист ... либо warning" + "Run onboarding again" in About/Advanced, but no home/location/state; Skip/Close behavior not specified (does Skip set `first_run_completed`? show warning?). | Define minimal KISS outcome: on leaving onboarding with no key and no installed local model, open Settings → Transcription with a **non-modal setup card** at the top ("Choose how Voxis transcribes: add a Cloud API key or install a Local model") that links to the API key field / local model list and disappears once configured; History empty state repeats the one-line guidance ("No transcriptions yet — finish setup to start recording") with a link to Settings; hotkey while unconfigured produces the typed `missing-api-key` / `missing-local-model` error with an "Open Settings" action. "Run onboarding again" resets the step UI only (does not erase config). Skip = same as Done, but checklist remains. |
| 9 | **VAD naming/toggle placement** | Task 10 separates VAD toggle from silence auto-stop, but Task 6 doesn't mention `vad.enabled`/`vad.backend`; current UI has `VAD → Voice Activity Detection / Filter silence` and `silence auto-stop`. | Put one toggle **"Voice activity filter (skip silence)"** in Recording & Hotkey right next to hotkey/mic (it changes behavior), with `vad.backend` + frames in Advanced; keep "Silence auto-stop" as a separate timing in Advanced. Make both labels reference distinct config keys in tests. |
| 10 | **Task 15 deps/files** | Depends on Task 12; touches `overlay_native/webview.rs` also rewritten by Task 8; Task 8 has no dependency on Task 2/6/10. | Make Task 15 depend on Task 8 (and 10 for the settings controls it touches); move the overlay reinit fix into Task 8 or order 8 before 15. Remove Task 12 dependency (not related). |

---

## 2. Live evidence from v0.2.2 (baseline that the plan must close)

### 2.1 Onboarding (confirmed)
- Step 1 shows "Test microphone" → on click, status "Microphone access granted" appears even with **zero audio devices** and pushes `Next` down (layout shift, see `02-mic-test.png`).
- Step 2 copy: "By default you hold **AltGr (right Alt)** to record. The **pill** overlay shows recording state." Actual config hotkey: `ctrl_r`; persisted overlay theme: `default` (a thin bottom strip, not a pill). Step 3 repeats AltGr + "You'll see the pill overlay glow while recording." (`03-step2.png`, `04-step3.png`).
- No Skip/Close, no provider setup, no API key/model step; content is a tiny top-left cluster (~360–580 px), buttons unstyled; step labels look like inert tabs.
- "Done — take me to the app" lands on **History**, 0 entries, status "Ready — Press Ctrl (Right) to record" (`05-main-after-onboarding.png`). `config.db`: `first_run_completed=true`, `active_provider=groq`, `api_key=""`, no local model installed, `overlay_enabled=true`, `overlay_position=bottom_left`, `overlay_theme=default`.

### 2.2 Hide / tray / relaunch (new, P0-class product gap)
- `Esc` hides the window (`11-after-esc.png`: only "Recording Overlay" window remains; process `/app/voice` still alive).
- No tray host in Xvfb (no StatusNotifier host), yet tray setup logs "complete". There is **no in-app way to re-show**; running `/app/voice` again spawns a **second process** and window (`12-relaunch-after-hide.png`, `pgrep` shows both old and new `/app/voice`). Two instances = duplicate hotkey listeners / tray icons / DB writers.
- Source `tray/mod.rs`: English-only `Show`, `Copy Last Message`, `Post-processing`, `Demo Overlay`, `Quit`. No in-app Quit or "Run onboarding again" in Settings (bottom of Settings verified live: Diagnostics, Check for Updates, Share profile only; `09-settings-end.png`).
- Source `Layout.tsx` has no Quit/Show control; footer is a non-clickable hint bar (`h History w Dictionary s Settings c Copy Esc Hide`; note `w` for Dictionary is idiosyncratic and unlocalised hotkey letters).

### 2.3 Settings / Save / provider / layout (confirmed)
- Fresh profile: Settings header Save button (disabled) sits at far right; language select "English" at top right; page header scrolls away (Save not sticky). At 500×400 and 350×250 window resizes are accepted (no min size; `25-win500.png`, `26-win350.png`).
- Cloud is active (`Provider` shows a "Groq" info select + "An informational label only..."; misleading dead control), while Local models wall with "on disk: 0.0 MB" appears first; API Key/Model/Custom Endpoint URL (in Advanced) below.
- `always_on_microphone` card visible with "Keep microphone capture warm..." (Linux); `Typing Delay`, `Notifications`, `VAD Voice Activity Detection`, `Paste Shortcuts` (`Linux only`, `ctrl+shift+v` etc.), LLM prompt UI, `Export Diagnostics`, `Check for Updates`, `Share profile` with destination placeholder `(e.g. /Users/you/Desktop/voxis-...)` on Linux. No `preset`/`Run onboarding again`, no `Quit`.
- RU switch (live via header select): status bar ungrammatical `Готов Нажмите Ctrl (Right) для записи`; hotkey select stays `Right Ctrl`; Hold Threshold helper still `(напр. AltGr+R)`; RU history header for 3 entries reads `3 записей` (wrong plural for 3; should be `3 записи`); `Сохранить` clipped by scrollbar (round-1, unchanged); RU Settings uses the same layout.
- Error/hotkey: `ctrl_r` hotkey did not fire under Xvfb/no-audio in this run (no log, no error surface); this is an environment limitation — plan's container gate must supply PulseAudio null-sink or an overlay/recording fixture, and must not rely on Xvfb hotkey injection alone.

### 2.4 Dictionary and History (confirmed)
- Dictionary: header shows `(1 entries)` after adding one entry; entry list is not visible/reachable within 900×700 in the live run (scrolling did not reveal it — worse than "below fold"); placeholder in EN shows Cyrillic example `солид`; Generate from History with no key is clickable and leaves states ambiguous; entries/deletion could not be exercised without reaching the list. Source confirms `DictionaryEntry.tsx` uses `window.confirm`.
- History: seeded 3 entries show 12-hour locale timestamps (`12/16/2026, 1:59:10 PM`) vs 24-hour header clock (`14:04`); Clear button wiped all 3 immediately with **no confirmation dialog** (`24-history-after-clear.png`, DB count 0) — `window.confirm` returned true silently. RU header `(3 записей)`.

---

## 3. Missing user-facing items / polish (ranked, with where to add)

### P1 — should be in the plan
1. **First-run landing & unconfigured state** (Task 4): checklist location/lifecycle, History empty-state guidance + link to Settings, unconfigured-hotkey error code with "Open Settings" action, "Run onboarding again" reset semantics (does not clear config). Add loading/empty states for Local model list ("no models installed → install/download") if not already there.
2. **Hide/close/tray/no-tray contract + single-instance** (Task 9): explicit rules from §1 row 7; test with `xdotool key Escape` and relaunch in container; add `tauri-plugin-single-instance` or equivalent if missing. Also localize tray items (`Show`, `Copy Last Message`, `Post-processing`, `Quit`), and tray tooltip; verify tray absent gracefully (no error dialogs/log spam).
3. **Self-hosted docs link & copy pass** (Task 10/11): replace the docker-compose instruction with a real link to `docs/SELF_HOSTED_TRANSCRIPTION.md` (or repo URL) and neutral helper text; remove `preserve_limit`, `Hold (legacy)`, "Check microphone permission" on Linux, `/Users/...` profile placeholder (OS-aware), `солид` EN placeholder. Task 4 file list should include `settingsRegistry.ts` (Hold Threshold helper lives there) — or explicitly assign it to Task 11.
4. **Async/loading/error states inventory** (Tasks 3, 5, 9, 10, 12): Save in-progress + failure surface, Update check (checking/up-to-date/available/error), Diagnostics export success/failure + OS-aware path shown, profile export success/failure, local download/verify/delete (with in-app confirm for deleting active model), hotkey apply failure/validation. Most are implied; none are in acceptance. Add one line to each task's acceptance.
5. **RU pluralization + grammar tests** (Tasks 11, 13): use i18next plural forms for `entries` (0/1/2/5) in both locales; status bar phrasing; localized hotkey name (`правый Ctrl` or `Ctrl (справа)`); same for failed/retention/days labels; test snapshot for RU and EN; ensure onboarding/Settings new strings exist in both locales (plan says EN/RU but only names a few keys).
6. **Overlay reduced-motion + state semantics** (Tasks 8/11): `prefers-reduced-motion` must apply to overlay theme animation too (not only Settings), and status must not be color-only; keep recording state text/icon. Scope says themes not redesigned, which is fine — add reduced-motion to Task 8 acceptance explicitly.
7. **Hotkey UX**: task list keeps the hotkey select (good) but doesn't say it must show a default/reset option, apply after Save with confirmation, update status bar and onboarding helper, or reject/flag duplicates with shortcut_bindings. Add "reset to default" and a test that changing hotkey + Save updates status bar; hide/read-only shortcut_bindings must not leave users stuck with no way to change the main hotkey.
8. **Diagnostics / Profiles spec** (Task 10): say what Diagnostics exports (log/config path, copied/redacted, no secrets — existing copy is fine; make paths OS-aware and show destination), and what Share profile does on Linux (file export only; no import prompt; destination placeholder OS-aware). Add success/error states.
9. **Search blackout env note** (Task 13): the WebKit/software-GL black frame on History search seen in round 1 should be re-verified on a composited desktop; add to manual verification / caveat rather than silently assuming fixed.
10. **Per-entry delete confirm** (Task 13 depends on Task 7): explicitly reuse `ConfirmDialog` for per-entry History delete and Local model delete (if destructive), not only bulk Clear / Dictionary.

### P2 — nice-to-have, cut if budget tight
- Footer shortcut hints: make footer items clickable (currently plain spans; header tabs are the only pointer nav) and fix `w` for Dictionary or show clickable labels; this improves discoverability on touch/trackpad.
- Empty states for Local Models / Failed transcriptions / Diagnostics; tooltips/aria-labels on icon-only buttons (`×`, `+ Add`, Reset, Verify/Delete); focus rings on custom switch labels and step indicator; tab order after onboarding; `aria-live` for save/error toasts.
- Default profile / first-launch locale from OS locale? Optional; not in audits.
- Optionally docs link for LLM / local models; consistent 24h time in History (already Task 13).

### Cuts / scope checks (keep KISS)
- Keep cuts from FIX_PLAN: no interactive dictation in onboarding, no full overlay visual/transparency redesign, no per-entry History edit, no Settings search/reset-to-defaults, no 500×400 responsive target, no schema removal of hidden fields, no shortcut_bindings rebind. Those are right.
- Cut the "three-way provider" as a distinct persisted mode (use Cloud+endpoint / Local); cut any new "Show" button inside the main window (doesn't solve hidden window; tray + single-instance + conditional hide do).
- Avoid re-designing onboarding visuals beyond centering/primary button/step semantics already promised; don't add a real live dictation test.

---

## 4. Task-by-task quick audit of the 15 tasks

| Task | Status vs product completeness |
|---|---|
| 1 Data safety/sanitization | Good; add explicit decision for old `overlay.theme=default`/`bottom_left` profile values and test; `preserve_limit` migration covered. |
| 2 Error codes/single surface | Good; add `missing-api-key`/`unconfigured` code + "Open Settings" action; local error text should mention Settings path; verify hotkey/no-device live with a fixture (Xvfb hotkey didn't fire in this run). |
| 3 Save UX/header/min size | Good; add saving/failure states, unsaved guard on Esc/Hide/close-to-tray/in-app nav, scrollbar gutter, min-size clamp test in real WM (not only mocked). |
| 4 Onboarding | Copy/mic/skip/aria OK; **missing home/checklist location + unconfigured state**; add `settingsRegistry.ts` to files for Hold Threshold helper; specify Skip semantics and RU copy/plural test. |
| 5 Provider state | Good; resolve "Select = dirty+Save" (remove either/or), hide inactive panel, add endpoint-in-Cloud test; ensure `api_url_override` remains editable and doesn't require restart. |
| 6 Hide dead controls | Good; `always_on_microphone` contradiction; `overlay.audio_boost` hide; `shortcut_bindings` hidden; note hiding `cloud_provider` doesn't remove endpoint self-hosted; keep config fields. |
| 7 In-app confirm | Good; add Local model delete / per-entry History delete to scope; test focus/Escape and keyboard. |
| 8 Overlay | Good; resolve default/migration + old `default` theme; add reduced-motion + state text/icon (not color-only); add container fixture step for recording state. |
| 9 Tray/quit | Needs the close/hide/no-tray/single-instance contract above; localize tooltip/menu; first-close notice; test no-tray. |
| 10 IA | Mostly good; resolve provider 2-way vs 3-way, VAD naming/placement, `check_for_update` explicit, docs link, Diagnostics/Profiles states, `always_on_microphone` one home, Quit placement; ensure "no working control lost" matrix includes hotkey default reset. |
| 11 Layout/a11y/RU | Good; pick native-select caveat; include Hold Threshold helper ownership; pluralization/grammar tests; focus ring for custom controls; OS-aware paths also in Diagnostics/Profiles. |
| 12 Local models | Good; add delete confirm + loading/error for verify/download + empty state; catalog wording; real "On disk" size; no hidden network blame. |
| 13 History | Good; reuse ConfirmDialog for per-entry delete; add blackout env note + composited-desktop check; RU plural spec; 24h everywhere. |
| 14 Dictionary | Good; make entries reachable/above fold (live: unreachable in 900×700, stronger than "below fold"); in-app delete confirm; Generate error clear + Settings link; disabled when no key optional. |
| 15 Backlog | Good; fix dependency (8, 10) and add own-window guard + suggestions URL/model test; keep `llm.api_key` as documented/unused or fix copy; remove redundant Task 12 dependency. |

---

## 5. Acceptance criteria fixes (must-add lines)
- Real container gate: add PulseAudio null-sink + short TTS/fixture WAV path (or documented overlay-state command) so "record → overlay pill/текст" is actually executable; keep a separate **desktop-compositor** item for overlay transparency/click-through; note Xvfb hotkey listener did not fire in this run.
- Add automated tests for: unconfigured first-run state (no key/model → checklist/banner + error action), hide/close behavior with and without tray + single-instance, RU plural forms (`0/1/2/5`), tray localization, missing-api-key code, endpoint-in-Cloud keeps Cloud provider, old-profile overlay defaults, per-entry/Local delete confirm, async loading/error states.
- Playwright mocked screenshots remain layout-regression only; explicitly list native selects/GTK dialogs/tray/close behavior as manual container/desktop checks (already in round-1 critique; keep).

---

## 6. Screenshot index (`research/ui-audit/reviews/round2/product-shots/`)
| File | Shows |
|---|---|
| `01-onboarding-step1.png` | Fresh onboarding step 1, small top-left cluster, idle overlay strip at bottom-left |
| `02-mic-test.png` | "Microphone access granted" with zero audio devices; Next shifted down |
| `03-step2.png` | Step 2 hard-coded AltGr + "pill overlay" promise, no Skip |
| `04-step3.png` | Step 3 AltGr "Try it" prose, Back / Done only |
| `05-main-after-onboarding.png` | Post-onboarding landing: History 0 entries, "Ready — Press Ctrl (Right) to record", no setup guidance |
| `06-settings-top.png` | Settings top (EN): Provider select, Local models wall, API key below fold |
| `07-settings-mid.png` | Settings mid: dead Provider info select, API Key/Model/Custom Endpoint (Advanced), shortcut bindings, always-on mic |
| `08-settings-bottom.png` | Settings lower: typing delay/notifications/paste shortcuts/VAD/LLM |
| `09-settings-end.png` | Settings end: Export Diagnostics, Check for Updates, Share profile with `/Users/...` placeholder; no Quit/Run onboarding |
| `10-dictionary-empty.png` / `13-dictionary.png` | Dictionary empty/added states |
| `11-after-esc.png` | Window hidden after Esc; only overlay remains |
| `12-relaunch-after-hide.png` | Second instance launched while first hidden (two `/app/voice` processes) |
| `14-dict-generate-error.png` | Generate from History clicked with no key |
| `15-dict-added.png` / `16-dict-entry.png` | Added entry `(1 entries)`; entry list not reachable in viewport |
| `17-settings-top2.png` / `18-lang-select-open.png` | Settings header / native light select popup |
| `19-settings-ru.png` | RU Settings: status bar `Готов Нажмите Ctrl (Right) для записи`, `Right Ctrl`, AltGr helper |
| `20-ru-status.png` / `21-ru-footer.png` | RU status/footer zoom |
| `22-history.png` / `23-history-seeded.png` | Empty RU history / 3 seeded entries with 12h timestamps |
| `24-history-after-clear.png` | 3 entries wiped with no confirmation dialog |
| `25-win500.png` / `26-win350.png` | Window allowed at 500×400 and 350×250 (no min size) |
| `27-ctrl-held.png` / `28-hotkey-after.png` | Ctrl_R hold produced no hotkey/error in Xvfb/no-audio (env caveat) |
| `29-settings-end-en.png` | Settings end EN (update/profile/diagnostics) |

---

## 7. Bottom line
Plan is **directionally strong and close**; it needs ~10 small text/acceptance edits (not new scope) to be executable: resolve the 8 open decisions in §1, add the first-run landing/unconfigured state, make hide/close/no-tray/single-instance explicit, fix Task 15 deps, add loading/error state lines and RU plural tests, and make the container verification actually able to record (null-sink/fixture) with a desktop-compositor overlay check. **Verdict: NEEDS-EDITS** (then READY-TO-EXECUTE).
