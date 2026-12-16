---
title: Security
layout: default
---

# Security

Do not commit API keys, access tokens, local SQLite databases, provider definitions, prompts, failed-audio retry files, logs, debug audio, or generated user data.

Runtime credentials must stay local and should be configured through the app settings UI / local config storage. The application does not automatically load API keys from environment variables.

Local runtime data includes `config.db`, `history.db`, `dictionary.txt`, `corrections.db`, `providers.db`, `prompts.db`, `failed_audio/`, `debug/`, `logs/`, `themes/`, and `models/` (local ASR models) under the platform config directory.

## Local models and on-device transcription

In **Local (on-device)** mode, recorded audio is transcribed by a model running inside the app process and is not sent to Groq or any other server. No API key is needed on that path. Model files are stored under the platform config directory in `models/<id>/` (`manifest.json`, model files, and a `.verified` marker).

Downloads and model imports treat manifests as user-trusted input:

- **SHA-256 is integrity, not authenticity.** The hashes live inside the manifest, so verification proves the downloaded/copied bytes match the manifest, not that the manifest came from a trusted party. Treat a manifest URL (or imported folder) as code-execution-equivalent input — the files are native ONNX model data — and only import from sources you trust.
- **HTTPS only.** Manifest URLs and file URLs must start with `https://`; `http://` is rejected and redirects cannot downgrade the scheme. The optional remote catalog URL is SHA-256 pinned at build time.
- Model files are never included in exported profiles — only the provider selection and model id travel.

## Theme code trust boundary

Overlay themes are executable JavaScript loaded into the app webview. They are trusted by design and are not sandboxed. Only install themes from sources you trust, and review `theme.js` before using third-party themes.

Before publishing, scan for real credentials.

```bash
git grep -InE '(ghp_|gho_|github_pat_|sk-[A-Za-z0-9]|GROQ_API_KEY|OPENAI_API_KEY|ANTHROPIC_API_KEY|access[_-]?token|api[_-]?key|secret)' -- . \
  ':(exclude)bun.lock' ':(exclude)bun.lockb'
```

If a real credential was ever committed to a public repository, rotate or revoke it immediately. Removing it from the current tree is not enough if the old Git history is public.

When debug mode is enabled, Voxis stores transcription metadata in
`debug/debug_log.jsonl` and keeps the three most recent WAV files. WAV files
are rotated automatically, but the JSONL log is append-only until you clear
all debug data. Disable debug mode during normal use and clear debug files
before sharing diagnostics.
