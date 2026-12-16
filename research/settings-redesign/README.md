# Settings Redesign Review Materials

Artifacts prepared for the Settings-page redesign review.

## Contents

- `SETTINGS_INVENTORY.md` — complete factual inventory of Settings:
  - all 47 `src/lib/settingsRegistry.ts` entries grouped by the 8 sections (`Provider`, `Recording`, `Output`, `Overlay`, `VAD`, `LLM`, `History`, `Advanced`) with key, label/i18n key, widget type, default, options (EN/RU labels), rendered EN description, gating (`visibleWhen`/`disabledWhen`/`getOptions`/disabled-note keys) and custom component;
  - `AppConfig` and nested structs (`VadConfig`, `OverlayConfig`, `LlmConfig`, `DictionaryConfig`, `AudioFeedbackSettings`, `AutoSubmitKey`, `ShortcutBinding`) with field types, serde default functions, defaults and `consts.rs` `DEFAULT_*` values;
  - separate tables for AppConfig fields not exposed in the Settings UI, registry entries without a direct config field / custom UI behavior, and legacy/compat/informational hints with exact source quotes;
  - per-field usage evidence (grep counts in `src-tauri/src` / `crates` / `src` excluding tests/config/mod.rs/bindings + runtime consumer file:line, or NOT USED).
- `SCREENSHOTS.md` — index of the 11 captured Settings screenshots with dimensions, file sizes, and one-line captions.
- `screenshots/` — PNG screenshots captured via Playwright with mocked Tauri IPC:
  - `00-settings-full.png` — full page, Cloud mode (EN)
  - `01-provider.png` … `08-advanced.png` — one per section in order
  - `09-provider-local.png`, `10-settings-local-full.png` — Local-provider variant with active GigaAM

## Capture method

Screenshots were produced with a temporary Playwright spec under `e2e/` using the same `__TAURI_INTERNALS__` mock pattern as `e2e/settings.spec.ts` / `e2e/local-models.spec.ts` (plus `e2e/helpers/tauriMock.ts` essentials). The spec was deleted after capture; `git status` shows only `research/settings-redesign/` as untracked.

## Key factual observations surfaced

- Fields with zero runtime consumers: `auto_enter`, `typing_delay`, `notifications`, `backend`, `history_days`, `text_processing`, `always_on_microphone`, `dictionary.path`; plus `overlay.size` and `overlay.audio_boost` are passed into `CreateOverlayParams` but never read/applied.
- `cloud_provider` is documented as an informational label only; the cloud client uses `api_url_override` or the default Groq endpoint.
- `llm.api_key` placeholder says "Leave empty to use main API key", but post-processing `build_llm_provider` only uses `llm.api_key` (batch suggestions has the fallback).
- `vad.enabled` and `vad.threshold` are consumed but not in the Settings registry; `vad.prefill_frames` placeholder is `2` while default/description are `6`.
- `shortcut_bindings` default is 2 bindings despite a doc comment saying "Empty by default"; hotkey listener still reads single `config.hotkey`, and `shortcut-binding-list` writes through commands without updating SettingsPage in-memory config.
- `llm.prompts`, `crash_diagnostics_status`, `export_diagnostics`, `check_for_update`, `profile_share` are registry entries without `AppConfig` fields.
