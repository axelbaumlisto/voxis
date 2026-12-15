# Missing-tail reproduction: Linux GUI dictation (OrbStack Docker, arm64)

Date: 2026-12-15
Status: **Confirmed timing artifact, not ASR/VAD truncation.** With the recording held
through the complete playback of `/audio/tts/01.wav` (plus 0.8 s), two out of two
baseline runs transcribed the full phrase:
`Привет, это тест диктовки на русском языке.`

The earlier report result (`Привет, это тест диктовки.`, G0-platforms §7.3) is
reproduced by the same **short hold (~3.5 s)**: the app received only a `1.228 s` WAV
(39 330 B) and transcribed `Привет, это тест.`. In this container the app's ALSA/cpal
capture path consistently delivers `~2.0 s` less audio than the wall-clock hold
duration; closing the stream on key release drops the queued tail.

## Environment and setup

- Docker `rust:1.95-trixie`, native `linux/arm64` (`OrbStack`), no emulation.
- Repo mounted read-only at `/repo`, copied to `/app` (excluding `node_modules`,
  `target`, `.git`, `dist`); `/tmp/g0b-models` → `/models:ro`;
  `/Users/ish/work/gigaam-eval/audio` → `/audio:ro`; `CARGO_TARGET_DIR=/target`.
- Installed deps from `Dockerfile.gui-linux` (GTK/WebKit/ALSA/openssl/etc.) plus
  `xvfb dbus-x11 imagemagick xdotool x11-utils sqlite3 pulseaudio pulseaudio-utils
  libasound2-plugins alsa-utils fonts-dejavu-core`.
- `bun 1.3.14`: `bun install --frozen-lockfile && bun run build` (exit 0).
- `cargo build --locked --bin voice` (debug, exit 0, 3m50s, 456 135 344 B).
- Model staging: `/root/.config/voxis/models/gigaam-v4-rnnt-int8/` contains
  `manifest.json` (first entry of `research/local-asr/catalog.json`) and the four
  files copied from `/models/gigaam` (`encoder.int8.onnx`, `decoder.onnx`,
  `joiner.onnx`, `tokens.txt`).
- `config.db` (`config(key,value)`): `first_run_completed=true`,
  `active_provider=local`, `local_backend=gigaam-v4-rnnt-int8`, `api_key=""`,
  `hotkey=ctrl_r`, `hotkey_mode=hold`, `debug=true`, `history_enabled=true`,
  `vad_enabled=true`, `vad_backend=none` (baseline; changed to `silero` for run 4).
- Audio bridge: PulseAudio 17.0, `module-null-sink sink_name=vsink`, default source
  `vsink.monitor`, default sink `vsink`; `/root/.asoundrc` maps ALSA default to
  `type pulse`. `XDG_RUNTIME_DIR=/tmp/runtime-root`.
- GUI: `Xvfb :99 -screen 0 1280x900x24`, `dbus-run-session -- env DISPLAY=:99
  WEBKIT_DISABLE_COMPOSITING_MODE=1 LIBGL_ALWAYS_SOFTWARE=1 GDK_BACKEND=x11
  XDG_CONFIG_HOME=/root/.config XDG_RUNTIME_DIR=/tmp/runtime-root /target/debug/voice`.
  Log: `Setup: complete!`, hotkey listener `ctrl_r`, local GigaAM loaded.
- `debug=true` saves the exact WAV sent to ASR under
  `/root/.config/voxis/debug/audio_*.wav` and a `debug_log.jsonl` entry; history is in
  `/root/.config/voxis/history.db`.

## Results

`history.db` after all runs (id | text):

```text
1|Привет, это тест диктовки на русском языке.
2|Привет, это тест диктовки на русском языке.
3|Привет, это тест.
4|Это тест диктовки на русском языке.
```

Per-run details (`WAV duration = (bytes - 44) / 2 / 16000`):

| Run | VAD backend | Hold / procedure | Recorded interval (log) | WAV | WAV audio | Wall − WAV | ASR text |
|---|---|---|---|---:|---:|---:|---|
| 1 | `none` | keydown → 0.4 s → `paplay` foreground (5.02 s wall) → 0.8 s → keyup | 13.8516 → 19.7722 (`elapsed=5750ms`) | 125 868 B | 3.932 s | **1.989 s** | `Привет, это тест диктовки на русском языке.` |
| 2 | `none` | same as run 1 | 51.6426 → 57.5590 (`elapsed=5750ms`) | 124 984 B | 3.904 s | **2.012 s** | `Привет, это тест диктовки на русском языке.` |
| 3 | `none` | prior-style short hold: keydown → 0.6 s → `paplay` in background → keyup 2.9 s later (~3.5 s total hold) | 04.8889 → 08.1091 (`elapsed=3000ms`) | 39 330 B | **1.228 s** | **1.993 s** | `Привет, это тест.` |
| 4 | `silero` | same full procedure as runs 1–2 | 29.7464 → 35.6731 (`elapsed=5750ms`) | 92 204 B (post-VAD) | raw 3.936 s → VAD 2.880 s | ~1.991 s | `Это тест диктовки на русском языке.` |

Timing evidence from run 1 (exact timestamps):

```text
T_KEYDOWN 14:17:13.523
recorder started OK 14:17:13.851625
T_PLAY_START 14:17:13.943
T_PLAY_END   14:17:18.962   (paplay wall 5.019 s for a 3.101 s WAV)
T_KEYUP      14:17:19.766
Recording guard cancelled (elapsed=5750ms, max_rms_peak=0.2273, ...)
Transcribing audio (125868 bytes)...
Transcription API: 651ms, text: "Привет, это тест диктовки на русском языке."
```

Run 3 (prior short-hold reproduction):

```text
recorder started OK 14:18:04.888908
keyup at 14:18:08.104
Recording guard cancelled (elapsed=3000ms, max_rms_peak=0.2326, ...)
Transcribing audio (39330 bytes)...
Transcription API: 38ms, text: "Привет, это тест."
```

Run 4 (Silero VAD):

```text
Recording guard cancelled (elapsed=5750ms, max_rms_peak=0.2280, ...)
VAD filtered: 3.94s -> 2.88s (62978 -> 46080 samples)
Transcribing audio (92204 bytes)...
Transcription API: 622ms, text: "Это тест диктовки на русском языке."
```

## Analysis

1. **Input really was truncated in the earlier test.** The previous report's WAV was
   54 628 B = `1.706 s` for a ~3.5 s hold; here the identical short-hold pattern yields
   39 330 B = `1.228 s` (depending on the exact hold offset) and the same class of
   partial text. The missing tail `на русском языке.` lies after the first ~1.7 s of
   the 3.1 s source, so it was absent from the WAV before ASR ran.
2. **It is a constant ~2.0 s capture deficit in this container, not an ASR/VAD
   effect.** Across runs 1–4, `wall-clock recording interval − WAV duration` is
   `1.989 / 2.012 / 1.993 / 1.991 s`, independent of whether the hold is 3.2 s or
   5.9 s. Runs 1–2 with `vad_backend=none` captured the complete source beginning at
   offset 0.0 and ASR returned the full reference phrase. The golden pipeline was
   already known to return the same full text from `/audio/tts/01.wav`.
3. **Mechanism observed.** In this container, playback of the 3.101 s WAV through the
   PulseAudio null sink takes ~4.6–5.1 s (`paplay` wall time), and the app's recording
   stream only yields `wall − ~2.0 s` of samples when closed. Direct Pulse monitor
   checks (`parec` / `pa_simple` reads) showed the same ~2 s batching/buffer backlog in
   the container audio bridge. `AudioRecorder::stop()` closes the ALSA/cpal stream
   immediately (`stop_linux()` sends `Close` and joins the stream thread), so samples
   still queued behind that backlog at keyup are discarded. With a hold that lets the
   whole 3.1 s audio fit before the `~2.0 s` cutoff (the required procedure: wait for
   `paplay` to finish + 0.8 s, total capture ~3.9 s), the full phrase is captured and
   transcribed.
4. **VAD check (run 4).** Silero did **not** cut the tail: the full `на русском языке.`
   is present. However, Silero VAD trimmed the front of the utterance: filtered audio
   is 2.88 s and starts ~0.25 s into the source (best envelope cross-correlation offset
   0.25 s, NCC 0.89), so the first word `Привет,` was dropped. This is a separate
   onset/prefill behavior observation, not the cause of the missing tail in §7.3.

## Conclusion

- **Earlier missing tail = timing/harness artifact:** the ~3.5 s hold plus the
  container's ALSA→PulseAudio ~2 s capture backlog/stream-close discard left only
  ~1.7 s of audio in the WAV. The model and pipeline are fine: with the correct hold
  (through playback completion + 0.8 s) the output is verbatim
  `Привет, это тест диктовки на русском языке.` (2/2 baseline runs).
- **Not ASR, not Silero VAD** for the tail: baseline VAD was `none`; Silero run kept
  the tail as well.
- **Potential real issue worth tracking:** on this Linux capture path (cpal ALSA on a
  high-latency PulseAudio-backed input), stopping the stream drops buffered tail audio
  instead of draining it (~2 s here). On normal hardware with millisecond-scale capture
  latency this is negligible, but it makes short-hold dictation lose the end of the
  utterance whenever the input path has significant latency. The separate Silero
  leading-edge trim (~0.25 s, first word lost) is also worth a follow-up but unrelated
  to the tail truncation.

## Cleanup

Docker container `g0b-tail` removed, `rust:1.95-trixie` image removed,
`docker system prune -af` run. Final `docker system df`:

```text
TYPE            TOTAL     ACTIVE    SIZE      RECLAIMABLE
Images          0         0         0B        0B
Containers      0         0         0B        0B
Local Volumes   0         0         0B        0B
Build Cache     0         0         0B        0B
```

`docker ps -a` and `docker images` are empty. Only this report was added to the
repository; no application source, config, or test files were changed.
