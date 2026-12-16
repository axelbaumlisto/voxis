# Code/Conformance Critic — Settings Cleanup Review

Reviewer: code/conformance critic (fresh-context verification of `SETTINGS_INVENTORY.md`)
Method: every AppConfig field and registry entry re-verified against the repo with targeted grep/sed (file:line evidence below). No project files modified.

## 0. Verdict on the inventory

**The inventory is substantively accurate.** All 20 legacy/mismatch hints in its §6 were re-verified and confirmed. Corrections and sharpenings are in §5; none overturn a claim, but several are imprecise enough to matter for a cleanup.

Key confirmations:
- Zero-runtime-consumer fields confirmed: `auto_enter`, `typing_delay`, `notifications`, `backend`, `history_days`, `text_processing`, `dictionary.path`, `always_on_microphone` (backend). Evidence:
  - `auto_enter` — only `config/mod.rs:323` (decl), `config_sqlite.rs:195,364`, `config_ini.rs:119-150` (legacy INI), `profile/mod.rs:116` (exclusion doc). Zero reads in `src-tauri/src`.
  - `typing_delay` — only decl + persistence + `validation.rs:129`. `src-tauri/src/output/mod.rs:132-160` has its own `typing_delay_ms` fed by `OutputHandler::default()` → `Self::new(12)` (hardcoded); nothing calls `OutputHandler::new(config.typing_delay)`.
  - `notifications` — only decl + persistence + a test assert (`commands/config.rs:128`). `tauri_plugin_notification::init()` at `src-tauri/src/lib.rs:275` is never gated on the flag; no other notification call sites.
  - `backend` (display backend) — only decl + persistence + `validation.rs:111`. Platform detection is env-based: `output/mod.rs:82-88` reads `WAYLAND_DISPLAY`. The only runtime `.backend` reads are `vad.backend` (`audio/vad/mod.rs:108`) and `overlay.backend`.
  - `history_days` — only decl + persistence + `validation.rs:130` (1..=365). Retention is `retention_period`/`retention_limit` (`setup/mod.rs:101-107` → `history_sqlite.rs:105-125`).
  - `text_processing` — only decl + persistence. Dictionary applied unconditionally: `orchestrator/post_process.rs:119` `final_text = apply_dictionary(app, &final_text);` — no config gate. `profile/mod.rs:131-134` explicitly documents it as unused.
  - `dictionary.path` — only decl + tests (`config/mod.rs:823,887`). Real dictionary path is `AppPaths::dictionary_file()`.
  - `always_on_microphone` — zero `src-tauri/src` reads; config doc (`config/mod.rs:420-431`) says macOS is always-on regardless, Linux/Windows TODO; the UI note in `AlwaysOnMicrophone.tsx` admits non-macOS is not honoured.
- Dead-but-plumbed params confirmed: `create_overlay` (`overlay_native/mod.rs:51-95`) reads only `enabled, backend, app_handle, position, margin, custom_pos, init_size` — `params.size` and `params.audio_boost` are never read. `SizeConfig::multiplier/width/height` have no callers. `AudioRecorder::set_audio_boost` (`audio/recorder.rs:130`) has zero non-test callers; recorder uses constructor default `8000`.
- `cloud_provider` informational confirmed: `cloud.rs:39-52` builds the client from `api_key/model/language/translate/api_url_override` only; `cloud_provider` is read only for the failed-audio label (`pipeline.rs:33`) and debug logs (`debug.rs:59`).
- Mismatches confirmed:
  - `vad.prefill_frames` placeholder `"2"` (`settingsRegistry.ts`, entry at line 448) vs default 6 (`config/mod.rs:583`) and description/en.json "default: 6" (`en.json:218`).
  - `llm.api_key` placeholder "Leave empty to use main API key" (`settingsRegistry.ts:485`) vs `build_llm_provider` (`llm/provider/mod.rs:52-65`) which uses **only** `config.llm.api_key` and returns `None` if empty; the top-level-`api_key` fallback exists only in the batch-suggestions path (`commands/suggestions.rs:107-119`).
  - `shortcut_bindings` doc "Empty by default — fresh installs go through `storage::shortcut_bindings_sqlite::seed_defaults_if_empty()`" (`config/mod.rs:385-386`) is doubly stale: `default_bindings()` returns 2 entries, and `storage/shortcut_bindings_sqlite` **does not exist** (only `prompts_sqlite::seed_defaults_if_empty`).
  - `overlay.backend` legacy strings: `overlay_native/mod.rs:72-91` — `"webview"`/`"auto"` handled, anything else warns "Unknown overlay backend ... falling back to auto" (covers `native`/`subprocess`/`nspanel`). UI collapses to `webview`/`none` (`OverlayBackendSelector.tsx:34,74`: any stored value ≠ `"none"` shows as on).
- Hidden-from-UI fields confirmed: `vad.enabled` (default true, consumed at `audio/vad/mod.rs:104`) and `vad.threshold` (consumed at `:110,119`) have no registry entry; with default `vad.backend="none"` VAD is off regardless of `enabled`.
- Validation gaps confirmed (`validation.rs::validate_config`): no validation for `hotkey_hold_ms`, `min_recording_ms`, `paste_shortcuts`, `overlay.theme`, `overlay.backend`, `overlay.audio_boost`, `overlay.margin`, `vad.*`, `llm.*`, `retention_period`, `retention_limit`, `api_url_override` (client-side only, `SettingsPage.tsx`), `auto_submit_key`. `retention_period` is not even matched against the policy strings `history_sqlite.rs:105-124` understands — an arbitrary stored string falls to the match arm for unknown policies (harmless no-op, but silently "never").
- `VALID_OVERLAY_THEMES = ["default","winamp_classic","neon"]` (`consts.rs:262`) is dead: single grep hit, doesn't contain the actual default `metaballs3d`, not used by validation.

## 1. Field-by-field classification (AppConfig + registry)

Legend: **KEEP** (works, keep as-is) · **HIDE→ADV** (works but niche; move to Advanced) · **REMOVE-UI** (remove from UI, keep field for compat) · **REMOVE-FIELD** (remove field with migration) · **FIX** (fix mismatch, keep setting).

### Provider
| Field/entry | Runtime consumer (evidence) | Class | Notes |
|---|---|---|---|
| `active_provider` | `transcription/mod.rs:139`, `orchestrator/transcription/config.rs:8`, `commands/local_models.rs:210` | KEEP | Real router (`"local"` vs `!= "local"`). |
| `cloud_provider` | `pipeline.rs:33` (failed-audio label), `debug.rs:59` (log) | REMOVE-UI | Informational only; routing is `api_url_override` or default Groq. Removing the registry entry loses nothing functional; the failed-audio label degrades gracefully. KEEP the field for profile compat (`profile/mod.rs:114-115` maps it for old profiles). |
| `api_key` | `cloud.rs:42`, `orchestrator/transcription/config.rs:11`, `suggestions.rs:113` | KEEP | Also feeds the `llm.api_key` "main key" story — see FIX below. |
| `model` | `cloud.rs:43`, `commands/recording.rs:147` | KEEP | |
| `language` | `cloud.rs:44,47`, `orchestrator/transcription/client.rs:20` | KEEP | |
| `api_url_override` | `cloud.rs:50,68-73` (`with_url`), client-side validation `SettingsPage.tsx:22-40` | KEEP | Only unvalidated-at-backend string users hand-edit; consider moving URL-shape validation into `validate_config` (low risk: validate `Option` only when `Some`). |

### Recording
| Field | Consumer | Class | Notes |
|---|---|---|---|
| `hotkey` | `setup/state.rs:183-190`, `config/change_handler.rs:35,50` (rebind on save) | KEEP | Legacy single hotkey is what the OS listener actually uses (`post_process.rs:128-134` confirms the rdev listener fires binding id `"transcribe"`). |
| `hotkey_hold_ms` | `orchestrator/recording.rs:313` | KEEP | Unvalidated but harmless (u32); optionally validate `0..=5000`. |
| `min_recording_ms` | `orchestrator/recording.rs:778`, plugin `pipeline.rs:310` | KEEP | No UI — fine as an internal default. |
| `silence_timeout_ms` | `guard.rs:282,471,498` via `orchestrator/recording.rs:531` | KEEP | Validated. |
| `max_recording_ms` | `orchestrator/recording.rs:527`, `guard.rs:283,466` | KEEP | Validated. |
| `shortcut_bindings` | `commands/shortcut_bindings.rs:19,32,51` (CRUD), `post_process.rs:64` (hardcoded id `"transcribe"`) | KEEP (field) / FIX (plumbing) | Duplication with `hotkey` is real but deliberate (phase migration, `shortcut/binding/mod.rs:16-19`). Real risk: the widget saves the whole config via the command while `SettingsPage`'s in-memory copy still holds the old bindings; a subsequent Save (`useSettings.ts:120` `saveConfig(config)`) clobbers the edited binding. FIX = wire `onChange`/`markConfigSaved` or make `SettingsPage` reload after widget writes. Do not remove either representation until the listener consumes bindings directly. |
| `hotkey_mode` | `orchestrator/recording.rs:247,556` | KEEP | Not truly duplicated by `always_on_microphone` (different axis: activation vs stream warmth). |
| `always_on_microphone` | backend: **none**; frontend widget reads/writes it | REMOVE-UI (or FIX) | macOS is always-on regardless (`config/mod.rs:420-431`); Linux/Windows unimplemented. Showing a toggle whose only effect is cosmetic is misleading. Keep field; remove entry or move behind a clearly-labelled "not yet effective" Advanced entry. |
| `audio_device` | `orchestrator/recording.rs:353,356`, `change_handler.rs:88` | KEEP | Registry static options are overridden at runtime by `useAudioDevices` — inventory correct; no action beyond a code comment. |

### Output
| Field | Consumer | Class | Notes |
|---|---|---|---|
| `auto_type` | `orchestrator/transcription/output.rs:27` | KEEP | |
| `auto_enter` | **none** | REMOVE-FIELD | Superseded by `auto_submit_key` (`output.rs:51`, `output/auto_submit/mod.rs:20`). Migration: existing `auto_enter=true` rows in config.db are read at `config_sqlite.rs:195` and INI at `config_ini.rs:119-150`. Risk is low (feature never worked — zero consumers), but a considerate migration maps `auto_enter=true && auto_submit_key=off` → `auto_submit_key=enter` on load, then drops the field. At minimum: remove registry entry + TS binding now, field later. |
| `append_trailing_space` | `output.rs:24`, `output/mod.rs:18` | KEEP | |
| `translate_to_english` | `cloud.rs:49`, `client.rs:21` | KEEP | |
| `auto_submit_key` | `output.rs:51`, `auto_submit/mod.rs:20` | KEEP | This is the real one. |
| `audio_feedback` | `orchestrator/recording.rs:401,424,643,692,796`, `audio_feedback/mod.rs:57,69,73` | KEEP | |
| `typing_delay` | **none** (hardcoded 12 at `output/mod.rs:138`) | REMOVE-FIELD (or FIX) | Either remove UI entry + field, or actually wire `OutputHandler::new(config.typing_delay)` at `setup/state.rs:134` — currently the validated field does nothing. Wiring is the smaller, honest fix; removal is safe (validated-but-unused). |
| `notifications` | **none** | REMOVE-FIELD | No notification ever fires (`lib.rs:275` plugin registered but unused). Remove registry entry + field; stale `notifications=…` row in config.db is ignored on load (explicit-key reads). |
| `paste_shortcuts` | `output.rs:36` | KEEP | Linux-only effect but the code reads it on all platforms; validated nowhere. Optional: add `VALID_PASTE_SHORTCUTS` membership check (consts exist, unused). |

### Overlay
| Field | Consumer | Class | Notes |
|---|---|---|---|
| `overlay.enabled` | `setup/overlay.rs:7,18`, `recording.rs:485,806`, `overlay_manager.rs:80,93,118,143` | KEEP | |
| `overlay.position` | `overlay_manager.rs:64`, `commands/config.rs:39` | KEEP | Validated. |
| `overlay.size` | parsed `overlay_manager.rs:65` → `params.size` **never read** (`overlay_native/mod.rs:51-95`) | REMOVE-UI | Pure placebo. Keep field (it's validated, so persisted junk can't break parsing); delete registry entry. Later: remove field + `CreateOverlayParams.size` + `SizeConfig` methods. |
| `overlay.margin` | `overlay_manager.rs:83`, `commands/config.rs:40` | KEEP | Unvalidated (i32) — low risk. |
| `overlay.audio_boost` | `overlay_manager.rs:85` → `params.audio_boost` **never read**; `AudioRecorder::set_audio_boost` (`recorder.rs:130`) has no callers | REMOVE-UI | Same placebo pattern. Note recorder hardcodes boost `8000` (`recorder.rs:103`) while UI offers 400-2000 — even if wired, the option scale is wrong. Keep field, delete entry; later remove field + param + method. |
| `overlay.theme` | `setup/mod.rs:59,65`, `commands/overlay.rs:58`, `overlay_manager.rs:77,84,95,100` | KEEP | Dead constant `VALID_OVERLAY_THEMES` can be deleted independently. |
| `overlay.backend` | `overlay_native/mod.rs:51,74` via `params.backend` | KEEP (rename later) | Works (on/off). Legacy strings route to webview with a warning — safe compat, keep the fallback match. |
| `overlay.custom_x/y/w/h` | `commands/overlay.rs:334-335,375-401`, `overlay_manager.rs:66,75-76,98-99`, `overlay_resize.rs` | KEEP | Internal drag/resize state; correctly not in UI. |

### VAD
| Field | Consumer | Class | Notes |
|---|---|---|---|
| `vad.enabled` | `audio/vad/mod.rs:104` | KEEP (hidden) | No UI; with default `backend="none"` it's moot. Either surface it or treat `backend` as the sole toggle (requires touching `build_vad` — not worth it now). |
| `vad.backend` | `audio/vad/mod.rs:108`, `recording.rs:51` (silero model path) | KEEP | |
| `vad.threshold` | `audio/vad/mod.rs:110,119` | KEEP (hidden) | Fine as internal default. |
| `vad.onset_frames` / `hangover_frames` | `audio/vad/mod.rs:136-137` | KEEP | Niche; candidates to move to Advanced if VAD section shrinks. |
| `vad.prefill_frames` | `audio/vad/mod.rs:135` | FIX | Placeholder `"2"` → `"6"` (`settingsRegistry.ts:448` entry, en.json:218 says 6, default is 6 at `config/mod.rs:583`). One-line fix. |

### LLM
| Field | Consumer | Class | Notes |
|---|---|---|---|
| `llm.enabled` | `llm/provider/mod.rs:54`, `post_process.rs:126`, `tray/mod.rs:24,140` | KEEP | |
| `llm.provider` | `llm/provider/mod.rs:59`, `suggestions.rs:99`, `debug.rs:43` | KEEP | |
| `llm.api_url` | `llm/provider/mod.rs:60` | KEEP | Displayed via provider-select; note batch path hardcodes `GROQ_CHAT_URL` (`suggestions.rs:98`) — separate wart, not a settings cleanup item. |
| `llm.api_key` | `llm/provider/mod.rs:61` (only this field; `None` if empty) | FIX | Placeholder promises main-key fallback that the interactive path doesn't implement (fallback only in `suggestions.rs:107-119`). FIX = implement fallback in `build_llm_provider` (take `&AppConfig`, use `llm.api_key` else `api_key`) or fix the placeholder. Implementing the fallback matches user expectation and is low risk. |
| `llm.model` | `llm/provider/mod.rs:62`, `debug.rs:44` | KEEP | |
| `llm.prompt` | `post_process.rs:136,518` (fallback when no active prompts.db template) | KEEP (hidden) | Legacy fallback is load-bearing for users who never opened the prompt manager. Never surface an editor; the registry `llm.prompts` description already documents precedence. |
| `llm.prompts` (registry) | prompts.db commands (`commands/*`, `prompts_sqlite`) | KEEP | Not a config field — correct in inventory. |

### History
| Field | Consumer | Class | Notes |
|---|---|---|---|
| `retention_period` | `setup/mod.rs:101,107` → `history_sqlite.rs:105-124` | KEEP | Unvalidated against the 5 policy strings; unknown values silently no-op ("never"). Optional: add choice validation. |
| `retention_limit` | `setup/mod.rs:102,107` | KEEP | Unvalidated (u32). |
| `history_enabled` | `output.rs:60` (gates `save_to_history`) | KEEP (hidden) | Real consumer; fine without UI. |
| `history_days` | **none** (validation only, `validation.rs:130`) | REMOVE-FIELD | Superseded by retention policy. Safe: nothing reads it; remove from `validate_config`, TS type, persistence in the same commit so stale db rows are simply ignored. |

### Advanced
| Field | Consumer | Class | Notes |
|---|---|---|---|
| `text_processing` | **none** (`post_process.rs:119` unconditional) | REMOVE-FIELD | The toggle lies ("Apply dictionary replacements" — always applied). Options: (a) remove UI entry + field, or (b) wire it (`if config.text_processing { apply_dictionary }`) — but (b) silently disables dictionary for existing users who toggled it off expecting nothing; (a) is safer. `profile/mod.rs` already excludes it. |
| `debug` | `pipeline.rs:82,87,135,170` etc. | KEEP | |
| `backend` | **none** (`output/mod.rs:82` env-based) | REMOVE-FIELD | Display-server choice does nothing. Validated-then-ignored. Remove entry + field + `VALID_BACKENDS` + INI reads (`config_ini.rs:126-127,156-157`) together. |
| `crash_diagnostics_status`, `export_diagnostics`, `check_for_update`, `profile_share` | commands, no config field | KEEP | |

### Not in UI (confirmed correctly absent)
`min_recording_ms`, `first_run_completed`, `vad.enabled`, `vad.threshold`, `overlay.custom_*`, `llm.api_url`, `llm.model` (via provider-select), `llm.prompt`, `dictionary.*` (Dictionary page: `learning_mode` consumed `post_process.rs:236-244`, `learning_threshold` `post_process.rs:245`) — all verified, no action.

## 2. Validation coverage summary (re-verified)

Validated in `validate_config`: `language`, `backend`, `dictionary.learning_mode`, `overlay.position`, `overlay.size`, `typing_delay` ≤1000, `history_days` 1..=365, `dictionary.learning_threshold` 1..=100, `silence_timeout_ms` (0 | 5000..=300000), `max_recording_ms` (0 | 10000..=780000), `hotkey` (`is_valid_hotkey`).
Not validated (accepted as-is by config load): `hotkey_hold_ms`, `min_recording_ms`, `paste_shortcuts`, `overlay.theme`, `overlay.backend`, `overlay.margin`, `overlay.audio_boost`, all `vad.*`, all `llm.*`, `retention_period`, `retention_limit`, `auto_submit_key`, `api_url_override` (client-only). Unknown keys in config.db are ignored (explicit-key reads at `config_sqlite.rs:82-94`), so REMOVAL of fields cannot break loading of old dbs — the main migration risk is elsewhere (below).

## 3. Prioritized SAFE cleanup plan

| P | Item | Action | Migration risk |
|---|---|---|---|
| P0 | `vad.prefill_frames` placeholder 2→6 | FIX-MISMATCH | None. |
| P0 | `llm.api_key` main-key fallback or placeholder fix | FIX-MISMATCH (prefer implement fallback in `build_llm_provider`) | Behavior change: users with only a main key suddenly get working LLM — desirable; note in changelog. |
| P0 | `shortcut_bindings` stale-save clobber | FIX plumbing (widget → `onChange`/`markConfigSaved` or post-write reload) | None if done before any UI removal. |
| P1 | `overlay.size`, `overlay.audio_boost`, `cloud_provider`, `always_on_microphone` registry entries | REMOVE-FROM-UI-KEEP-COMPAT (delete entries + i18n strings; keep fields) | None: fields stay validated/persisted; old dbs/profiles unaffected. |
| P1 | `text_processing` entry, `backend` entry, `typing_delay` entry, `notifications` entry, `auto_enter` entry | REMOVE-FROM-UI first (ship), REMOVE-FIELD later | Field removal: stale rows ignored on load. INI legacy import (`config_ini.rs:119-127,149-157,246`) references these fields — must be edited in the same commit (drops INI migration of those keys; acceptable, they were inert). Profile export unaffected (already excluded, `profile/mod.rs:105-134`). specta TS bindings regenerate — update `src/bindings.ts` consumers and `useSettings` defaults. |
| P2 | `history_days`, `auto_enter`, `notifications`, `backend`, `text_processing`, `dictionary.path` Rust fields | REMOVE-FIELD-WITH-MIGRATION (after P1 soak) | Only compile-level risk: INI import lines, `config_ini.rs` tests, `validation.rs` entries for `history_days`/`backend`. Consider one-time `auto_enter=true → auto_submit_key=enter` map on load for kindness; everything else can be dropped silently because the feature never functioned. |
| P2 | Dead code: `VALID_OVERLAY_THEMES`, `VALID_PASTE_SHORTCUTS` (unused), `CreateOverlayParams.size`/`audio_boost`, `SizeConfig` methods, `AudioRecorder::set_audio_boost` | REMOVE | None; `overlay.size`/`audio_boost` fields remain but become pure legacy data. |
| P3 | Optional validation additions: `retention_period` ∈ policy set, `paste_shortcuts` ∈ `VALID_PASTE_SHORTCUTS`, `api_url_override` URL-shape | FIX | Low; only rejects previously-tolerated junk. |
| P3 | `hotkey`/`shortcut_bindings` unification | DEFER | Needs listener to consume bindings directly (`post_process.rs:128-134` TODO). Do not remove `hotkey` until then. |

## 4. What the inventory got wrong or left imprecise (corrections)

1. §6.7 says `storage::shortcut_bindings_sqlite` "does not exist in the tree (only `prompts_sqlite::seed_defaults_if_empty` exists)" — confirmed; additionally `crates/tauri-plugin-voxis/src/profile_source.rs:695` calls the prompts one, so the stale doc comment is the only remaining reference.
2. §4.1 `always_on_microphone` grep counts: frontend consumer is the custom widget itself (`AlwaysOnMicrophone.tsx` reads/writes the flag), so the field is not entirely unconsumed — it's unconsumed *by the backend*, which is the part that matters. Inventory wording is fine but should say "no backend consumer" everywhere for consistency.
3. §6.16: `typing_delay`'s hardcoded default is `12` both in `output/mod.rs:138` (`Self::new(12)`) and coincidentally equals `DEFAULT_TYPING_DELAY` — so removing the field with migration cannot change behavior (current behavior is always 12 ms regardless of stored value). Worth stating explicitly: removal is behavior-neutral *even for users who changed the setting*, because the value was never read.
4. §6.5 `backend`: also carried through legacy INI import (`config_ini.rs:126-127,156-157`) — any field removal must include those lines, which the inventory doesn't mention in its migration-risk notes.
5. §6.20 claims `retention_period` unvalidated — confirmed, and sharpened: an invalid stored policy string doesn't error; `cleanup_by_retention`'s match silently does nothing for unknown values, i.e. unknown ⇒ "never" semantics.
6. §1.3 `paste_shortcuts` description says "Linux only" — the code path (`copy_and_paste_with_shortcuts`, `output.rs:36`) runs on all platforms; whether non-Linux platforms branch on shortcuts inside the output module wasn't audited within budget, so the "Linux only" claim is UI-level truth, not verified at the call site.
7. Minor: registry `backend` entry (line 549) indeed has no description while `en.json` carries unused `settings.backendDesc` — inventory correct; add to the dead-i18n list along with `VALID_OVERLAY_THEMES`.

## 5. Residual risks / not audited

- Non-Linux behavior of `copy_and_paste_with_shortcuts` (item 4.6 above).
- Whether any third-party tooling (docs, E2E tests in `e2e/`, harness) references the removed registry keys — registry removal will break `data-testid`s used by Playwright specs (`auto-submit-select` etc. were noted; testid sweep not done here).
- `config_ini.rs` fixtures/tests would need updating in every field-removal commit (compile errors will surface them; low risk of silent breakage).
- Profile golden file `storage/data_gate_golden.json` may pin field sets; not inspected within budget.
