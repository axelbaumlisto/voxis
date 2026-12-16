# Settings Inventory — Voxis

Factual inventory of the Settings page as implemented on this checkout.

Primary sources parsed:
- `src/lib/settingsRegistry.ts` (registry entries, gating predicates, section order)
- `src/lib/constants.ts` (select options / hotkey options)
- `src/i18n/locales/en.json`, `src/i18n/locales/ru.json` (`settings.*`)
- `crates/voxis-core/src/config/mod.rs` (`AppConfig` + nested structs + serde/defaults)
- `crates/voxis-core/src/config/consts.rs` (`DEFAULT_*`, `VALID_*`, URLs)
- `crates/voxis-core/src/config/validation.rs`
- `crates/voxis-core/src/output_types.rs`, `crates/voxis-core/src/audio_feedback_types.rs`, `crates/voxis-core/src/shortcut/binding/mod.rs`
- `src/pages/SettingsPage.tsx`, `src/pages/settingsRenderers.tsx`, `src/components/settings/*`
- `src-tauri/src/**` and `crates/**` for runtime consumers

Conventions:
- **Description (EN)** is the string actually rendered: `descriptionKey` resolved through `en.json` when present, otherwise the raw registry `description`. Where the raw registry description differs from `en.json`, the difference is called out in a note below the table.
- **Options** lists `value — EN label / RU label`. Options with a `labelKey` use `settings.options.*` from both locale files; options without `labelKey` render their literal English `label` in both locales.
- **Default** comes from `AppConfig::default()` / nested `Default` impls; serde defaults are listed separately in §2.
- **Grep counts** for §4: word-boundary matches in `src-tauri/src`, `crates`, `src`, excluding `crates/voxis-core/src/config/mod.rs`, `src/bindings.ts`, test files (`tests.rs`, `test.rs`, `*.test.*`, `__tests__/`, `tests/`, `src/test/`), and `crates/voxis-core/src/config/validation.rs` is included. Top-level fields are counted by bare field name; nested fields are counted with the qualified `section.field` pattern (bare names such as `enabled`, `path`, `theme` are dominated by unrelated identifiers). Counts include persistence code (`storage/config_sqlite.rs`, `storage/config_ini.rs`) and profile sync (`profile/mod.rs`); the "Consumed at / status" column identifies actual runtime reads.
- Section order from `getSections()` is: **Provider, Recording, Output, Overlay, VAD, LLM, History, Advanced** (8 sections, 47 registry entries).

---

## 1. Settings Registry by Section

Total: 47 entries. All are rendered in registry order inside `.settings-grid` (CSS grid, `repeat(auto-fill, minmax(320px, 1fr))`).

### 1.1 Provider (6 entries)

| key | label (labelKey) | type | default | options | description (EN) | enabled / gating |
|---|---|---|---|---|---|---|
| `active_provider` | Transcription source (`settings.transcriptionSource`) | custom (`local-models-panel`) | `"groq"` (`DEFAULT_PROVIDER`) | Buttons: `Cloud` (writes `"groq"`), `Local (on-device)` (writes `"local"`) — `settings.localModels.cloud` / `settings.localModels.local`: EN `Cloud` / `Local (on-device)`, RU `Облако` / `Локально (на устройстве)` | Choose cloud transcription (Groq/OpenAI-compatible API) or an on-device model that runs inside Voxis without sending audio anywhere. | Always visible. Custom widget owns mode, model list, import form, install/select/verify/delete. |
| `cloud_provider` | Provider (`settings.provider`) | select | `"groq"` (`DEFAULT_PROVIDER`) | `groq` — Groq; `openai` — OpenAI (literal labels, no i18n keys) | An informational label only. Transcription routing follows the Custom Endpoint URL field below when it is set; otherwise the default Groq endpoint is always used, regardless of this selection. | `visibleWhen: cloudOnly` (`active_provider !== "local"`) |
| `api_key` | API Key (`settings.apiKey`) | password | `""` | — | — (placeholder `Enter API key`) | `visibleWhen: cloudOnly` |
| `model` | Model (`settings.model`) | select | `"whisper-large-v3"` (`DEFAULT_MODEL`) | `whisper-large-v3` — whisper-large-v3; `whisper-large-v3-turbo` — whisper-large-v3-turbo (literal labels) | — | `visibleWhen: cloudOnly` |
| `language` | Language (`settings.language`) | select | `"auto"` (`DEFAULT_AUTO`) | `auto` Auto-detect / Автоопределение; `ru` Russian / Русский; `en` English / Английский; `de` German / Немецкий; `fr` French / Французский; `es` Spanish / Испанский; `zh` Chinese / Китайский; `ja` Japanese / Японский; `ko` Korean / Корейский; `pt` Portuguese / Португальский; `it` Italian / Итальянский; `nl` Dutch / Нидерландский; `pl` Polish / Польский; `uk` Ukrainian / Украинский | — | `getOptions: getLanguageOptions` — when local active and an installed active model exists, filters to `auto` + model's advertised languages. `disabledWhen: isLocalActive && !activeLocalModel`; disabled note `settings.localGating.localModelMissing` = "Select an installed local model to use this setting." |
| `api_url_override` | Custom Endpoint URL (Advanced) (`settings.apiUrlOverride`) | input | `null` (`Option<String>`, serde `None`) | — | Point transcription at any OpenAI-compatible endpoint, such as a self-hosted transcription server. Leave blank to use the default Groq endpoint. See the self-hosted transcription setup docs for details. | `visibleWhen: cloudOnly`. SettingsPage adds validation (`isApiUrlOverrideValid`: empty or `http://`/`https://` URL; Save disabled when invalid), error text `settings.apiUrlOverrideInvalid`, and a "Use Local Server (Self-Hosted)" button setting `http://localhost:8000/v1/audio/transcriptions`. |

Provider notes:
- `cloud_provider` registry description vs route: `src-tauri/src/orchestrator/transcription/pipeline.rs:27-34` uses `config.cloud_provider` only as the failed-audio label (`failed_provider_label`); `crates/voxis-core/src/transcription/cloud.rs:39-52` builds the cloud provider from `api_key`, `model`, `language`, `translate_to_english`, and `api_url_override` only. `settings.cloudProviderDesc` is identical in EN and RU.
- `active_provider` default is `"groq"` (`DEFAULT_PROVIDER`, not `"cloud"`). Cloud detection everywhere is `!= "local"` or `== "local"`.
- LocalModelsPanel renders model cards regardless of Cloud/Local mode. Card states: `not_installed` (Download), `downloading` (progress bar + Cancel), `installed` (Select unless active, Verify, Delete; "Verified ✓" when `verified`), `broken` (reason + Delete), `update_available` ("Update available" badge + Update button).

### 1.2 Recording (8 entries)

| key | label (labelKey) | type | default | options | description (EN) | enabled / gating |
|---|---|---|---|---|---|---|
| `hotkey` | Hotkey (`settings.hotkey`) | select | `"ctrl_r"` (`DEFAULT_HOTKEY`) | `getOptions: getHotkeyOptions` (platform-filtered): `ctrl_r` Right Ctrl (mac: Right ⌃), `ctrl_l` Left Ctrl (mac: Left ⌃), `alt_r` Right Alt (mac: Right ⌥), `alt_l` Left Alt (mac: Left ⌥), `super_r` Right Cmd / Right Win, `super_l` Left Cmd / Left Win, `f12`, `f11`, `f10`, `f9`, `f8` (literal labels, no i18n keys). | — | Always visible; validated by `is_valid_hotkey` in `validation.rs`. In non-Tauri/Vite environment platform falls back to `linux`. |
| `hotkey_hold_ms` | Hold Threshold (ms) (`settings.hotkeyHoldMs`) | input | `300` (`DEFAULT_HOTKEY_HOLD_MS`) | — | Minimum hold time before recording starts. Short presses are treated as key combinations (e.g. AltGr+R). | placeholder `300`; not validated in `validate_config` (`guard.rs:392` notes it is intentionally unvalidated). |
| `silence_timeout_ms` | Silence auto-stop (ms) (`settings.silenceTimeoutMs`) | input | `60000` (`DEFAULT_SILENCE_TIMEOUT_MS`) | — | Stop recording automatically after this much continuous silence. Detection uses a 10 s rolling window (stop ≈ N + 10 s); brief isolated words do not reset it. 5000-300000; 0 = off. | placeholder `60000`; validated `0` or `5000..=300000` (`validate_zero_or_range`). |
| `max_recording_ms` | Max recording length (ms) (`settings.maxRecordingMs`) | input | `600000` (`DEFAULT_MAX_RECORDING_MS`) | — | Hard cap on a single recording. 10000-780000 (~13 min, the transcription API limit); 0 = off (recording still stops at ~13 min, the transcription limit — the raw audio buffer keeps a separate, larger safety backstop). | placeholder `600000`; validated `0` or `10000..=780000` (`MAX_RECORDING_MS_CEILING`). |
| `shortcut_bindings` | Shortcut bindings (`settings.shortcutBindings`) | custom (`shortcut-binding-list`) | `default_bindings()`: 2 entries — `transcribe` (`alt_r`), `transcribe_post_process` (`ctrl+alt_r`) | Table of bindings: editable free-text "Combo" input per row + "Reset" button (calls `update_shortcut_binding` / `reset_shortcut_binding`). | Map keys to different actions (raw transcribe / transcribe + LLM post-process). The legacy single Hotkey above stays for back-compat. | Always visible. Custom component takes no props; reads/writes via `src/bindings.ts` commands directly. |
| `hotkey_mode` | Activation mode (`settings.hotkeyMode`) | select | `"hold"` | `hold` — Hold (legacy) / Удержание (как раньше); `toggle` — Toggle (tap to start/stop) / Переключение (нажать для старта/стопа) | Hold: record while the key is held (legacy). Toggle: tap to start, tap again to stop — friendlier for long dictation. | Always visible. |
| `always_on_microphone` | Always-on microphone (`settings.alwaysOnMicrophone`) | custom (`always-on-microphone`) | `false` | Checkbox (hardcoded label `Keep microphone capture warm between recordings`) | Keep the audio capture stream alive between recordings to remove the cold-start delay on the first sample of each take. | Always visible. On macOS when enabled shows privacy/battery note (`settings.alwaysOnMicrophonePrivacy*`); on other platforms always shows grey "not yet honoured on this platform" note (`settings.alwaysOnMicrophoneUnsupported`). |
| `audio_device` | Audio Device (`settings.audioDevice`) | select | `"default"` (`DEFAULT_AUDIO_DEVICE`) | Registry static options only: `default` — Default / По умолчанию (`settings.options.audioDeviceDefault`). At runtime `SettingsPage.tsx` overrides with `useAudioDevices` options: always starts with `{label: "Default", value: "default"}`, then one entry per non-default device returned by `list_audio_devices`, plus current device marked `"(current)"` if missing. | — | Always visible. Shows error `settings.audioDevicesUnavailable` if listing fails. |

### 1.3 Output (9 entries)

| key | label (labelKey) | type | default | options | description (EN) | enabled / gating |
|---|---|---|---|---|---|---|
| `auto_type` | Auto-type (`settings.autoType`) | switch | `true` | — | Automatically type transcribed text | Always visible. |
| `auto_enter` | Auto-enter (`settings.autoEnter`) | switch | `false` | — | Press Enter after typing | Always visible. |
| `append_trailing_space` | Append trailing space (`settings.appendTrailingSpace`) | switch | `false` | — | Add a single space after each dictation so consecutive recordings don't merge. No-op if the text already ends in whitespace. | Always visible. |
| `translate_to_english` | Translate to English (`settings.translateToEnglish`) | switch | `false` | — | Ask Whisper to translate the audio to English instead of transcribing in the source language (Groq / OpenAI task=translate). | `disabledWhen: isLocalActive && !(activeLocalModel?.capabilities.translate ?? false)`. Disabled note: `settings.localGating.translateUnsupported` ("Translate to English is not supported by the active local model.") when a local model exists, else `settings.localGating.localModelMissing`. |
| `auto_submit_key` | Auto-submit after typing (`settings.autoSubmitKey`) | custom (`auto-submit-select`) | `"off"` (`AutoSubmitKey::Off`) | Native `<select data-testid="auto-submit-select">`: `off` — Off (don't submit); `enter` — Enter; `cmd_enter` — Cmd+Enter (macOS) / Super+Enter (other); `shift_enter` — Shift+Enter. Labels hardcoded in component (not in locale files). | Press Enter (or Cmd/Super/Shift + Enter) after the transcription is typed so chat clients send the message without you touching the keyboard. | Always visible. |
| `audio_feedback` | Audio feedback (`settings.audioFeedback`) | custom (`audio-feedback`) | `{ enabled: false, volume: 0.6 }` (`AudioFeedbackSettings::default()`) | Checkbox "Enable beeps" (`settings.audioFeedbackEnable`: EN `Enable beeps` / RU `Включить сигналы`); range slider min 0 max 1 step 0.05 showing `N%`, label `settings.audioFeedbackVolume` (EN `Volume` / RU `Громкость`); slider disabled while `enabled` is false. | Short beeps on recording start, stop, and failure so you know the hotkey registered without looking at the overlay. | Always visible. |
| `typing_delay` | Typing Delay (ms) (`settings.typingDelay`) | input | `12` (`DEFAULT_TYPING_DELAY`) | — | — (placeholder `12`) | Always visible; validated `<= 1000` (`validate_max`). |
| `notifications` | Notifications (`settings.notifications`) | switch | `true` | — | Show desktop notifications | Always visible. |
| `paste_shortcuts` | Paste Shortcuts (`settings.pasteShortcuts`) | custom (`paste-shortcut-checkboxes`) | `"ctrl_shift_v"` (`DEFAULT_PASTE_SHORTCUTS`) | Checkboxes from `PASTE_SHORTCUT_OPTIONS` (literal labels): `ctrl_shift_v` Ctrl+Shift+V, `ctrl_v` Ctrl+V, `shift_insert` Shift+Insert. Config value is a comma-separated string; unchecking all writes `ctrl_shift_v`. | Keyboard shortcuts for paste (Linux only) | Always visible. |

### 1.4 Overlay (7 entries)

| key | label (labelKey) | type | default | options | description (EN) | enabled / gating |
|---|---|---|---|---|---|---|
| `overlay.enabled` | Enabled (`settings.overlayEnabled`) | switch | `true` | — | Show recording overlay | Always visible. |
| `overlay.position` | Position (`settings.overlayPosition`) | select | `"bottom_center"` (`DEFAULT_OVERLAY_POSITION`) | `bottom_left` Bottom Left / Снизу слева; `bottom_right` Bottom Right / Снизу справа; `bottom_center` Bottom Center / Снизу по центру; `top_left` Top Left / Сверху слева; `top_right` Top Right / Сверху справа; `top_center` Top Center / Сверху по центру; `center` Center / По центру; `left_center` Left Center / Слева по центру; `right_center` Right Center / Справа по центру | — | Always visible; validated against `VALID_OVERLAY_POSITIONS`. Changing position or margin clears `custom_x/custom_y` in `save_config`. |
| `overlay.size` | Size (`settings.overlaySize`) | select | `"medium"` (`DEFAULT_OVERLAY_SIZE`) | `small` Small / Маленький; `medium` Medium / Средний; `large` Large / Большой | — | Always visible; validated against `VALID_OVERLAY_SIZES`. |
| `overlay.margin` | Margin (px) (`settings.overlayMargin`) | input | `30` (`DEFAULT_OVERLAY_MARGIN`) | — | — (placeholder `30`) | Always visible. |
| `overlay.audio_boost` | Audio Sensitivity (`settings.audioSensitivity`) | select | `800.0` (`DEFAULT_AUDIO_BOOST`, f32) | `400` Low (400) / Низкая (400); `800` Medium (800) / Средняя (800); `1200` High (1200) / Высокая (1200); `1600` Very High (1600) / Очень высокая (1600); `2000` Maximum (2000) / Максимальная (2000) | Waveform sensitivity (higher = more responsive for quiet mics) | Always visible. Select values are strings in constants, converted to number by `convertToTypedValue`. |
| `overlay.theme` | Theme (`settings.theme`) | custom (`theme-select`) | `"metaballs3d"` (`DEFAULT_OVERLAY_THEME`) | Runtime list from `get_visualization_themes` (builtin theme folders + user themes; `useVisualizationThemes` falls back to `Default` if empty, and prefixes `${selectedTheme} (missing)` if current value absent). Buttons: Preview (`preview_visualization_theme`), Reload + Preview, Export to edit (`export_builtin_theme`). | Visualization preset (built-in and custom themes) | Always visible. `constants.ts OVERLAY_THEME_OPTIONS` (`default`, `winamp_classic`, `neon`) is not used by this widget. |
| `overlay.backend` | Overlay (`settings.overlayBackend`; raw label `Backend`) | custom (`overlay-backend-select`) | `"webview"` | Boolean switch: checked ↔ `"webview"`, unchecked ↔ `"none"`. Any stored value other than `"none"` is shown as on; toggling off writes `"none"`, on writes `"webview"`. Shows "Requires restart to take effect." after change. | Show the on-screen indicator (the animated pill) while recording (rendered EN; registry raw fallback: `Overlay rendering backend (advanced)`) | Always visible. |

### 1.5 VAD (4 entries)

| key | label (labelKey) | type | default | options | description (EN) | enabled / gating |
|---|---|---|---|---|---|---|
| `vad.backend` | Voice Activity Detection (`settings.vadBackend`) | select | `"none"` | `none` Off (no filtering) / Выключено (без фильтрации); `threshold` Threshold (simple RMS) / Порог (простой RMS); `silero` Silero (ML model) / Silero (модель ML) | Filter silence from recordings before transcription | Always visible. Runtime requires `vad.enabled == true` AND backend != `"none"` (`audio/vad/mod.rs:104-108`). `vad.enabled` (default true) has no UI control. |
| `vad.onset_frames` | Onset (frames) (`settings.vadOnsetFrames`) | input | `3` | — | Consecutive voice frames required to trigger speech start (default: 3) | placeholder `3` |
| `vad.hangover_frames` | Hangover (frames) (`settings.vadHangoverFrames`) | input | `5` | — | Silence frames tolerated before ending speech (default: 5) | placeholder `5` |
| `vad.prefill_frames` | Prefill (frames) (`settings.vadPrefillFrames`) | input | `6` (`DEFAULT_VAD_PREFILL_FRAMES` in `config/mod.rs`) | — | Past frames included when speech starts (default: 6) | placeholder `2` (mismatch with default/description — factual) |

VAD notes:
- `vad.enabled` (default `true`) and `vad.threshold` (default `0.5`) exist in `VadConfig` and are consumed by `build_vad` (`audio/vad/mod.rs:104,110,119`) but are **not present in the registry**.
- `vad.backend` default is `"none"`; with default config `vad.enabled=true` but `build_vad` still returns `None` because backend is `"none"`.

### 1.6 LLM (4 entries)

| key | label (labelKey) | type | default | options | description (EN) | enabled / gating |
|---|---|---|---|---|---|---|
| `llm.enabled` | Enable LLM (`settings.enableLlm`) | switch | `false` | — | Use LLM for grammar correction | Always visible. |
| `llm.provider` | LLM Provider (`settings.llmProvider`) | custom (`provider-select`) | `llm.provider = "groq"` | Custom widget renders: provider dropdown from `get_llm_providers` (builtin + custom providers), model dropdown from selected provider's models, readonly API URL input, Add/Edit/Remove provider actions. Selecting provider/model calls `onProviderChange` which writes `llm.provider`, `llm.api_url`, `llm.model`. | Select LLM provider and model | Always visible. |
| `llm.api_key` | LLM API Key (`settings.llmApiKey`) | password | `""` | — | — (placeholder `Leave empty to use main API key`) | Always visible. |
| `llm.prompts` | Prompt templates (`settings.llmPrompts`) | custom (`llm-prompt-manager`) | — (no AppConfig field; stored in `prompts.db`) | Active prompt `<select>` from `list_llm_prompts` (plus "No active prompt" option), per-prompt name + prompt textarea rows, delete buttons, "New prompt" create button. Persists via prompts commands (`list_llm_prompts`, `get_active_llm_prompt_id`, `set_active_llm_prompt_id`, `create_llm_prompt`, `update_llm_prompt`, `delete_llm_prompt`). | Multiple named prompts for the LLM post-processor. The selected template wins; if none is selected the legacy llm.prompt string is used (back-compat). | Always visible. |

LLM notes:
- `llm.api_url`, `llm.model` have no separate registry entries; they are displayed/edited through the `provider-select` custom widget. `llm.prompt` (legacy string) has no registry entry or editor.
- `llm.api_key` placeholder says "Leave empty to use main API key", but `build_llm_provider` (`crates/voxis-core/src/llm/provider/mod.rs:52-65`) only uses `config.llm.api_key` (availability requires non-empty). The fallback to top-level `api_key` exists only in batch suggestion processing (`commands/suggestions.rs:107-119`).

### 1.7 History (2 entries)

| key | label (labelKey) | type | default | options | description (EN) | enabled / gating |
|---|---|---|---|---|---|---|
| `retention_period` | History retention (`settings.retentionPeriod`) | select | `"never"` | `never` Never (keep everything) / Никогда (хранить всё); `preserve_limit` Only the N most recent / Только N последних; `days_3` 3 days / 3 дня; `weeks_2` 2 weeks / 2 недели; `months_3` 3 months / 3 месяца | Auto-delete old transcription history. 'Never' keeps everything; 'preserve_limit' keeps only the N most recent (see Recent Limit below). | Always visible. Applied once at app startup (`setup/mod.rs:95-115`). |
| `retention_limit` | Recent limit (preserve_limit policy) (`settings.retentionLimit`) | input | `100` | — | How many recent entries to keep when 'History retention' is set to 'Only the N most recent'. | placeholder `100` |

### 1.8 Advanced (7 entries)

| key | label (labelKey) | type | default | options | description (EN) | enabled / gating |
|---|---|---|---|---|---|---|
| `text_processing` | Text Processing (`settings.textProcessing`) | switch | `true` | — | Apply dictionary replacements | Always visible. |
| `debug` | Debug Mode (`settings.debug`) | switch | `false` | — | Enable debug logging | Always visible. |
| `backend` | Display Backend (`settings.backend`) | select | `"auto"` | `auto` Auto / Авто; `x11` X11 / X11; `wayland` Wayland / Wayland; `darwin` macOS / macOS; `windows` Windows / Windows | — (registry has no description; `settings.backendDesc` exists in locales but is not referenced by the registry) | Always visible; validated against `VALID_BACKENDS`. |
| `crash_diagnostics_status` | Crash Diagnostics (`settings.crashDiagnostics`) | custom (`crash-diagnostics-status`) | — (no AppConfig field) | Renders only when `get_crash_diagnostics` returns a non-null `settings_notice`; otherwise returns `null` (field absent from the section). | Shows local crash evidence when the previous run ended uncleanly or crash capture is unavailable. | Always visible in registry; runtime-conditional render inside component. |
| `export_diagnostics` | Export Diagnostics (`settings.exportDiagnostics`) | custom (`export-diagnostics`) | — (no AppConfig field) | Button "Export Diagnostics" (hardcoded label; busy shows "Exporting…") invoking `export_diagnostics`; displays returned path or error. | Copy logs and debug files plus a redacted config summary into a local folder for troubleshooting. Nothing is sent anywhere; API keys and secrets are never included. | Always visible. |
| `check_for_update` | Check for Updates (`settings.checkForUpdate`) | custom (`check-for-update`) | — (no AppConfig field) | Button "Check for Updates" / "Checking…" invoking `check_for_update`; on result shows up-to-date or update-available + release link; errors shown inline. | Check GitHub for a newer Voxis release. Runs only when you click — no automatic background checks. | Always visible. |
| `profile_share` | Share profile to device (`settings.profileShare`) | custom (`profile-share`) | — (no AppConfig field) | Interface `<select>` from `list_share_interfaces`, Start/Stop (`start_profile_share`/`stop_profile_share`), QR/code display for active session, encrypted export path + passphrase inputs + "Export profile file…" (`export_profile_file`). | Send your provider/model/guard/LLM/dictionary settings to another device via QR code (LAN) or an encrypted file. API keys travel encrypted; nothing is ever sent unencrypted or to a third-party service. | Always visible. |

---

## 2. Rust Config Schema, Defaults, and Constants

### 2.1 `AppConfig` fields (`crates/voxis-core/src/config/mod.rs`)

| field | type | serde default attribute / fn | default value | source |
|---|---|---|---|---|
| `api_key` | `String` | `#[serde(default)]` | `""` | `String::default()` |
| `model` | `String` | `default_model` | `"whisper-large-v3"` | `DEFAULT_MODEL` (`consts.rs:104`) |
| `language` | `String` | `default_language` | `"auto"` | `DEFAULT_AUTO` (`consts.rs:238`) |
| `hotkey` | `String` | `default_hotkey` | `"ctrl_r"` | `DEFAULT_HOTKEY` (`consts.rs:120`) |
| `hotkey_hold_ms` | `u32` | `default_hotkey_hold_ms` | `300` | `DEFAULT_HOTKEY_HOLD_MS` (`consts.rs:127`) |
| `min_recording_ms` | `u32` | `default_min_recording_ms` | `300` | `DEFAULT_MIN_RECORDING_MS` (`consts.rs:133`) |
| `silence_timeout_ms` | `u32` | `default_silence_timeout_ms` | `60_000` | `DEFAULT_SILENCE_TIMEOUT_MS` (`consts.rs:139`) |
| `max_recording_ms` | `u32` | `default_max_recording_ms` | `600_000` | `DEFAULT_MAX_RECORDING_MS` (`consts.rs:146`) |
| `auto_type` | `bool` | `default_true` | `true` | fn literal |
| `auto_enter` | `bool` | `#[serde(default)]` | `false` | bool default |
| `typing_delay` | `u32` | `default_typing_delay` | `12` | `DEFAULT_TYPING_DELAY` (`consts.rs:211`) |
| `notifications` | `bool` | `default_true` | `true` | fn literal |
| `backend` | `String` | `default_backend` | `"auto"` | `DEFAULT_AUTO` (`consts.rs:238`) |
| `debug` | `bool` | `#[serde(default)]` | `false` | bool default |
| `audio_device` | `String` | `default_audio_device` | `"default"` | `DEFAULT_AUDIO_DEVICE` (`consts.rs:214`) |
| `history_enabled` | `bool` | `default_true` | `true` | fn literal |
| `history_days` | `u32` | `default_history_days` | `30` | `DEFAULT_HISTORY_DAYS` (`consts.rs:217`) |
| `active_provider` | `String` | `default_provider` | `"groq"` | `DEFAULT_PROVIDER` (`consts.rs:220`) |
| `cloud_provider` | `String` | `default_provider` | `"groq"` | `DEFAULT_PROVIDER` (`consts.rs:220`) |
| `local_backend` | `String` | `default_local_backend` | `"gigaam-v4-rnnt-int8"` | `DEFAULT_LOCAL_BACKEND` (`consts.rs:226`) |
| `text_processing` | `bool` | `default_true` | `true` | fn literal |
| `append_trailing_space` | `bool` | `#[serde(default)]` | `false` | bool default |
| `translate_to_english` | `bool` | `#[serde(default)]` | `false` | bool default |
| `auto_submit_key` | `AutoSubmitKey` | `#[serde(default)]` | `AutoSubmitKey::Off` | enum `#[default] Off`; serde `snake_case` (`off`, `enter`, `cmd_enter`, `shift_enter`) |
| `audio_feedback` | `AudioFeedbackSettings` | `#[serde(default)]` | `{ enabled: false, volume: 0.6 }` | `AudioFeedbackSettings::default()` (`audio_feedback_types.rs`) |
| `shortcut_bindings` | `Vec<ShortcutBinding>` | `default = "crate::shortcut::binding::default_bindings"` | 2 entries: `transcribe` (`alt_r`, action `Transcribe`), `transcribe_post_process` (`ctrl+alt_r`, action `TranscribePostProcess { prompt_id: None }`) | `shortcut/binding/mod.rs`; note source doc says "Empty by default" (stale — actual default is 2 entries, test asserts `len() == 2`) |
| `first_run_completed` | `bool` | `#[serde(default)]` | `false` | bool default |
| `hotkey_mode` | `String` | `default_hotkey_mode` | `"hold"` | fn literal `"hold".to_string()` |
| `retention_period` | `String` | `default_retention_period` | `"never"` | fn literal `"never".to_string()` |
| `retention_limit` | `u32` | `default_retention_limit` | `100` | fn literal `100` |
| `always_on_microphone` | `bool` | `#[serde(default)]` | `false` | bool default |
| `paste_shortcuts` | `String` | `default_paste_shortcuts` | `"ctrl_shift_v"` | `DEFAULT_PASTE_SHORTCUTS` (`consts.rs:265`) |
| `api_url_override` | `Option<String>` | `#[serde(default, skip_serializing_if = "Option::is_none")]` | `None` | Option default |
| `vad` | `VadConfig` | `#[serde(default)]` | `VadConfig::default()` | see 2.2 |
| `overlay` | `OverlayConfig` | `#[serde(default)]` | `OverlayConfig::default()` | see 2.2 |
| `llm` | `LlmConfig` | `#[serde(default)]` | `LlmConfig::default()` | see 2.2 |
| `dictionary` | `DictionaryConfig` | `#[serde(default)]` | `DictionaryConfig::default()` | see 2.2 |

### 2.2 Nested config structs

**`VadConfig`** (`config/mod.rs:107-145`):

| field | type | serde default | default | const / source |
|---|---|---|---|---|
| `enabled` | `bool` | `default_true` | `true` | fn literal |
| `backend` | `String` | `default_vad_backend` | `"none"` | fn literal `"none".to_string()` |
| `threshold` | `f32` | `default_vad_threshold` | `0.5` | `DEFAULT_VAD_THRESHOLD` (`consts.rs:241`) |
| `onset_frames` | `u32` | `default_vad_onset_frames` | `3` | fn literal |
| `hangover_frames` | `u32` | `default_vad_hangover_frames` | `5` | fn literal |
| `prefill_frames` | `u32` | `default_vad_prefill_frames` | `6` | module-local `const DEFAULT_VAD_PREFILL_FRAMES: u32 = 6` (`config/mod.rs:583`) |

**`OverlayConfig`** (`config/mod.rs:153-212`):

| field | type | serde default | default | const / source |
|---|---|---|---|---|
| `enabled` | `bool` | `default_true` | `true` | fn literal |
| `position` | `String` | `default_overlay_position` | `"bottom_center"` | `DEFAULT_OVERLAY_POSITION` (`consts.rs:244`) |
| `size` | `String` | `default_overlay_size` | `"medium"` | `DEFAULT_OVERLAY_SIZE` (`consts.rs:247`) |
| `margin` | `i32` | `default_overlay_margin` | `30` | `DEFAULT_OVERLAY_MARGIN` (`consts.rs:250`) |
| `audio_boost` | `f32` | `default_audio_boost` | `800.0` | `DEFAULT_AUDIO_BOOST` (`consts.rs:253`) |
| `theme` | `String` | `default_overlay_theme` | `"metaballs3d"` | `DEFAULT_OVERLAY_THEME` (`consts.rs:259`) |
| `backend` | `String` | `default_overlay_backend` | `"webview"` | fn literal; comment: "Single cross-platform overlay backend. Legacy values ("auto"/"native"/"subprocess"/"nspanel") still route here via graceful fallback." |
| `custom_x` | `Option<i32>` | `#[serde(default, skip_serializing_if = "Option::is_none")]` | `None` | Option default |
| `custom_y` | `Option<i32>` | same | `None` | Option default |
| `custom_w` | `Option<u32>` | same | `None` | Option default |
| `custom_h` | `Option<u32>` | same | `None` | Option default |

**`LlmConfig`** (`config/mod.rs:219-241`):

| field | type | serde default | default | const / source |
|---|---|---|---|---|
| `enabled` | `bool` | `#[serde(default)]` | `false` | bool default |
| `provider` | `String` | `default_provider` | `"groq"` | `DEFAULT_PROVIDER` (`consts.rs:220`) |
| `api_url` | `String` | `default_llm_url` | `"https://api.groq.com/openai/v1/chat/completions"` | `GROQ_CHAT_URL` (`consts.rs:110`) |
| `api_key` | `String` | `#[serde(default)]` | `""` | String default |
| `model` | `String` | `default_llm_model` | `"llama-3.3-70b-versatile"` | `DEFAULT_LLM_MODEL` (`consts.rs:107`) |
| `prompt` | `String` | `default_llm_prompt` | `DEFAULT_LLM_PROMPT` (long grammar-fix prompt, `config/mod.rs:23-45`) | `const DEFAULT_LLM_PROMPT` (`config/mod.rs:23`) |

**`DictionaryConfig`** (`config/mod.rs:249-263`):

| field | type | serde default | default | const / source |
|---|---|---|---|---|
| `path` | `String` | `#[serde(default)]` | `""` | String default |
| `learning_mode` | `String` | `default_learning_mode` | `"auto"` | `DEFAULT_AUTO` (`consts.rs:238`) |
| `learning_threshold` | `u32` | `default_learning_threshold` | `3` | `DEFAULT_LEARNING_THRESHOLD` (`consts.rs:256`) |

**Embedded pure types**

- `AutoSubmitKey` (`crates/voxis-core/src/output_types.rs`): enum `Off` (`#[default]`), `Enter`, `CmdEnter`, `ShiftEnter`; `#[serde(rename_all = "snake_case")]`.
- `AudioFeedbackSettings` (`crates/voxis-core/src/audio_feedback_types.rs`): `enabled: bool`, `volume: f32`; `Default = { enabled: false, volume: 0.6 }`; fields have no per-field serde defaults (whole struct is `#[serde(default)]` on `AppConfig`).
- `ShortcutBinding` / `ShortcutAction` (`crates/voxis-core/src/shortcut/binding/mod.rs`): `ShortcutBinding { id, name, description, default_binding, current_binding, action }`; `ShortcutAction` is `#[serde(tag = "kind", rename_all = "snake_case")]`, variants `Transcribe` (default) and `TranscribePostProcess { prompt_id: Option<String> }`. `default_bindings()` returns ids `transcribe` and `transcribe_post_process`.

### 2.3 Constants (`crates/voxis-core/src/config/consts.rs`)

| constant | value | used as default? | notes |
|---|---|---|---|
| `DEFAULT_MODEL` | `"whisper-large-v3"` | yes (`model`) | |
| `DEFAULT_LLM_MODEL` | `"llama-3.3-70b-versatile"` | yes (`llm.model`) | |
| `GROQ_CHAT_URL` | `"https://api.groq.com/openai/v1/chat/completions"` | yes (`llm.api_url`) | |
| `GROQ_API_URL` | `"https://api.groq.com/openai/v1/audio/transcriptions"` | no | used by cloud transcription client default |
| `DEFAULT_HOTKEY` | `"ctrl_r"` | yes (`hotkey`) | |
| `DEFAULT_HOTKEY_HOLD_MS` | `300` | yes (`hotkey_hold_ms`) | |
| `DEFAULT_MIN_RECORDING_MS` | `300` | yes (`min_recording_ms`) | |
| `DEFAULT_SILENCE_TIMEOUT_MS` | `60_000` | yes (`silence_timeout_ms`) | |
| `DEFAULT_MAX_RECORDING_MS` | `600_000` | yes (`max_recording_ms`) | |
| `MAX_RECORDING_MS_CEILING` | `780_000` | no (validation ceiling) | validated upper bound for `max_recording_ms` |
| `ABS_MAX_RECORDING_MS` | `1_800_000` | no (hard backstop) | applied when `max_recording_ms == 0` |
| `SILENCE_RMS` / `GUARD_POLL_MS` / `SILENCE_WINDOW_MS` / `SILENCE_FRACTION` / `PRE_CUTOFF_BEEP_MS` | `0.02` / `250` / `10_000` / `0.80` / `3_000` | no | recording-guard constants |
| `DEFAULT_TYPING_DELAY` | `12` | yes (`typing_delay`) | |
| `DEFAULT_AUDIO_DEVICE` | `"default"` | yes (`audio_device`) | |
| `DEFAULT_HISTORY_DAYS` | `30` | yes (`history_days`) | |
| `DEFAULT_PROVIDER` | `"groq"` | yes (`active_provider`, `cloud_provider`, `llm.provider`) | |
| `DEFAULT_LOCAL_BACKEND` | `"gigaam-v4-rnnt-int8"` | yes (`local_backend`) | legacy ids `"mlx"`, `"faster-whisper"`, `"whisper_cpp"` preserved on load and resolve to `ModelNotInstalled` |
| `REMOTE_CATALOG_URL` / `REMOTE_CATALOG_SHA256` | `""` / `""` | no | remote catalog disabled by default |
| `DEFAULT_AUTO` | `"auto"` | yes (`language`, `backend`, `dictionary.learning_mode`) | |
| `DEFAULT_VAD_THRESHOLD` | `0.5` | yes (`vad.threshold`) | |
| `DEFAULT_OVERLAY_POSITION` | `"bottom_center"` | yes (`overlay.position`) | |
| `DEFAULT_OVERLAY_SIZE` | `"medium"` | yes (`overlay.size`) | |
| `DEFAULT_OVERLAY_MARGIN` | `30` | yes (`overlay.margin`) | |
| `DEFAULT_AUDIO_BOOST` | `800.0` | yes (`overlay.audio_boost`) | |
| `DEFAULT_LEARNING_THRESHOLD` | `3` | yes (`dictionary.learning_threshold`) | |
| `DEFAULT_OVERLAY_THEME` | `"metaballs3d"` | yes (`overlay.theme`) | |
| `VALID_OVERLAY_THEMES` | `["default", "winamp_classic", "neon"]` | no | does not contain `metaballs3d`; appears unused outside consts |
| `DEFAULT_PASTE_SHORTCUTS` | `"ctrl_shift_v"` | yes (`paste_shortcuts`) | |
| `VALID_PASTE_SHORTCUTS` | `["ctrl_shift_v", "ctrl_v", "shift_insert"]` | no | |
| `VALID_LANGUAGES` | 14 codes (matches language options) | — | used in `validate_config` |
| `VALID_BACKENDS` | `auto`, `x11`, `wayland`, `darwin`, `windows` | — | used in `validate_config` |
| `VALID_OVERLAY_POSITIONS` | 9 positions | — | used in `validate_config` |
| `VALID_OVERLAY_SIZES` | `small`, `medium`, `large` | — | used in `validate_config` |
| `VALID_LEARNING_MODES` | `disabled`, `pending`, `auto` | — | used in `validate_config` |
| `VALID_SINGLE_HOTKEYS`, `VALID_MODIFIERS`, `COMBO_KEYS` | key lists | — | used by `is_valid_hotkey` |

Validation (`validation.rs::validate_config`) covers: `language`, `backend`, `dictionary.learning_mode`, `overlay.position`, `overlay.size`, `typing_delay` (`<= 1000`), `history_days` (`1..=365`), `dictionary.learning_threshold` (`1..=100`), `silence_timeout_ms` (`0` or `5000..=300000`), `max_recording_ms` (`0` or `10000..=780000`), `hotkey` (`is_valid_hotkey`). No validation for: `hotkey_hold_ms`, `min_recording_ms`, `always_on_microphone`, `paste_shortcuts`, `overlay.theme`, `overlay.backend`, `overlay.audio_boost`, `vad.*`, `llm.*`, `retention_period`, `retention_limit`, `api_url_override` (validated only client-side in SettingsPage), `auto_submit_key`.

---

## 3. Registry Entries Without a Direct Config Field, and Special Gating

### 3.1 Entries whose key is not an `AppConfig` field / custom UI

| registry key | section | how it works |
|---|---|---|
| `crash_diagnostics_status` | Advanced | No config field, no `onChange`. `CrashDiagnosticsStatus.tsx` calls `getCrashDiagnostics()` on mount; returns `null` unless `report.settings_notice` is non-null. Renders `<FieldWrapper label description>` + `[data-testid="crash-diagnostics-status"]` notice text. |
| `export_diagnostics` | Advanced | No config field. `ExportDiagnostics.tsx` renders a button invoking `export_diagnostics`; displays returned folder path (`Diagnostics exported to: <path>`) or inline error. 100% local according to component doc. |
| `check_for_update` | Advanced | No config field. `UpdateNotice.tsx` renders a button invoking `check_for_update` on click only; shows up-to-date or update-available + release link, or error. No automatic polling. |
| `profile_share` | Advanced | No config field. `ProfileShare.tsx` calls `list_share_interfaces`, manages a LAN QR share session via `start_profile_share`/`stop_profile_share`/`profile-share-delivered` event, and encrypted file export via `export_profile_file`. |
| `llm.prompts` | LLM | No `AppConfig` field (not `llm.prompts` on `LlmConfig`). `LlmPromptManager.tsx` manages prompt rows in `prompts.db` through `src/bindings.ts` commands (`list_llm_prompts`, `get_active_llm_prompt_id`, `set_active_llm_prompt_id`, `create_llm_prompt`, `update_llm_prompt`, `delete_llm_prompt`). Selected prompt id is stored in prompts storage, not config. |

### 3.2 Keys that are real config fields but whose custom widget bypasses the generic `config`/`onChange` plumbing

| registry key | widget | behavior |
|---|---|---|
| `active_provider` | `local-models-panel` | Writes `active_provider` via `onChange` (and `local_backend` on select); also calls backend commands `local_model_set_active` / `local_model_remove` which persist config directly; `onPersistedConfigChange` mirrors persisted fields into `originalConfig`. |
| `shortcut_bindings` | `shortcut-binding-list` | Component takes no props and does not call `onChange`. Reads/writes config directly via `list_shortcut_bindings`, `update_shortcut_binding`, `reset_shortcut_binding`, which each load and save the entire `AppConfig`. |
| `always_on_microphone` | `always-on-microphone` | Passes `config.always_on_microphone` and `onChange`; writes boolean. |
| `auto_submit_key` | `auto-submit-select` | Writes string value (`off`/`enter`/`cmd_enter`/`shift_enter`). |
| `audio_feedback` | `audio-feedback` | Writes `{enabled, volume}` object to key `audio_feedback` via dot-path updater (single top-level key). |
| `paste_shortcuts` | `paste-shortcut-checkboxes` | Writes comma-separated string. |
| `overlay.theme` | `theme-select` | Writes `overlay.theme`; lists themes through `getVisualizationThemes`. |
| `overlay.backend` | `overlay-backend-select` | Boolean mapping to `"webview"`/`"none"`. |
| `llm.provider` | `provider-select` | Widget has no `onChange`; uses `onProviderChange` which sets `llm.provider`, `llm.api_url`, `llm.model` together. |
| `llm.prompts` | `llm-prompt-manager` | See 3.1. |

---

## 4. AppConfig Field Usage Evidence

Grep counts are `src-tauri/src / crates / src` (see conventions at top). "Consumed at" lists runtime reads (up to 3); persistence-only references are called out as NOT USED where no runtime consumer exists.

### 4.1 Top-level `AppConfig` fields

| field | grep hits (tauri / crates / src) | consumed at / status |
|---|---|---|
| `api_key` | 65 / 144 / 5 | `crates/voxis-core/src/transcription/cloud.rs:42`; `src-tauri/src/orchestrator/transcription/config.rs:11` (empty check); `src-tauri/src/commands/suggestions.rs:113` (batch fallback) |
| `model` | 134 / 550 / 143 | `crates/voxis-core/src/transcription/cloud.rs:43`; `src-tauri/src/commands/recording.rs:147` (legacy transcribe command) |
| `language` | 40 / 171 / 20 | `crates/voxis-core/src/transcription/cloud.rs:44,47`; `src-tauri/src/orchestrator/transcription/client.rs:20` |
| `hotkey` | 120 / 269 / 36 | `src-tauri/src/setup/state.rs:183` (startup listener); `src-tauri/src/config/change_handler.rs:35,50` (save-time rebind) |
| `hotkey_hold_ms` | 2 / 15 / 2 | `src-tauri/src/orchestrator/recording.rs:313` (hold debounce) |
| `min_recording_ms` | 1 / 36 / 1 | `src-tauri/src/orchestrator/recording.rs:778`; `crates/tauri-plugin-voxis/src/pipeline.rs:310` (plugin host) |
| `silence_timeout_ms` | 5 / 72 / 2 | `crates/voxis-core/src/guard.rs:282` (fed into guard cfg; used at `guard.rs:471,498`); `crates/tauri-plugin-voxis/src/pipeline.rs`; used by recording guard from `orchestrator/recording.rs:531` |
| `max_recording_ms` | 5 / 67 / 2 | `src-tauri/src/orchestrator/recording.rs:527`; `crates/voxis-core/src/guard.rs:283,466` |
| `auto_type` | 2 / 18 / 2 | `src-tauri/src/orchestrator/transcription/output.rs:27` |
| `auto_enter` | 0 / 16 / 2 | **NOT USED** — only persistence/INI/profile exclusion/TS type/registry; zero runtime reads (src-tauri/src hits = 0) |
| `typing_delay` | 0 / 27 / 2 | **NOT USED** — only validation (`validation.rs:129`) and persistence; `OutputHandler::default()` hardcodes `Self::new(12)` at `src-tauri/src/output/mod.rs:139`; no `config.typing_delay` read |
| `notifications` | 1 / 17 / 5 | **NOT USED** — only `commands/config.rs:128` test assertion and persistence; no runtime check (`tauri_plugin_notification` is initialized at `src-tauri/src/lib.rs:275` but config flag never consulted) |
| `backend` | 53 / 126 / 49 | **NOT USED** — only validated (`validation.rs:111`) and persisted; no runtime read of `config.backend` (platform selection uses env `WAYLAND_DISPLAY` in `output/mod.rs:82`) |
| `debug` | 127 / 42 / 8 | `src-tauri/src/orchestrator/transcription/pipeline.rs:82,87,135,170` |
| `audio_device` | 6 / 30 / 6 | `src-tauri/src/orchestrator/recording.rs:353,356`; change breadcrumb `config/change_handler.rs:88` |
| `history_enabled` | 1 / 9 / 1 | `src-tauri/src/orchestrator/transcription/output.rs:60` |
| `history_days` | 0 / 16 / 1 | **NOT USED** — only validation (`validation.rs:130`, 1..=365) and persistence; retention is driven by `retention_period`/`retention_limit` |
| `active_provider` | 22 / 36 / 14 | `crates/voxis-core/src/transcription/mod.rs:139`; `src-tauri/src/orchestrator/transcription/config.rs:8`; `src-tauri/src/commands/local_models.rs:210` |
| `cloud_provider` | 6 / 15 / 2 | `src-tauri/src/orchestrator/transcription/pipeline.rs:33` (failed-audio label only); `src-tauri/src/orchestrator/transcription/debug.rs:59` (debug log field) |
| `local_backend` | 12 / 35 / 8 | `crates/voxis-core/src/transcription/mod.rs:142`; `src-tauri/src/commands/local_models.rs:210,696`; `src-tauri/src/orchestrator/transcription/pipeline.rs:31` |
| `text_processing` | 0 / 15 / 2 | **NOT USED** — only persistence/INI/profile note/TS type/registry; zero runtime reads (src-tauri/src hits = 0; `profile/mod.rs:131-134` documents this) |
| `append_trailing_space` | 5 / 8 / 2 | `src-tauri/src/orchestrator/transcription/output.rs:24`; `src-tauri/src/output/mod.rs:18` |
| `translate_to_english` | 1 / 18 / 3 | `crates/voxis-core/src/transcription/cloud.rs:49`; `src-tauri/src/orchestrator/transcription/client.rs:21` |
| `auto_submit_key` | 3 / 16 / 3 | `src-tauri/src/orchestrator/transcription/output.rs:51`; `src-tauri/src/output/auto_submit/mod.rs:20` (docs/emit) |
| `audio_feedback` | 31 / 39 / 3 | `src-tauri/src/orchestrator/recording.rs:401,424` (also 643,692,796); `src-tauri/src/audio_feedback/mod.rs:69` (`settings.enabled`), volume clamped at `audio_feedback/mod.rs:57,73` |
| `shortcut_bindings` | 13 / 13 / 1 | `src-tauri/src/commands/shortcut_bindings.rs:19,32,51`; `src-tauri/src/orchestrator/post_process.rs:64` (`resolve_binding_action`) |
| `first_run_completed` | 3 / 8 / 1 | `src-tauri/src/commands/onboarding.rs:18,26`; frontend `App.tsx` calls `commands.isFirstRun()` |
| `hotkey_mode` | 2 / 9 / 2 | `src-tauri/src/orchestrator/recording.rs:247,556` |
| `retention_period` | 1 / 9 / 2 | `src-tauri/src/setup/mod.rs:101,107` (startup cleanup) |
| `retention_limit` | 3 / 8 / 2 | `src-tauri/src/setup/mod.rs:102,107` |
| `always_on_microphone` | 0 / 8 / 3 | **NOT USED by backend** — zero src-tauri/src reads; only src (registry/custom widget) + persistence/profile. `config/mod.rs:422-431` doc says macOS stream stays warm regardless and Linux/Windows is TODO ("flag is honoured in the config schema today") |
| `paste_shortcuts` | 1 / 11 / 3 | `src-tauri/src/orchestrator/transcription/output.rs:36` |
| `api_url_override` | 7 / 83 / 5 | `crates/voxis-core/src/transcription/cloud.rs:50`; diagnostics redaction summary (`commands/diagnostics.rs`); frontend validation `SettingsPage.tsx:29` |

### 4.2 Nested fields (counts use qualified `section.field` pattern)

| field | grep hits (tauri / crates / src) | consumed at / status |
|---|---|---|
| `vad.enabled` | 0 / 4 / 0 | `src-tauri/src/audio/vad/mod.rs:104` (via `&VadConfig`); not in settings registry |
| `vad.backend` | 0 / 2 / 1 | `src-tauri/src/audio/vad/mod.rs:108`; registry `vad.backend` |
| `vad.threshold` | 0 / 5 / 0 | `src-tauri/src/audio/vad/mod.rs:110,119`; not in settings registry |
| `vad.onset_frames` | 0 / 2 / 1 | `src-tauri/src/audio/vad/mod.rs:137` |
| `vad.hangover_frames` | 0 / 2 / 1 | `src-tauri/src/audio/vad/mod.rs:136` |
| `vad.prefill_frames` | 0 / 2 / 1 | `src-tauri/src/audio/vad/mod.rs:135` |
| `overlay.enabled` | 13 / 4 / 3 | `src-tauri/src/setup/overlay.rs:7,18`; `src-tauri/src/orchestrator/recording.rs:485,806`; `src-tauri/src/orchestrator/overlay_manager.rs:80,93,118,143` |
| `overlay.position` | 5 / 8 / 1 | `src-tauri/src/orchestrator/overlay_manager.rs:64`; `src-tauri/src/commands/config.rs:39` (clears custom coords on change) |
| `overlay.size` | 3 / 11 / 1 | Parsed at `overlay_manager.rs:65` into `CreateOverlayParams.size`, but `create_overlay` (`overlay_native/mod.rs:51-95`) never reads `params.size`; `WebviewOverlay::new` receives only position/margin/custom_pos/init_size (`webview.rs:137-149`). No runtime effect on window size (theme manifest/default `PILL_WIDTH×PILL_HEIGHT` wins). Also read only in reinit log at `overlay_manager.rs:111`. |
| `overlay.margin` | 5 / 8 / 1 | `overlay_manager.rs:83`; `commands/config.rs:40`; `overlay_native/webview.rs` placement |
| `overlay.audio_boost` | 2 / 2 / 1 | Passed to `CreateOverlayParams.audio_boost` at `overlay_manager.rs:85`, but `create_overlay` never reads `params.audio_boost`; recorder's `set_audio_boost` (`audio/recorder.rs:130`) has no callers (grep finds only definition). Effectively no runtime effect. |
| `overlay.theme` | 8 / 7 / 2 | `src-tauri/src/setup/mod.rs:59,65`; `src-tauri/src/commands/overlay.rs:58`; `overlay_manager.rs:77,84,95,100` |
| `overlay.backend` | 1 / 6 / 3 | `src-tauri/src/overlay_native/mod.rs:51,74` (via `params.backend`); `overlay_manager.rs:86` |
| `overlay.custom_x` | 4 / 1 / 0 | `src-tauri/src/commands/overlay.rs:334,351`; `overlay_manager.rs:66`; `commands/config.rs:42` |
| `overlay.custom_y` | 4 / 1 / 0 | `commands/overlay.rs:335,352`; `overlay_manager.rs:66`; `commands/config.rs:43` |
| `overlay.custom_w` | 6 / 1 / 0 | `commands/overlay.rs:375,400`; `overlay_manager.rs:75,98`; `overlay_resize.rs` |
| `overlay.custom_h` | 4 / 1 / 0 | `commands/overlay.rs:376,401`; `overlay_manager.rs:76,99`; `overlay_resize.rs` |
| `llm.enabled` | 8 / 6 / 1 | `crates/voxis-core/src/llm/provider/mod.rs:54`; `src-tauri/src/orchestrator/post_process.rs:126`; `src-tauri/src/tray/mod.rs:24,140` |
| `llm.provider` | 3 / 9 / 3 | `crates/voxis-core/src/llm/provider/mod.rs:59` (display name in `HttpLlmProvider`); `src-tauri/src/commands/suggestions.rs:99` (label prefix); `orchestrator/transcription/debug.rs:43` |
| `llm.api_url` | 0 / 6 / 2 | `crates/voxis-core/src/llm/provider/mod.rs:60` (request URL in `HttpLlmProvider`); `src-tauri/src/commands/suggestions.rs:98` ignores it (always `GROQ_CHAT_URL`) |
| `llm.api_key` | 10 / 17 / 1 | `crates/voxis-core/src/llm/provider/mod.rs:61`; `src-tauri/src/commands/suggestions.rs:109` (preferred key); diagnostics redaction summary |
| `llm.model` | 2 / 6 / 5 | `crates/voxis-core/src/llm/provider/mod.rs:62`; `debug.rs:44`; batch suggestions hardcode `"llama-3.3-70b-versatile"` at `suggestions.rs:101` |
| `llm.prompt` | 5 / 12 / 2 | `src-tauri/src/orchestrator/post_process.rs:136` (fallback when no active prompt template), `post_process.rs:518`; `debug.rs:45`; `DEFAULT_LLM_PROMPT` in `config/mod.rs:23` |
| `dictionary.path` | 0 / 5 / 0 | **NOT USED** — only persisted/legacy INI/JSON; dictionary storage uses `AppPaths::dictionary_file()` (`crates/voxis-core/src/storage/paths.rs:194`, `storage/factory.rs:53`) |
| `dictionary.learning_mode` | 1 / 10 / 3 | `src-tauri/src/orchestrator/post_process.rs:236-244`; `src-tauri/src/commands/suggestions.rs:33`; frontend `DictionaryPage.tsx:32,43` |
| `dictionary.learning_threshold` | 2 / 8 / 1 | `src-tauri/src/orchestrator/post_process.rs:245`; `src-tauri/src/commands/suggestions.rs:39`; validated `1..=100` |

### 4.3 Summary: fields with zero runtime consumers

`auto_enter`, `typing_delay`, `notifications`, `backend`, `history_days`, `text_processing`, `always_on_microphone`, `dictionary.path` — zero runtime reads outside persistence/validation/TS types/registry/docs.
Additionally `overlay.size` and `overlay.audio_boost` are read into `CreateOverlayParams` but that struct field is never consumed by `create_overlay` / `WebviewOverlay`; `overlay.audio_boost` is also never passed to `AudioRecorder::set_audio_boost` (which has no callers).

---

## 5. Fields NOT Exposed in the Settings UI

### 5.1 `AppConfig` fields with no registry entry

| field | default | notes |
|---|---|---|
| `min_recording_ms` | `300` | Only in config/storage/profile/plugin pipeline; no UI control. |
| `history_enabled` | `true` | No UI; used at `output.rs:60` to gate history writes. |
| `history_days` | `30` | Validated 1..=365; no UI, no runtime consumer. |
| `first_run_completed` | `false` | Set by onboarding flow (`commands/onboarding.rs`), checked by `is_first_run`; not in Settings. |
| `vad.enabled` | `true` | Consumed by `build_vad`; no UI toggle (VAD section exposes only backend/onset/hangover/prefill). |
| `vad.threshold` | `0.5` | Consumed by threshold/Silero VAD; no UI control. |
| `overlay.custom_x` | `None` | Set by overlay drag (`commands/overlay.rs:334`), cleared on preset change. |
| `overlay.custom_y` | `None` | Set by overlay drag (`commands/overlay.rs:335`). |
| `overlay.custom_w` | `None` | Set by overlay resize grip (`commands/overlay.rs:375`). |
| `overlay.custom_h` | `None` | Set by overlay resize grip (`commands/overlay.rs:376`). |
| `llm.api_url` | `GROQ_CHAT_URL` | No separate registry key; displayed read-only and set via provider-select widget (`llm.provider` entry). |
| `llm.model` | `"llama-3.3-70b-versatile"` | No separate registry key; editable via provider-select widget model dropdown. |
| `llm.prompt` | `DEFAULT_LLM_PROMPT` | No registry key or editor; only used as fallback when no prompt template is active (prompts live in `prompts.db` via `llm.prompts`). |
| `dictionary.path` | `""` | No UI; unused at runtime. |
| `dictionary.learning_mode` | `"auto"` | Not in Settings; edited on Dictionary page (`DictionaryPage.tsx`). |
| `dictionary.learning_threshold` | `3` | Not in Settings; edited on Dictionary page (`DictionaryPage.tsx`). |

### 5.2 Registry entries with no `AppConfig` field

`crash_diagnostics_status`, `export_diagnostics`, `check_for_update`, `profile_share`, `llm.prompts` (see §3.1).

### 5.3 Registry keys that are "extra" relative to flat AppConfig keys

`overlay.*`, `vad.*`, `llm.*` keys are dot paths into nested config (`getConfigValue` / `setNestedValue` in `src/lib/config.ts` and `useSettings.ts`). `llm.prompts` does not resolve to any config value.

---

## 6. Legacy / Compatibility / Informational Hints (with exact source lines)

1. **`cloud_provider` — informational label only.**
   - `src/lib/settingsRegistry.ts:113-119`:
     `"An informational label only. Transcription routing follows the Custom Endpoint URL field below when it is set; otherwise the default Groq endpoint is always used, regardless of this selection."`
   - `src/i18n/locales/en.json` `settings.cloudProviderDesc` identical; RU: `"Только информационная метка. Маршрутизация транскрипции определяется полем «Пользовательский URL эндпоинта» ниже, если оно задано; в противном случае всегда используется стандартный эндпоинт Groq, независимо от этого выбора."`
   - `crates/voxis-core/src/profile/mod.rs:114-115`: `cloud_provider remains mapped to provider above for backwards compatibility.`
   - Runtime: `pipeline.rs:27-34` uses it only for failed-audio label; `debug.rs:59` logs it; cloud HTTP client `cloud.rs:39-52` never reads it.

2. **`overlay.size` — parsed but not applied to the overlay window.**
   - `config/mod.rs:159` `pub size: String`, default `"medium"`.
   - `src-tauri/src/orchestrator/overlay_manager.rs:65` `let size = OverlaySizeConfig::parse(&config.overlay.size);` → passed as `size` into `CreateOverlayParams` (`overlay_manager.rs:79-91`).
   - `src-tauri/src/overlay_native/mod.rs:16-33` defines `CreateOverlayParams { ..., pub size: OverlaySizeConfig, ... }`.
   - `overlay_native/mod.rs:51-95` `create_overlay` reads `params.enabled`, `params.backend`, `params.app_handle`, `params.position`, `params.margin`, `params.custom_pos`, `params.init_size` — never `params.size`.
   - `overlay_native/webview.rs:137-149`: `WebviewOverlay::new(app, position, margin, custom_pos, init_size)`; `let (w, h) = init_size.unwrap_or((PILL_WIDTH, PILL_HEIGHT));` — window size comes from theme manifest `overlay_width/height` or `overlay.custom_w/h`, not `overlay.size`.
   - `overlay/types.rs:93-118`: `SizeConfig::multiplier/width/height` have no callers outside the type definition.

3. **`overlay.audio_boost` — passed to `CreateOverlayParams` but not read.**
   - `overlay_manager.rs:85` `audio_boost: config.overlay.audio_boost,`
   - `overlay_native/mod.rs:23` `pub audio_boost: f32,` — not read anywhere in `create_overlay`/`webview.rs`.
   - `src-tauri/src/audio/recorder.rs:130` `pub fn set_audio_boost(&self, boost: f32)` has no callers (only `get_audio_boost` called at `commands/recording.rs:125`, using the constructor default `8000` stored at `audio/recorder.rs:103`).

4. **`overlay.backend` — legacy strings routed to webview.**
   - `config/mod.rs:169-172`:
     `/// Overlay backend: `"auto"` (default, picks best), `"webview"`, or `"none"`.`
     `/// Legacy values (`"native"`, `"subprocess"`, `"nspanel"`) fall back to the`
     `/// webview overlay for back-compat.`
   - `config/mod.rs:211-215`:
     `fn default_overlay_backend() -> String { // Single cross-platform overlay backend. Legacy values ("auto"/"native"/"subprocess"/"nspanel") still route here via graceful fallback. "webview".to_string() }`
   - `src-tauri/src/overlay_native/mod.rs:46-49`: docs on Phase 7 cleanup removing `native` (egui+glfw) and `subprocess`; `overlay_native/mod.rs:72-91` match `"webview"`, `"auto"`, `other => warn "Unknown overlay backend ... falling back to auto"`.
   - `src/lib/constants.ts:88-99` comments: Phase 7 cleanup removed `native`/`subprocess`; Rust still accepts legacy strings (`"auto"/"native"/"subprocess"/"nspanel"`) as fallback aliases. UI collapses to On=`"webview"` / Off=`"none"` (`OverlayBackendSelector.tsx:1-16`, `:47-55`).

5. **`backend` (Display Backend) — validated only, no runtime consumer.**
   - `config/mod.rs:328-329` `pub backend: String`, serde `default_backend`, default `"auto"`.
   - `crates/voxis-core/src/profile/mod.rs:105-106`: `- `backend` — desktop display-server selection (`x11`/`wayland`/`darwin`/`windows`), meaningless to a plugin.`
   - `crates/voxis-core/src/config/validation.rs:111`: `errors.extend(validate_choice("backend", &config.backend, VALID_BACKENDS));`
   - Runtime platform selection: `src-tauri/src/output/mod.rs:78-84`: uses `std::env::var("WAYLAND_DISPLAY")`, not `config.backend`.

6. **`auto_enter` vs `auto_submit_key` overlap.**
   - `auto_enter`: `config/mod.rs:322-323` boolean, default false; registry `settingsRegistry.ts:265-270` "Press Enter after typing"; zero runtime reads (grep in §4.1).
   - `auto_submit_key`: `config/mod.rs:371-376` doc: `/// Auto-submit key combo emitted at the end of the output pipeline. /// `Off` = no extra keystroke (default). `Enter` / `CmdEnter` / /// `ShiftEnter` press the chord...`; `output_types.rs:15-24` enum `Off`/`Enter`/`CmdEnter`/`ShiftEnter`; consumed at `orchestrator/transcription/output.rs:51` and `output/auto_submit/mod.rs`.
   - Both are rendered in Output (`auto_enter` switch + `auto_submit_key` select); only `auto_submit_key` is read.

7. **`hotkey` vs `shortcut_bindings` duplication.**
   - Registry `settingsRegistry.ts:210-218`: `shortcut_bindings` label "Shortcut bindings", description `"Map keys to different actions (raw transcribe / transcribe + LLM post-process). The legacy single Hotkey above stays for back-compat."`
   - `config/mod.rs:382-389`:
     `/// Multi-binding shortcut list (#2). Lives in config alongside the`
     `/// legacy single `hotkey` string so callers can opt in gradually.`
     `/// Empty by default — fresh installs go through`
     `/// `storage::shortcut_bindings_sqlite::seed_defaults_if_empty()``
     — Note: actual `default_bindings()` returns 2 entries and both serde and `Default` use it; `storage::shortcut_bindings_sqlite` does not exist in the tree (only `prompts_sqlite::seed_defaults_if_empty` exists).
   - `crates/voxis-core/src/shortcut/binding/mod.rs:16-19`: `Pre-Phase-B/2 we had ONE global hotkey (`AppConfig.hotkey`) ... This module introduces multiple named bindings...`
   - Runtime: hotkey listener is configured with `config.hotkey` only (`setup/state.rs:183`, `config/change_handler.rs:35,50`); `shortcut_bindings` is read by `commands/shortcut_bindings.rs` CRUD and by `post_process.rs:64` with hardcoded binding id `"transcribe"` (`post_process.rs:128-134` comment: "'transcribe' is the binding id that the single-key rdev listener currently fires").
   - `ShortcutBindingList` saves via commands without updating the SettingsPage in-memory config; no `onChange`/`markConfigSaved` wiring.

8. **`local_backend` legacy values (`mlx`, `faster-whisper`, `whisper_cpp`).**
   - `consts.rs:222-226`:
     `/// Default local ASR model id for transcription (an entry id from the bundled`
     `/// local model catalog, PLAN §4.7). Legacy values (`"mlx"`, `"faster-whisper"`,`
     `/// `"whisper_cpp"`) in existing configs resolve to `ModelNotInstalled` until`
     `/// the user installs/selects a model.`
     `pub const DEFAULT_LOCAL_BACKEND: &str = "gigaam-v4-rnnt-int8";`
   - `config/mod.rs:699-736`: tests `legacy_local_config_json_loads_without_losing_backend_id` and `legacy_local_backend_without_host_resolves_to_model_not_installed` for `["faster-whisper", "mlx"]`.
   - `crates/voxis-core/src/storage/config_sqlite.rs:593-595`: test comment `... (e.g. local_backend = "faster-whisper") must load through SQLite`.

9. **`vad.backend` and VAD semantics.**
   - `config/mod.rs:111-113`: `/// VAD backend: "none" (no filtering, default), "threshold" (RMS-based), or "silero" (Silero ONNX model).`
   - `config/mod.rs:107-108` `VadConfig { pub enabled: bool ... }` default `true`; `audio/vad/mod.rs:94-97` docs: `enabled=false or backend == "none" → None`, `"threshold" → SmoothedVad<ThresholdVad>`, `"silero" → SmoothedVad<SileroVad>`, `unknown backend → None with warning`.
   - UI `vad.backend` has default `"none"`; no UI for `vad.enabled` or `vad.threshold`.

10. **`text_processing` — unused legacy toggle.**
    - `crates/voxis-core/src/profile/mod.rs:131-134`:
      `/// - `text_processing` — present in `AppConfig`/storage but not read by any`
      `///   pipeline code we could find (`grep -rn text_processing` outside`
      `///   storage round-trip code is empty); excluded as an unused legacy toggle`
      `///   rather than guessed at.`
    - Registry `settingsRegistry.ts:531-539`: `key: "text_processing"`, description `"Apply dictionary replacements"`; runtime `post_process.rs:119` applies dictionary unconditionally (`final_text = apply_dictionary(app, &final_text);`) with no `config.text_processing` check.

11. **`always_on_microphone` — macOS always-on regardless / Linux+Windows TODO.**
    - `config/mod.rs:416-431` doc:
      `/// **Platform behaviour**:` (`config/mod.rs:420-431`)
      `///  - macOS: the audio thread already implements pause/resume`
      `///    (see `recorder::stop_macos_pause`) so the stream is`
      `///    effectively always-on regardless of this flag — we surface`
      `///    the toggle for UX parity with Linux/Windows and for the`
      `///    privacy notice.`
      `///  - Linux/Windows: TODO — currently the cpal stream is dropped`
      `///    on `stop()`. Wiring is left for a follow-up commit; the`
      `///    flag is honoured in the config schema today.`
    - `AlwaysOnMicrophone.tsx:5-15` component doc repeats that Linux/Windows backend does not honour the flag and shows an informational note instead of the privacy warning.

12. **`api_url_override` / default endpoint routing.**
    - `cloud.rs:37-52`: `/// Build a cloud provider from app config. `api_url_override` switches the client to `TranscriptionClient::with_url` ... otherwise the default Groq endpoint is used.`
    - `cloud.rs:68-73`: `match self.api_url.as_deref() { Some(url) => TranscriptionClient::with_url(..., url), None => TranscriptionClient::new(...) }`.
    - `SettingsPage.tsx:22-40` validation `isApiUrlOverrideValid`; `settings.selfHosted` preset button writes `http://localhost:8000/v1/audio/transcriptions`.

13. **`llm.prompt` legacy fallback.**
    - Registry `settingsRegistry.ts:488-496` (`llm.prompts`): `"Multiple named prompts for the LLM post-processor. The selected template wins; if none is selected the legacy llm.prompt string is used (back-compat)."`
    - `post_process.rs:22-24`: `/// Pure resolver for the LLM prompt body that should drive this post-process run. Falls back to the legacy `llm.prompt` string (back-compat for users who never opened the new prompt manager).`
    - `post_process.rs:126-136`: passes `&config.llm.prompt` to `resolve_active_prompt_string`.

14. **`overlay.theme` default vs legacy theme constants.**
    - `config/consts.rs:259` `DEFAULT_OVERLAY_THEME = "metaballs3d"`; `consts.rs:262` `VALID_OVERLAY_THEMES = &["default", "winamp_classic", "neon"]` (does not include metaballs3d; not used in validation).
    - `src/lib/constants.ts:120-124` `OVERLAY_THEME_OPTIONS` lists only Default (Blue)/Winamp Classic/Neon (unused by `ThemeSelect`, which queries `get_visualization_themes`).

15. **`notifications` — desktop notification plugin registered but config flag unused.**
    - `src-tauri/src/lib.rs:275` `.plugin(tauri_plugin_notification::init())`.
    - No runtime read of `config.notifications`; only persistence/test assertion (`commands/config.rs:128`).

16. **`typing_delay` — OutputHandler default hardcoded.**
    - `src-tauri/src/setup/state.rs:134` `let output = Arc::new(OutputHandler::default());` (also `src-tauri/src/output/mod.rs:138` `Self::new(12)`)
    - `src-tauri/src/output/mod.rs:136-141` `impl Default for OutputHandler { fn default() -> Self { Self::new(12) } }` (call at line 138)
    - `src-tauri/src/output/mod.rs:143-150` `OutputHandler::new(typing_delay_ms)`; `type_text` uses `self.typing_delay_ms` (`output/mod.rs:209`). Nothing calls `OutputHandler::new(config.typing_delay)`.

17. **`shortcut_bindings` doc says empty by default; actual default is 2 bindings.**
    - `config/mod.rs:386` comment says `Empty by default — fresh installs go through storage::shortcut_bindings_sqlite::seed_defaults_if_empty()`, while `config/mod.rs:388-389` uses `default = "crate::shortcut::binding::default_bindings"` and `config/mod.rs:479` uses `default_bindings()`, which returns 2 entries (`shortcut/binding/mod.rs:58-98`); test `config/mod.rs:666` asserts `config.shortcut_bindings.len() == 2`.

18. **`api_key` (main) fallback differs from `llm.api_key` placeholder.**
    - Registry `llm.api_key` placeholder `"Leave empty to use main API key"` (`settingsRegistry.ts:485`).
    - `crates/voxis-core/src/llm/provider/mod.rs:52-65`: `build_llm_provider(&config.llm)` uses `config.api_key` (the `LlmConfig` field) and returns `None` if empty (`HttpLlmProvider::is_available`: `!self.api_key.trim().is_empty()` at `http.rs:72`). The top-level fallback is only implemented for batch suggestions in `commands/suggestions.rs:107-119`.

19. **Unused i18n / raw description drift.**
    - `en.json` `settings.backendDesc` exists (`"Windowing/display backend used for output injection"`) but registry `backend` entry has no `descriptionKey`/`description` — unused string.
    - Rendered EN description differs from registry raw fallback for: `active_provider` (en.json adds `"without sending audio anywhere."`), `silence_timeout_ms` (en.json adds rolling-window sentence), `max_recording_ms` (en.json adds raw-buffer backstop sentence), `overlay.backend` (en.json label `Overlay` vs raw `Backend`; en.json description `Show the on-screen indicator (the animated pill) while recording` vs raw `Overlay rendering backend (advanced)`).

20. **Validation gaps / placeholder mismatches (factual).**
    - `vad.prefill_frames` placeholder is `"2"` (`settingsRegistry.ts:455`) while default and description say `6`.
    - `SettingsPage.tsx` `audio_device` static registry options contain only Default; runtime `useAudioDevices` overrides it.
    - `shortcut_bindings` update via commands can be overwritten by a later `save_config` from stale in-memory config (component does not call `onChange`/`markConfigSaved`).

---

## 7. i18n Strings Relevant to Settings

Locale files are `src/i18n/locales/en.json` and `ru.json` under `settings.*` (372 lines each).

- Section titles (`settings.sections.*`): Provider/Recording/Output/Overlay/VAD/LLM/History/Advanced; RU: Провайдер / Запись / Вывод / Оверлей / VAD / LLM / История / Дополнительно.
- Labels/descriptions: `settings.transcriptionSource`, `transcriptionSourceDesc`, `provider`, `cloudProviderDesc`, `apiKey`, `model`, `language`, `apiUrlOverride`, `apiUrlOverrideDesc`, `apiUrlOverrideInvalid`, `useLocalServerPreset`, `useLocalServerPresetHint`, `hotkey`, `hotkeyHoldMs`, `hotkeyHoldMsDesc`, `silenceTimeoutMs`, `silenceTimeoutMsDesc`, `maxRecordingMs`, `maxRecordingMsDesc`, `shortcutBindings`, `shortcutBindingsDesc`, `hotkeyMode`, `hotkeyModeDesc`, `alwaysOnMicrophone`, `alwaysOnMicrophoneDesc`, `alwaysOnMicrophonePrivacyTitle/Body/Emphasis/Battery`, `alwaysOnMicrophoneUnsupported`, `audioDevice`, `autoType`, `autoTypeDesc`, `autoEnter`, `autoEnterDesc`, `appendTrailingSpace`, `appendTrailingSpaceDesc`, `translateToEnglish`, `translateToEnglishDesc`, `autoSubmitKey`, `autoSubmitKeyDesc`, `audioFeedback`, `audioFeedbackDesc`, `audioFeedbackVolume`, `audioFeedbackEnable`, `typingDelay`, `notifications`, `notificationsDesc`, `pasteShortcuts`, `pasteShortcutsDesc`, `overlayEnabled`, `overlayEnabledDesc`, `overlayPosition`, `overlaySize`, `overlayMargin`, `audioSensitivity`, `audioSensitivityDesc`, `theme`, `themeDesc`, `themeLoading`, `overlayBackend`, `overlayBackendDesc`, `overlayBackendRestart`, `vadBackend`, `vadBackendDesc`, `vadOnsetFrames`, `vadOnsetFramesDesc`, `vadHangoverFrames`, `vadHangoverFramesDesc`, `vadPrefillFrames`, `vadPrefillFramesDesc`, `enableLlm`, `enableLlmDesc`, `llmProvider`, `llmProviderDesc`, `llmApiKey`, `llmPrompts`, `llmPromptsDesc`, `retentionPeriod`, `retentionPeriodDesc`, `retentionLimit`, `retentionLimitDesc`, `textProcessing`, `textProcessingDesc`, `debug`, `debugDesc`, `backend`, `backendDesc` (unused), `crashDiagnostics`, `crashDiagnosticsDesc`, `crashDiagnosticsNoticeTitle`, `exportDiagnostics`, `exportDiagnosticsDesc`, `checkForUpdate`, `checkForUpdateDesc`, `profileShare`, `profileShareDesc`, `updateChecking`, `updateUpToDate`, `updateAvailable`, `updateDownload`, `updateCheckFailed`.
- `settings.localGating.*`: `translateUnsupported`, `localModelMissing`.
- `settings.localModels.*`: full local-model panel strings incl. statuses (`statusNotInstalled`, `statusInstalled`, `statusBroken`, `statusDownloading`), actions, catalog/import, error code map (`errors.*`).
- `settings.options.*`: hotkey mode, retention policies, backends, audio device default, 14 languages, 9 overlay positions, 3 overlay sizes, 3 VAD backends, 5 audio boost levels — EN and RU both present.
- Hardcoded (not localized) UI strings: hotkey option labels, cloud provider/model options, hotkey combo table headers ("Action", "Combo"), provider-select labels ("LLM Provider", "LLM Model", "API URL", "Automatically set by provider"), auto-submit option labels, paste shortcut labels, always-on microphone checkbox label, export-update busy button text, profile share export labels.
