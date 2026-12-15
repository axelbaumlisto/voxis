# Real-audio-device E2E: Linux GUI dictation in Docker with `/dev/snd` passthrough

Date: 2026-12-15, repo `2ba0359` (working tree clean before this report).
Host: macOS arm64 (OrbStack, Docker 29.8.2, linux/arm64). Container: `rust:1.95-trixie`
(native arm64), `--device /dev/snd`, repo copied into `/app` (host repo untouched),
`CARGO_TARGET_DIR=/target`, models `/models:ro`, audio `/audio:ro`.

Verdict: **PASS** — real Linux `voice` GUI (debug build, no linker workarounds) recorded
through the passed-through virtio-snd card and produced the exact target phrase in
`history.db` in both variants (VAD off and VAD Silero on). Caveat: the physical
microphone path worked initially and then went digital-zero because the host MacBook
lid was closed (`AppleClamshellState=Yes`); live dictation was therefore run with
PulseAudio's **monitor of the real `plughw:0,0` sink** as the capture source (explicitly
allowed fallback), while playback went through the real audio device.

## 1. Device visibility in container

`docker run --device /dev/snd` exposes the OrbStack virtio-snd card inside the container:

```text
# ls -l /dev/snd
crw-rw---- 1 root 18 116,  0 controlC0
crw-rw---- 1 root 18 116, 24 pcmC0D0c
crw-rw---- 1 root 18 116, 16 pcmC0D0p
crw-rw---- 1 root 18 116, 33 timer

# arecord -l
card 0: SoundCard [VirtIO SoundCard], device 0: virtio-snd [VirtIO PCM 0]
  Subdevices: 1/1

# aplay -l
card 0: SoundCard [VirtIO SoundCard], device 0: virtio-snd [VirtIO PCM 0]
  Subdevices: 1/1
```

(`/proc/asound` is masked in the container; OrbStack VM `orbctl run` shows
`0 [SoundCard]: virtio-snd - VirtIO SoundCard`.)

## 2. Audio path checks (RMS evidence)

`/tmp/rms.py` / `/tmp/rmsraw.py`: RMS and peak normalised to full scale.

**Direct ALSA capture while playing 16 kHz mono `/audio/tts/01.wav` via `aplay -D default`**
(this was the REAL mic picking up the MacBook speakers acoustically):

| Capture | RMS | Peak |
|---|---:|---:|
| `arecord -D plughw:0,0` 2 s, no playback (noise floor) | 0.0014 | 0.0059 |
| `arecord -D plughw:0,0` 4 s while `aplay -D plughw:0,0 01.wav` | 0.0209 | 0.1160 |
| `arecord -D default` 4 s while `aplay -D default 01.wav` | 0.0217 | 0.1194 |

Both `aplay` and `arecord` exited 0; full-duplex works on virtio-snd. After ~15:23 UTC
all captures on the card became **exact digital zero** (`rms=0.0000 peak=0.0000`) even
with `arecord` alone and with host `afplay` playing. Root cause is host-side, not the
container: `ioreg -r -k AppleClamshellState` reports `AppleClamshellState = Yes` (lid
closed → built-in mic muted/disconnected), host `ffmpeg -f avfoundation` also records
silence, and OrbStack Helper logs show input started on `BuiltInMicrophoneDevice` but
providing zeros. A full OrbStack stop/start and container restart did not restore it.
The same clamshell condition also explained the app's first attempt failing its
"2000 ms of exact digital silence" recording guard.

**PulseAudio 17.0 fallback (real device sink + its monitor source):**

```text
pactl load-module module-alsa-sink   device=plughw:0,0 sink_name=real_sink rate=48000 channels=2
pactl load-module module-alsa-source device=plughw:0,0 source_name=real_mic rate=48000 channels=1
pactl set-default-sink real_sink
pactl set-default-source real_sink.monitor
```

Sinks/sources: `real_sink` (module-alsa-sink, s16le 2ch 48000 Hz),
`real_sink.monitor`, `real_mic` (module-alsa-source). `/root/.asoundrc` maps ALSA
`default` → `type pulse` so cpal uses PulseAudio.

| Capture | RMS | Peak |
|---|---:|---:|
| `parec --device=real_sink.monitor`, while `paplay --device=real_sink 01.wav` (4.07 s) | 0.1116 | 0.5399 |
| `parec --device=real_mic`, while `paplay --device=real_sink 01.wav` (4.12 s) | 0.0000 | 0.0000 |
| cpal probe `default` (via ALSA pulse) 4 s, while `paplay --device=real_sink 01.wav` | 0.1138 | 0.5394 |

cpal probe: `nonzero=272666/346162` samples; `default_input_config` =
44100 Hz / 2 ch / F32. Note cpal 0.15.3 `Device` opens both playback and capture
handles on the named ALSA device, so while cpal holds raw `hw:0,0`/`default` a
concurrent `aplay -D plughw:0,0` fails with `Device or resource busy`; through the
PulseAudio ALSA plugin this is harmless.

## 3. Build and app staging

- `bun install --frozen-lockfile` + `bun run build` (bun 1.3.14) and
  `cargo build --locked --bin voice` (debug, no `RUSTFLAGS`, no linker workaround) →
  exit 0, `/target/debug/voice` 457,093,704 B.
- `~/.config/voxis/models/gigaam-v4-rnnt-int8/`: `encoder.int8.onnx`, `decoder.onnx`,
  `joiner.onnx`, `tokens.txt` from `/models/gigaam` + `manifest.json` (entry 0 of
  `catalog.json`).
- `~/.config/voxis/config.db` (`config(key,value)`):
  `first_run_completed=true`, `active_provider=local`, `cloud_provider=local`,
  `local_backend=gigaam-v4-rnnt-int8`, `api_key=""`, `hotkey=ctrl_r`,
  `hotkey_mode=hold`, `auto_type=false`, `notifications=false`,
  `vad_prefill_frames=6`.
- GUI: `Xvfb :99 -screen 0 1280x900x24`; app under
  `dbus-run-session -- env DISPLAY=:99 WEBKIT_DISABLE_COMPOSITING_MODE=1
  LIBGL_ALWAYS_SOFTWARE=1 GDK_BACKEND=x11 XDG_CONFIG_HOME=/root/.config
  XDG_RUNTIME_DIR=/tmp/runtime-root /target/debug/voice`. Window `Voxis` found via
  `xdotool search --name Voxis` (`2097155`); startup log shows
  `Hotkey listener started: ctrl_r`, `Setup: complete!`, `Loaded 0 history entries`.
- Dictation sequence (both variants): `xdotool keydown Control_R` → 0.5 s →
  `paplay --device=real_sink /audio/tts/01.wav` (blocks ~3.7 s for the 3.1 s clip,
  playback through the real ALSA device) → 0.8 s → `xdotool keyup Control_R` →
  wait for transcription → read `history.db`.

## 4. Results per variant

### Variant A — VAD disabled (`vad_enabled=false`, `vad_backend=none`)

- Key down 15:29:11.70Z; recorder started on `device=default` 15:29:12.02Z
  (`recorder started OK`); key up 15:29:16.24Z.
- Guard: `Recording guard cancelled (elapsed=4000ms, max_rms_peak=0.2303,
  last_window_silent_fraction=0.00)`.
- `Transcribing audio (130438 bytes)...` (≈4.07 s at 16 kHz mono i16);
  `Transcription API: 644ms, text: "Привет, это тест диктовки на русском языке."`
- `history.db`: `1|Привет, это тест диктовки на русском языке.|2026-12-15 15:29:17|`

### Variant B — VAD enabled (`vad_enabled=true`, `vad_backend=silero`, `vad_prefill_frames=6`)

- Key down 15:29:37.43Z; recorder started 15:29:37.77Z; key up 15:29:41.99Z.
- Guard: `elapsed=4000ms, max_rms_peak=0.2303, last_window_silent_fraction=0.00`.
- `VAD filtered: 4.07s -> 3.24s (65196 -> 51840 samples)`
  (Silero model resolved from `/app/src-tauri/resources/silero_vad_v4.onnx`).
- `Transcribing audio (103724 bytes)...`; `Transcription API: 60ms, text:
  "Привет, это тест диктовки на русском языке."`
- `history.db`: `2|Привет, это тест диктовки на русском языке.|2026-12-15 15:29:42|`

Screenshot `research/local-asr/real-device-container-dictation.png` (1280×900, taken
after variant B) shows the History page with both entries rendering the full phrase
«Привет, это тест диктовки на русском языке.».

## 5. Blockers / caveats

1. **Physical mic is not usable while the host lid is closed.** It did work briefly
   (acoustic loopback RMS 0.0209/0.0217), then the host built-in mic started returning
   exact zeros (`AppleClamshellState=Yes`). Both variants therefore used the real-device
   PulseAudio sink monitor (`real_sink.monitor`), not the acoustic mic path. The real
   playback device was in the loop (`module-alsa-sink` on `plughw:0,0`), and the
   delivery to the card should still be re-run with the lid open if an acoustic
   mic-to-speaker pass is required.
2. cpal on raw ALSA opens both directions; PulseAudio in the container with
   `~/.asoundrc` → `pulse` is the reliable way to use cpal with "default" on this setup.
3. Non-fatal warning: `arboard` clipboard handoff timeout (no clipboard manager in
   Xvfb); transcription/history unaffected.

## 6. Cleanup

`docker rm -f g0-realdev`, `docker rmi -f rust:1.95-trixie`, `docker system prune -af`.
Final `docker system df`:

```text
TYPE            TOTAL     ACTIVE    SIZE      RECLAIMABLE
Images          0         0         0B        0B
Containers      0         0         0B        0B
Local Volumes   0         0         0B        0B
Build Cache     0         0         0B        0B
```

Repo changes: only this report and
`research/local-asr/real-device-container-dictation.png`.
