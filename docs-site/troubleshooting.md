---
title: Troubleshooting
layout: default
---

# Troubleshooting

## No transcription or empty output

1. Verify that the app settings contain a transcription API key (not needed in Local mode when an installed model is active).
2. Check that the selected audio input device actually produces sound.
3. On Linux/PipeWire, try setting the working microphone as the system default input and select `Default` in Voxis.
4. If VAD is enabled, switch the VAD backend to `Off (no filtering)` or tune onset/hangover/prefill so speech is not trimmed away.
5. Remember that recordings shorter than the minimum captured-audio duration are dropped before API submission. The default is 300 ms after VAD.
6. Check app logs in the platform config directory's `logs/` directory and debug files in `debug/` when debug mode is enabled.

## Wrong microphone on Linux

The device names shown by ALSA/CPAL may differ from the names shown by KDE/PipeWire. A working PipeWire input can be selected as system default with `wpctl set-default <id>`, then Voxis can use `Default`.

Useful commands:

```bash
wpctl status
pactl list sources short
arecord -l
```

## Permissions

Microphone permission is required for recording. Auto-typing and global hotkeys may also require OS accessibility/input permissions. The app includes permission commands and a permission banner that can request microphone/accessibility permission and open the relevant system settings where supported.

## Theme changes do not appear

User themes are preserved on startup. If a v2 theme already exists in the user themes directory, updating the bundled copy alone will not overwrite it. Copy updated `theme.js` and `theme.json` into the user theme directory, then reload/reselect the theme or use Reload + Preview.

## Missing API key after setting environment variables

The application stores API keys in local config and does not automatically read `GROQ_API_KEY` or `OPENAI_API_KEY` from the shell. Enter keys in Settings.

## Local models (on-device)

- **Download stuck or connection dropped:** progress updates about 10 times a second and continues in the global indicator while you navigate away from Settings. If the connection drops, click **Download** again — files larger than 8 MB resume from their `.part` file when the server supports HTTP Range requests; if the server ignores Range or the file changed, that file restarts from zero. **Cancel** discards the partial staging directory, so the next download starts from zero.
- **Model shows Broken or Verify fails:** a file is missing, has the wrong size, or its SHA-256 no longer matches. Click **Verify** to re-check. If it still fails, **Delete** the model and download or re-import it. For imported models, ensure the manifest `id` matches the folder name and every listed file is present.
- **"Not enough disk space":** downloads check free space against the sum of the model's files before starting. Delete unused models (the **On disk** line shows the installed total) or free space. Sizes are roughly 247 MB for GigaAM-v4 and ~1.04 GB for Whisper large-v3-turbo, plus temporary staging during download.
- **SHA-256 or size mismatch during download:** the download was corrupted or the server sent unexpected bytes. Retry; cancelled or integrity-failed downloads remove their staging files. For BYO manifests, make sure `size` and `sha256` match the actual files.
- **"This model layout is not supported" (`unsupported_architecture`) or `feature_dim_mismatch` (BYO):** imported folders must use a NeMo transducer (`encoder*.onnx`, `decoder*.onnx`, `joiner*.onnx`, `tokens.txt`) or Whisper (`*encoder*.onnx`, `*decoder*.onnx`, `*tokens*.txt`) layout, or include a valid `manifest.json`. If the encoder expects a different feature dimension, set `runtime.feature_dim` in the installed `manifest.json` (64 for GigaAM, 80 for Whisper). A custom model id cannot collide with a catalog id.
- **"Audio is too long for local transcription (maximum 30 minutes)" (`audio_too_long`):** split long recordings into shorter ones; local inference also times out after 5 minutes per request. The cloud 25 MB upload limit does not apply in Local mode.
- **"The model is in use" (`busy`):** the model is still serving a recording (or a timed-out inference is finishing). Wait for the current transcription to finish, then retry delete/reinstall/select. Switching models mid-recording does not break the in-flight recording.
- **Local selected but nothing works / "choose a model" banner:** Local is active but `local_backend` points to an uninstalled or legacy value (`mlx`, `faster-whisper`, `whisper_cpp`, or a model from another machine's profile). Download or **Select** an installed model; importing a profile never copies model files.
- **"Check catalog updates" fails (`catalog_unavailable`) / offline:** the shipped build has no remote catalog URL configured, or you are offline. Bundled catalog downloads and installed models keep working without the network; a previously cached remote catalog is used when present.
- **Engine load or timeout errors:** confirm the model is **Installed** and **Verified ✓**. Low-memory machines may fail to load Whisper turbo (~2.2 GiB RSS); GigaAM-v4 uses much less memory.

## Provider selection confusion

**Transcription source** (`active_provider`) is **Cloud** or **Local (on-device)**; cloud fields are hidden in Local mode, and `local_backend` picks the installed local model. In Cloud mode the Provider setting offers Groq and OpenAI labels, but the current transcription client does not route by that label; it uses the default Groq-compatible transcription URL unless a Custom Endpoint URL is set in Settings → Provider → "Custom Endpoint URL (Advanced)" (stored as `api_url_override`; also settable by tests or a custom build). Use a Groq `gsk_...` key for the default endpoint. OpenAI `sk-...` is only an example of OpenAI credential format. LLM provider settings are separate from transcription and support builtin Groq, OpenAI, and OpenRouter chat-completions providers plus custom provider definitions. To point Voxis at a self-hosted or alternative transcription endpoint via `api_url_override`, see [Self-Hosted Transcription](self-hosted-transcription.md).

## Build failures on Linux

Install Tauri/WebKitGTK and audio development dependencies for your distribution. The GitHub test workflow lists the Ubuntu packages used in CI: `libgtk-3-dev`, `libwebkit2gtk-4.1-dev`, `libappindicator3-dev`, `librsvg2-dev`, `patchelf`, and `libasound2-dev`.
