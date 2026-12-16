---
title: Settings
layout: default
---

# Settings

Settings are edited in the app and stored locally under the platform config directory. The Settings page is generated from `src/lib/settingsRegistry.ts`; dictionary learning controls also appear on the Dictionary page.

## Provider

### Transcription source

- **Transcription source** (`active_provider`): **Cloud** (`groq`/`openai`, any non-`local` value) or **Local (on-device)** (`local`). Default is Cloud (`groq`). Cloud sends audio to the configured API; Local runs the selected model inside Voxis and sends no audio anywhere. Switching does not change `local_backend`.
- **Cloud / Local** buttons at the top of the Provider section switch `active_provider` between `groq` and `local`. If Local is active but `local_backend` is not an installed model (including legacy values from older builds such as `mlx`, `faster-whisper`, or `whisper_cpp`), a warning banner asks you to choose or download a model.

### Cloud mode fields

These fields are shown only while Cloud is selected:

- Provider (`cloud_provider`): Groq or OpenAI in the UI. This label is stored in config and debug metadata, but the current transcription client does not route by it; it uses the default Groq-compatible transcription URL unless a Custom Endpoint URL is set in Settings → Provider → "Custom Endpoint URL (Advanced)" (stored as `api_url_override`, with client-side URL validation and a one-click preset for the documented self-hosted `speaches` setup; also settable by tests or a custom build). For self-hosted or alternative protocol-compatible endpoints, see [Self-Hosted Transcription](self-hosted-transcription.md).
- API Key (`api_key`): password field stored locally. For default Groq transcription, paste the raw `gsk_...` key only — no `Bearer ` prefix, no quotes, no extra spaces. Groq keys are created in the [Groq Console](https://console.groq.com/). OpenAI keys commonly look like `sk-...`, but that is only an OpenAI credential-format example, not the expected key for default Groq transcription. Not required in Local mode.
- Model (`model`): cloud Whisper dropdown, default `whisper-large-v3`; the other UI choice is `whisper-large-v3-turbo`. Applies only in Cloud mode.
- Custom Endpoint URL (Advanced) (`api_url_override`): see Provider above; hidden in Local mode.
- Language (`language`): auto-detect plus Russian, English, German, French, Spanish, Chinese, Japanese, Korean, Portuguese, Italian, Dutch, Polish, and Ukrainian. In Local mode the list is filtered to the active installed model's languages, and the control is disabled until an installed model is active.

### Local (on-device) models

The Local sub-panel manages models that run inside the app process via embedded sherpa-onnx. Models are stored under the platform config directory in `models/<id>/` (for example `~/.config/voxis/models/<id>/` on Linux), with `manifest.json` and the model files. Each card shows size, license, languages, whether translate is supported, and its source (`Catalog` or `Imported`).

- **Status**: `Not installed`, `Downloading N% (x / y MB)`, `Installed`, or `Broken` with the reason shown inline.
- **Download / Cancel**: Download fetches the model with a progress bar (percent plus MB done/total). Cancel stops it and shows a neutral "Download cancelled." notice. While a download is running, other model actions are disabled. Downloads keep running when you leave Settings; the global download indicator outside Settings lists each active download with percent and Cancel.
- **Update**: when the remote catalog has a newer version, the card shows `Update available` and an Update button.
- **Verify**: re-checks every declared file's size and SHA-256 and writes a persistent verification marker; a passing model shows `Verified ✓`. The marker is tied to the current `manifest.json` — editing or replacing the manifest clears the badge until Verify runs again.
- **Select / Active**: Select re-verifies the model, then sets `local_backend` to its id and switches `active_provider` to `local`. The active model shows `Active`.
- **Delete**: destructive action with an inline confirmation (`Yes, delete` / `No`). Deleting the active local model resets `active_provider` to `groq` (Cloud). Deleting a model while a recording is using it fails with a busy error until that recording finishes.
- **On disk**: total size of installed models, shown above the list.
- **Check catalog updates**: refreshes the optional remote catalog (off by default in shipped builds; requires `https://` and a build-time SHA-256 pin). Offline or unconfigured it reports an error; the bundled catalog and installed models keep working.
- **Import model**: accepts a folder path or an `https://` manifest URL. `http://` is rejected. **Choose folder…** opens the native directory picker and fills the field without starting the import. Imported models cannot reuse a catalog id or an existing id; folders without `manifest.json` auto-detect `nemo_transducer` or `whisper` layouts.
- **Capability gating**: each card lists languages and translate support. Settings gates the Language and Translate to English (`translate_to_english`) controls to the active installed local model: `nemo_transducer` (GigaAM) does not support translate, so it is greyed out; a missing active model disables language/translate with a note to select an installed model.

## Recording

- Hotkey (`hotkey`): Right/Left Ctrl, Right/Left Alt, platform Super/Cmd/Win keys, or F8-F12 in the UI. Rust validation also accepts additional single keys and modifier combos.
- Hold threshold (`hotkey_hold_ms`): default 300 ms.
- Shortcut bindings (`shortcut_bindings`): custom multi-binding editor.
- Activation mode (`hotkey_mode`): hold or toggle.
- Always-on microphone (`always_on_microphone`): stored in config; macOS already keeps the stream warm, Linux/Windows wiring is not implemented yet.
- Audio Device (`audio_device`): `Default` or a listed device from `list_audio_devices`.

## Output

- Auto-type (`auto_type`): enabled by default. When enabled, text is typed directly; on supported platforms a failed auto-type can fall back to clipboard paste.
- Clipboard paste mode: when auto-type is disabled, the app saves the clipboard, copies/pastes the transcription with configured paste shortcuts, and then attempts to restore the previous clipboard.
- Auto-enter (`auto_enter`), append trailing space (`append_trailing_space`), translate to English (`translate_to_english`), auto-submit key, audio feedback, typing delay, notifications, and paste shortcuts.
- Paste shortcut choices are `Ctrl+Shift+V`, `Ctrl+V`, and `Shift+Insert`.

## Overlay

- Enabled (`overlay.enabled`).
- Position (default bottom-center): bottom-left, bottom-right, bottom-center, top-left, top-right, top-center, center, left-center, or right-center.
- Size (`overlay.size`): small, medium, or large is still stored for compatibility, but the current webview overlay uses its standard window size unless the selected theme declares valid `overlay_width` and `overlay_height` in its manifest.
- Margin, audio sensitivity/boost, theme (default `metaballs3d`), and backend.
- Backend is a custom on/off control: on maps to the cross-platform webview backend and off maps to `none`. Legacy backend strings still fall back in Rust but are not UI choices.

## VAD

VAD settings include backend (`none`, `threshold`, or `silero`), onset frames, hangover frames, and prefill frames. Rust defaults are enabled = true, backend = `none`, threshold = `0.5`, onset = `3`, hangover = `5`, and prefill = `6`.

## LLM

LLM settings are separate from transcription settings. They include enable/disable, LLM provider/model selection, a separate LLM API key field, and prompt templates. Defaults are disabled with Groq provider, model `llama-3.3-70b-versatile`, Groq chat-completions URL, and an empty LLM API key. Builtin LLM provider definitions include Groq (`llama-3.3-70b-versatile`, `llama-3.1-8b-instant`, `mixtral-8x7b-32768`), OpenAI (`gpt-4o`, `gpt-4o-mini`, `gpt-4-turbo`, `gpt-3.5-turbo`), and OpenRouter (`anthropic/claude-3.5-sonnet`, `google/gemini-pro-1.5`, `meta-llama/llama-3.1-70b-instruct`); custom provider definitions are stored locally in `providers.db`.

## Dictionary learning

Dictionary entries and learning controls are on the Dictionary page. Learning modes are disabled, pending/manual, or auto. The default learning mode is `auto` and the default learning threshold is `3`.

## History and advanced

History settings in the UI include retention policy (`never`, `preserve_limit`, `days_3`, `weeks_2`, `months_3`; default `never`) and preserve-limit count (default `100`). The older `history_enabled` / `history_days` config fields still exist in storage defaults (`true` / `30`) but are not Settings-page controls. Advanced settings include text processing, debug mode, and display backend (`auto`, `x11`, `wayland`, `darwin`, `windows`).
