---
title: Voxis Documentation
layout: default
---

# Voxis

Voxis is a blazing fast desktop voice dictation app built with Tauri v2, React 18, TypeScript, and Rust.

The app records audio from a selected input device, transcribes it through a cloud Whisper-compatible client (default Groq endpoint) or a built-in in-process local model, optionally applies dictionary and LLM post-processing, and outputs the final text by auto-typing or clipboard paste.

## Features

* Built-in on-device transcription with no server, Python, or Docker: GigaAM-v4 for Russian/English (~247 MB) and optional Whisper large-v3-turbo for 99 languages + translate (~1.04 GB).
* Local mode keeps audio on your machine; manage models in **Settings → Transcription → Local (on-device)**.
* Cloud transcription through any OpenAI-compatible `/audio/transcriptions` endpoint (Groq by default) or the built-in local engine.
* Native hotkeys, VAD, dictionary replacements, LLM post-processing, history, and editable overlay themes.

## Navigation

* [Installation](installation.md)
* [Usage](usage.md)
* [Settings](settings.md)
* [Themes](themes.md)
* [Self-Hosted Transcription](self-hosted-transcription.md)
* [Development](development.md)
* [Security](security.md)
* [Troubleshooting](troubleshooting.md)

---
<div style="text-align: right;">
  <a href="./ru/" style="text-decoration: none; font-weight: bold;">🇷🇺 Читать на русском</a>
</div>
