# Round-3 Completeness Critic — settings-ui-fixes plan vs all evidence + live v0.2.2 GUI

Reviewer: round-3 completeness critic (fresh context). App source **not modified**.
Container: `comp-rev` (OrbStack, `archlinux:latest` amd64, Xvfb 1280×900, no WM/compositor,
no `/dev/snd`, WebKitGTK 2.54.x, release `voxis-linux-x64-gui` v0.2.2 + resources from
`Voxis_0.2.2_amd64.deb`). Live clicks: onboarding (fresh profile, Test microphone, Steps 2–3,
Done), Settings top/mid/bottom, real `Export Diagnostics`, `Check for Updates`, DB inspection.
Screenshots: `research/ui-audit/reviews/round2/completeness-shots/`:
`00-fresh-onboarding.png`, `06-onb2.png`, `07-onb3.png`, `17-settings.png`,
`20-settings-bottom.png`, `22-export-diag.png`, `24-update-result.png`,
`25-settings-top-now.png`, `26-settings-mid.png`.

## Verdict: **NEEDS-ADDITIONS**

The 15-task plan is a strong skeleton: it folds in nearly every P0/P1 from `area-{a,b,c}`,
the settings-redesign synthesis and the round-1 critic corrections (dead controls, retention
0, load validation trap, provider state, error surface, Save UX, min size, onboarding hotkey
and mic test, overlay, in-app confirm, History/Dictionary polish). However it is **not
complete**: several working user-facing features have no home in the new IA, several
acceptance lines are ambiguous/contradictory or untestable, multiple Rust verify commands do
not compile the crates whose files the task edits, and a number of round-1/secondary findings
(B F15–F18, A#15/#19/#22, VAD two-field mapping, prefill placeholder, LLM prompt UI, profiles
copy, audio feedback, diagnostics) are unmapped or only implicitly "covered".

## Live verification log (this container)

| Action | Observation | Evidence |
|---|---|---|
| Fresh launch | Onboarding Step 1 rendered; idle overlay window mapped at `30,762 320×108` (`Recording Overlay`), visible strip at bottom-left | `00-fresh-onboarding.png`, xdotool geometry |
| Click **Test microphone** (zero audio devices) | Prints `Microphone access granted` (false positive, still v0.2.2 bug) | live OCR; `00-fresh-onboarding.png` |
| Step 2 | Copy: “By default you hold **AltGr (right Alt)** to record” while runtime/status is `Ctrl (Right)` and DB `hotkey=ctrl_r` | `06-onb2.png` |
| Step 3 | Static prose “Step 3 - Try it / Hold **AltGr** in any text field…” with only Back / Done — no Skip, no input, no try-it | `07-onb3.png` |
| Done → Settings | Fresh DB `active_provider=groq`, `overlay_position=bottom_left`, `overlay_theme=default`, `overlay_backend=webview`, `local_backend=gigaam-v4-rnnt-int8`; Settings opens with Local models wall (GigaAM + Whisper with long language blob) before Cloud fields | `17-settings.png`; sqlite dump |
| Settings bottom | `Advanced` contains Export Diagnostics, Check for Updates, Share profile (Destination path placeholder is macOS `/Users/you/Desktop/voxis-…` on Linux), plus dead/legacy text; no Audio Feedback visible near Output mid | `20-settings-bottom.png`, `26-settings-mid.png` |
| Click **Export Diagnostics** | Succeeds but UI prints raw absolute path `Diagnostics exported to /root/.config/voxis/diagnostics-export-1797429377` (unwrapped) | `22-export-diag.png` |
| Click **Check for Updates** | Button click; no visible result/error text in OCR after several seconds (network/libcurl in container) — update states not exercised | `24-update-result.png` |
| Tray | Log: `Setup: setting up system tray... tray setup complete`; no StatusNotifier host in container → menu cannot be clicked live | `/tmp/voice.log` |
| DB defaults | `audio_feedback_enabled=false`, `audio_feedback_volume=0.6`, `history_enabled=true`, `vad_enabled=true`, `vad_backend=none`, `vad_prefill_frames=6`, `retention_period=never`, `retention_limit=100` | sqlite dump |

Residual limits: no audio device, no compositor, no tray host, no Playwright run; tray menu
items, local model download/verify/delete, cloud 401, LLM prompts and profile export were
verified from source/inventory/round-1 evidence, not all clicked live.

## Coverage matrix (evidence ID → plan task → status)

### area-a (#1–22)
| ID | Finding | Task(s) | Status |
|---|---|---|---|
| A#1 | AltGr wrong hotkey | T4 | covered (test EN/RU) |
| A#2 | Mic false positive | T4 | covered (continue-anyway added) |
| A#3 | “Try it” not real | cut/defer FIX_PLAN; T4 | **PARTIAL**: T4 acceptance doesn’t require removing/renaming the unkept “Try it” promise or honest Step 3 |
| A#4 | No skip/close, fake tabs | T4 | covered (acceptance includes Skip/Close, aria-current) |
| A#5 | Visual hierarchy/tiny cluster | T4 | **PARTIAL**: only primary Next/Done in acceptance, no centering/layout acceptance (live `00-fresh-onboarding.png`) |
| A#6 | stretch grid empty cards | T11 | covered |
| A#7 | Save UX clipped/not sticky | T3 | covered |
| A#8 | Validation far from Save | T3 | covered (inline + summary/focus) |
| A#9 | Cloud buried under Local | T5/T10 | covered (hide inactive panel) |
| A#10 | Dead Provider select | T6 | covered |
| A#11 | Local/Cloud state divergence | T5 | covered |
| A#12 | legacy banner wording | T12 | covered |
| A#13 | import placeholder/path error | T11/T12 | covered |
| A#14 | raw errors/broken/progress/size | T12 | covered (except repair path, see G12) |
| A#15 | light folder dialog + Ctrl+L bug | T11 | **PARTIAL/WEAK**: only “decision documented (custom combobox or caveat)”; functional Ctrl+L bug not fixed/owned |
| A#16 | layout shift + catalog text | T12 | covered |
| A#17 | duplicate overlay toggles/restart note | T6 | covered |
| A#18 | dead controls | T6/T10 | **PARTIAL**: audio_feedback and diagnostics/export/crash not placed; history_enabled/UI language unresolved (G1/G2/G15) |
| A#19 | shortcut table + LLM prompt cramped/clipped | T6 hides shortcut table; T11 only LLM collapsed | **GAP**: LLM prompt manager/+Add/×/Active prompt/API URL clipping not in acceptance (G13) |
| A#20 | platform copy/paths/link | T11 | **PARTIAL**: docker command in GUI, no docs link, profile path macOS placeholder in EN, no acceptance (G7/G8) |
| A#21 | tiny targets | T11 | **PARTIAL**: no concrete control list/switch hit area/text size (G16) |
| A#22 | Verify/Delete micro-UX (busy guard, layout shift, tiny Yes/No) | T12 | **GAP**: only download progress layout shift covered; verify/delete busy-state + confirm UX missing (G12) |

### area-b (F01–F18)
| ID | Finding | Task(s) | Status |
|---|---|---|---|
| F01 | Save clipped | T3 | covered |
| F02 | header raw errors/validation far | T2/T3 | covered (but Linux no-device hint omission, G10) |
| F03 | overlay opaque rect/z-order | T8 | **PARTIAL**: click-through/z-order acceptance lacks test/verify & composited-desktop check (G20) |
| F04 | wrong History empty state | T13 | covered |
| F05 | stray retry error line | T13 | covered |
| F06 | Dictionary below fold | T14 | covered |
| F07 | dirty/save confirmation | T3 | covered |
| F08 | min window size | T3 | covered (real-window verify global only) |
| F09 | RU status sentence | T11 | covered |
| F10 | light native selects | T11 | **PARTIAL**: only “decision documented”; untestable acceptance, no decision/caveat evidence required (G16) |
| F11 | Dictionary stale error | T14 | covered |
| F12 | failed metadata/order | T13 | covered |
| F13 | per-entry delete + native confirm | T7/T13 | covered for History/Dictionary (local model delete confirm still unaddressed, G12) |
| F14 | Dictionary padding | T14 | covered |
| F15 | local card clipped mid-line | — | **GAP**: not in T11/T12 acceptance (G12) |
| F16 | overlay reinit duplicate webview | T15 | covered acceptance, missing container window-count test (G20) |
| F17 | transient black frame (Margin field; History search) | — | **GAP**: not in plan (G11) |
| F18 | select-all text + error not visible | — | **GAP**: not mapped; T3 may mitigate error visibility only (G11) |

### area-c (#1–17)
| ID | Finding | Task(s) | Status |
|---|---|---|---|
| C#1 | AltGr copy | T4 | covered |
| C#2 | header error contrast/overlap/reflow | T2 | covered (named contrast tokens/text size weak, G10) |
| C#3 | overlay invisible/idle | T8 | covered |
| C#4 | stale error priority | T2 | covered |
| C#5 | raw error strings | T2 | **PARTIAL**: config validation raw strings (`crates/voxis-core/src/config/validation.rs`, `commands/config.rs`) not in T2 file list/acceptance (G23) |
| C#6 | catalog network-blaming | T12 | covered |
| C#7 | broken warm engine/revalidation | T5 | covered |
| C#8 | shortcut table squeeze | T6 | covered (hidden) |
| C#9 | reimport catalog-id | T12 | covered |
| C#10 | contrast/targets/text | T2/T11 | **PARTIAL**: 11px metadata/error text, switch/checkbox hit area not explicit (G16) |
| C#11 | Importing wording | T12 | covered |
| C#12 | Save clip/scroll | T3 | covered |
| C#13 | two-column stretch | T11 | covered |
| C#14 | import input narrow | T11 | covered |
| C#15 | On disk 0.0 MB | T12 | covered |
| C#16 | History polish | T13 | covered |
| C#17 | auto-type own-window guard | T15 | covered |

### settings-redesign dispositions / round-1 critic corrections
| Item | Task(s) | Status |
|---|---|---|
| Dead fields hidden: cloud_provider, overlay.size, auto_enter, typing_delay, notifications, text_processing, always_on_microphone, shortcut_bindings, overlay.audio_boost | T6 | covered; internal ambiguity: T10 says shortcut_bindings “скрыт/read-only”, T6 says hide (G15) |
| overlay.backend merged with overlay.enabled | T6 | **PARTIAL**: no explicit write mapping (`webview`/`none`) vs legacy values in acceptance |
| `vad.enabled`+`vad.backend` single toggle two-field write / existing configs | T10 | **GAP**: only naming/separating acceptance (G4) |
| `vad.prefill_frames` placeholder 2→6 | — | **GAP** (G4) |
| `llm.api_key` fallback decision + placeholder | T15 | covered in acceptance, but T15 files omit `src/lib/settingsRegistry.ts:485` where placeholder lives (G15) |
| suggestions honor llm.api_url/model | T15 | covered |
| retention_limit=0 fix + cross-field validation | T1 | **CONTRADICTION/AMBIGUOUS** (G3) |
| load-time sanitization corrupt config | T1 | covered |
| history clear + dict delete in-app confirm | T7 | covered |
| min window + cut 500×400 | T3 | covered |
| Save disabled when clean/dirty/Saved/unsaved guard | T3 | covered |
| provider render from persisted active_provider; hide inactive panel; no silent Select | T5 | covered |
| overlay defaults single source of truth | T8 | **PARTIAL**: assumes bottom_center/metaballs3d, omits fixture/test file updates, fresh DB is bottom_left/default (G9) |
| onboarding first-run setup outcome + Run setup again | T4/T10 | **PARTIAL**: “or explicit warning” allowed, no concrete checklist location/flow/tests; Run again behavior unspecified (G18) |
| tray localize, remove Demo, in-app Quit/Show, no-tray Linux | T9 | **PARTIAL**: Copy Last Message / Post-processing check-item behavior, tooltip/left-click, no-tray verification missing (G14) |
| black frame / select-all findings | — | **GAP** (G11) |
| unused/working hidden fields `history_enabled`, UI language selector | T10 | **GAP/undecided**: not mentioned in acceptance (G15) |
| profiles export/import scope & OS-aware path | T10/T11 | **PARTIAL/GAP** (G7) |
| self-hosted first-class + docs link + URL validation | T10/T3/T1 | **PARTIAL/GAP** (G8) |

## Numbered gaps / corrections

Severity: **High** = missing feature/finding or contradictory acceptance that could cause
regression or untestable gate; **Med** = partial coverage / ambiguity; **Low** = polish/copy.

1. **[High] `audio_feedback` (working feature) has no home in the target IA and is absent from the entire plan.** A working setting (`audio_feedback_enabled`/`audio_feedback_volume`, live DB; `AudioFeedback.tsx`, 31 runtime hits per inventory §4.1; product critic keeps it as a compact top-level Output row) is not listed in Task 10’s 6-section acceptance nor in any other task. “No working control lost” acceptance cannot be verified against the inventory matrix. Evidence: live config dump (`audio_feedback_enabled|false`, `audio_feedback_volume|0.6`); `SETTINGS_INVENTORY.md` §1.3; `26-settings-mid.png`. **Edit T10:** add `audio_feedback` (Enable beeps + Volume) under Output (or Recording & Hotkey); add it to the inventory-matrix assertion; add registry/snapshot test that AudioFeedback renders and persists. File list already has `src/components/settings/*`; explicitly add `src/components/settings/AudioFeedback.tsx`.

2. **[High] Diagnostics export / crash diagnostics status have no task owner and Task 10 dropped “diagnostics”.** Live `Export Diagnostics` succeeds but renders raw absolute path `/root/.config/voxis/diagnostics-export-1797429377` (`22-export-diag.png`); `crash_diagnostics_status` is runtime-conditional; Task 10 acceptance has only “debug” in Advanced/About (FIX_PLAN F1.1 said debug/diagnostics, Task 10 omitted it). No acceptance for localized result/reveal action, error state, redaction promise, or crash notice placement. **Edit T10 (Advanced/About = debug + Export Diagnostics + Crash Diagnostics notice)** and **T2/T3** acceptance: no raw absolute path in user-visible result (use localized “Exported to …” + copy/reveal, path in tooltip/detail), errors typed/i18n; add vitest + snapshot and a container click check.

3. **[High] Retention-0 semantics are internally contradictory and range validation is incomplete.** Task 1 acceptance simultaneously requires “`retention_limit=0` с `preserve_limit` не удаляет историю (семантика `0 = без лимита`)” and “cross-field validation `preserve_limit ⇒ limit ≥ 1`”; migration of stored zeros is unspecified. Separately, Task 3 covers only “non-numeric input blocked + inline error”, not range/enum/clamp server-side: `overlay.margin`, `hotkey_hold_ms`, `vad.*` frames, `retention_period` enum, `paste_shortcuts`, `api_url_override` are unvalidated or client-only (inventory §2.3; round-1 code critic P0-1/P1-3). **Edit T1:** pick one semantics (recommend: 0 = no-op/invalid, never wipe; reject saving 0 under `preserve_limit`, migrate stored `preserve_limit`+0 to `never`/no-op or sanitize to safe default on load), test load + save + startup cleanup. **Edit T3:** require range validation + clamp on blur for every numeric field, inline error incl. range, server-side validation parity in `crates/voxis-core/src/config/validation.rs`; add `retention_limit` disabled/hidden when policy ≠ `preserve_limit`.

4. **[High] VAD single-toggle implementation requirements and prefill fix are missing.** Task 10 acceptance only renames/separates “Voice activity filter (skip silence)”; there is no acceptance/step that the toggle must write **both** `vad.enabled` and `vad.backend` (existing configs can have `vad_enabled=false, vad_backend=silero`; `build_vad` returns None when enabled=false — toggle silently no-ops), no decision/migration for the `vad_enabled=true, vad_backend=none` default state, and `vad.prefill_frames` placeholder remains `2` while default/description is `6` (inventory §1.5; round-1 code critic #7/§3.2d). **Edit T10:** add acceptance “toggle writes both fields (off → backend=none; on → enabled=true + last non-none backend, default silero if model present, else threshold) + migration/default test”; fix prefill placeholder 2→6 + registry test. Evidence: live DB `vad_enabled=true`, `vad_backend=none`, `vad_prefill_frames=6`.

5. **[High] Per-task Verify commands do not compile/check `src-tauri` despite editing it.** Task 1 files include `src-tauri/src/setup/mod.rs`, `src-tauri/src/commands/config.rs` but Verify is only `cargo test -p voxis-core --features local-asr`; Task 4 edits `src-tauri/src/commands/onboarding.rs`, `recording.rs` but verifies only `bun run test:run`; Task 5 Verify is vague “cargo tests”; Task 12 edits `src-tauri/src/commands/local_models.rs` but verifies only voxis-core; Task 15 edits `src-tauri/src/commands/suggestions.rs`, `src-tauri/src/overlay_native/webview.rs` but verifies only voxis-core + bun. Only Task 9 has `cargo check -p voice`. **Edit every task whose Files list contains `src-tauri/**`:** add `cargo check -p voice` (or `cargo test -p voice --lib`) to Verify. Also add explicit test file paths for new tests and a Playwright command (`bun run test:e2e`/snapshot update) because Task 10 acceptance requires EN/RU snapshots but no task owns/executes them.

6. **[High] Task 15 is mis-sequenced and its file list misses the placeholder source.** Task 15 (suggestions hardcode Groq, ignoring `llm.api_url`/`llm.model` — a privacy/functional bug; auto-type own-window; overlay reinit) **Depends: Task 12** (local models micro-UX) and is last, delaying a P1 privacy fix for no reason. Task 15 acceptance also requires fixing the `llm.api_key` placeholder/copy, but the live placeholder `"Leave empty to use main API key"` lives in `src/lib/settingsRegistry.ts:485`, which is not in Task 15 Files. **Edit:** make T15 independent or depend only on T2/T10; move before T12 (or split LLM/suggestions into an early task); add `src/lib/settingsRegistry.ts` + registry/i18n test + `cargo test -p voice --lib` for `suggestions.rs`/`webview.rs`.

7. **[High] Onboarding first-run outcome is left vague (“чеклист … либо явный warning”), and its acceptance misses Try-it honesty, focus visibility, visual hierarchy.** Task 4 accepts “либо явный warning” as sufficient, which still lets onboarding end with Cloud + empty key + no local model → first dictation guaranteed to fail (round-1 product §2.3, critic_ux P0-8). Acceptance does not require: removing the unkept “Try it” promise/label (live `07-onb3.png` still says “Step 3 - Try it / Hold AltGr…”), a non-color-visible focus ring on every onboarding control/no invisible tab stops (round-1 product `05-onboarding-focus-tabs.png`), centering/layout of the tiny top-left cluster (live `00-fresh-onboarding.png`), or matching Settings’ mic-error copy (“could not list audio devices”, not “check microphone permission” on Linux). “Run onboarding again” has no behavior/test (does it preserve config? navigate? skip?). **Edit T4 acceptance/steps:** concrete setup outcome (provider choice Cloud+key or Local model download OR a persistent “Finish setup” checklist banner in Settings + warning at onboarding end) with test; Step 3 honest non-promise copy (or functional try-it deferred to P2); focus-visible/onboarding keyboard test; copy matches Settings; Run-again spec (sets `first_run_completed=false`, keeps config, navigates to onboarding, Skip/Close works) + test.

8. **[High] `shortcut_bindings` is contradictory between T6 and T10.** T6 acceptance hides `shortcut_bindings`; T10 acceptance lists “Advanced/About (…, shortcut_bindings (скрыт/read-only) …)” — keeping a read-only dead table in Advanced undermines dead-control cleanup and contradicts T6. Also T6 doesn’t specify overlay.backend merge write/read mapping (`webview`/`none`; legacy values) or i18n/testid cleanup for removed entries. **Edit:** T10 remove `shortcut_bindings` from Advanced list (hidden until real rebind backlog); T6 add explicit mapping (`on→webview`, `off→none`, any non-`none` reads as on), registry test, and removal of orphaned i18n keys/testids (round-1 code critic §3.1a/c).

9. **[High/Med] Overlay defaults acceptance contradicts fresh-profile evidence and omits fixture/test updates + onboarding copy.** Task 8 acceptance says “проверен единый источник дефолтов bottom_center/metaballs3d (v0.2.2 писал bottom_left/default; main после 5329984)”, ambiguous which wins; files list omits `crates/voxis-core/src/config/consts.rs`, `crates/voxis-core/src/storage/data_gate_golden.json`, `crates/voxis-core/src/storage/fixtures/pre_t1/config_db.sql`, `src/lib/__tests__/config.test.ts` (all exist; golden fixture and frontend test pin `bottom_left`/`default`). Live fresh DB: `overlay_position=bottom_left`, `overlay_theme=default`. Also onboarding copy promises a “pill” while default theme is bars — Task 4/8 acceptances don’t reconcile copy. **Edit T8:** decide canonical defaults explicitly (either change onboarding/UI to bottom_left/default and update code defaults/tests, or change seeding/fixtures to bottom_center/metaballs3d and update golden/pre_t1/frontend tests), list all fixture/test files, add test; add “onboarding overlay copy matches actual default theme/position” acceptance. Evidence: `17-settings.png`, DB dump.

10. **[High/Med] Self-hosted / custom endpoint and profile share gaps.** (a) Task 10 says Self-hosted first-class and URL visible in Cloud, but acceptance/steps omit removing the `docker compose …` command from GUI copy, adding a real docs link (`docs/SELF_HOSTED_TRANSCRIPTION.md`), and URL validation parity (client-only today; round-1 code critic P0-1, critic_ux P1-2, product §4.4). (b) Task 10/11 do not fix the profile share placeholder: live Advanced shows macOS `Destination path (e.g. /Users/you/Desktop/voxis-…)` on Linux (`20-settings-bottom.png`) and Task 10 acceptance only says “profiles” (OS-aware paths appears only inside Task 11’s ru-copy bullet). No scope decision for profiles export vs import (product: `profile_share` is export/LAN share only — don’t promise import), no validation/error acceptance for passphrase/destination path. **Edit T10/T11:** add self-hosted option/copy/docs link + URL validation acceptance; add profile_share acceptance (OS-aware destination placeholder all locales, export-only scope, localized validation/error, snapshot) and files (`src/components/settings/ProfileShare*`, `src-tauri/src/profile_share/**`).

11. **[Med] Config-validation error localization has no file/acceptance owner.** Round-1 code critic P2-2 notes live validation trap surfaces raw English concatenated string `backend: Invalid backend 'bogus'; history_days: ...`; Task 2 acceptance says no raw strings/prefixes/serde, but Task 2 Files omit `crates/voxis-core/src/config/validation.rs` and `src-tauri/src/commands/config.rs` (Task 1 touches them for retention/sanitization, not error i18n). **Edit T2 Files + acceptance:** include config validation errors in typed error-code mapping (EN/RU) and tests; or explicitly assign to T1 with code→i18n acceptance.

12. **[Med] Error-surface acceptance under-specifies platform-aware copy, contrast pairs/text size, and stale clearing details.** Task 2 acceptance lists codes/contrast ≥4.5:1 but omits FIX_PLAN F0.1’s “no-device actionable hint not ‘check microphone permission’ on Linux” and the named failing pairs/11–12px text from area-c #10 / product §1.2 (header `#ff0000` on `#1e90ff` 1.24:1, status white on red 4.0:1, inline red on `#1c1c1c` 4.26:1; 11px metadata). Round-1 UX also asked clear on route change/navigation and window reopen; Task 2 says provider/model/route (okay) but no navigation/window-reopen test. **Edit T2 acceptance:** add Linux no-device copy + test, name contrast tokens and min text size, add route/navigation/reopen stale-clear tests; add `src/lib/__tests__/error*.test.ts` paths.

13. **[Med] Local models micro-UX misses several audited sub-findings.** Area-a #22 (Verify/Delete enabled during verify, layout shifts, tiny Yes/No in confirm), area-b F15 (local card content clipped mid-line), critic_ux P1-7 (duplicate top download bar + card progress, two blue primaries, raw 30-language blob, broken card raw error with only Delete/no repair), and delete confirm for local models (not `window.confirm`, but tiny inline Yes/No) are not in Task 12 acceptance (only progress layout shift and import/catalog messages). **Edit T12 acceptance/steps:** disable destructive/verify actions while busy; in-app explicit Cancel/Delete confirm for model deletion (reuse ConfirmDialog from T7); suppress duplicate global progress bar; collapse language list to first 3 + “+N”; one primary per card; broken card repair/re-download action or clear scope; add `src/components/settings/__tests__/LocalModelsPanel.test.tsx`.

14. **[Med] Onboarding/LLM prompt manager UI clipping is unmapped (A#19).** Task 6 hides shortcut bindings; Task 11 only says “LLM collapsed при disabled”. Critic_ux P0-6 documents clipped `+ Add`, tiny `×`, inline Active prompt select, prompt textareas, readonly-looking truncated API URL, Add provider mini-button. No task acceptance covers prompt manager layout/interaction or provider add/remove UX. **Edit T11** (or new small task): when LLM enabled, provider/model/API key compact rows; prompt selector `Prompt: [..] · Manage prompts…` modal/drawer or expanded layout with normal-size buttons, tests + screenshot; fix API URL label/read-only presentation.

15. **[Med] Tray task lacks behavioral acceptance.** Task 9 covers localization/remove Demo/in-app Quit/Show/no-tray Linux, but not `Copy Last Message` (visibility/disabled when no last message), `Post-processing` check item sync with `llm.enabled` (and save/emit semantics), tray tooltip/left-click, or a test that no-tray Linux doesn’t panic/crash. Live container has no StatusNotifier host (tray log only). **Edit T9:** add explicit acceptance for all menu items’ behavior and localization, Post-processing toggle persistence/event, Copy Last Message conditional, tooltip/click, and no-tray verification (log/screenshot + test). Also fix dependency: T9 does not need T6.

16. **[Med] B F17/F18 unmapped.** B F17 transient full-window black frame while typing in Margin field (and product critic’s History-search blackout `18-history-search-black.png`) has no task/verification; B F18 Settings text fully selected during silence-timeout validation and error not visible is unmapped. **Edit:** add to Task 3/T13 verification/acceptance: no select-all on focus/typing numeric fields; error visible/focused; add manual/composited-desktop check for black-frame repro + document Xvfb/software-GL env caveat in Verification (FIX_PLAN acceptance mentions separate compositor-overlay item, but plan Verification section omits it). Evidence: round-1 product-shots `18-history-search-black.png`; area-b F17/F18.

17. **[Med] A#15 native-select/folder-dialog acceptance is only “documented decision”.** Task 11 allows either custom combobox or documented caveat, and lumps “GTK-диалоги”; but the folder picker has a functional bug (Ctrl+L path entry leaves list empty and Open disabled) plus light dialog over dark UI (A#15). Documentation alone cannot pass a failing file-picking flow. **Edit T11:** separate select popup decision (custom accessible combobox OR explicit GTK caveat with screenshot/known-issue) from folder picker acceptance; require either fix (usable Ctrl+L / path entry + dark theme attempt) or explicit won’t-fix with documented workaround and test/manual evidence.

18. **[Med] A11y acceptance lacks concrete control targets and text minimum.** Task 11 says “хит-таргеты ≥ 32–44px; focus rings/порядок, reduced-motion”, but doesn’t enumerate the actual failing controls (switches 32×16, checkboxes 13–20px, LLM `×`/`+ Add`/Reset, `Verify/Delete`, model Delete confirm Yes/No) or 11px metadata/error text (area-c #10, product §1.2). Also test methodology not specified. **Edit T11 acceptance:** explicit list + measured minimum (e.g. switch row ≥44×24 with label click, icon buttons ≥32px, metadata/error text ≥12px) + keyboard/focus test; add `src/styles/__tests__` or Playwright checks.

19. **[Low/Med] “No working control lost” matrix has undecided working/hidden fields.** `history_enabled` has a runtime consumer (`output.rs:60`) but no UI/registry; header UI-language selector duplicates “Language” label with Transcription language (critic_ux P1-4); `min_recording_ms` exists but hidden. Task 10 doesn't say whether these stay hidden/out-of-scope or get placed. **Edit T10 acceptance:** explicitly list `history_enabled`, header UI language, `min_recording_ms`, `llm.provider` custom providers, `profile_share`, `crash_diagnostics_status` as “keep/place/hide” decisions in matrix; rename header UI-language label (“Interface language”) or note decision.

20. **[Low] UX copy/quality gaps not owned.** `Check catalog updates` button (T12 covers hide/message), `vad.prefill_frames` placeholder (G4), `llm.api_key` placeholder (G6), `preserve_limit` jargon (T10 says no jargon for retention; T11 copy), RU status punctuation (T11), EN placeholder `солид` (T11), OS-aware paths (T10/T11), `Hold (legacy)` (T10), `Translate to English: not supported` raw note (T5/T11 display), Custom Endpoint docs link (G10). Also Task 11 acceptance says “EN-плейсхолдер `солид`” — wording is ambiguous (Russian example leak in EN UI) but fine. Add copy-pass checklist to T11 referencing inventory/critic_ux P1-2/P2-1 and locale snapshot tests.

## Top 10 gaps to fix before implementation

1. **Add `audio_feedback` to target IA/Task 10** (working feature currently absent from entire plan).
2. **Own diagnostics/export + crash notice** in Task 10/Task 2 (live raw absolute path screenshot; no owner).
3. **Resolve retention-0 contradiction + add server-side range/enum validation** (Task 1/Task 3) for margin/hotkey_hold/vad/retention/api_url_override.
4. **Specify VAD toggle two-field write/migration + fix `vad.prefill_frames` 2→6** (Task 10).
5. **Fix per-task Verify commands** to compile/check `src-tauri` in Tasks 1/4/5/12/15 and name Playwright snapshot command/tests.
6. **Move Task 15 (LLM/suggestions privacy fix) earlier, drop dependency on Task 12, add `settingsRegistry.ts` to its files** (placeholder lives there).
7. **Make onboarding outcome concrete/honest**: no “or warning” loophole, remove unkept “Try it” promise or defer, focus/visual tests, spec Run-onboarding-again.
8. **Fix T6/T10 shortcut_bindings contradiction + overlay.backend write mapping**, and add self-hosted docs link/URL validation + OS-aware profile share scope to T10/T11.
9. **Overlay defaults: pick canonical source, update fixtures/tests (golden/pre_t1/config.test.ts/consts), reconcile onboarding “pill” copy** (Task 8).
10. **Map remaining audited items**: B F15/F17/F18, A#19 LLM prompt UI, A#22 verify/delete busy+confirm, A#15 folder picker Ctrl+L, T9 tray behavior, config validation error i18n.

## Suggested acceptance amendments (copy-paste ready)

- **Task 10 acceptance add:** “Audio Feedback (Enable beeps + Volume) renders under Output (or Recording & Hotkey) and persists; Diagnostics: Export Diagnostics + crash notice render under Advanced/About; export result is localized/no raw absolute path; matrix from SETTINGS_INVENTORY covers every working control (incl. audio_feedback, history_enabled, profile_share, crash_diagnostics_status, UI language, min_recording_ms) with keep/place/hide decision; shortcut_bindings hidden (not read-only) until rebind backlog; retained settings `history_enabled`/UI-language explicitly decided.”
- **Task 1 acceptance replace retention sentence with:** “Decision: `preserve_limit` requires limit ≥ 1; `0` is never a silent wipe (treated as invalid/no-op on saved configs and sanitized on load; migration maps legacy `preserve_limit`+0 to `never` or safe default). Tests: startup cleanup with stored `0` + 3 rows keeps rows; save rejects `0` under `preserve_limit` with localized inline error; `never`/N policies pass.”
- **Task 3 acceptance add:** “All numeric settings reject non-numeric at input time, clamp/validate on blur and save (`overlay.margin`, `hotkey_hold_ms`, `silence_timeout_ms`, `max_recording_ms`, `vad.*`, `retention_limit`); errors inline + summary/focus; server-side `validate_config` parity; `retention_limit` disabled/hidden unless `preserve_limit`; no select-all text behavior.”
- **Every task editing `src-tauri/**` Verify add:** `cargo test -p voice --lib` (or `cargo check -p voice`) plus named cargo/vitest/Playwright test paths.
- **Task 8 acceptance replace defaults sentence with:** “Canonical default decided and documented: fresh profile after onboarding matches `AppConfig::default()` (update golden/pre_t1 fixtures + `src/lib/__tests__/config.test.ts` if bottom_center/metaballs3d is canonical, or update code/default tests if bottom_left/default is canonical); onboarding overlay copy agrees; idle overlay hidden, REC/Transcribing pill/state visible; compositor-desktop check item in Verification.”
- **Task 4 acceptance replace first-run sentence with:** “Onboarding either reaches a concrete working setup (Cloud API key validated or Local model downloaded/selected) or shows a blocking/persistent Finish-setup outcome in Settings; first dictation cannot silently fail; Run onboarding again accessible in About/Advanced, sets `first_run_completed=false` without wiping config, navigates to onboarding, Skip/Close works; Step 3 copy is honest (no unkept Try-it promise) and focus-visible/keyboard tested; mic-error copy matches Settings and is Linux-aware.”
- **Task 15 edit:** Depends: — (or Task 2); Files add `src/lib/settingsRegistry.ts`, `src/i18n/locales/{en,ru}.json`; Verify add `cargo test -p voice --lib`.

## Residual risks / unverified

- Tray menu items could not be clicked live in container (no StatusNotifier host); behavior verified from `src-tauri/src/tray/mod.rs` only.
- `Check for Updates` result did not surface visible text after click in this container (network limitations); update-state UX not live-verified.
- No audio device, so happy-path recording/transcribing overlay, cloud 401, local model download/import/verify/delete, LLM prompt manager and profile export were not re-clicked live this round; they are assessed against inventory/code/round-1 screenshots.
- No source read-only modification; only report + screenshots written outside app source.
