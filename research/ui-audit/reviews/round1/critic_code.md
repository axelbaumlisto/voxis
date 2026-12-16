# Round-2 Code/Conformance Critic — FIX_PLAN fact-check (code + live Arch GUI)

Reviewer: code/conformance critic (fresh context). App source NOT modified.
Method: repo inspection at HEAD + real Voxis v0.2.2 Linux GUI (`voxis-linux-x64-gui`) in an
Arch Linux OrbStack container under Xvfb (`:99`, 1280×900), dbus-run-session, software GL.
Clicks via `xdotool`, screenshots via ImageMagick `import`, OCR via `tesseract` (tsv/eng+rus).
Screenshots: `research/ui-audit/reviews/round1/code-shots/`.
Note: several files moved since the round-1 settings review — config/validation/history/LLM provider
now live under `crates/voxis-core/src/` (e.g. `crates/voxis-core/src/storage/history_sqlite.rs`,
`crates/voxis-core/src/config/validation.rs`, `crates/voxis-core/src/llm/provider/mod.rs`).

## 0. Verdict (TL;DR)

FIX_PLAN's factual claims about dead/mismatched settings are **confirmed**, and the live app
reproduces them: every control listed in FIX_PLAN §F2.2 that we could find in the UI persists to
`config.db` and changes no behaviour. However the plan has **one unsafe removal strategy** and
**four missing code-level fixes**:

1. **Unsafe:** removing `backend`, `typing_delay`, `overlay.size`, `history_days` from the UI while
   leaving their save-time validation active turns the already-live validation trap into an
   **unfixable deadlock** (Save always rejected, no field to edit). `history_days` is *already*
   not in the UI — a bad stored value already blocks every save today (proven live).
2. **Missing:** `retention_limit=0` wipe is real and destructive (proven live: 3 rows → 0 on
   startup); FIX_PLAN only muses about semantics in F3 and gives no concrete fix/migration.
3. **Missing:** `shortcut_bindings` is treated as a layout issue (F2.3), but the Combo editor is
   inert in the backend and the stale-Save clobber is a frontend/backend state bug (not fixed by
   moving it to Advanced or restyling the table).
4. **Missing:** LLM fixes — FIX_PLAN only says fix the `llm.api_key` placeholder copy, never
   decides whether to implement the fallback, and **omits** that suggestions hardcode Groq
   URL/model (`llm.api_url`/`llm.model` ignored) — a privacy/functional bug.
5. **Missing / stale:** `overlay.audio_boost` is still listed in the target Advanced section while
   being a pure placebo; `vad.enabled`+`vad.backend` "one toggle" needs explicit two-field write
   mapping (otherwise the toggle silently stays off); `history_days` and `dictionary.path` are
   already absent from the registry, so "remove from UI" for them is a no-op.

## 1. Claim-by-claim verification

| # | Claim | Verdict | Evidence |
|---|---|---|---|
| 1 | `overlay.audio_boost` unwired; effective boost hardcoded 800 | **CONFIRMED (code + live)** | Recorder initialises `audio_boost: Arc::new(AtomicU32::new(8000))` (`src-tauri/src/audio/recorder.rs:103`); level uses `signals.audio_boost.load()/10.0` (`src-tauri/src/audio/level.rs:86`) → 800.0. `AudioRecorder::set_audio_boost` (`recorder.rs:130-137`) has zero non-test callers (only test `src-tauri/src/config/change_handler.rs:180`). `overlay.audio_boost` flows to `CreateOverlayParams.audio_boost` (`orchestrator/overlay_manager.rs:85`, `overlay_native/mod.rs:23,119`) and is never read. UI options 400–2000 vs setter clamp 100–10000 vs default 800 (scale mismatch if wired). Live: changed UI "Audio Sensitivity" Medium (800)→Large (1200); `config.db overlay_audio_boost 800→1200`; no behavioural change. |
| 2 | `shortcut_bindings` Combo column inert; stale Save clobbers edits | **CONFIRMED (code)** | Backend `update_shortcut_binding` (`src-tauri/src/commands/shortcut_bindings.rs:25-41`) only mutates `config.shortcut_bindings[i].current_binding` and `factory.config().save(&config)` — no `validate_config`/`is_valid_hotkey`, no `apply_config_changes`, no hotkey rebind, no `config-changed` emit. `reset_shortcut_binding` identical (`:44-58`). `config/change_handler.rs:28-50` only restarts the listener when `config.hotkey` changes; `post_process.rs:64` only resolves an action from `shortcut_bindings` for whatever binding id the listener reports. Frontend `ShortcutBindingList.tsx:47-58` persists via command and updates only local list state; `SettingsPage` in-memory config is untouched, and Save posts the whole stale config (`hooks/useSettings.ts:120`), overwriting the binding edit in SQLite. (Live stale-save click test skipped for budget; mechanism is unambiguous from code.) |
| 3 | `retention_limit = 0` deletes all history | **CONFIRMED (code + live)** | `crates/voxis-core/src/storage/history_sqlite.rs:103-115`: `preserve_limit` runs `DELETE FROM history WHERE id NOT IN (SELECT id FROM history ORDER BY timestamp DESC LIMIT ?1)`; `LIMIT 0` → empty set → `NOT IN ()` true for all rows. Startup calls it with `config.retention_limit as usize` (`src-tauri/src/setup/mod.rs:101-112`). **Live:** set retention `preserve_limit` + limit `0` via UI and Save; inserted 3 history rows into `history.db`; restarted app → log `retention cleanup: deleted 3 history rows under policy 'preserve_limit'`, `select count(*) from history` = 0. |
| 4 | Save-time validation trap (validated on save, not load) | **CONFIRMED (code + live); worse with planned UI removal** | `validate_config` only called in `src-tauri/src/commands/config.rs:47` (`save_config`); `get_config` (`:17-20`) returns config without validation. Live: manually set `backend='bogus'`, `history_days=0` in `config.db`, restarted, opened Settings, toggled Auto-enter, clicked Save → status bar showed raw `backend: Invalid backend 'bogus'; history_days: ...`; Save rejected; `auto_enter` stayed `true`, DB unchanged. `history_days` has **no UI control at all** (not in `settingsRegistry.ts`), so the trap is already unfixable in the shipped app; FIX_PLAN §F2.2 additionally removes `backend`, `typing_delay`, `overlay.size` from UI while leaving their validation in `crates/voxis-core/src/config/validation.rs:111,125,130,140`. |
| 5 | Suggestions ignore `llm.api_url`/`llm.model`; key fallback only in batch path | **CONFIRMED (code)** | `src-tauri/src/commands/suggestions.rs:96-103` constructs `HttpLlmProvider` with `crate::config::GROQ_CHAT_URL` and literal `"llama-3.3-70b-versatile"`; only `batch_api_key` (`:108-119`) falls back `llm.api_key` → top-level `api_key`. `config.llm.api_url`/`config.llm.model` unused there. Comment at `:85-95` acknowledges "Groq-specific endpoint/model". |
| 6 | `llm.api_key` placeholder promises main-key fallback the interactive path lacks | **CONFIRMED (code + live)** | Placeholder `"Leave empty to use main API key"` visible in live UI (screenshot `s5.png`) from `src/lib/settingsRegistry.ts:480-486`; `build_llm_provider(&AppLlmConfig)` (`crates/voxis-core/src/llm/provider/mod.rs:51-65`) reads only `config.llm.api_key`; `HttpLlmProvider::is_available()` is false on empty key (`crates/voxis-core/src/llm/provider/http.rs:71-73`). Only `suggestions.rs` implements fallback. |
| 7 | `vad.prefill_frames` placeholder 2 vs default 6 | **CONFIRMED (code + live)** | `src/lib/settingsRegistry.ts:448` placeholder `"2"`, description says default 6; default 6 at `crates/voxis-core/src/config/mod.rs:583`; live input shows value `6` (`s5.png`). |
| 8 | Dead fields have zero runtime consumers | **CONFIRMED (code + live)** | See §2 live table. `auto_enter`, `typing_delay`, `notifications`, `text_processing`, `history_days`, `backend`, `cloud_provider`, `overlay.size`, `overlay.audio_boost`, `always_on_microphone` persist only. `notifications`: plugin init only, no call site gates on flag. `text_processing`: dictionary applied unconditionally. `cloud_provider`: only failed-audio label/debug. `always_on_microphone`: widget itself displays an on-platform warning in live UI ("This option is not yet honoured on this platform… enabling it has no effect", `s2.png`). |
| 9 | `overlay.size` parsed into params but never read | **CONFIRMED** | `orchestrator/overlay_manager.rs:65` → `CreateOverlayParams.size`; `overlay_native/mod.rs:51-95` never reads `size`. Live: UI Size Medium→Large persisted, no effect. |
| 10 | `overlay.backend` legacy fallback safe; UI on/off duplicates `overlay.enabled` | **CONFIRMED (code)** | `overlay_native/mod.rs:56-95`: `"webview"` and `"auto"` handled, any other value (legacy `native`/`subprocess`/junk) logs warning and falls through to auto/webview; `"none"` returns `NoopOverlay`. Current DB `overlay_backend=webview`. |
| 11 | Default overlay position/theme in fresh v0.2.2 = `bottom_center` + `metaballs3d`? | **CONTRADICTED by live app (needs investigation)** | `AppConfig::default()` tests assert `bottom_center` + `metaballs3d` (`crates/voxis-core/src/config/mod.rs:648,802-806`; `consts.rs:259`), but a fresh live `config.db` after onboarding contains `overlay_position=bottom_left`, `overlay_theme=default`, `overlay_backend=webview`, `local_backend=gigaam-v4-rnnt-int8`. Same values appear in `crates/voxis-core/src/storage/data_gate_golden.json:60,64` and `fixtures/pre_t1/config_db.sql:42`. FIX_PLAN F1.4 "check defaults (bottom_center + metaballs3d)" will not reproduce unless the seeding/fallback path is found (`setup/mod.rs:52-75` theme-fallback runs only if theme missing; investigate fixture/golden seeding vs AppConfig::default). |

## 2. Live Arch GUI test log (Voxis v0.2.2 release binary)

Environment: Arch container, Xvfb `:99` 1280×900, `WEBKIT_DISABLE_COMPOSITING_MODE=1
LIBGL_ALWAYS_SOFTWARE=1 GDK_BACKEND=x11 XDG_CONFIG_HOME=/root/.config`; `config.db` at
`/root/.config/voxis/config.db`. DB inspected before/after each action (sqlite3 diff).

**Onboarding** (`00-start.png`–`03-try.png`):
- Step 2 copy says "By default you hold **AltGr (right Alt)**" while live runtime hotkey and
  status bar are `ctrl_r` / "Ctrl (Right)"; DB `hotkey=ctrl_r`. Confirms F1.1 hotkey-copy bug.
- Step 3 "Try it" has no input field, only instructions + Back/Done; no Skip. Confirms F1.1.
- Onboarding completion created `config.db` with `first_run_completed=true`.

**Dead controls clicked in Settings** (UI zoom ctrl+- ×4 to fit both columns; screenshots
`s0..s7.png`, after-states `08/09/11/13/14`):

| Control (UI) | DB key | Before | After | Runtime effect |
|---|---|---|---|---|
| Auto-enter switch | `auto_enter` | `false` | `true` | none (no consumer; `auto_submit_key` is the real one) |
| Notifications switch | `notifications` | `true` | `false` | none |
| Typing Delay (ms) input `12`→`500` | `typing_delay` | `12` | `500` | none — `OutputHandler` hardcodes `Self::new(12)` (`src-tauri/src/output/mod.rs:132-148`), no `OutputHandler::new(config.typing_delay)` call |
| Overlay Size Medium→Large | `overlay_size` | `medium` | `large` | none (param unread) |
| Audio Sensitivity Medium (800)→Large (1200) | `overlay_audio_boost` | `800` | `1200` | none (level uses recorder 8000/10=800) |
| Text Processing switch on→off | `text_processing` | `true` | `false` | none (dictionary applied unconditionally) |
| Display Backend Auto→X11 | `backend` | `auto` | `x11` | none (display path is env-based) |
| History retention → preserve_limit; Recent limit 100→0 | `retention_period`, `retention_limit` | `never`, `100` | `preserve_limit`, `0` | **destructive**: startup wiped 3/3 history rows (see §1 #3) |
| Cloud Provider Groq→OpenAI | `cloud_provider` | `groq` | `openai` | none (routing ignores it; endpoint unchanged) |
| Always-on microphone checkbox | `always_on_microphone` | `false` | `true` | none on Linux; widget itself warns no effect |
| History retention 100 (valid save) | — | — | — | all above saved in one `save_config`; no UI error |

**Not present in UI at all** (contrary to FIX_PLAN §F2.2 removal list):
`history_days` and `dictionary.path` have no `settingsRegistry.ts` entry (`grep` finds neither;
`history_days` only in Rust config/validation/config_sqlite; `dictionary.path` only in config/tests).
`local_backend` is likewise not a registry setting; it is updated by the Local Models panel.

**Save-time validation trap live** (`16-trap-before.png`, `17/18-trap.png`):
- Set `backend='bogus'`, `history_days=0` in `config.db` (stale/manual/legacy config), restart.
- Settings loads fine (no load-time validation).
- Toggling any working control (Auto-enter) then Save → rejected with raw backend message
  `backend: Invalid backend 'bogus'; history_days: ...`; DB unchanged (`auto_enter` stayed `true`,
  `backend=bogus`, `history_days=0`). All saves blocked.

**Other live observations**:
- Overlay at startup: `get_current_overlay_theme called, returning: default`; DB has
  `overlay_theme=default`, `overlay_position=bottom_left` (see §1 #11).
- Settings page shows Local models panel (GigaAM/Whisper download cards) expanded even while
  Cloud is selected; Cloud `api_key`/`model`/`cloud_provider` fields appear further down left
  column, below the local-model list (`s2.png`).
- LLM card is fully expanded while "Enable LLM" is off; API URL label says "Automatically set by
  provider" (read-only appearance) while `llm.api_url`/`llm.model` are editable via provider
  selector only (`s5.png`).
- VAD "Voice Activity Detection" select defaults to "Off (no filtering)" (`vad_backend=none`),
  while `vad_enabled=true` is hidden (`s5.png`). `build_vad` returns `None` if `!config.enabled`
  **or** `backend=="none"` (`src-tauri/src/audio/vad/mod.rs:101-110`).
- "Check catalog updates" button is visible even though `REMOTE_CATALOG_URL` and
  `REMOTE_CATALOG_SHA256` are both `""` (`crates/voxis-core/src/config/consts.rs:231,235`),
  and `local_catalog_refresh` unconditionally passes them (`src-tauri/src/commands/local_models.rs:540-551`);
  `refresh_catalog_from` returns `CatalogError` "remote catalog is not configured…" (`crates/voxis-core/src/transcription/local/catalog.rs:73`).
- `overlay.size` invalid value in DB would also block save once its select is removed (same trap
  class as #4).

## 3. FIX_PLAN removal / compatibility analysis

### 3.1 Safe to remove from UI only (keep AppConfig fields)
`cloud_provider`, `overlay.size`, `overlay.audio_boost`, `auto_enter`, `typing_delay`,
`notifications`, `text_processing`, `always_on_microphone`, `backend`.
Safe because:
- `config_sqlite.rs` reads explicit keys and ignores unknown keys; keeping fields means old
  DB rows/round-trips are untouched (`config_sqlite.rs:150-260`, save at `:400-420`).
- Legacy INI import (`crates/voxis-core/src/storage/config_ini.rs:119-157,226,238,246-247`)
  still parses these keys; keeping fields avoids editing INI tests/fixtures now.
- Profiles exclude them (`crates/voxis-core/src/profile/mod.rs:93-134`); `cloud_provider` and
  `local_backend` are the exceptions that ARE mapped in profiles (`:333,409-417`) and must keep
  their fields (plan already keeps fields).
- **Caveats the plan misses:**
  a) Registry removal breaks any Playwright/e2e/testids or i18n keys referencing removed entries
     (`settings.*` strings in `en.json`/`ru.json`) — clean up in same commit.
  b) Do **not** remove `overlay.audio_boost` from validation/fields silently — it is validated
     nowhere, but it IS in FIX_PLAN's target Advanced list (F2.1) while being placebo. Remove it
     from UI too (or wire it: recorder `set_audio_boost(config.overlay.audio_boost)` on init/change,
     fix scale).
  c) `overlay.backend` merge: keep backend fallback match (`overlay_native/mod.rs:68-93`); write
     `"webview"` when toggle on and `"none"` when off; read any value != "none" as on (legacy
     `native`/`subprocess`/junk still work via fallback).
  d) `vad.enabled`/`vad.backend` single toggle "Ignore silence": must write **both** fields:
     off → `vad.backend="none"`; on → `vad.backend` = "silero" (or "threshold" if no model) **and**
     `vad.enabled=true`. Existing configs with `vad_enabled=false, vad_backend="silero"` exist
     (default is enabled=true; but users may have toggled); `build_vad` (`audio/vad/mod.rs:104`)
     returns None if enabled=false, so a UI toggle that only sets backend would silently no-op.
     Also decide default for new users (VAD off by default today, silero model bundled at
     resources).

### 3.2 Requires code fix, not just UI/copy
- **Validation / load sanitization** (see §3.3): `validate_config` currently validates fields
  whose UI controls will be gone (`backend`, `typing_delay`, `overlay.size`, `history_days`).
  Either stop validating inert/removed fields, or sanitize on load; ideally both: keep
  validation for fields with real consumers, coerce invalid persisted values to defaults on load,
  and surface server validation errors localized inline. Also validate `retention_period` ∈
  policy set and `retention_limit` (see below), `paste_shortcuts`, `api_url_override` (currently
  client-only in `SettingsPage.tsx`).
- **`retention_limit=0`**: pick semantics and implement in three places:
  `crates/voxis-core/src/storage/history_sqlite.rs:103-115` (guard: if policy=preserve_limit and
  limit==0 → treat as "keep nothing"? No: safer to no-op or require >=1; never silently wipe),
  `crates/voxis-core/src/config/validation.rs` (cross-field: preserve_limit ⇒ limit ≥ 1),
  and startup migration for existing `retention_limit=0` rows (treat as "never"/no-op until user
  chooses, to avoid data loss on upgrade). Plan text "0 нельзя с preserve_limit? или семантика
  0=без лимита" is not a decision; `0 = unlimited` would disagree with the SQL parameterization
  unless explicitly coded (e.g. skip cleanup when 0).
- **`shortcut_bindings`**: FIX_PLAN only says restyle/uncollapse table. Required:
  (1) `update_shortcut_binding`/`reset_shortcut_binding` must validate `new_combo`
  (`is_valid_hotkey` / combo parser), emit `config-changed` or return updated config, and either
  register the binding with the OS listener or restrict editing to the legacy `hotkey`;
  (2) fix stale-Save clobber: `ShortcutBindingList.tsx:47-58` must call parent
  `markConfigSaved({shortcut_bindings: ...})` (or SettingsPage must reload config on
  `config-changed`); (3) listener currently only reacts to `config.hotkey`
  (`config/change_handler.rs:35,50`), so advertising per-action Combo editing without backend
  rebind is a false promise. Until (1) is done, hide `shortcut_bindings` from UI (registry entry
  removal only; keep field) or clearly mark read-only.
- **`llm.api_key`** decision required: either pass top-level `api_key` into
  `build_llm_provider` (signature currently takes `&AppLlmConfig`,
  `crates/voxis-core/src/llm/provider/mod.rs:51`; callers pass `&config.llm`) as fallback, or
  change placeholder AND description to say the key is required (no fallback). Plan only
  mentions "исправить плейсхолдер" — pick one; implementing fallback matches the
  suggestions batch path (`suggestions.rs:108-119`) and user expectation, but is a behaviour
  change (document in changelog). Note `llm.api_url` label "Automatically set by provider" implies
  fixed provider URL while users can set custom endpoint in provider-select.
- **Suggestions ignoring `llm.api_url`/`llm.model`** (not in FIX_PLAN at all): `suggestions.rs:96-103`
  hardcodes `GROQ_CHAT_URL` + `llama-3.3-70b-versatile`. If a user configures a custom LLM
  provider/key, "Generate suggestions" sends text to Groq with their key. Fix to honor
  `config.llm.api_url`/`model` (falling back to Groq defaults only when empty), or explicitly
  rename UI/action as Groq-only; add a test.
- **Catalog stub** (F2.4): backend already returns a clear error when URL/SHA empty
  (`catalog.rs:73`), and `local_catalog_refresh` always passes the empty constants
  (`local_models.rs:540-551`). UI should hide/disable "Check catalog updates" when
  `REMOTE_CATALOG_URL.is_empty()` (expose config/availability flag to frontend or map error code),
  and never surface raw `CatalogError` text (localized code).
- **Error sanitization** (F1.2): backend has stable codes on `HostError` (`host.rs:69-79`,
  `code()` for i18n), while `Display` already prefixes `"local engine error: {0}"`
  (`host.rs:54`) — wrapping an inner error that also includes that prefix yields the duplicate
  observed in the audit. Plan says "маппить в i18n-коды — проверить где сырое протекает";
  concrete work: strip/normalize prefix in Display, ensure `TranscriptionError::Engine` carries
  `code` end-to-end, frontend maps code→i18n with raw message in tooltip only, tests for
  duplicates/paths. Live validation errors are also raw English concatenated strings
  (`backend: Invalid backend 'bogus'; history_days: ...`) — same i18n issue for config validation.
- **Defaults mismatch** (§1 #11): investigate why fresh install persists `bottom_left`/`default`
  while code default/tests assert `bottom_center`/`metaballs3d`. Check seeding/fixture path before
  "fixing defaults"; don't change `DEFAULT_OVERLAY_*` without finding writer (golden fixture
  `data_gate_golden.json` pins bottom_left/default).

### 3.3 Profiles / INI / persisted config compatibility
- UI-only removal (keeping AppConfig fields) is compatible with profiles and INI import. No
  profile change needed. `cloud_provider`/`local_backend` remain mapped by profiles.
- If/when fields are truly deleted from `AppConfig` (Phase C), the same commit must touch:
  - `crates/voxis-core/src/storage/config_sqlite.rs` load/save lines (`history_days:248,418`,
    `auto_enter:195,364?`, `typing_delay`, `notifications`, `backend`, etc.) and its round-trip tests;
  - `crates/voxis-core/src/storage/config_ini.rs:119-157,226,238,246-247` + fixtures/tests;
  - `crates/voxis-core/src/config/validation.rs` choice/range checks (remove `backend`,
    `history_days`, `typing_delay`, `overlay.size` validations with fields);
  - `crates/voxis-core/src/config/mod.rs` struct/defaults/tests (`:323` etc.);
  - `profile/mod.rs` docs/exclusions; `data_gate_golden.json` if field set changes.
  Plan's "поля AppConfig не удалять — совместимость" avoids all this; keep that and do not
  schedule Phase C unless needed.
- Removing controls from UI while keeping validation is the **only** compatibility hazard; see §3.2.

## 4. Prioritized corrections/additions to FIX_PLAN

**P0-1 — Fix validation-on-load/save trap before removing any field from UI** (§F1.2/F2.2/F3):
- In `validate_config` (or load path): do not validate inert fields that will have no UI
  (`backend`, `history_days`, `typing_delay`, `overlay.size`), or normalize invalid persisted
  values to defaults on load; add `retention_period` choice validation + cross-field
  `retention_limit` validation; validate `api_url_override`/`paste_shortcuts`.
- Add regression test: config with invalid inert values must still load and Save must not be
  blocked; live test already shows current deadlock (`18-trap.png`). `history_days` is currently
  unfixable through UI (no registry entry) — concrete existing bug, not just future risk.
- UI: inline error per field + translated messages instead of raw concatenated backend string.

**P0-2 — `retention_limit=0` destructive wipe** (§F3):
- Decide semantics (recommend: `preserve_limit` requires limit ≥ 1; 0 = no-op/invalid) and enforce
  in `history_sqlite.rs:103-115` (`if policy == "preserve_limit" && preserve_limit == 0 { return Ok(0) }`),
  `validation.rs`, and startup upgrade path (existing configs with 0 should not wipe history on
  first launch after update). Add test for 0 and for normal N. Live proof log: deleted 3/3.

**P0-3 — `retention_period`/`retention_limit` startup cleanup runs before/independent of UI**:
- Because cleanup runs in a spawned thread at startup (`setup/mod.rs:101-112`), any bad stored
  policy/limit acts before the user can open Settings; sanitize before spawning and validate
  policy string (unknown currently silently no-ops; document/translate).

**P0-4 — Shortcut bindings: hide-until-fixed or fix backend plumbing** (§F2.3):
- Add to FIX_PLAN explicitly (currently only layout): validate combo in
  `update_shortcut_binding`, emit `config-changed`/use `markConfigSaved`, rebind listener or
  stop claiming per-action shortcuts; live code shows listener reacts only to `config.hotkey`
  (`change_handler.rs:35-50`). At minimum remove `shortcut_bindings` from UI in Phase A; do not
  move an inert editor to Advanced.

**P1-1 — LLM fallback + suggestions endpoint** (§F2.2/F2.3):
- Decide `llm.api_key` fallback (implement in `build_llm_provider` by passing top-level key, or
  change placeholder & description); add `llm.enabled` gating collapse (already planned).
- Add missing item: suggestions (`suggestions.rs:96-103`) ignore `llm.api_url`/`llm.model` and
  hardcode Groq + `llama-3.3-70b-versatile`; fix or label Groq-only.

**P1-2 — Overlay/VAD consistency** (§F2.1/F2.2):
- Remove `overlay.audio_boost` from UI too (currently listed in Advanced target) or wire
  `set_audio_boost` + fix 400–2000 vs 100–10000 scale; keep `overlay.size` removal.
- "Ignore silence" toggle mapping must write both `vad.enabled` and `vad.backend` (see §3.2d);
  keep `vad.prefill_frames` placeholder fix 2→6 (`settingsRegistry.ts:448`).
- Overlay backend merge: on = `"webview"`, off = `"none"`, any other stored value reads as on
  and falls back safely (`overlay_native/mod.rs:68-93`); drop stale "Requires restart" copy
  (reinit reads fresh config).

**P1-3 — F2.2 stale field list**: remove "history_days" and "dictionary.path" from the
"remove from UI" list (already absent from registry; only field/validation cleanup later).
`local_backend` is not a separate registry control (already handled via Local Models panel).
Also note `cloud_provider` IS in UI under Cloud only; `overlay.audio_boost` is in UI under Overlay.

**P2-1 — Catalog stub UI** (§F2.4): `REMOTE_CATALOG_URL=""` / `REMOTE_CATALOG_SHA256=""`
(`consts.rs:231,235`); hide/disable "Check catalog updates" when empty and map
`catalog.rs:73` error to localized message; never show raw catalog error.

**P2-2 — Error sanitization** (§F1.2): use `HostError::code()`/i18n mapping; remove duplicate
`"local engine error:"` prefix at source (`host.rs:54`), strip absolute paths, localize config
validation errors; add tests.

**P2-3 — Overlay defaults investigation** (§F1.4): fresh live app shows `bottom_left`/`default`
with `overlay_backend=webview`, `local_backend=gigaam-v4-rnnt-int8`; find seeding/fallback source
(golden fixture `data_gate_golden.json:60,64` matches) before asserting `bottom_center`/
`metaballs3d` as fixed default.

**Acceptance additions**:
- cargo: validate/load regression for invalid inert fields; retention_limit=0 no-wipe; VAD
  enabled/backend toggle mapping; shortcut binding validation + config-changed; LLM fallback +
  suggestions endpoint.
- vitest/Playwright: removed registry keys don't break tests/testids; Save not blocked after
  loading sanitized config; "Saved" feedback; inline validation localized.
- Live Arch run: repeat §2 clicks and confirm dead controls gone/readonly, retention 0 safe,
  no validation deadlock after injecting `backend=bogus`/`history_days=0`.

## 5. Residual risks / not verified within budget
- Live shortcut-binding stale-save click sequence not executed (code mechanism verified; widget
  requires scrolling to Recording widget not clearly visible in captured viewport).
- Did not click "Test microphone" / verify onboarding mic permission behavior live (prior area-A
  audit covers; screenshots confirm copy/step issues).
- Did not verify whether `config_sqlite` write of `bottom_left/default` comes from onboarding
  save vs fixture seeding; exact writer still open.
- Did not run cargo/vitest suites (read-only task, time budget).
