---
title: Usage
layout: default
---

# Usage

## Recording flow

1. Press the configured hotkey. The default is Right Ctrl (`ctrl_r`) with a 300 ms hold threshold.
2. Voxis starts recording from the selected audio input device (`Default` unless changed).
3. In hold mode, release the hotkey to stop. In toggle mode, tap once to start and tap again to stop.
4. The captured audio is filtered by VAD if a VAD backend is selected, then queued for transcription (cloud API or local model, depending on **Transcription source**).
5. Recordings shorter than the minimum captured-audio duration are dropped before transcription. The current default is 300 ms after VAD.
6. The app applies dictionary replacements, hallucination filtering for known no-speech phrases, optional translation-to-English request handling (cloud Whisper or a translate-capable local Whisper model), optional LLM post-processing, and output formatting.
7. The final text is auto-typed when auto-type is enabled. Otherwise the app uses clipboard copy/paste with the configured paste shortcuts and attempts to restore the previous clipboard.

The overlay mirrors idle, recording, transcribing, and error states. It also supports press/release dictation on opaque canvas pixels, so transparent areas of larger aquarium-style themes do not start recording.

## Local (on-device) transcription

Voxis can transcribe offline with a model running inside the app process (no server, Python, or Docker).

1. Open **Settings → Transcription** and choose **Local (on-device)** under **Transcription source**.
2. In **Local models**, click **Download** on a catalog model. **GigaAM-v4** (Russian/English, ~247 MB) is the recommended default; **Whisper large-v3-turbo** (~1.04 GB) covers 99 languages and can translate to English, but is much slower on CPU. The first download needs an internet connection; after that, transcription stays on your device.
3. Model cards show **Not installed**, **Downloading N%**, **Installed**, or **Broken** (with the reason). Wait for **Installed**, then click **Select** (it becomes **Active**). If Local is selected with no active installed model, a banner prompts you to choose or download one.
4. Downloads keep running while you navigate elsewhere in the app; the global download indicator outside Settings shows the model, percent, and a Cancel button.
5. Dictate as usual. Recordings go to the local model instead of the cloud API, and no API key is needed in Local mode. Local audio is capped at 30 minutes per recording, and language / translate options are limited to the active model's capabilities.

You can also import your own model folder or `https://` manifest URL from the same panel. See [Settings](settings.md#provider) and the repository reference [docs/LOCAL_MODELS.md](https://github.com/axelbaumlisto/voxis/blob/main/docs/LOCAL_MODELS.md).

## Pages and shortcuts

The main app pages are History (`/` and `/history`), Dictionary (`/dictionary`), and Settings (`/settings`). The first-run flow uses `/onboarding`.

Layout shortcuts are `h` for History, `w` for Dictionary, `s` for Settings, `c` to copy the last transcription, and `Esc` to hide the window. The shortcut handler ignores key presses while typing in inputs or text areas.

## History, dictionary, and failed audio

Transcription history defaults to enabled in config (`history_enabled`, not exposed as a Settings toggle). Saved entries go to local `history.db`. History retention is controlled in Settings (`retention_period` / `retention_limit`). Failed transcriptions are stored in `failed_audio/` with WAV audio and JSON metadata; the storage keeps up to three entries (FIFO) and the History page can retry or dismiss them.

Dictionary entries replace recognized text with preferred spelling or terms. Learning suggestions can be disabled, kept pending for manual approval, or applied automatically depending on dictionary settings.

## Runtime data locations

Runtime data is stored under the platform config directory in a `voxis` folder, for example `~/.config/voxis/` on Linux. Important files/directories include `config.db`, `history.db`, `dictionary.txt`, `corrections.db`, `providers.db`, `prompts.db`, `failed_audio/`, `debug/`, `logs/`, `themes/`, and `models/` (local ASR models, each in `models/<id>/`).
