---
title: Settings
layout: default
---

# Settings

Settings are edited in the app and stored locally under the platform config directory. The Settings page is generated from `src/lib/settingsRegistry.ts`; dictionary learning controls also appear on the Dictionary page. The page has six sections: **Transcription**, **Recording & Hotkey**, **Output**, **Overlay**, **History & Privacy**, and **Advanced & About** (collapsed by default). Changes are pending until you press **Save** in the pinned footer; unsaved edits are guarded when leaving the page, closing the window or quitting.

## Transcription

### Transcription source

- **Transcription source** (`active_provider`): **Cloud** (`groq`/`openai`, any non-`local` value) or **Local (on-device)** (`local`). Default is Cloud (`groq`). Cloud sends audio to the configured API; Local runs the selected model inside Voxis and sends no audio anywhere. Switching is pending until Save and does not change `local_backend`.
- If Local is active but `local_backend` is not an installed model (including legacy values from older builds such as `mlx`, `faster-whisper`, or `whisper_cpp`), a warning banner asks you to choose or download a model.
- If neither a Cloud API key nor an installed local model is configured, a setup card appears at the top of the section with links to both options; it disappears once transcription is configured.

### Cloud mode fields

These fields are shown only while Cloud is selected:

- API Key (`api_key`): password field stored locally. For default Groq transcription, paste the raw `gsk_...` key only — no `Bearer ` prefix, no quotes, no extra spaces. Groq keys are created in the [Groq Console](https://console.groq.com/). OpenAI keys commonly look like `sk-...`, but that is only an OpenAI credential-format example, not the expected key for default Groq transcription. Not required in Local mode.
- Model (`model`): cloud Whisper dropdown, default `whisper-large-v3`; the other UI choice is `whisper-large-v3-turbo`. Applies only in Cloud mode.
- Custom Endpoint URL (`api_url_override`): optional, shown in Cloud mode. Blank uses the default Groq-compatible transcription URL; a valid `http(s)://` URL with a host points Voxis at a self-hosted or alternative protocol-compatible endpoint. See [Self-Hosted Transcription](self-hosted-transcription.md).
- Language (`language`): auto-detect plus Russian, English, German, French, Spanish, Chinese, Japanese, Korean, Portuguese, Italian, Dutch, Polish, and Ukrainian. In Local mode the list is filtered to the active installed model's languages, and the control is disabled until an installed model is active.
- Translate to English (`translate_to_english`): shown in this section; in Local mode gated by the active model's capabilities (`nemo_transducer`/GigaAM does not support translate, so it is greyed out).

The legacy `cloud_provider` label is still stored in config for compatibility but is no longer a Settings control — routing follows the endpoint URL.

### Local (on-device) models

The Local panel manages models that run inside the app process via embedded sherpa-onnx. Models are stored under the platform config directory in `models/<id>/` (for example `~/.config/voxis/models/<id>/` on Linux), with `manifest.json` and the model files. Each card shows size, license, languages, whether translate is supported, and its source (`Catalog` or `Imported`).

- **Status**: `Not installed`, `Downloading N% (x / y MB)`, `Installed`, or `Broken` with a localized reason shown inline (`reason_code` from the backend; raw details only in logs).
- **Download / Cancel**: Download fetches the model with a progress bar (percent plus MB done/total). Cancel stops it and shows a neutral "Download cancelled." notice. While a download is running, other model actions are disabled. Downloads keep running when you leave Settings; the global indicator outside Settings shows each active download with percent and Cancel (and stays visible for URL imports that have no card yet).
- **Update**: when the remote catalog has a newer version, the card shows `Update available` and an Update button.
- **Verify**: re-checks every declared file's size and SHA-256 and writes a persistent verification marker; a passing model shows `Verified ✓`. The marker is tied to the current `manifest.json` — editing or replacing the manifest clears the badge until Verify runs again.
- **Select (dirty + Save)**: choosing a model marks it as the pending selection; press **Save** to persist `local_backend` and switch `active_provider` to `local`. The card shows `Selected` (pending) or `Active` only when the persisted config points at it — never while Cloud is active.
- **Delete**: destructive action with an in-app confirmation dialog (`Cancel` / `Delete`). Deleting the active local model resets `active_provider` to `groq` (Cloud). Deleting a model while a recording is using it fails with a busy error until that recording finishes, and a broken catalog model offers `Re-download` alongside `Delete`.
- **On disk**: total size of installed models, shown above the list (real `Installed.size`, not 0 for broken cards).
- **Check catalog updates**: hidden in shipped builds (remote catalog URL/SHA are not configured); when unconfigured the panel shows an honest "not configured in this build" notice instead of a network-blame error. The bundled catalog and installed models keep working.
- **Import model**: accepts a folder path or an `https://` manifest URL. `http://` is rejected. **Choose folder…** opens the native directory picker; on Linux GTK pickers the `Ctrl+L` path entry can leave the list empty and disable Open — paste the absolute folder path into the import field instead and press Import. Imported models cannot reuse a catalog id or an existing id (re-importing a catalog id offers Re-download); missing/non-folder paths report specific localized errors; folders without `manifest.json` auto-detect `nemo_transducer` or `whisper` layouts.
- **Capability gating**: Settings gates the Language and Translate to English controls to the active installed local model. A missing active model disables language/translate with a note to select an installed model.

## Recording & Hotkey

- Hotkey (`hotkey`): Right/Left Ctrl, Right/Left Alt, platform Super/Cmd/Win keys, or F8-F12 in the UI, plus a reset-to-default button. A change applies after Save; the status bar and onboarding copy show the configured hotkey. Rust validation also accepts additional single keys and modifier combos.
- Activation mode (`hotkey_mode`): `Hold to talk` or `Toggle (tap to start/stop)`.
- Audio Device (`audio_device`): `Default` or a listed device from `list_audio_devices`, with a **Test microphone** action that really probes the default input and reports a localized error when no capture device is available.
- Hold Threshold (`hotkey_hold_ms`): default 300 ms.
- Voice activity filter (skip silence): one switch backed by `vad.enabled` + `vad.backend`. ON writes `enabled=true, backend=silero` (Silero VAD ships with the app); OFF writes `enabled=false, backend=none`. Legacy configs with `enabled=true, backend=none` read as OFF.

## Output

- Auto-type (`auto_type`): enabled by default. When enabled, text is typed directly; when a Voxis window itself is focused, the transcription is copied to the clipboard and not typed or pasted into Voxis.
- Clipboard paste mode: when auto-type is disabled, the app saves the clipboard, copies/pastes the transcription with configured paste shortcuts, and then attempts to restore the previous clipboard. The same own-window guard applies (clipboard-only when a Voxis window is focused).
- Auto-submit after typing (`auto_submit_key`) and Append trailing space (`append_trailing_space`).
- Audio feedback (`audio_feedback`): enable beeps and volume.
- Paste shortcut choices are `Ctrl+Shift+V`, `Ctrl+V`, and `Shift+Insert` (paste shortcuts are configured in config; shown in Advanced when relevant).
- LLM post-processing (`llm.*`): a card here (collapsed while disabled). When enabled it shows provider/model/API key rows, the prompt selector with `Manage prompts…`, and custom providers add/edit/remove. `llm.api_key` is required for post-processing; the fallback to the main transcription key applies only to suggestion generation (the placeholder and description say so). Suggestions honor `llm.api_url`/`llm.model`. Provider/model defaults: Groq, `llama-3.3-70b-versatile`.
- Legacy `auto_enter`, `typing_delay`, and `notifications` remain in config for compatibility but are not UI controls (they have no runtime effect).

## Overlay

- Enabled (`overlay.enabled`): canonical on/off; on persists `overlay.backend=webview`, off persists `none`. Legacy backend strings still read as on.
- Position (default bottom-center): bottom-left, bottom-right, bottom-center, top-left, top-right, top-center, center, left-center, or right-center.
- Margin (`overlay.margin`) in pixels and theme (default `metaballs3d`).
- Overlay drag/resize grip labels and tooltips follow the UI language (EN/RU).
- The overlay window is hidden while idle, shows a state surface (text + icon + color) while recording/transcribing/queued, is click-through while visible (except theme preview, which is interactive so drag/resize grips work), and honors `prefers-reduced-motion` (static frame for animated themes). Theme preview hides the idle window again when you leave Settings.
- Legacy `overlay.size` and `overlay.audio_boost` are stored for compatibility only — not UI controls, no runtime effect.

## History & Privacy

- Save transcription history (`history_enabled`): toggle; when off, new transcriptions are not added to History.
- History retention (`retention_period`): `never` (default), `preserve_limit` (recent entries only), `days_3`, `weeks_2`, `months_3`.
- Recent limit (`retention_limit`, default 100): only available when retention is `preserve_limit`; requires a value of at least 1. `0` never wipes history — legacy `preserve_limit`+0 configs are normalized to `never` on load.
- Cleared history and deleted dictionary entries require an in-app confirmation dialog.

## Advanced & About

Collapsed by default. Contains:

- VAD backend (`none`/`threshold`/`silero`), onset frames, hangover frames, prefill frames (default 6).
- Timings: Silence auto-stop (`silence_timeout_ms`), Max recording length (`max_recording_ms`), Hold threshold is in Recording, Minimum recording length (`min_recording_ms`, default 0 = off).
- Debug mode and display backend override (`backend`: `auto`/`x11`/`wayland`/`darwin`/`windows`, stored for compatibility).
- **Export Diagnostics**: writes a redacted diagnostics bundle; the result is shown localized (copy/reveal action, destination path in tooltip) with loading/success/error states.
- Crash diagnostics status: runtime notice shown only when a crash report exists.
- Paste shortcuts and Always-on microphone (`always_on_microphone`): enabled on macOS; disabled with "Not supported on this platform" on Linux/Windows.
- **Export profile** (`profile_share`): export-only, OS-aware destination path with localized validation and loading/success/error states.
- **Check for Updates**: click-only (no auto-check on start) with idle / checking / up-to-date / available / error states and neutral localized errors.
- Version, **Run onboarding again** (resets `first_run_completed` without touching the rest of the config and opens onboarding), and **Quit Voxis**. Closing the window with the X button or Esc hides to tray when a tray host is available, otherwise quits; hiding with unsaved Settings changes asks first.

The old `shortcut_bindings` editor is hidden until real rebinding support lands (`hotkey` is the single active binding); `dictionary.path` / `history_days` remain config-only fields.
