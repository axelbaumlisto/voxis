#!/usr/bin/env bash
# Voxis Linux container smoke gate (Task 16).
#
# Spins an Arch (or Debian) container with Xvfb + PulseAudio null-sink + a
# TTS fixture WAV + xdotool, launches the real `voice` binary, and exercises
# the container-gate checks from the Settings UI fixes plan:
#
#   - fresh launch provider mode == config.db.active_provider (cloud + local)
#   - no-device hotkey -> one localized error surface (no reflow, no dup)
#   - unconfigured hotkey -> typed missing-api-key + Open Settings -> setup card
#   - retention_limit=0 + 3 rows preserved (and normalized on Save)
#   - corrupt inert config -> Save works
#   - min window size clamp
#   - record via null-sink + fixture WAV -> overlay visible / idle hidden
#   - recording overlay click-through -> click lands on the window below
#   - theme preview hover grips drag/resize persist custom x/y/w/h
#   - cloud 401 localized error; auto-type own-window guard clipboard-only
#   - history_enabled=false skips history
#   - onboarding EN/RU + Skip marks first run complete
#   - VAD legacy enabled=true/backend=none -> off; toggle ON -> enabled=true/backend=silero
#   - Run onboarding again keeps config and opens onboarding
#   - all Settings sections; in-app confirm dialogs (History/Dictionary/Local model)
#   - local model import/verify/delete (tiny offline fixture); catalog download
#     (~247 MB from HuggingFace) and warm-engine unload stay documented SKIPs
#   - diagnostics export success+failure; profile export fail+success
#   - update check idle/error (offline) + available/up-to-date (local fake
#     GitHub endpoint via VOXIS_UPDATE_API_URL)
#   - RU copy/pluralization (1/2/5)
#   - tray no-host non-fatal; single-instance; in-app Quit; Esc quit (no tray)
#
# Native compositor / GTK dialog checks (overlay transparency, click-through
# hit-testing, drag grip, folder picker Ctrl+L, native select popup, History
# search blackout / Margin black-frame) are NOT container-testable under Xvfb
# (no compositor, software GL) — see research/ui-audit/README.md for the
# desktop-compositor manual sign-off checklist.
#
# Usage:
#   scripts/container-smoke.sh [options]
#     --binary PATH       Linux voice binary to mount into the container
#     --version VERSION   Download release vVERSION instead of mounting a binary
#     --image IMAGE       Container image (default: archlinux:latest)
#     --out DIR           Evidence dir (default: research/ui-audit/container-smoke)
#     --fixture-wav PATH  Host WAV fixture to mount (else espeak-ng generates one)
#     --infra-only        Validate container infra only; skip app checks as SKIP
#     --keep-container    Keep the container after the run for inspection
#     -h, --help
#
# Env: VOXIS_BINARY, VOXIS_VERSION, VOXIS_IMAGE, VOXIS_OUT,
#      VOXIS_FIXTURE_WAV, VOXIS_RELEASE_URL, VOXIS_PLATFORM (default
#      linux/amd64; archlinux:latest is amd64-only)
#
# Xvfb/software-GL caveats: no window manager/compositor, no StatusNotifier
# tray host, WebKit runs with WEBKIT_DISABLE_COMPOSITING_MODE=1 and
# LIBGL_ALWAYS_SOFTWARE=1. Esc/X behaviour is therefore the no-tray quit path.
# OCR-based clicks use tesseract (eng+rus) on 2x-upscaled root screenshots.

set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"

# =============================================================================
# Outer (host) mode: start the container, mount the script, re-exec it inside
# =============================================================================
if [ "${1:-}" != "--inside" ]; then
  BINARY="${VOXIS_BINARY:-}"
  VERSION="${VOXIS_VERSION:-}"
  IMAGE="${VOXIS_IMAGE:-archlinux:latest}"
  OUT_DIR="${VOXIS_OUT:-$ROOT_DIR/research/ui-audit/container-smoke}"
  FIXTURE_WAV="${VOXIS_FIXTURE_WAV:-}"
  INFRA_ONLY=0
  KEEP_CONTAINER=0

  usage() { awk 'NR>1 { if ($0 ~ /^set -euo pipefail/) exit; sub(/^# ?/, ""); print }' "$0"; }

  while [ $# -gt 0 ]; do
    case "$1" in
      --binary) BINARY="$2"; shift 2 ;;
      --binary=*) BINARY="${1#*=}"; shift ;;
      --version) VERSION="$2"; shift 2 ;;
      --version=*) VERSION="${1#*=}"; shift ;;
      --image) IMAGE="$2"; shift 2 ;;
      --image=*) IMAGE="${1#*=}"; shift ;;
      --out) OUT_DIR="$2"; shift 2 ;;
      --out=*) OUT_DIR="${1#*=}"; shift ;;
      --fixture-wav) FIXTURE_WAV="$2"; shift 2 ;;
      --fixture-wav=*) FIXTURE_WAV="${1#*=}"; shift ;;
      --infra-only) INFRA_ONLY=1; shift ;;
      --keep-container) KEEP_CONTAINER=1; shift ;;
      -h|--help) usage; exit 0 ;;
      *) echo "Unknown option: $1" >&2; usage >&2; exit 2 ;;
    esac
  done

  if ! command -v docker >/dev/null 2>&1; then
    echo "FAIL: docker is required for scripts/container-smoke.sh" >&2
    exit 2
  fi

  if [ "$INFRA_ONLY" -eq 0 ] && [ -z "$BINARY" ] && [ -z "$VERSION" ]; then
    echo "error: pass --binary PATH or --version VER (or --infra-only)" >&2
    exit 2
  fi
  if [ -n "$BINARY" ] && [ ! -x "$BINARY" ]; then
    echo "error: binary not found or not executable: $BINARY" >&2
    exit 2
  fi
  if [ -n "$FIXTURE_WAV" ] && [ ! -f "$FIXTURE_WAV" ]; then
    echo "error: fixture WAV not found: $FIXTURE_WAV" >&2
    exit 2
  fi

  mkdir -p "$OUT_DIR"
  OUT_DIR="$(cd "$OUT_DIR" && pwd)"

  CONTAINER="voxis-smoke-$$"
  # shellcheck disable=SC2329  # invoked via trap EXIT
  cleanup() {
    if [ "$KEEP_CONTAINER" -eq 1 ]; then
      echo "Container kept: $CONTAINER (docker rm -f $CONTAINER)"
    else
      docker rm -f "$CONTAINER" >/dev/null 2>&1 || true
    fi
  }
  trap cleanup EXIT

  # archlinux:latest publishes amd64 only (area-a/c audits ran it under
  # Rosetta with --platform linux/amd64). Override with VOXIS_PLATFORM for
  # native arm64 images (e.g. Debian on arm64).
  PLATFORM="${VOXIS_PLATFORM:-linux/amd64}"
  docker_args=(
    --name "$CONTAINER"
    --platform "$PLATFORM"
    --shm-size=1g
    -v "$ROOT_DIR/scripts/container-smoke.sh:/smoke/run.sh:ro"
    -v "$OUT_DIR:/out"
  )
  if [ -n "$BINARY" ]; then
    BINARY_ABS="$(cd "$(dirname "$BINARY")" && pwd)/$(basename "$BINARY")"
    docker_args+=(-v "$BINARY_ABS:/opt/voxis/voice:ro")
  fi
  if [ -d "$ROOT_DIR/src-tauri/resources" ]; then
    docker_args+=(-v "$ROOT_DIR/src-tauri/resources:/opt/voxis/resources:ro")
  fi
  if [ -n "$FIXTURE_WAV" ]; then
    FIXTURE_ABS="$(cd "$(dirname "$FIXTURE_WAV")" && pwd)/$(basename "$FIXTURE_WAV")"
    docker_args+=(-v "$FIXTURE_ABS:/fixtures/fixture.wav:ro")
  fi
  if [ -d "$ROOT_DIR/e2e/fixtures/audio" ]; then
    docker_args+=(-v "$ROOT_DIR/e2e/fixtures/audio:/fixtures/audio:ro")
  fi

  inner_args=(--inside --image "$IMAGE" --out /out)
  [ "$INFRA_ONLY" -eq 1 ] && inner_args+=(--infra-only)
  [ -n "$VERSION" ] && inner_args+=(--version "$VERSION")
  [ -n "$FIXTURE_WAV" ] && inner_args+=(--fixture-wav /fixtures/fixture.wav)

  echo "Container: $IMAGE  out: $OUT_DIR"
  if [ "$INFRA_ONLY" -eq 1 ]; then
    echo "Mode: infra-only (app checks will be SKIPped)"
  elif [ -n "$VERSION" ]; then
    echo "Binary: release v$VERSION (downloaded inside the container)"
  else
    echo "Binary: $BINARY (mounted read-only at /opt/voxis/voice)"
  fi

  set +e
  docker run --rm "${docker_args[@]}" "$IMAGE" \
    bash /smoke/run.sh "${inner_args[@]}" 2>&1 | tee "$OUT_DIR/run.log"
  status="${PIPESTATUS[0]}"
  set -e

  echo "Log: $OUT_DIR/run.log"
  exit "$status"
fi

# =============================================================================
# Inner (container) mode
# =============================================================================
shift # --inside
IMAGE="archlinux:latest"
INFRA_ONLY=0
VERSION=""
FIXTURE_ARG=""
EVIDENCE_DIR=""
while [ $# -gt 0 ]; do
  case "$1" in
    --image) IMAGE="$2"; shift 2 ;;
    --version) VERSION="$2"; shift 2 ;;
    --infra-only) INFRA_ONLY=1; shift ;;
    --fixture-wav) FIXTURE_ARG="$2"; shift 2 ;;
    --out) EVIDENCE_DIR="$2"; shift 2 ;;
    *) echo "Unknown inner option: $1" >&2; exit 2 ;;
  esac
done

TMP="${TMPDIR:-/tmp}/voxis-smoke"
rm -rf "$TMP"
mkdir -p "$TMP/logs" "$TMP/scenarios" "$TMP/evidence"
EVIDENCE_DIR="${EVIDENCE_DIR:-$TMP/evidence}"
mkdir -p "$EVIDENCE_DIR"
VOICE_BIN="/opt/voxis/voice"
HTTP_PORT="${VOXIS_HTTP_PORT:-8765}"
HTTP_MODE_FILE="$TMP/http-mode"
RELEASE_FILE="$TMP/release-tag"
HTTP_LOG="$TMP/logs/fake-server.log"

export DISPLAY=:99
export XDG_RUNTIME_DIR="$TMP/runtime-root"
mkdir -p "$XDG_RUNTIME_DIR"
chmod 700 "$XDG_RUNTIME_DIR"
export LIBGL_ALWAYS_SOFTWARE=1
export WEBKIT_DISABLE_COMPOSITING_MODE=1
export GDK_BACKEND=x11
export XDG_CACHE_HOME="$TMP/xdg-cache"
export XDG_DATA_HOME="$TMP/xdg-data"

MAIN_WID=""
OCR_LANG="eng"
APP_PID=""
APP_CFG_DIR=""
APP_LOG=""
PASS_COUNT=0
FAIL_COUNT=0
SKIP_COUNT=0

pass() { PASS_COUNT=$((PASS_COUNT + 1)); printf '[PASS] %s — %s\n' "$1" "${2:-}"; }
fail() { FAIL_COUNT=$((FAIL_COUNT + 1)); printf '[FAIL] %s — %s\n' "$1" "${2:-}"; }
skip() { SKIP_COUNT=$((SKIP_COUNT + 1)); printf '[SKIP] %s — %s\n' "$1" "${2:-}"; }
section() { printf '\n== %s ==\n' "$1"; }

save_evidence() {
  local name="$1" src="${2:-$TMP/screen.png}"
  if [ -f "$src" ]; then cp "$src" "$EVIDENCE_DIR/$name" 2>/dev/null || true; fi
  if [ -n "$APP_LOG" ] && [ -f "$APP_LOG" ]; then
    cp "$APP_LOG" "$EVIDENCE_DIR/$(basename "$APP_LOG")" 2>/dev/null || true
  fi
}

# ---- package installation ---------------------------------------------------
install_packages() {
  section "Installing container dependencies"
  if command -v pacman >/dev/null 2>&1; then
    # --disable-sandbox: Docker's seccomp blocks pacman's Landlock/syscall
    # sandbox (see research/ui-audit/area-a/report.md).
    pacman -Sy --noconfirm --needed --disable-sandbox \
      gtk3 webkit2gtk-4.1 libayatana-appindicator librsvg libsoup3 \
      alsa-lib alsa-plugins alsa-utils dbus \
      xorg-server-xvfb xorg-xwininfo xorg-xev xdotool imagemagick \
      tesseract tesseract-data-eng tesseract-data-rus \
      sqlite python ttf-dejavu curl xclip xdg-utils \
      openbox wmctrl \
      pulseaudio espeak-ng >/dev/null
    # autocutsel is optional and not packaged in every Arch repo/mirror —
    # never abort setup_deps over it; the Xvfb startup starts it if present.
    if ! pacman -S --noconfirm --needed --disable-sandbox autocutsel >/dev/null 2>&1; then
      echo "Note: autocutsel unavailable on this Arch mirror; continuing without it"
    fi
  elif command -v apt-get >/dev/null 2>&1; then
    export DEBIAN_FRONTEND=noninteractive
    apt-get update -qq
    local libs=(libgtk-3-0 libasound2)
    if apt-cache show libgtk-3-0t64 >/dev/null 2>&1; then
      libs=(libgtk-3-0t64 libasound2t64)
    fi
    apt-get install -y --no-install-recommends -qq \
      ca-certificates curl sqlite3 python3 fonts-dejavu-core \
      xvfb xdotool x11-utils imagemagick \
      tesseract-ocr tesseract-ocr-eng tesseract-ocr-rus \
      pulseaudio pulseaudio-utils libasound2-plugins alsa-utils \
      dbus libwebkit2gtk-4.1-0 libayatana-appindicator3-1 librsvg2-2 libsoup-3.0-0 \
      xclip xdg-utils espeak-ng locales openbox wmctrl "${libs[@]}" >/dev/null
    # autocutsel is optional (see Arch branch above).
    apt-get install -y --no-install-recommends -qq autocutsel >/dev/null 2>&1 \
      || echo "Note: autocutsel unavailable via apt; continuing without it"
  else
    echo "Unsupported container distro (need pacman or apt-get)" >&2
    exit 2
  fi

  # Locales for EN/RU WebKit navigator.language (best effort; env LANG is also
  # passed to the app so onboarding RU copy resolves even if localedef fails).
  localedef -i en_US -f UTF-8 en_US.UTF-8 2>/dev/null || true
  localedef -i ru_RU -f UTF-8 ru_RU.UTF-8 2>/dev/null || true
  # Bundle resources where Tauri's resource_dir may look for them.
  if [ -d /opt/voxis/resources ]; then
    mkdir -p /usr/lib/Voxis/resources /usr/lib/voxis/resources
    cp /opt/voxis/resources/* /usr/lib/Voxis/resources/ 2>/dev/null || true
    cp /opt/voxis/resources/* /usr/lib/voxis/resources/ 2>/dev/null || true
  fi
}

# ---- display / dbus / audio -------------------------------------------------
setup_display() {
  section "Starting Xvfb + DBus"
  Xvfb :99 -screen 0 1280x900x24 -nolisten tcp >"$TMP/logs/xvfb.log" 2>&1 &
  XVFB_PID=$!
  local i
  for i in $(seq 1 40); do
    if xdotool getdisplaygeometry >/dev/null 2>&1; then break; fi
    sleep 0.25
  done
  [ "$(xdotool getdisplaygeometry)" = "1280 900" ] || {
    echo "Xvfb failed to start" >&2
    return 1
  }
  DBUS_SESSION_BUS_ADDRESS="$(dbus-daemon --session --fork --print-address=1 2>/dev/null | head -1)"
  export DBUS_SESSION_BUS_ADDRESS
  [ -n "$DBUS_SESSION_BUS_ADDRESS" ] || {
    echo "dbus-daemon failed to start" >&2
    return 1
  }
  # Headless X11 has no CLIPBOARD_MANAGER: arboard owns CLIPBOARD only for
  # ~100 ms while its handover request times out, so a plain `xclip -o` after
  # the fact reads empty. The own-window-guard check therefore runs a tight
  # capture loop DURING the copy window (see
  # check_auto_type_guard_and_clipboard) to prove the real clipboard contents.
  # autocutsel is still started best-effort for other paths.
  if command -v autocutsel >/dev/null 2>&1; then
    # Detach fully (setsid, fds redirected): with -fork the daemon inherits
    # stdout/stderr pipes and a caller capturing this function blocks.
    (setsid autocutsel -selection CLIPBOARD -fork >/dev/null 2>&1 </dev/null &) || true
  fi
  pass "infra: Xvfb 1280x900 + session bus"
}

setup_audio() {
  section "Starting PulseAudio null-sink + TTS fixture"
  cat >"$HOME/.asoundrc" <<'EOF'
pcm.!default { type pulse }
ctl.!default { type pulse }
EOF
  pulseaudio --daemonize=yes --exit-idle-time=-1 --disallow-exit \
    --log-target="file:$TMP/logs/pulse.log" >/dev/null 2>&1 || true
  local i
  for i in $(seq 1 30); do
    if pactl info >/dev/null 2>&1; then break; fi
    sleep 0.25
  done
  if ! pactl info >/dev/null 2>&1; then
    # Some containers need a fresh daemon invocation without --daemonize.
    pulseaudio -D --exit-idle-time=-1 --disallow-exit \
      --log-target="file:$TMP/logs/pulse.log" >/dev/null 2>&1 || true
    sleep 1
  fi
  pactl info >/dev/null 2>&1 || {
    tail -20 "$TMP/logs/pulse.log" 2>/dev/null || true
    return 1
  }
  pactl load-module module-null-sink sink_name=vsink rate=48000 channels=1 \
    sink_properties=device.description=VSink >/dev/null
  pactl set-default-sink vsink
  pactl set-default-source vsink.monitor
  pass "infra: PulseAudio null-sink (vsink + vsink.monitor)"

  local fixture="${FIXTURE_ARG:-}"
  if [ -z "$fixture" ]; then
    if [ -f /fixtures/fixture.wav ]; then
      fixture=/fixtures/fixture.wav
    else
      fixture="$TMP/fixture.wav"
      espeak-ng -w "$fixture" "Testing one two three" >/dev/null 2>&1 || true
    fi
  fi
  if [ ! -s "$fixture" ] && [ -f /fixtures/audio/hello_speech.wav ]; then
    fixture=/fixtures/audio/hello_speech.wav
  fi
  if [ ! -s "$fixture" ]; then
    return 1
  fi
  FIXTURE_WAV="$fixture"
  pass "infra: fixture WAV ready ($(basename "$FIXTURE_WAV"))"

  # Recording input: a low-latency PulseAudio pipe-source fed the fixture PCM
  # on a loop. module-null-sink's monitor has a ~2 s latency tail, which
  # arrives after the app's 2 s dead-stream silence guard and makes every take
  # discard as DeviceSilent. The pipe source delivers samples immediately.
  local vmic_rate vmic_ch
  read -r vmic_rate vmic_ch < <(python3 - "$FIXTURE_WAV" <<'PY'
import sys, wave
with wave.open(sys.argv[1], "rb") as w:
    print(w.getframerate(), w.getnchannels())
PY
)
  VMIC_FIFO="$TMP/vmic.fifo"
  rm -f "$VMIC_FIFO"
  # module-pipe-source creates the FIFO itself; loading it does not block on
  # a writer, so start the paced writer immediately afterwards.
  if pactl load-module module-pipe-source source_name=vmic file="$VMIC_FIFO" \
      format=s16le rate="$vmic_rate" channels="$vmic_ch" >/dev/null 2>>"$TMP/logs/pulse.log"; then
    python3 - "$FIXTURE_WAV" "$VMIC_FIFO" "$vmic_rate" "$vmic_ch" >"$TMP/logs/vmic.log" 2>&1 <<'PY' &
import sys, time, wave
fixture, fifo, rate, channels = sys.argv[1], sys.argv[2], int(sys.argv[3]), int(sys.argv[4])
with wave.open(fixture, "rb") as w:
    raw = w.readframes(w.getnframes())
frame_bytes = channels * 2
if not raw or len(raw) < frame_bytes:
    sys.exit(1)
# 100 ms chunks, paced to real time so the pipe-source never starves.
chunk = max(frame_bytes, (rate // 10) * frame_bytes)
with open(fifo, "wb", buffering=0) as f:
    sent_frames = 0
    start = time.monotonic()
    pos = 0
    while True:
        end = pos + chunk
        part = raw[pos:end]
        if len(part) < chunk:
            part += raw[:chunk - len(part)]
        f.write(part)
        pos = (pos + chunk) % ((len(raw) // frame_bytes) * frame_bytes)
        sent_frames += len(part) // frame_bytes
        delay = start + sent_frames / rate - time.monotonic()
        if delay > 0:
            time.sleep(delay)
PY
    VMIC_WRITER_PID=$!
    sleep 0.2
    pactl set-default-source vmic
    pass "infra: pipe-source microphone (vmic)"
  else
    fail "infra: pipe-source microphone" "module-pipe-source load failed"
  fi

  # Validate the capture path actually carries signal through the null-sink.
  # parec writes raw PCM (no container header that an abrupt kill can lose).
  { pactl list short sinks; echo ---; pactl list short sources; } >"$TMP/logs/audio-debug.log" 2>&1 || true
  rm -f "$TMP/capture-check.pcm"
  parec --device=vsink.monitor --format=s16le --rate=48000 --channels=1 \
    --latency-msec=20 >"$TMP/capture-check.pcm" 2>"$TMP/logs/parec.log" &
  local rec_pid=$!
  sleep 0.4
  paplay --device=vsink --latency-msec=20 "$FIXTURE_WAV" >/dev/null 2>>"$TMP/logs/paplay.log" &
  local play_pid=$!
  sleep 0.5
  wait "$play_pid" 2>/dev/null || true
  # module-null-sink exposes its monitor with ~2s configured latency; wait for
  # the delayed samples to reach the capture stream before stopping parec.
  sleep 2.6
  kill "$rec_pid" 2>/dev/null || true
  wait "$rec_pid" 2>/dev/null || true
  local capture_result=1 capture_detail=""
  capture_detail="$(python3 - "$TMP/capture-check.pcm" <<'PY'
import struct, sys
name = sys.argv[1]
try:
    data = open(name, "rb").read()
except Exception as e:
    print(f"read-error:{e}")
    sys.exit(1)
n = (len(data) // 2) * 2
samples = struct.unpack("<%dh" % (n // 2), data[:n]) if n else ()
peak = max(abs(s) for s in samples) if samples else 0
print(f"bytes={len(data)} peak={peak}")
sys.exit(0 if peak > 200 else 1)
PY
  )" && capture_result=0 || capture_result=1
  if [ "$capture_result" -eq 0 ]; then
    pass "infra: null-sink monitor carries fixture audio"
  else
    local pcm_size
    pcm_size=$(wc -c <"$TMP/capture-check.pcm" 2>/dev/null | tr -d ' ' || echo 0)
    cp "$TMP/logs/audio-debug.log" "$EVIDENCE_DIR/audio-debug.log" 2>/dev/null || true
    cp "$TMP/capture-check.pcm" "$EVIDENCE_DIR/capture-check.pcm" 2>/dev/null || true
    fail "infra: null-sink monitor carries fixture audio" \
      "pcm=${pcm_size}B ${capture_detail} (details: $EVIDENCE_DIR/audio-debug.log)"
  fi
}

# ---- OCR / xdotool helpers --------------------------------------------------
ocr_prepare() {
  import -display :99 -window root "$TMP/screen.png" 2>/dev/null || true
  # Two preprocessing passes (both 2x):
  # - grayscale + auto-level: psm 11 finds per-word text across the 3-column
  #   Settings grid and reads colored status/error bars reliably;
  # - color: psm 6 reliably reads white-on-blue buttons ("Save", "Cloud",
  #   "Next") that psm 11 drops.
  if command -v magick >/dev/null 2>&1; then
    magick "$TMP/screen.png" -colorspace Gray -auto-level -resize 200% "$TMP/screen-2x.png" 2>/dev/null || cp "$TMP/screen.png" "$TMP/screen-2x.png"
    magick "$TMP/screen.png" -resize 200% "$TMP/screen-2x-color.png" 2>/dev/null || cp "$TMP/screen-2x.png" "$TMP/screen-2x-color.png"
  else
    convert "$TMP/screen.png" -colorspace Gray -auto-level -resize 200% "$TMP/screen-2x.png" 2>/dev/null || cp "$TMP/screen.png" "$TMP/screen-2x.png"
    convert "$TMP/screen.png" -resize 200% "$TMP/screen-2x-color.png" 2>/dev/null || cp "$TMP/screen-2x.png" "$TMP/screen-2x-color.png"
  fi
}

ocr_text() {
  ocr_prepare
  tesseract "$TMP/screen-2x.png" stdout -l "$OCR_LANG" --psm 11 2>/dev/null || true
  tesseract "$TMP/screen-2x-color.png" stdout -l "$OCR_LANG" --psm 6 2>/dev/null || true
  # Modal ConfirmDialog titles/body are small text over a dimmed backdrop;
  # full-screen passes drop them. A 3x center crop reads them reliably.
  local center="$TMP/screen-center.png"
  if command -v magick >/dev/null 2>&1; then
    magick "$TMP/screen.png" -crop 600x300+340+300 +repage -colorspace Gray -auto-level -resize 300% "$center" 2>/dev/null || true
  else
    convert "$TMP/screen.png" -crop 600x300+340+300 +repage -colorspace Gray -auto-level -resize 300% "$center" 2>/dev/null || true
  fi
  if [ -s "$center" ]; then
    tesseract "$center" stdout -l "$OCR_LANG" --psm 6 2>/dev/null || true
  fi
}

contains() {
  local haystack="$1" needle="$2"
  grep -Fqi -- "$needle" <<<"$haystack"
}

screen_has() {
  local text
  text="$(ocr_text)"
  contains "$text" "$1"
}

wait_for_text() {
  local needle="$1" timeout="${2:-10}" start now
  start=$(date +%s)
  while :; do
    if contains "$(ocr_text)" "$needle"; then return 0; fi
    now=$(date +%s)
    [ $((now - start)) -ge "$timeout" ] && return 1
    sleep 0.4
  done
}

wait_for_no_text() {
  local needle="$1" timeout="${2:-8}" start now
  start=$(date +%s)
  while :; do
    if ! contains "$(ocr_text)" "$needle"; then return 0; fi
    now=$(date +%s)
    [ $((now - start)) -ge "$timeout" ] && return 1
    sleep 0.4
  done
}

# click_text <needle> [nth] [ymin:xmin] [matchcase] [exclude]
#   nth: 1-based occurrence (default 1), or "last"
#   region fractions filter the line center within the screen (e.g. "0.8:0.5"
#   for the pinned Save button in the bottom-right footer).
#   matchcase "1": require exact-case needle (excludes lowercase error prose
#   such as "Could not export diagnostics..." when clicking "Export Diagnostics").
#   exclude: pipe-separated substrings; skip OCR lines containing any of them
#   (e.g. "Esc|Voxis" to avoid the Layout footer's "Esc Quit" label and the
#   "Quit Voxis" row label when targeting the Settings Quit button).
click_text() {
  local needle="$1" nth="${2:-1}" region="${3:-}" matchcase="${4:-0}" exclude="${5:-}" coords
  ocr_prepare
  rm -f "$TMP/ocr.tsv" "$TMP/ocr-color.tsv"
  tesseract "$TMP/screen-2x.png" "$TMP/ocr" -l "$OCR_LANG" --psm 11 tsv >/dev/null 2>&1 || true
  tesseract "$TMP/screen-2x-color.png" "$TMP/ocr-color" -l "$OCR_LANG" --psm 6 tsv >/dev/null 2>&1 || true
  coords="$(python3 - "$TMP/ocr.tsv" "$TMP/ocr-color.tsv" "$needle" "$nth" "$region" "$matchcase" "$exclude" <<'PY'
import csv, sys
paths, needle, nth, region, matchcase, exclude = [sys.argv[1], sys.argv[2]], sys.argv[3], sys.argv[4], sys.argv[5], sys.argv[6] == "1", sys.argv[7]
needle_cmp = needle if matchcase else needle.lower()
exclude_parts = [p if matchcase else p.lower() for p in exclude.split("|") if p]
def line_matches(text: str) -> bool:
    hay = text if matchcase else text.lower()
    if any(p in hay for p in exclude_parts):
        return False
    return needle_cmp in hay
lines = {}
line_order = []
for pidx, path in enumerate(paths):
    try:
        rows = list(csv.DictReader(open(path, encoding="utf-8"), delimiter="\t"))
    except Exception:
        continue
    for r in rows:
        t = (r.get("text") or "").strip()
        if not t:
            continue
        try:
            key = (pidx, int(r["block_num"]), int(r["par_num"]), int(r["line_num"]))
            left, top, w, h = int(r["left"]), int(r["top"]), int(r["width"]), int(r["height"])
        except Exception:
            continue
        if key not in lines:
            lines[key] = []
            line_order.append(key)
        lines[key].append({"t": t, "l": left, "t_": top, "r": left + w, "b": top + h})
W, H = 2560, 1800  # 1280x900 root screenshot upscaled 2x
ymin = xmin = 0.0
if region:
    try:
        ymin, xmin = [float(x) for x in region.split(":")]
    except Exception:
        ymin = xmin = 0.0
raw = []
for key in line_order:
    words = lines[key]
    for i in range(len(words)):
        for j in range(i, len(words)):
            if line_matches(" ".join(w["t"] for w in words[i:j + 1])):
                raw.append((key, i, j))
                break
# Keep only minimal spans: a span that strictly contains another matching
# span in the same line is a line-crossing false hit (e.g. "History
# Dictionary Settings" for needle "Settings") and would click between words.
minimal = []
for key, i, j in raw:
    if any(k == key and i2 >= i and j2 <= j and (i2, j2) != (i, j) for k, i2, j2 in raw):
        continue
    minimal.append((key, i, j))
matches = []
for key, i, j in minimal:
    span = lines[key][i:j + 1]
    cx = (min(w["l"] for w in span) + max(w["r"] for w in span)) / 2
    cy = (min(w["t_"] for w in span) + max(w["b"] for w in span)) / 2
    if cy >= ymin * H and cx >= xmin * W:
        matches.append((cx / 2, cy / 2))
if not matches:
    sys.exit(0)
if nth == "last":
    cx, cy = matches[-1]
else:
    idx = max(1, int(nth)) - 1
    if idx >= len(matches):
        sys.exit(0)
    cx, cy = matches[idx]
print(int(cx), int(cy))
PY
)"
  if [ -z "$coords" ]; then
    echo "click_text: '$needle' not found (nth=$nth region=$region)" >&2
    return 1
  fi
  # shellcheck disable=SC2086
  click_xy $coords
}

# Move the pointer and left-click at X Y. Bounded: `xdotool mousemove --sync`
# blocks forever when the pointer is already at the target (e.g. reopening the
# same Delete button after Escape), so never use the bare --sync chain here.
click_xy() {
  local x="$1" y="$2"
  timeout 2 xdotool mousemove --sync "$x" "$y" 2>/dev/null \
    || timeout 2 xdotool mousemove "$x" "$y" 2>/dev/null || true
  sleep 0.1
  timeout 3 xdotool click 1 2>/dev/null || true
  sleep 0.3
}

click_wait() {
  local needle="$1" timeout="${2:-8}" nth="${3:-1}" region="${4:-}" start now
  start=$(date +%s)
  while :; do
    if click_text "$needle" "$nth" "$region" >/dev/null 2>&1; then return 0; fi
    now=$(date +%s)
    [ $((now - start)) -ge "$timeout" ] && { echo "click_wait failed: $needle" >&2; return 1; }
    sleep 0.4
  done
}

# Click the pinned Settings footer Save button. OCR sometimes misses the
# white-on-blue label; the footer button is geometrically fixed bottom-right.
click_save() {
  if click_text "Save" last "0.75:0.5" >/dev/null 2>&1; then return 0; fi
  xdotool mousemove 1230 735 click 1
  sleep 0.3
}

# Click the center of a red danger button (button.danger, #b71c1c). OCR drops
# the white-on-red "Delete" label at full-screen scale, and once an error text
# mentioning "Delete ..." is on screen, text matching becomes ambiguous.
# Optional region "xmin:ymin:xmax:ymax" filters candidates in screen pixels.
click_red_button() {
  local region="${1:-0:0:1280:900}" coords
  ocr_prepare
  coords="$(python3 - "$TMP/screen.png" "$region" <<'PYBUTTON'
import shutil, subprocess, sys, re
img, region = sys.argv[1], sys.argv[2]
parts = [float(x) for x in region.split(":")]
xmin, ymin, xmax, ymax = parts if len(parts) == 4 else (0.0, 0.0, 1280.0, 900.0)
magick = ["magick"] if shutil.which("magick") else ["convert"]
out = subprocess.run(
    magick + [img, "-fuzz", "22%", "-fill", "white", "-opaque", "rgb(183,28,28)",
              "-fill", "black", "+opaque", "white",
              "-define", "connected-components:verbose=true",
              "-connected-components", "4", "null:"],
    capture_output=True, text=True,
).stdout
best = None
for line in out.splitlines():
    m = re.match(r"\s*\d+:\s+(\d+)x(\d+)\+(\d+)\+(\d+)\s+[\d.]+,[\d.]+\s+(\d+)\s+srgb", line)
    if not m:
        continue
    w, h, x, y, area = int(m.group(1)), int(m.group(2)), int(m.group(3)), int(m.group(4)), int(m.group(5))
    if not (40 <= w <= 240 and 18 <= h <= 60):
        continue
    cx, cy = x + w / 2, y + h / 2
    if not (xmin <= cx <= xmax and ymin <= cy <= ymax):
        continue
    if best is None or area > best[0]:
        best = (area, int(cx), int(cy))
if best:
    print(best[1], best[2])
PYBUTTON
)"
  if [ -z "$coords" ]; then
    echo "click_red_button: no danger button found (region=$region)" >&2
    return 1
  fi
  # shellcheck disable=SC2086
  click_xy $coords
}

# Retry click_text until `marker` text appears (focus rings / transient OCR
# misses can hide a button label on one screenshot). Optional fixed fallback
# coordinates "X Y" are clicked if OCR never finds the needle.
click_until_text() {
  local needle="$1" nth="$2" region="$3" marker="$4" fallback="${5:-}" i
  for i in 1 2 3 4; do
    if click_text "$needle" "$nth" "$region" >/dev/null 2>&1; then
      if wait_for_text "$marker" 3; then return 0; fi
    fi
    sleep 0.3
  done
  if [ -n "$fallback" ]; then
    # shellcheck disable=SC2086
    click_xy $fallback
    sleep 0.1
    if wait_for_text "$marker" 4; then return 0; fi
  fi
  return 1
}

# Accept the centered ConfirmDialog's destructive action by clicking its red
# confirm button (dialog title/body live in the screen center band).
confirm_dialog_accept() {
  if ! click_red_button "300:250:980:650"; then
    # Fallback: initial focus is Cancel, so one Tab focuses Delete.
    xdotool key Tab
    sleep 0.1
    xdotool key Return
    sleep 0.4
  fi
}

scroll_content() { # $1 clicks (positive down, negative up)
  local n="${1:-5}" button=5 count i
  count="$n"
  if [ "$n" -lt 0 ]; then button=4; count=$((-n)); fi
  xdotool mousemove 640 420
  for i in $(seq 1 "$count"); do
    xdotool click "$button"
    sleep 0.08
  done
  sleep 0.3
}

scroll_top() { scroll_content -25; }

# Poll a screenshot while scrolling until `needle` is visible.
scroll_until_text() {
  local needle="$1" dir="${2:-down}" tries="${3:-10}" i
  for i in $(seq 1 "$tries"); do
    if screen_has "$needle"; then return 0; fi
    if [ "$dir" = "up" ]; then scroll_content -4; else scroll_content 4; fi
  done
  return 1
}

find_main_window() {
  xdotool search --onlyvisible --name '^Voxis$' 2>/dev/null | head -1 || true
}

fit_main_window() {
  [ -n "$MAIN_WID" ] || return 1
  xdotool windowmove "$MAIN_WID" 0 0 2>/dev/null || true
  xdotool windowsize "$MAIN_WID" 1280 860 2>/dev/null || true
  timeout 2 xdotool windowfocus --sync "$MAIN_WID" 2>/dev/null \
    || timeout 2 xdotool windowfocus "$MAIN_WID" 2>/dev/null || true
  sleep 0.6
}

focus_main() {
  [ -n "$MAIN_WID" ] || return 0
  timeout 2 xdotool windowfocus --sync "$MAIN_WID" 2>/dev/null \
    || timeout 2 xdotool windowfocus "$MAIN_WID" 2>/dev/null || true
}

# ---- config / history / dictionary fixture helpers --------------------------
sql_escape() { printf '%s' "$1" | sed "s/'/''/g"; }

seed_config() {
  local dir="$1"; shift
  local db="$dir/voxis/config.db"
  mkdir -p "$dir/voxis"
  sqlite3 "$db" "CREATE TABLE IF NOT EXISTS config (key TEXT PRIMARY KEY, value TEXT NOT NULL);"
  local kv key val
  for kv in "$@"; do
    key="${kv%%=*}"
    val="${kv#*=}"
    sqlite3 "$db" "INSERT INTO config(key,value) VALUES('$(sql_escape "$key")','$(sql_escape "$val")') ON CONFLICT(key) DO UPDATE SET value=excluded.value;"
  done
}

config_get() {
  local dir="$1" key="$2"
  sqlite3 "$dir/voxis/config.db" "SELECT value FROM config WHERE key='$(sql_escape "$key")';" 2>/dev/null || true
}

seed_history() {
  local dir="$1"; shift
  local db="$dir/voxis/history.db"
  mkdir -p "$dir/voxis"
  sqlite3 "$db" "CREATE TABLE IF NOT EXISTS history (id INTEGER PRIMARY KEY AUTOINCREMENT, text TEXT NOT NULL, language TEXT DEFAULT '', timestamp DATETIME DEFAULT CURRENT_TIMESTAMP, duration REAL);"
  local text esc
  for text in "$@"; do
    esc="$(sql_escape "$text")"
    sqlite3 "$db" "INSERT INTO history(text,language,timestamp,duration) VALUES('$esc','en',datetime('now'),1.0);"
  done
}

history_count() {
  local dir="$1"
  local db="$dir/voxis/history.db"
  if [ ! -f "$db" ]; then echo 0; return; fi
  sqlite3 "$db" "SELECT COUNT(*) FROM history;" 2>/dev/null || echo 0
}

seed_dictionary() {
  local dir="$1"; shift
  mkdir -p "$dir/voxis"
  printf '%s\n' "$@" >"$dir/voxis/dictionary.txt"
}

seed_tiny_model() { # creates a tiny valid model folder at $2, id $3
  local dir="$1" id="$2"
  mkdir -p "$dir"
  printf 'tiny-model-bytes-%s\n' "$id" >"$dir/model.bin"
  local size sha
  size="$(wc -c <"$dir/model.bin" | tr -d ' ')"
  sha="$(sha256sum "$dir/model.bin" | awk '{print $1}')"
  cat >"$dir/manifest.json" <<EOF
{
  "schema": 1,
  "id": "$id",
  "name": "Tiny Test Model",
  "version": "1.0.0",
  "license": "MIT",
  "engine": "sherpa-onnx",
  "architecture": "whisper",
  "languages": ["en"],
  "capabilities": { "translate": true },
  "files": [
    { "path": "model.bin", "size": $size, "sha256": "$sha", "url": "https://example.invalid/model.bin" }
  ],
  "config": {},
  "runtime": { "num_threads": 1 }
}
EOF
  local msha
  msha="$(sha256sum "$dir/manifest.json" | awk '{print $1}')"
  printf '{"manifest_sha256":"%s","verified_at":1}\n' "$msha" >"$dir/.verified"
}

# ---- app lifecycle ----------------------------------------------------------
new_scenario() {
  local name="$1"
  local dir="$TMP/scenarios/$name"
  rm -rf "$dir"
  mkdir -p "$dir/voxis"
  printf '%s' "$dir"
}

launch_app() {
  local scen="$1" lang="${2:-en_US.UTF-8}" i
  APP_CFG_DIR="$scen/voxis"
  APP_LOG="$TMP/logs/app-$(date +%s%N).log"
  mkdir -p "$APP_CFG_DIR" "$scen/xdg-data" "$scen/xdg-cache"
  # Tesseract with eng+rus misreads white-on-blue buttons ("Save" -> "ЕЯ")
  # and Latin labels as Cyrillic even in EN UI; use the scenario's primary
  # language instead (RU keeps rus+eng for mixed copy).
  case "$lang" in
    ru*) OCR_LANG="rus+eng" ;;
    *) OCR_LANG="eng" ;;
  esac
  env DISPLAY=:99 \
    DBUS_SESSION_BUS_ADDRESS="${DBUS_SESSION_BUS_ADDRESS:-}" \
    XDG_CONFIG_HOME="$scen" \
    XDG_DATA_HOME="$scen/xdg-data" \
    XDG_CACHE_HOME="$scen/xdg-cache" \
    XDG_RUNTIME_DIR="$XDG_RUNTIME_DIR" \
    LANG="$lang" LC_ALL="$lang" LANGUAGE="${lang%%.*}" \
    WEBKIT_DISABLE_COMPOSITING_MODE=1 LIBGL_ALWAYS_SOFTWARE=1 GDK_BACKEND=x11 \
    VOXIS_UPDATE_API_URL="${VOXIS_UPDATE_API_URL:-}" \
    "$VOICE_BIN" >>"$APP_LOG" 2>&1 &
  APP_PID=$!
  MAIN_WID=""
  for i in $(seq 1 80); do
    MAIN_WID="$(find_main_window)"
    if [ -n "$MAIN_WID" ]; then break; fi
    if ! kill -0 "$APP_PID" 2>/dev/null; then
      echo "app exited before window appeared:" >&2
      tail -30 "$APP_LOG" >&2 || true
      return 1
    fi
    sleep 0.25
  done
  if [ -z "$MAIN_WID" ]; then
    echo "main window not found after launch" >&2
    tail -30 "$APP_LOG" >&2 || true
    return 1
  fi
  fit_main_window
  sleep 0.8
}

stop_app() {
  if [ -n "${APP_PID:-}" ] && kill -0 "$APP_PID" 2>/dev/null; then
    kill "$APP_PID" 2>/dev/null || true
    local i
    for i in $(seq 1 30); do
      kill -0 "$APP_PID" 2>/dev/null || break
      sleep 0.1
    done
    kill -9 "$APP_PID" 2>/dev/null || true
    wait "$APP_PID" 2>/dev/null || true
  fi
  APP_PID=""
  MAIN_WID=""
}

wait_app_exit() {
  local timeout="${1:-8}" i
  for i in $(seq 1 $((timeout * 10))); do
    if ! kill -0 "$APP_PID" 2>/dev/null; then return 0; fi
    sleep 0.1
  done
  return 1
}

wait_for_overlay_visible() {
  local timeout="${1:-5}" i
  for i in $(seq 1 $((timeout * 5))); do
    if [ -n "$(xdotool search --onlyvisible --name 'Recording Overlay' 2>/dev/null | head -1 || true)" ]; then
      return 0
    fi
    sleep 0.2
  done
  return 1
}

wait_for_overlay_hidden() {
  local timeout="${1:-8}" i
  for i in $(seq 1 $((timeout * 5))); do
    if [ -z "$(xdotool search --onlyvisible --name 'Recording Overlay' 2>/dev/null | head -1 || true)" ]; then
      return 0
    fi
    sleep 0.2
  done
  return 1
}

open_settings() {
  click_wait "Settings" 8 || return 1
  wait_for_text "Transcription" 8 || return 1
  scroll_top
  sleep 0.4
}

# ---- fake transcription / update endpoints ----------------------------------
start_fake_http() {
  echo 200 >"$HTTP_MODE_FILE"
  echo "v0.0.0" >"$RELEASE_FILE"
  python3 - "$HTTP_PORT" "$HTTP_MODE_FILE" "$RELEASE_FILE" >"$HTTP_LOG" 2>&1 <<'PY' &
import http.server, json, sys
port, mode_file, release_file = int(sys.argv[1]), sys.argv[2], sys.argv[3]

class Handler(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        if self.path.startswith("/releases/latest"):
            try:
                tag = open(release_file).read().strip() or "v0.0.0"
            except Exception:
                tag = "v0.0.0"
            body = json.dumps({
                "tag_name": tag,
                "html_url": "https://github.com/axelbaumlisto/voxis/releases/tag/" + tag,
            }).encode()
            self.send_response(200)
            self.send_header("Content-Type", "application/json")
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            self.wfile.write(body)
            return
        self.send_response(404)
        self.end_headers()

    def do_POST(self):
        length = int(self.headers.get("Content-Length", "0"))
        if length:
            self.rfile.read(length)
        try:
            mode = open(mode_file).read().strip()
        except Exception:
            mode = "200"
        if mode == "401":
            body = json.dumps({"error": {"message": "Invalid API key"}}).encode()
            self.send_response(401)
            self.send_header("Content-Type", "application/json")
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            self.wfile.write(body)
            return
        body = json.dumps({"text": "Guard test phrase", "language": "en", "duration": 1.0}).encode()
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def log_message(self, fmt, *args):
        print(fmt % args, flush=True)

http.server.ThreadingHTTPServer(("127.0.0.1", port), Handler).serve_forever()
PY
  HTTP_PID=$!
  local i
  for i in $(seq 1 20); do
    if curl -s -o /dev/null "http://127.0.0.1:$HTTP_PORT/" 2>/dev/null; then break; fi
    sleep 0.2
  done
}

# ---- shared routines --------------------------------------------------------
# Launch a configured-cloud scenario pointing at the fake local endpoint.
launch_fake_cloud() {
  local name="$1" lang="${2:-en_US.UTF-8}" extra_api_key="${3:-sk-smoke-key}"
  local scen
  scen="$(new_scenario "$name")"
  seed_config "$scen" \
    "first_run_completed=true" \
    "active_provider=groq" \
    "api_key=$extra_api_key" \
    "api_url_override=http://127.0.0.1:$HTTP_PORT/v1/audio/transcriptions" \
    "hotkey=ctrl_r" \
    "hotkey_hold_ms=300" \
    "auto_type=false" \
    "append_trailing_space=false" \
    "history_enabled=true" \
    "overlay_enabled=true" \
    "overlay_backend=webview" \
    "overlay_position=bottom_center" \
    "overlay_theme=default" \
    "audio_device=default" \
    "vad_enabled=false" \
    "vad_backend=none" \
    "retention_period=never" \
    "retention_limit=100"
  launch_app "$scen" "$lang"
}

hold_hotkey_with_audio() {
  local wav="$FIXTURE_WAV"
  focus_main
  xdotool keydown Control_R
  sleep 0.7
  paplay --device=vsink --latency-msec=20 "$wav" >/dev/null 2>&1 &
  local play_pid=$!
  wait "$play_pid" 2>/dev/null || true
  # Keep recording through the null-sink monitor's ~2s latency tail.
  sleep 2.6
  xdotool keyup Control_R
}

# =============================================================================
# Checks (each function records PASS/FAIL/SKIP and continues)
# =============================================================================

check_no_device_hotkey() {
  local name="no-device hotkey error surface"
  local scen
  scen="$(new_scenario "no-audio")"
  seed_config "$scen" \
    "first_run_completed=true" \
    "active_provider=groq" \
    "api_key=sk-smoke-key" \
    "hotkey=ctrl_r" \
    "hotkey_hold_ms=300" \
    "auto_type=false" \
    "overlay_enabled=true" \
    "overlay_backend=webview"
  if ! launch_app "$scen" "en_US.UTF-8"; then
    fail "$name" "app did not launch"
    return 0
  fi
  focus_main
  xdotool keydown Control_R
  sleep 0.5
  xdotool keyup Control_R
  if wait_for_text "Could not list audio" 10; then
    local txt
    txt="$(ocr_text)"
    local hits
    hits="$(printf '%s\n' "$txt" | grep -Fci "Could not list audio" || true)"
    if [ "$hits" -eq 1 ] && ! contains "$txt" "microphone permission"; then
      pass "$name" "single localized no-device surface"
    else
      fail "$name" "expected exactly one no-device surface without permission copy (hits=$hits)"
    fi
    save_evidence "no-device-error.png"
  else
    fail "$name" "no-device error not surfaced"
    save_evidence "no-device-error-missing.png"
  fi
  # Status bar row stays single-line: compare header bottom vs status text rows
  # via OCR is brittle; assert tabs remain visible below the error (no reflow
  # pushed them off-screen) and there is no duplicate in the title row.
  if screen_has "History" && screen_has "Dictionary" && screen_has "Settings"; then
    pass "no-device error no reflow" "tabs still rendered below status bar"
  else
    fail "no-device error no reflow" "tabs missing after error (layout reflow?)"
  fi
  stop_app
}

check_unconfigured_hotkey() {
  local name="unconfigured hotkey typed error + Open Settings"
  local scen
  scen="$(new_scenario "unconfigured")"
  seed_config "$scen" \
    "first_run_completed=true" \
    "active_provider=groq" \
    "api_key=" \
    "hotkey=ctrl_r" \
    "hotkey_hold_ms=300" \
    "overlay_enabled=true" \
    "overlay_backend=webview"
  if ! launch_app "$scen" "en_US.UTF-8"; then
    fail "$name" "app did not launch"
    return 0
  fi
  focus_main
  xdotool keydown Control_R
  sleep 0.4
  xdotool keyup Control_R
  if wait_for_text "No API key configured" 10; then
    if wait_for_text "Open Settings" 5; then
      pass "$name" "missing_api_key copy + Open Settings action"
    else
      fail "$name" "error copy present but Open Settings action missing"
    fi
    save_evidence "unconfigured-hotkey.png"
  else
    fail "$name" "typed missing-api-key error not surfaced"
    save_evidence "unconfigured-hotkey-missing.png"
    stop_app
    return 0
  fi
  if click_text "Open Settings" 1 >/dev/null 2>&1; then
    if wait_for_text "Finish setup to start dictating" 8; then
      pass "unconfigured Open Settings navigation" "setup card visible in Settings"
    else
      fail "unconfigured Open Settings navigation" "setup card not visible"
    fi
  else
    fail "unconfigured Open Settings navigation" "Open Settings button not clickable"
  fi
  stop_app
}

check_fresh_cloud_provider_and_sections() {
  local name="fresh launch provider mode (cloud)"
  local scen
  scen="$(new_scenario "fresh-cloud")"
  seed_config "$scen" \
    "first_run_completed=true" \
    "active_provider=groq" \
    "api_key=sk-smoke-key" \
    "hotkey=ctrl_r" \
    "hotkey_hold_ms=300" \
    "overlay_enabled=true" \
    "overlay_backend=webview"
  if ! launch_app "$scen" "en_US.UTF-8"; then
    fail "$name" "app did not launch"
    return 0
  fi
  if open_settings; then
    if wait_for_text "API Key" 5 && ! screen_has "Local models"; then
      pass "$name" "active_provider=groq renders Cloud fields, local panel hidden"
    else
      fail "$name" "expected Cloud fields for active_provider=groq"
    fi
  else
    fail "$name" "could not open Settings"
  fi

  # All six sections visible while scrolling the Settings body. Use unique
  # title words so nav tabs / descriptions cannot satisfy a missing section.
  local wanted=("Transcription" "Hotkey" "Output" "Overlay" "Privacy" "Advanced") missing=()
  local seen="" i n
  scroll_top
  for i in $(seq 1 8); do
    local txt
    txt="$(ocr_text)"
    for n in "${wanted[@]}"; do
      if contains "$txt" "$n"; then
        case " $seen " in *" $n "*) ;; *) seen="$seen $n" ;; esac
      fi
    done
    scroll_content 4
  done
  for n in "${wanted[@]}"; do
    case " $seen " in *" $n "*) ;; *) missing+=("$n") ;; esac
  done
  if [ "${#missing[@]}" -eq 0 ]; then
    pass "all Settings sections render (EN)" "Transcription/Recording/Output/Overlay/History/Advanced"
  else
    fail "all Settings sections render (EN)" "missing: ${missing[*]}"
    save_evidence "settings-sections-missing.png"
  fi

  # Min-size clamp (tauri.conf minWidth=860 minHeight=600).
  xdotool windowsize "$MAIN_WID" 400 300 2>/dev/null || true
  sleep 0.6
  local geom w h
  geom="$(xdotool getwindowgeometry --shell "$MAIN_WID" 2>/dev/null || true)"
  w="$(printf '%s\n' "$geom" | awk -F= '/^WIDTH=/{print $2}')"
  h="$(printf '%s\n' "$geom" | awk -F= '/^HEIGHT=/{print $2}')"
  if [ -n "$w" ] && [ -n "$h" ] && [ "$w" -ge 860 ] && [ "$h" -ge 600 ]; then
    pass "min window size clamp" "requested 400x300 -> ${w}x${h}"
  else
    fail "min window size clamp" "requested 400x300 -> ${w:-?}x${h:-?}"
  fi
  stop_app
}

check_retention_zero_preserves_rows() {
  local name="retention_limit=0 keeps 3 rows"
  local scen
  scen="$(new_scenario "retention-zero")"
  seed_config "$scen" \
    "first_run_completed=true" \
    "active_provider=groq" \
    "api_key=sk-smoke-key" \
    "retention_period=preserve_limit" \
    "retention_limit=0" \
    "hotkey=ctrl_r" \
    "overlay_enabled=true" \
    "overlay_backend=webview"
  seed_history "$scen" "Row one" "Row two" "Row three"
  if ! launch_app "$scen" "en_US.UTF-8"; then
    fail "$name" "app did not launch"
    return 0
  fi
  sleep 1.5
  local count
  count="$(history_count "$scen")"
  if [ "$count" -eq 3 ]; then
    pass "$name" "3 seeded rows preserved across startup"
  else
    fail "$name" "expected 3 rows after startup, got $count"
  fi
  # Normalized read: the UI shows retention as Never, and after dirtying a
  # field (toggle history) + Save the normalized policy is persisted ('never')
  # while the 3 rows stay intact.
  if open_settings && scroll_until_text "Save transcription history" down 8; then
    click_text "Save transcription history" 1 >/dev/null 2>&1 || true
    sleep 0.3
    click_save
    sleep 1
    local policy
    policy="$(config_get "$scen" "retention_period")"
    count="$(history_count "$scen")"
    if [ "$policy" = "never" ] && [ "$count" -eq 3 ]; then
      pass "retention legacy normalize on save" "retention_period=$policy, rows=$count"
    else
      fail "retention legacy normalize on save" "policy=$policy rows=$count"
    fi
  else
    fail "retention legacy normalize on save" "could not reach History section"
  fi
  stop_app
}

check_corrupt_config_save() {
  local name="corrupt inert config -> Save works"
  local scen
  scen="$(new_scenario "corrupt-config")"
  seed_config "$scen" \
    "first_run_completed=true" \
    "active_provider=groq" \
    "api_key=sk-smoke-key" \
    "backend=bogus" \
    "history_days=0" \
    "overlay_size=huge" \
    "typing_delay=9999" \
    "retention_period=preserve_limit" \
    "retention_limit=0" \
    "hotkey=ctrl_r" \
    "overlay_enabled=true" \
    "overlay_backend=webview"
  if ! launch_app "$scen" "en_US.UTF-8"; then
    fail "$name" "app did not launch"
    return 0
  fi
  if ! open_settings; then
    fail "$name" "could not open Settings"
    stop_app
    return 0
  fi
  # Dirty a field so the Save button is enabled (loaded config is not dirty).
  if scroll_until_text "Save transcription history" down 8; then
    click_text "Save transcription history" 1 >/dev/null 2>&1 || true
    sleep 0.3
  fi
  click_save
  sleep 1
  local saved_log=0 policy
  if grep -q "save_config called" "$APP_LOG" 2>/dev/null; then saved_log=1; fi
  policy="$(config_get "$scen" "retention_period")"
  if [ "$saved_log" -eq 1 ] && [ "$policy" = "never" ] && ! screen_has "Failed to save"; then
    pass "$name" "save_config accepted inert corrupt fields; retention normalized to never"
  else
    fail "$name" "save log=$saved_log retention=$policy"
    save_evidence "corrupt-config-save.png"
  fi
  stop_app
}

check_overlay_and_cloud_401() {
  local name="record -> overlay visible; cloud 401 localized; idle hidden"
  echo 401 >"$HTTP_MODE_FILE"
  if ! launch_fake_cloud "cloud-401" "en_US.UTF-8" "sk-smoke-invalid"; then
    fail "$name" "app did not launch"
    return 0
  fi
  if wait_for_overlay_hidden 3; then
    pass "overlay hidden at idle" "no visible Recording Overlay window at idle"
  else
    fail "overlay hidden at idle" "overlay window visible while idle"
  fi
  focus_main
  xdotool keydown Control_R
  sleep 0.7
  if wait_for_overlay_visible 5; then
    pass "overlay visible while recording" "Recording Overlay mapped during hotkey hold"
  else
    fail "overlay visible while recording" "overlay not visible during recording"
  fi
  paplay --device=vsink --latency-msec=20 "$FIXTURE_WAV" >/dev/null 2>&1 &
  local play_pid=$!
  if wait_for_text "Recording" 5; then
    pass "recording state surfaced" "status/overlay shows Recording"
  else
    fail "recording state surfaced" "Recording text not found while holding hotkey"
  fi
  save_evidence "overlay-recording.png"
  wait "$play_pid" 2>/dev/null || true
  # Keep recording through the null-sink monitor's ~2s latency tail.
  sleep 2.6
  xdotool keyup Control_R
  if wait_for_text "Cloud transcription rejected" 15; then
    local txt
    txt="$(ocr_text)"
    if contains "$txt" "401" && ! contains "$txt" "Invalid API key provided"; then
      pass "cloud 401 localized error" "localized 401 copy without raw provider body"
    else
      fail "cloud 401 localized error" "expected localized 401 copy only"
    fi
    save_evidence "cloud-401.png"
  else
    fail "cloud 401 localized error" "cloud_401 copy not surfaced"
    save_evidence "cloud-401-missing.png"
  fi
  if wait_for_overlay_hidden 10; then
    pass "overlay hidden after error/idle" "window unmapped again"
  else
    fail "overlay hidden after error/idle" "overlay stayed visible"
  fi
  stop_app
}

# Overlay recording surface must be click-through: a click on the visible
# overlay pill has to land on the window underneath (verified with an `xev`
# target window that logs ButtonPress), never on the overlay itself.
check_overlay_click_through() {
  local name="recording overlay click-through"
  echo 200 >"$HTTP_MODE_FILE"
  local scen
  scen="$(new_scenario "overlay-click-through")"
  seed_config "$scen" \
    "first_run_completed=true" \
    "active_provider=groq" \
    "api_key=sk-smoke-key" \
    "api_url_override=http://127.0.0.1:$HTTP_PORT/v1/audio/transcriptions" \
    "hotkey=ctrl_r" \
    "hotkey_hold_ms=300" \
    "auto_type=false" \
    "history_enabled=true" \
    "overlay_enabled=true" \
    "overlay_backend=webview" \
    "overlay_position=bottom_center" \
    "overlay_theme=default" \
    "overlay_margin=30" \
    "audio_device=default" \
    "vad_enabled=false" \
    "vad_backend=none"
  if ! launch_app "$scen" "en_US.UTF-8"; then
    fail "$name" "app did not launch"
    return 0
  fi
  # Target window covering the bottom-center overlay zone (120x108 pill at
  # x=(1280-320)/2=480, y=900-108-30=762).
  xev -geometry 700x300+290+560 -bw 0 -name voxis-ct-target -event button \
    >"$TMP/logs/xev-ct.log" 2>&1 &
  local xev_pid=$!
  sleep 0.8
  focus_main
  xdotool keydown Control_R
  sleep 1.0
  if ! wait_for_overlay_visible 5; then
    fail "$name" "overlay not mapped during hotkey hold"
    xdotool keyup Control_R 2>/dev/null || true
    kill "$xev_pid" 2>/dev/null || true
    stop_app
    return 0
  fi
  local owid geom ox oy ow oh cx cy labels_before labels_after xev_hits hotkey_enters
  owid="$(xdotool search --onlyvisible --name 'Recording Overlay' 2>/dev/null | head -1 || true)"
  geom="$(xdotool getwindowgeometry --shell "$owid" 2>/dev/null || true)"
  ox="$(printf '%s\n' "$geom" | awk -F= '/^X=/{print $2}')"
  oy="$(printf '%s\n' "$geom" | awk -F= '/^Y=/{print $2}')"
  ow="$(printf '%s\n' "$geom" | awk -F= '/^WIDTH=/{print $2}')"
  oh="$(printf '%s\n' "$geom" | awk -F= '/^HEIGHT=/{print $2}')"
  # Stack the overlay above the xev target (no WM to keep it on top).
  xdotool windowraise "$owid" 2>/dev/null || true
  sleep 0.3
  : >"$TMP/logs/xev-ct.log"
  labels_before="$(grep -c 'on_hotkey_pressed: enter' "$APP_LOG" 2>/dev/null || true)"
  cx=$((ox + ow / 2))
  cy=$((oy + oh / 2))
  xdotool mousemove "$cx" "$cy"
  sleep 0.2
  xdotool click 1
  sleep 0.5
  xev_hits="$(grep -c ButtonPress "$TMP/logs/xev-ct.log" 2>/dev/null || true)"
  labels_after="$(grep -c 'on_hotkey_pressed: enter' "$APP_LOG" 2>/dev/null || true)"
  hotkey_enters=$((labels_after - labels_before))
  xdotool keyup Control_R 2>/dev/null || true
  kill "$xev_pid" 2>/dev/null || true
  if [ "$xev_hits" -ge 1 ] && [ "$hotkey_enters" -eq 0 ]; then
    pass "$name" "click at overlay centre ($cx,$cy) reached the xev window below; overlay swallowed nothing"
  else
    fail "$name" "xev ButtonPress=$xev_hits (want >=1), overlay hotkey starts=$hotkey_enters (want 0), geom=${ox:-?},${oy:-?} ${ow:-?}x${oh:-?}"
    save_evidence "overlay-click-through-failure.png"
  fi
  if wait_for_overlay_hidden 12; then
    pass "click-through overlay hidden after release/idle" "window unmapped again"
  else
    fail "click-through overlay hidden after release/idle" "overlay stayed visible"
    save_evidence "click-through-not-hidden.png"
    tail -15 "$APP_LOG" >"$EVIDENCE_DIR/click-through-app-tail.log" 2>/dev/null || true
  fi
  stop_app
}

# Theme preview is the interactive surface: hovering reveals the drag grip
# (green ✛ top-left), press-and-hold + drag moves the window and persists
# overlay_custom_x/y, and the bottom-right resize grip persists
# overlay_custom_w/h.
check_preview_grips() {
  local name="theme preview grips (hover/drag/resize)"
  local scen
  scen="$(new_scenario "preview-grips")"
  seed_config "$scen" \
    "first_run_completed=true" \
    "active_provider=groq" \
    "api_key=sk-smoke-key" \
    "hotkey=ctrl_r" \
    "overlay_enabled=true" \
    "overlay_backend=webview" \
    "overlay_theme=metaballs3d" \
    "overlay_position=bottom_center" \
    "overlay_margin=30" \
    "audio_device=default"
  if ! launch_app "$scen" "en_US.UTF-8"; then
    fail "$name" "app did not launch"
    return 0
  fi
  if ! open_settings; then
    fail "$name" "could not open Settings"
    stop_app
    return 0
  fi
  # Scroll the Overlay section's Preview button into view and click it.
  # OCR occasionally misses the label on one frame, so retry a few times and
  # verify the overlay window actually mapped.
  local found=0 i clicked=0 owid="" geom
  for i in $(seq 1 10); do
    if screen_has "Preview"; then found=1; break; fi
    scroll_content 4
  done
  if [ "$found" -eq 1 ]; then
    for i in 1 2 3 4; do
      if click_text "Preview" last >/dev/null 2>&1; then
        owid="$(xdotool search --onlyvisible --name 'Recording Overlay' 2>/dev/null | head -1 || true)"
        if [ -n "$owid" ]; then clicked=1; break; fi
      fi
      sleep 0.4
    done
  fi
  if [ "$clicked" -ne 1 ]; then
    fail "$name" "Preview button not found/clickable or overlay did not map"
    save_evidence "preview-grips-missing.png"
    stop_app
    return 0
  fi
  sleep 1.0
  local ox oy ow oh
  geom="$(xdotool getwindowgeometry --shell "$owid" 2>/dev/null || true)"
  ox="$(printf '%s\n' "$geom" | awk -F= '/^X=/{print $2}')"
  oy="$(printf '%s\n' "$geom" | awk -F= '/^Y=/{print $2}')"
  ow="$(printf '%s\n' "$geom" | awk -F= '/^WIDTH=/{print $2}')"
  oh="$(printf '%s\n' "$geom" | awk -F= '/^HEIGHT=/{print $2}')"
  if [ -z "$owid" ] || [ -z "$ox" ] || [ -z "$oy" ]; then
    fail "$name" "preview overlay window not mapped"
    save_evidence "preview-grips-missing.png"
    stop_app
    return 0
  fi
  # Hover over the preview centre: the drag grip (green ✛, rgb(34,197,94))
  # must appear in the top-left 20x20 corner.
  xdotool mousemove $((ox + ow / 2)) $((oy + oh / 2))
  sleep 0.7
  import -display :99 -window root "$TMP/screen.png" 2>/dev/null || true
  local green
  green="$(convert "$TMP/screen.png" -crop "20x20+${ox}+${oy}" +repage \
    -fuzz 22% -fill white -opaque "rgb(34,197,94)" -fill black +opaque white \
    -format "%[fx:mean*w*h]" info: 2>/dev/null || echo 0)"
  green="${green%.*}"
  local hover_ok=0
  if [ -n "$green" ] && [ "$green" -ge 20 ] 2>/dev/null; then hover_ok=1; fi
  if [ "$hover_ok" -eq 1 ]; then
    pass "preview hover reveals drag grip" "green ✛ pixels=$green in the top-left 20x20 corner"
  else
    fail "preview hover reveals drag grip" "green pixels=${green:-0} (want >=20) at ${ox},${oy} ${ow}x${oh}"
    save_evidence "preview-grip-hover-failure.png"
  fi
  # Press-and-hold on the grip (>= ARM_MS=300) and drag +120,+48.
  local gx=$((ox + 6)) gy=$((oy + 6)) k
  xdotool mousemove "$gx" "$gy"
  sleep 0.2
  xdotool mousedown 1
  sleep 0.55
  for k in 1 2 3 4 5 6 7 8 9 10 11 12; do
    xdotool mousemove $((gx + k * 10)) $((gy + k * 4))
    sleep 0.03
  done
  sleep 0.2
  xdotool mouseup 1
  sleep 0.7
  local cpos_x cpos_y moved_x moved_y
  cpos_x="$(config_get "$scen" overlay_custom_x)"
  cpos_y="$(config_get "$scen" overlay_custom_y)"
  geom="$(xdotool getwindowgeometry --shell "$owid" 2>/dev/null || true)"
  moved_x="$(printf '%s\n' "$geom" | awk -F= '/^X=/{print $2}')"
  moved_y="$(printf '%s\n' "$geom" | awk -F= '/^Y=/{print $2}')"
  if [ -n "$cpos_x" ] && [ -n "$cpos_y" ] && [ "$moved_x" -gt "$ox" ] 2>/dev/null && [ "$moved_y" -gt "$oy" ] 2>/dev/null; then
    pass "preview drag moves overlay and persists position" "custom_x/y=${cpos_x},${cpos_y} (window ${ox},${oy} -> ${moved_x},${moved_y})"
  else
    fail "preview drag moves overlay and persists position" "custom_x/y=${cpos_x:-empty},${cpos_y:-empty} window ${ox},${oy} -> ${moved_x:-?},${moved_y:-?}"
    save_evidence "preview-drag-failure.png"
  fi
  # set_overlay_custom_position re-inits the overlay backend (window is
  # re-pinned/clamped to the persisted spot, and may be recreated): re-read
  # the live window id + geometry before the resize gesture.
  sleep 0.4
  owid="$(xdotool search --onlyvisible --name 'Recording Overlay' 2>/dev/null | head -1 || true)"
  geom="$(xdotool getwindowgeometry --shell "$owid" 2>/dev/null || true)"
  ox="$(printf '%s\n' "$geom" | awk -F= '/^X=/{print $2}')"
  oy="$(printf '%s\n' "$geom" | awk -F= '/^Y=/{print $2}')"
  ow="$(printf '%s\n' "$geom" | awk -F= '/^WIDTH=/{print $2}')"
  oh="$(printf '%s\n' "$geom" | awk -F= '/^HEIGHT=/{print $2}')"
  if [ -z "$ox" ] || [ -z "$oy" ] || [ -z "$ow" ] || [ -z "$oh" ]; then
    fail "preview resize grip resizes overlay and persists size" "overlay window lost after drag re-init"
    save_evidence "preview-resize-failure.png"
    stop_app
    return 0
  fi
  # Hover again, then drag the bottom-right resize grip +64,+64.
  xdotool mousemove $((ox + ow / 2)) $((oy + oh / 2))
  sleep 0.6
  local rx=$((ox + ow - 7)) ry=$((oy + oh - 7))
  xdotool mousemove "$rx" "$ry"
  sleep 0.4
  xdotool mousedown 1
  sleep 0.25
  for k in 1 2 3 4 5 6 7 8; do
    xdotool mousemove $((rx + k * 8)) $((ry + k * 8))
    sleep 0.04
  done
  sleep 0.2
  xdotool mouseup 1
  sleep 0.7
  local csize_w csize_h new_w new_h
  csize_w="$(config_get "$scen" overlay_custom_w)"
  csize_h="$(config_get "$scen" overlay_custom_h)"
  geom="$(xdotool getwindowgeometry --shell "$owid" 2>/dev/null || true)"
  new_w="$(printf '%s\n' "$geom" | awk -F= '/^WIDTH=/{print $2}')"
  new_h="$(printf '%s\n' "$geom" | awk -F= '/^HEIGHT=/{print $2}')"
  if [ -n "$csize_w" ] && [ -n "$csize_h" ] && [ "$new_w" -gt "$ow" ] 2>/dev/null && [ "$new_h" -gt "$oh" ] 2>/dev/null; then
    pass "preview resize grip resizes overlay and persists size" "custom_w/h=${csize_w},${csize_h} (window ${ow}x${oh} -> ${new_w}x${new_h})"
  else
    fail "preview resize grip resizes overlay and persists size" "custom_w/h=${csize_w:-empty},${csize_h:-empty} window ${ow}x${oh} -> ${new_w:-?}x${new_h:-?}"
    save_evidence "preview-resize-failure.png"
  fi
  stop_app
}

check_auto_type_guard_and_clipboard() {
  local name="auto-type own-window guard -> clipboard-only"
  echo 200 >"$HTTP_MODE_FILE"
  local scen
  scen="$(new_scenario "autotype-guard")"
  seed_config "$scen" \
    "first_run_completed=true" \
    "active_provider=groq" \
    "api_key=sk-smoke-key" \
    "api_url_override=http://127.0.0.1:$HTTP_PORT/v1/audio/transcriptions" \
    "hotkey=ctrl_r" \
    "hotkey_hold_ms=300" \
    "auto_type=true" \
    "append_trailing_space=false" \
    "history_enabled=true" \
    "overlay_enabled=true" \
    "overlay_backend=webview" \
    "auto_submit_key=off"
  if ! launch_app "$scen" "en_US.UTF-8"; then
    fail "$name" "app did not launch"
    return 0
  fi
  # arboard owns CLIPBOARD only for the ~100 ms CLIPBOARD_MANAGER handover
  # wait; Xvfb has no manager, so watch the selection during the copy window
  # with a tight xclip loop and save the first match to a file.
  local cap="$TMP/clip-capture.txt"
  rm -f "$cap"
  (
    end=$(( $(date +%s) + 30 ))
    while [ "$(date +%s)" -lt "$end" ]; do
      c="$(timeout 2 xclip -o -selection clipboard 2>/dev/null || true)"
      if contains "$c" "Guard test phrase"; then
        printf '%s' "$c" >"$cap"
        break
      fi
      sleep 0.01
    done
  ) &
  local clip_watch_pid=$!
  hold_hotkey_with_audio
  if wait_for_text "Guard test phrase" 15 || [ "$(history_count "$scen")" -ge 1 ]; then
    sleep 0.6
    if grep -q "Typing/pasting skipped because a Voxis window is focused" "$APP_LOG" 2>/dev/null; then
      kill "$clip_watch_pid" 2>/dev/null || true
      wait "$clip_watch_pid" 2>/dev/null || true
      local clip="" row
      [ -f "$cap" ] && clip="$(cat "$cap")"
      row="$(history_count "$scen")"
      if contains "$clip" "Guard test phrase"; then
        pass "$name" "no typing into Voxis; clipboard had transcription (captured live)"
        pass "auto-type guard history row" "history row recorded"
      elif [ "$row" -ge 1 ]; then
        # Headless X11 caveat: the capture loop missed arboard's short
        # clipboard ownership window (no CLIPBOARD_MANAGER under Xvfb). The
        # own-window guard itself is proven by the log line + history row;
        # clipboard persistence is covered by unit tests + manual sign-off.
        skip "$name" "own-window guard log + history row present; clipboard capture missed the live owner window (clip='${clip}')"
      else
        fail "$name" "guard log present but neither clipboard text nor history row (clip='${clip}', rows=$row)"
      fi
    else
      kill "$clip_watch_pid" 2>/dev/null || true
      fail "$name" "own-window guard log line not found"
    fi
  else
    kill "$clip_watch_pid" 2>/dev/null || true
    fail "$name" "transcription did not complete via fake endpoint"
    save_evidence "autotype-guard-missing.png"
  fi
  stop_app
}

check_history_disabled() {
  local name="history_enabled=false skips history"
  echo 200 >"$HTTP_MODE_FILE"
  local scen
  scen="$(new_scenario "history-disabled")"
  seed_config "$scen" \
    "first_run_completed=true" \
    "active_provider=groq" \
    "api_key=sk-smoke-key" \
    "api_url_override=http://127.0.0.1:$HTTP_PORT/v1/audio/transcriptions" \
    "hotkey=ctrl_r" \
    "hotkey_hold_ms=300" \
    "auto_type=false" \
    "append_trailing_space=false" \
    "history_enabled=false" \
    "overlay_enabled=true" \
    "overlay_backend=webview"
  if ! launch_app "$scen" "en_US.UTF-8"; then
    fail "$name" "app did not launch"
    return 0
  fi
  hold_hotkey_with_audio
  # Proof that transcription actually completed is required; a silent failed
  # recording must NOT pass just because history stayed empty.
  local proof=0 i
  for i in $(seq 1 30); do
    if grep -q "Transcription API" "$APP_LOG" 2>/dev/null; then
      proof=1
      break
    fi
    sleep 0.5
  done
  sleep 0.5
  local count
  count="$(history_count "$scen")"
  if [ "$proof" -ne 1 ]; then
    fail "$name" "transcription did not complete (no 'Transcription API' log); cannot verify history_enabled=false"
  elif [ "$count" -eq 0 ]; then
    pass "$name" "transcription succeeded but no history row added"
  else
    fail "$name" "history_enabled=false still added $count row(s) after transcription"
  fi
  stop_app
}

check_onboarding_locales() {
  local lang title skip_text label
  for spec in "en:en_US.UTF-8:Welcome to Voxis:Skip setup:EN" "ru:ru_RU.UTF-8:Добро пожаловать:Пропустить настройку:RU"; do
    lang="${spec%%:*}"; spec="${spec#*:}"
    local locale="${spec%%:*}"; spec="${spec#*:}"
    title="${spec%%:*}"; spec="${spec#*:}"
    skip_text="${spec%%:*}"
    label="${spec#*:}"
    local scen
    scen="$(new_scenario "onboarding-$lang")"
    # No config.db -> AppConfig default (first_run_completed=false).
    if ! launch_app "$scen" "$locale"; then
      fail "onboarding $label" "app did not launch"
      continue
    fi
    if wait_for_text "$title" 12; then
      if screen_has "$skip_text"; then
        pass "onboarding $label" "welcome + localized skip copy"
      else
        fail "onboarding $label" "welcome shown but skip copy '$skip_text' missing"
        save_evidence "onboarding-$lang.png"
      fi
    else
      fail "onboarding $label" "welcome '$title' not found"
      save_evidence "onboarding-$lang.png"
    fi
    if click_text "$skip_text" 1 >/dev/null 2>&1; then
      sleep 1
      local fc
      fc="$(config_get "$scen" "first_run_completed")"
      if [ "$fc" = "true" ]; then
        pass "onboarding $label Skip marks first run complete" "first_run_completed=true"
      else
        fail "onboarding $label Skip marks first run complete" "first_run_completed='$fc'"
      fi
    else
      fail "onboarding $label Skip marks first run complete" "skip button not clickable"
    fi
    stop_app
  done
}

check_llm_api_key_placeholder() {
  local name="llm.api_key placeholder/copy"
  local scen
  scen="$(new_scenario "llm-key-copy")"
  seed_config "$scen" \
    "first_run_completed=true" \
    "active_provider=groq" \
    "api_key=sk-smoke-key" \
    "hotkey=ctrl_r" \
    "overlay_enabled=true" \
    "overlay_backend=webview"
  if ! launch_app "$scen" "en_US.UTF-8"; then
    fail "$name" "app did not launch"
    return 0
  fi
  if ! open_settings; then
    fail "$name" "could not open Settings"
    stop_app
    return 0
  fi
  local found_llm=0 i
  for i in $(seq 1 8); do
    if screen_has "LLM post-processing"; then
      found_llm=1
      break
    fi
    scroll_content 4
  done
  if [ "$found_llm" -ne 1 ] || ! click_text "LLM post-processing" 1 >/dev/null 2>&1; then
    fail "$name" "LLM post-processing switch not found/clickable"
    stop_app
    return 0
  fi
  # Enable LLM -> llm.api_key row shows placeholder + honest fallback copy.
  local found_text=0
  for i in $(seq 1 8); do
    if screen_has "Required for LLM post-processing"; then found_text=1; break; fi
    scroll_content 3
  done
  if [ "$found_text" -eq 1 ]; then
    local txt
    txt="$(ocr_text)"
    if contains "$txt" "suggestion"; then
      pass "$name" "placeholder + suggestions-only fallback copy visible"
    else
      fail "$name" "placeholder visible but fallback copy missing"
    fi
    save_evidence "llm-api-key-placeholder.png"
  else
    fail "$name" "placeholder/copy 'Required for LLM post-processing' not visible"
    save_evidence "llm-api-key-placeholder-missing.png"
  fi
  stop_app
}

check_vad_legacy_toggle() {
  # T17: the VAD toggle is a single ON/OFF control; ON always writes
  # enabled=true/backend=silero (bundled Silero ONNX), OFF writes false/none.
  local scen backend_expected="silero"
  scen="$(new_scenario "vad-silero")"
  seed_config "$scen" \
    "first_run_completed=true" \
    "active_provider=groq" \
    "api_key=sk-smoke-key" \
    "hotkey=ctrl_r" \
    "vad_enabled=true" \
    "vad_backend=none" \
    "overlay_enabled=true" \
    "overlay_backend=webview"
  if ! launch_app "$scen" "en_US.UTF-8"; then
    fail "VAD legacy true/none toggle (silero)" "app did not launch"
    stop_app
    return 0
  fi
  if ! open_settings; then
    fail "VAD legacy true/none toggle (silero)" "could not open Settings"
    stop_app
    return 0
  fi
  # Scroll until the Recording section's VAD toggle row is visible.
  local found=0 i
  for i in $(seq 1 6); do
    if screen_has "Voice activity filter"; then found=1; break; fi
    scroll_content 3
  done
  if [ "$found" -ne 1 ]; then
    fail "VAD legacy true/none toggle (silero)" "VAD toggle not found in Settings"
    save_evidence "vad-silero-missing.png"
    stop_app
    return 0
  fi
  if click_text "Voice activity filter" 1 >/dev/null 2>&1; then
    sleep 0.3
    click_save
    sleep 1
    local enabled backend
    enabled="$(config_get "$scen" "vad_enabled")"
    backend="$(config_get "$scen" "vad_backend")"
    if [ "$enabled" = "true" ] && [ "$backend" = "$backend_expected" ]; then
      pass "VAD legacy true/none toggle (silero)" "off-read -> ON writes enabled=true backend=$backend"
    else
      fail "VAD legacy true/none toggle (silero)" "enabled=$enabled backend=$backend (want true/$backend_expected)"
    fi
  else
    fail "VAD legacy true/none toggle (silero)" "VAD toggle row not clickable"
  fi
  stop_app
}

check_settings_advanced_suite() {
  local name="advanced suite (diagnostics/profile/update/run-onboarding)"
  local scen
  scen="$(new_scenario "advanced-suite")"
  seed_config "$scen" \
    "first_run_completed=true" \
    "active_provider=groq" \
    "api_key=sk-smoke-secret-value" \
    "hotkey=ctrl_r" \
    "overlay_enabled=true" \
    "overlay_backend=webview"
  if ! launch_app "$scen" "en_US.UTF-8"; then
    fail "$name" "app did not launch"
    return 0
  fi
  if ! open_settings; then
    fail "$name" "could not open Settings"
    stop_app
    return 0
  fi
  # Expand Advanced (starts collapsed at bottom of Settings grid).
  local expanded=0 i
  for i in $(seq 1 8); do
    if screen_has "Advanced & About"; then
      if click_text "Advanced & About" 1 >/dev/null 2>&1; then expanded=1; break; fi
    fi
    scroll_content 5
  done
  if [ "$expanded" -ne 1 ]; then
    fail "$name" "Advanced section toggle not found"
    save_evidence "advanced-missing.png"
    stop_app
    return 0
  fi
  sleep 0.5

  # --- Diagnostics export: force failure with colliding target files, then success ---
  for i in $(seq 1 10); do
    if screen_has "Export Diagnostics"; then break; fi
    scroll_content 4
  done
  local now
  now="$(date +%s)"
  for i in $(seq 0 30); do
    : >"$APP_CFG_DIR/diagnostics-export-$((now + i))"
  done
  if click_text "Export Diagnostics" last >/dev/null 2>&1; then
    if wait_for_text "Could not export diagnostics" 8; then
      pass "diagnostics export failure" "localized error surfaced"
    else
      fail "diagnostics export failure" "expected localized diagnostics error"
    fi
    rm -rf "$APP_CFG_DIR"/diagnostics-export-* 2>/dev/null || true
    sleep 0.3
    # The error sentence ("Could not export diagnostics...") is still on
    # screen. Click the case-sensitive "Export Diagnostics" button (last match
    # is the button, below its field label); case matching excludes the
    # lowercase error prose regardless of OCR line ordering.
    local clicked=0 _ci=0
    while [ "$_ci" -lt 3 ]; do
      if click_text "Export Diagnostics" last "" 1 >/dev/null 2>&1; then clicked=1; break; fi
      sleep 0.5
      _ci=$((_ci + 1))
    done
    if [ "$clicked" -eq 0 ]; then
      fail "diagnostics export success" "Export Diagnostics button not clickable after error"
    elif wait_for_text "Diagnostics exported" 10; then
      local export_dir
      export_dir="$(find "$APP_CFG_DIR" -maxdepth 1 -type d -name 'diagnostics-export-*' | head -1 || true)"
      if [ -n "$export_dir" ] && [ -f "$export_dir/config-summary.txt" ] && \
         ! grep -Rq "sk-smoke-secret-value" "$export_dir" 2>/dev/null; then
        pass "diagnostics export success" "folder created; api key redacted"
      else
        fail "diagnostics export success" "export folder missing or secret leaked"
      fi
    else
      fail "diagnostics export success" "success message not surfaced"
    fi
  else
    fail "diagnostics export" "Export Diagnostics button not clickable"
  fi

  # --- Profile export: empty path error -> unwritable path error -> success ---
  rm -f /tmp/voxis-profile.vxp
  scroll_content 4
  local found_profile=0
  for i in $(seq 1 8); do
    if screen_has "Export profile file"; then found_profile=1; break; fi
    scroll_content 4
  done
  if [ "$found_profile" -eq 1 ]; then
    if click_text "Export profile file" 1 >/dev/null 2>&1; then
      if wait_for_text "Enter a destination file path" 5; then
        pass "profile export empty-path validation" "inline path-required error"
      else
        fail "profile export empty-path validation" "missing required-path error"
      fi
    else
      fail "profile export empty-path validation" "export button not clickable"
    fi
    if click_text "Destination file" 1 >/dev/null 2>&1; then
      xdotool type --delay 15 "/proc/voxis-profile.vxp"
      sleep 0.2
      click_text "Export profile file" 1 >/dev/null 2>&1 || true
      if wait_for_text "Could not export the profile" 6; then
        pass "profile export failure" "localized error for unwritable path"
      else
        fail "profile export failure" "expected localized profile export error"
      fi
      # Replace path with a writable one (focus input via label, select all).
      # Remove any stale file first so success proves THIS run wrote it.
      rm -f /tmp/voxis-profile.vxp
      click_text "Destination file" 1 >/dev/null 2>&1 || true
      xdotool key ctrl+a
      xdotool type --delay 15 "/tmp/voxis-profile.vxp"
      sleep 0.2
      click_text "Export profile file" 1 >/dev/null 2>&1 || true
      if wait_for_text "Profile exported" 8 && [ -s /tmp/voxis-profile.vxp ]; then
        pass "profile export success" "new sealed profile file written"
      else
        fail "profile export success" "profile file not newly written or success text missing"
      fi
    else
      fail "profile export failure/success" "destination input label not clickable"
    fi
  else
    fail "profile export failure/success" "Export profile field not found in Advanced"
  fi

  # --- Update check: idle button + offline error state ---
  scroll_content 4
  local found_update=0
  for i in $(seq 1 8); do
    if screen_has "Check for Updates"; then found_update=1; break; fi
    scroll_content 4
  done
  if [ "$found_update" -eq 1 ]; then
    pass "update check idle state" "Check for Updates button rendered"
    # api.github.com is mapped to 127.0.0.1 in container setup => fast error.
    if click_text "Check for Updates" last >/dev/null 2>&1; then
      if wait_for_text "Try again later" 20; then
        local txt
        txt="$(ocr_text)"
        if contains "$txt" "network" || contains "$txt" "internet"; then
          fail "update check error copy" "error text blamed the network"
        else
          pass "update check error state" "localized neutral error copy"
        fi
      else
        fail "update check error state" "error state not surfaced"
      fi
    else
      fail "update check error state" "Check for Updates button not clickable"
    fi
  else
    fail "update check states" "Check for Updates field not found in Advanced"
  fi

  # --- Run onboarding again: keeps config, opens onboarding ---
  scroll_content 5
  local found_run=0
  for i in $(seq 1 8); do
    if screen_has "Run onboarding again"; then found_run=1; break; fi
    scroll_content 5
  done
  if [ "$found_run" -eq 1 ]; then
    if click_text "Run onboarding again" last >/dev/null 2>&1; then
      sleep 1
      local key fc
      key="$(config_get "$scen" "api_key")"
      fc="$(config_get "$scen" "first_run_completed")"
      if wait_for_text "Welcome to Voxis" 8 && [ "$key" = "sk-smoke-secret-value" ] && [ "$fc" = "false" ]; then
        pass "Run onboarding again" "onboarding opened; api_key kept; first_run_completed=false"
      else
        fail "Run onboarding again" "welcome/key=$key/first_run_completed=$fc"
      fi
    else
      fail "Run onboarding again" "button not clickable"
    fi
  else
    fail "Run onboarding again" "entry not found in Advanced"
  fi
  stop_app
}

check_local_models_and_provider() {
  local name="local provider mode + import/verify/delete"
  local scen
  scen="$(new_scenario "local-models")"
  seed_config "$scen" \
    "first_run_completed=true" \
    "active_provider=local" \
    "local_backend=whisper-large-v3-turbo-int8" \
    "api_key=" \
    "hotkey=ctrl_r" \
    "overlay_enabled=true" \
    "overlay_backend=webview"
  local fixture_model="$TMP/tiny-model-src"
  seed_tiny_model "$fixture_model" "tiny-model"
  if ! launch_app "$scen" "en_US.UTF-8"; then
    fail "$name" "app did not launch"
    return 0
  fi
  if ! open_settings; then
    fail "$name" "could not open Settings"
    stop_app
    return 0
  fi
  if wait_for_text "Local models" 5 && ! screen_has "Custom Endpoint"; then
    pass "fresh launch provider mode (local)" "active_provider=local renders local panel, cloud fields hidden"
  else
    fail "fresh launch provider mode (local)" "expected Local panel for active_provider=local"
  fi
  # Scroll to the import form inside the local panel.
  local found_import=0 i
  for i in $(seq 1 10); do
    if screen_has "Import model"; then found_import=1; break; fi
    scroll_content 4
  done
  if [ "$found_import" -ne 1 ]; then
    fail "local model import/verify/delete" "Import model form not found"
    save_evidence "local-import-missing.png"
    stop_app
    return 0
  fi
  if click_text "Import model" 1 >/dev/null 2>&1; then
    xdotool type --delay 10 "$fixture_model"
    sleep 0.2
    xdotool key Return
    if wait_for_text "Tiny Test Model" 10 || scroll_until_text "Tiny Test Model" up 8; then
      pass "local model import" "tiny fixture imported offline"
    else
      fail "local model import" "imported model card not shown"
      save_evidence "local-import-failed.png"
    fi
  else
    fail "local model import" "Import model label not clickable"
  fi
  # Verify imported model. Import already writes .verified (so the badge is
  # already visible); remove the marker first, then click Verify and require
  # the backend verify command to recreate it with a fresh verified_at. This
  # makes the check non-vacuous: no marker recreated => FAIL, and a missed
  # click leaves it missing. The green "Verified" badge is low-contrast and
  # not OCR-reliable, so the marker recreation is the observable transition.
  local marker="$APP_CFG_DIR/models/tiny-model/.verified" v0 v1
  v0="$(grep -o "verified_at[^,}]*" "$marker" 2>/dev/null || true)"
  rm -f "$marker"
  sleep 0.2
  if click_text "Verify" 1 >/dev/null 2>&1; then
    v1=""
    local _vi=0
    while [ "$_vi" -lt 25 ]; do
      v1="$(grep -o "verified_at[^,}]*" "$marker" 2>/dev/null || true)"
      if [ -n "$v1" ] && [ "$v1" != "$v0" ]; then break; fi
      sleep 0.3
      _vi=$((_vi + 1))
    done
    if [ -n "$v1" ] && [ "$v1" != "$v0" ]; then
      pass "local model verify" "verify command recreated .verified marker ($v1)"
    else
      fail "local model verify" "verify marker not recreated after Verify click (marker='${v1}', before='${v0}')"
    fi
  else
    fail "local model verify" "Verify button not clickable"
  fi
  # Delete with in-app confirm: Escape cancels, then confirm via the dialog's
  # red confirm button. Card Delete button is white-on-red and OCR misses it;
  # locate it by its button.danger color in the left Settings column.
  scroll_until_text "Tiny Test Model" down 4 || true
  if click_red_button "0:150:430:900"; then
    if wait_for_text "Delete local model" 5; then
      xdotool key Escape
      if wait_for_no_text "Delete local model" 4 && screen_has "Tiny Test Model"; then
        pass "local model delete confirm cancel" "Escape closes dialog and keeps model card"
      else
        fail "local model delete confirm cancel" "dialog stayed open or model disappeared after Escape"
        save_evidence "local-delete-cancel-failed.png"
      fi
      if click_red_button "0:150:430:900"; then
        sleep 0.5
        if wait_for_text "Delete local model" 5; then
          confirm_dialog_accept
          sleep 1
          if ! screen_has "Tiny Test Model"; then
            pass "local model delete" "model removed after in-app confirm"
          else
            fail "local model delete" "model still shown after confirm"
          fi
        else
          fail "local model delete" "ConfirmDialog not shown after reopen"
        fi
      else
        fail "local model delete" "Delete button not clickable after cancel"
      fi
    else
      fail "local model delete confirm" "ConfirmDialog not shown"
    fi
  else
    fail "local model delete" "Delete button not clickable"
  fi
  skip "local model download install" "requires network + ~247 MB download; import/verify/delete exercised offline"
  skip "broken warm-engine" "needs a real warmed ASR engine; cold broken status covered by unit/UI tests"
  stop_app
}

check_confirm_dialogs_history_dictionary() {
  local name="in-app confirm dialogs (History/Dictionary)"
  local scen
  scen="$(new_scenario "confirm-dialogs")"
  seed_config "$scen" \
    "first_run_completed=true" \
    "active_provider=groq" \
    "api_key=sk-smoke-key" \
    "hotkey=ctrl_r" \
    "overlay_enabled=true" \
    "overlay_backend=webview"
  seed_history "$scen" "First history row" "Second history row"
  seed_dictionary "$scen" "solid = SOLID"
  if ! launch_app "$scen" "en_US.UTF-8"; then
    fail "$name" "app did not launch"
    return 0
  fi
  # History entry delete: cancel then confirm.
  if wait_for_text "First history row" 8 && click_text "Delete" 1 >/dev/null 2>&1; then
    if wait_for_text "Delete transcription" 5; then
      xdotool key Escape
      sleep 0.4
      if screen_has "Delete transcription"; then
        fail "history entry delete confirm cancel" "dialog stayed open after Escape"
      else
        pass "history entry delete confirm cancel" "Escape closes dialog, entry kept"
      fi
      if click_text "Delete" 1 >/dev/null 2>&1; then
        sleep 0.4
        if wait_for_text "Delete transcription" 5; then confirm_dialog_accept; fi
        sleep 0.8
        if [ "$(history_count "$scen")" -eq 1 ]; then
          pass "history entry delete" "one row deleted after in-app confirm"
        else
          fail "history entry delete" "row count $(history_count "$scen") (want 1)"
        fi
      else
        fail "history entry delete" "Delete button not clickable after cancel"
      fi
    else
      fail "history entry delete confirm" "ConfirmDialog not shown"
    fi
  else
    fail "history entry delete" "history entry/Delete button not found"
  fi
  # History Clear: cancel then confirm.
  if click_text "Clear" 1 "0.0:0.0" >/dev/null 2>&1; then
    if wait_for_text "Clear history" 5; then
      xdotool key Escape
      sleep 0.4
      if [ "$(history_count "$scen")" -eq 1 ]; then
        pass "history clear confirm cancel" "Escape keeps the row"
      else
        fail "history clear confirm cancel" "row count changed after Escape"
      fi
      local clear_ok=0
      if click_until_text "Clear" 1 "0.0:0.0" "Clear history" "1226 115"; then clear_ok=1; fi
      if [ "$clear_ok" -eq 1 ]; then confirm_dialog_accept; fi
      sleep 0.8
      if [ "$(history_count "$scen")" -eq 0 ]; then
        pass "history clear" "history cleared after in-app confirm"
      else
        fail "history clear" "history rows remain: $(history_count "$scen")"
      fi
    else
      fail "history clear confirm" "ConfirmDialog not shown"
    fi
  else
    fail "history clear" "Clear button not clickable"
  fi

  # Dictionary delete: cancel then confirm.
  if click_text "Dictionary" 1 >/dev/null 2>&1 && wait_for_text "Add New Entry" 8; then
    if click_text "Delete" 1 >/dev/null 2>&1; then
      if wait_for_text "Delete dictionary entry" 5; then
        xdotool key Escape
        sleep 0.4
        if grep -q "solid = SOLID" "$scen/voxis/dictionary.txt" 2>/dev/null; then
          pass "dictionary delete confirm cancel" "Escape keeps entry"
        else
          fail "dictionary delete confirm cancel" "entry removed after Escape"
        fi
        local del_ok=0
        # The row Delete button is at a fixed spot top-right of the entry card;
        # OCR intermittently drops it (same-color text/border), so use the
        # geometric fallback after the text click retries.
        if click_until_text "Delete" 1 "0.0:0.0" "Delete dictionary entry" "1226 309"; then del_ok=1; fi
        if [ "$del_ok" -eq 1 ]; then confirm_dialog_accept; fi
        sleep 0.8
        if ! grep -q "solid" "$scen/voxis/dictionary.txt" 2>/dev/null; then
          pass "dictionary delete" "entry removed after in-app confirm"
        else
          fail "dictionary delete" "entry still present after confirm"
        fi
      else
        fail "dictionary delete confirm" "ConfirmDialog not shown"
      fi
    else
      fail "dictionary delete" "Delete button not clickable"
    fi
  else
    fail "dictionary navigation" "Dictionary page not opened"
  fi
  stop_app
}

check_ru_copy_pluralization() {
  local count expected scen
  for pair in "1:1 запись" "2:2 записи" "5:5 записей"; do
    count="${pair%%:*}"
    expected="${pair#*:}"
    scen="$(new_scenario "ru-plural-$count")"
    seed_config "$scen" \
      "first_run_completed=true" \
      "active_provider=groq" \
      "api_key=sk-smoke-key" \
      "hotkey=ctrl_r" \
      "overlay_enabled=true" \
      "overlay_backend=webview"
    local i rows=()
    for i in $(seq 1 "$count"); do rows+=("Строка $i"); done
    seed_history "$scen" "${rows[@]}"
    if ! launch_app "$scen" "ru_RU.UTF-8"; then
      fail "RU pluralization ($count)" "app did not launch"
      continue
    fi
    if wait_for_text "$expected" 12; then
      if screen_has "Настройки"; then
        pass "RU pluralization ($count)" "found '$expected' + RU nav copy"
      else
        fail "RU pluralization ($count)" "plural text found but RU nav missing"
      fi
    else
      fail "RU pluralization ($count)" "expected '$expected'"
      save_evidence "ru-plural-$count.png"
    fi
    stop_app
  done
}

check_tray_single_instance_quit() {
  local name="tray no-host non-fatal + single-instance + Esc quit"
  echo 200 >"$HTTP_MODE_FILE"
  local scen
  scen="$(new_scenario "tray-quit")"
  seed_config "$scen" \
    "first_run_completed=true" \
    "active_provider=groq" \
    "api_key=sk-smoke-key" \
    "hotkey=ctrl_r" \
    "overlay_enabled=true" \
    "overlay_backend=webview"
  if ! launch_app "$scen" "en_US.UTF-8"; then
    fail "$name" "app did not launch"
    return 0
  fi
  local tray_logged=0 tray_i=0
  while [ "$tray_i" -lt 20 ] && [ "$tray_logged" -eq 0 ]; do
    if grep -q "system tray unavailable" "$APP_LOG" 2>/dev/null; then
      tray_logged=1
      break
    fi
    tray_i=$((tray_i + 1))
    sleep 0.25
  done
  if kill -0 "$APP_PID" 2>/dev/null && [ "$tray_logged" -eq 1 ] && \
     ! grep -q "PANIC" "$APP_LOG" 2>/dev/null; then
    pass "tray no-host non-fatal" "app alive; logged 'system tray unavailable'; no panic"
  else
    fail "tray no-host non-fatal" "alive=$(kill -0 "$APP_PID" 2>/dev/null && echo yes || echo no) tray_log=$tray_logged panic=$(grep -c PANIC "$APP_LOG" 2>/dev/null || true)"
  fi
  # Single-instance: second launch exits quickly; first stays alive.
  local second_rc=0
  timeout 10 env DISPLAY=:99 \
    DBUS_SESSION_BUS_ADDRESS="${DBUS_SESSION_BUS_ADDRESS:-}" \
    XDG_CONFIG_HOME="$scen" \
    XDG_RUNTIME_DIR="$XDG_RUNTIME_DIR" \
    LANG=en_US.UTF-8 LC_ALL=en_US.UTF-8 \
    WEBKIT_DISABLE_COMPOSITING_MODE=1 LIBGL_ALWAYS_SOFTWARE=1 GDK_BACKEND=x11 \
    "$VOICE_BIN" >>"$APP_LOG" 2>&1 || second_rc=$?
  sleep 0.5
  local proc_count
  proc_count="$(pgrep -fc "$VOICE_BIN" 2>/dev/null || echo 0)"
  if [ "$second_rc" -eq 0 ] && kill -0 "$APP_PID" 2>/dev/null && [ "$proc_count" -eq 1 ]; then
    pass "single-instance" "second launch handed off and exited; primary alive"
  else
    fail "single-instance" "second rc=$second_rc primary_alive=$(kill -0 "$APP_PID" 2>/dev/null && echo yes || echo no) procs=$proc_count"
  fi

  # Esc with no tray host quits the app. Click inside the page first so the
  # WebKit document (not only the X toplevel) receives the key event.
  focus_main
  xdotool mousemove 640 400 click 1
  sleep 0.3
  xdotool key Escape
  if wait_app_exit 8; then
    pass "Esc hide-or-quit (no tray)" "Esc quit the process when tray unavailable"
  else
    fail "Esc hide-or-quit (no tray)" "process still alive after Escape"
    stop_app
  fi
  APP_PID=""
  MAIN_WID=""

  # In-app Quit (Advanced/About) exits cleanly.
  scen="$(new_scenario "in-app-quit")"
  seed_config "$scen" \
    "first_run_completed=true" \
    "active_provider=groq" \
    "api_key=sk-smoke-key" \
    "hotkey=ctrl_r" \
    "overlay_enabled=true" \
    "overlay_backend=webview"
  if launch_app "$scen" "en_US.UTF-8" && open_settings; then
    local found_adv=0 i
    for i in $(seq 1 8); do
      if screen_has "Advanced & About"; then
        if click_text "Advanced & About" 1 >/dev/null 2>&1; then
          found_adv=1
          break
        fi
      fi
      scroll_content 5
    done
    local found_quit=0
    for i in $(seq 1 10); do
      if screen_has "Quit Voxis"; then found_quit=1; break; fi
      scroll_content 5
    done
    # The Layout footer renders "Esc Quit" in no-tray mode (new in v0.3.2),
    # so exclude footer ("Esc") and prose/row-label ("Quit Voxis", "Quit exits")
    # lines and target the standalone Settings Quit button (exact-case "Quit").
    # Try each remaining match (nth=1..last) because OCR can split the footer
    # key/label into separate lines; the first click that exits wins.
    local quit_clicked=0 quit_exited=0
    if [ "$found_adv" -eq 1 ] && [ "$found_quit" -eq 1 ]; then
      for i in 1 2 3 4; do
        if ! click_text "Quit" "$i" "" 1 "Esc|Voxis|exits|Closing" >/dev/null 2>&1; then
          break
        fi
        quit_clicked=1
        if wait_app_exit 4; then quit_exited=1; break; fi
      done
    fi
    if [ "$quit_exited" -eq 1 ]; then
      pass "in-app Quit" "Advanced/About Quit exits the process"
    elif [ "$quit_clicked" -eq 1 ]; then
      cp "$TMP/screen.png" "$EVIDENCE_DIR/in-app-quit-fail.png" 2>/dev/null || true
      ocr_text > "$EVIDENCE_DIR/in-app-quit-fail-ocr.txt" 2>/dev/null || true
      fail "in-app Quit" "process stayed alive after Quit"
    else
      fail "in-app Quit" "Advanced/About or Quit entry not found/clickable"
    fi
  else
    fail "in-app Quit" "app/Settings did not open"
  fi
  stop_app
}

check_update_check_online() {
  local name="update check available/up-to-date"
  local scen
  scen="$(new_scenario "update-online")"
  seed_config "$scen" \
    "first_run_completed=true" \
    "active_provider=groq" \
    "api_key=sk-smoke-key" \
    "hotkey=ctrl_r" \
    "overlay_enabled=true" \
    "overlay_backend=webview"
  echo "v99.99.99" >"$RELEASE_FILE"
  export VOXIS_UPDATE_API_URL="http://127.0.0.1:$HTTP_PORT/releases/latest"
  if ! launch_app "$scen" "en_US.UTF-8"; then
    unset VOXIS_UPDATE_API_URL
    fail "$name" "app did not launch"
    return 0
  fi
  unset VOXIS_UPDATE_API_URL
  if ! open_settings; then
    fail "$name" "could not open Settings"
    stop_app
    return 0
  fi
  local i
  for i in $(seq 1 8); do
    if screen_has "Advanced & About"; then
      if click_text "Advanced & About" 1 >/dev/null 2>&1; then break; fi
    fi
    scroll_content 5
  done
  sleep 0.5
  local found_update=0
  for i in $(seq 1 10); do
    if screen_has "Check for Updates"; then found_update=1; break; fi
    scroll_content 4
  done
  if [ "$found_update" -ne 1 ]; then
    fail "$name" "Check for Updates field not found"
    stop_app
    return 0
  fi
  # Newer release available.
  if click_text "Check for Updates" last >/dev/null 2>&1; then
    if wait_for_text "is available" 15 && screen_has "Download"; then
      pass "update check available" "newer tag (v99.99.99) surfaced with Download link"
    else
      fail "update check available" "available state/version not shown"
      save_evidence "update-available-missing.png"
    fi
  else
    fail "update check available" "Check for Updates button not clickable"
  fi
  # Older release => up to date.
  echo "v0.0.1" >"$RELEASE_FILE"
  if click_text "Check for Updates" last >/dev/null 2>&1; then
    if wait_for_text "up to date" 15; then
      pass "update check up-to-date" "older tag v0.0.1 shows up-to-date row"
    else
      fail "update check up-to-date" "up-to-date state not shown"
      save_evidence "update-uptodate-missing.png"
    fi
  else
    fail "update check up-to-date" "Check for Updates button not clickable"
  fi
  echo "v0.0.0" >"$RELEASE_FILE"
  stop_app
}

check_x_button_close() {
  local name="X button close/hide-or-quit"
  if ! command -v openbox >/dev/null 2>&1 || ! command -v wmctrl >/dev/null 2>&1; then
    skip "$name" "openbox/wmctrl unavailable in this image"
    return 0
  fi
  local scen xdisplay=:98
  scen="$(new_scenario "x-close")"
  seed_config "$scen" \
    "first_run_completed=true" \
    "active_provider=groq" \
    "api_key=sk-smoke-key" \
    "hotkey=ctrl_r" \
    "auto_type=false" \
    "overlay_enabled=true" \
    "overlay_backend=webview"
  Xvfb "$xdisplay" -screen 0 1280x900x24 -nolisten tcp >"$TMP/logs/xvfb-98.log" 2>&1 &
  local xvfb98=$!
  local i
  for i in $(seq 1 40); do
    DISPLAY=$xdisplay xdotool getdisplaygeometry >/dev/null 2>&1 && break
    sleep 0.25
  done
  DISPLAY=$xdisplay openbox >"$TMP/logs/openbox.log" 2>&1 &
  local wm_pid=$!
  sleep 0.8
  local log="$TMP/logs/app-xclose.log"
  env DISPLAY=$xdisplay \
    DBUS_SESSION_BUS_ADDRESS="${DBUS_SESSION_BUS_ADDRESS:-}" \
    XDG_CONFIG_HOME="$scen" \
    XDG_DATA_HOME="$scen/xdg-data" \
    XDG_CACHE_HOME="$scen/xdg-cache" \
    XDG_RUNTIME_DIR="$XDG_RUNTIME_DIR" \
    LANG=en_US.UTF-8 LC_ALL=en_US.UTF-8 LANGUAGE=en \
    WEBKIT_DISABLE_COMPOSITING_MODE=1 LIBGL_ALWAYS_SOFTWARE=1 GDK_BACKEND=x11 \
    "$VOICE_BIN" >"$log" 2>&1 &
  local pid=$!
  local listed=0
  for i in $(seq 1 40); do
    if DISPLAY=$xdisplay wmctrl -l 2>/dev/null | grep -q "Voxis"; then listed=1; break; fi
    sleep 0.25
  done
  if [ "$listed" -ne 1 ]; then
    fail "$name" "main window not listed by WM"
    cp "$log" "$EVIDENCE_DIR/xclose-app.log" 2>/dev/null || true
    kill "$pid" 2>/dev/null || true
  else
    # WM_DELETE_WINDOW is what a titlebar X click sends. No tray host in the
    # container => close_action(tray_available=false, dirty=false) = Quit.
    DISPLAY=$xdisplay wmctrl -c "Voxis"
    local exited=0
    for i in $(seq 1 80); do
      if ! kill -0 "$pid" 2>/dev/null; then exited=1; break; fi
      sleep 0.1
    done
    if [ "$exited" -eq 1 ]; then
      pass "$name" "WM close (X) on clean window quit the app (no tray host)"
    else
      fail "$name" "process stayed alive after WM close"
      kill -9 "$pid" 2>/dev/null || true
    fi
  fi
  kill "$wm_pid" 2>/dev/null || true
  kill "$xvfb98" 2>/dev/null || true
  wait "$pid" 2>/dev/null || true
  wait "$wm_pid" 2>/dev/null || true
  wait "$xvfb98" 2>/dev/null || true
}

# =============================================================================
# Main
# =============================================================================
print_summary() {
  section "Summary"
  printf 'PASS=%d FAIL=%d SKIP=%d\n' "$PASS_COUNT" "$FAIL_COUNT" "$SKIP_COUNT"
  [ "$FAIL_COUNT" -eq 0 ]
}

cleanup_inside() {
  stop_app
  if [ -n "${HTTP_PID:-}" ]; then kill "$HTTP_PID" 2>/dev/null || true; fi
  if [ -n "${VMIC_WRITER_PID:-}" ]; then kill "$VMIC_WRITER_PID" 2>/dev/null || true; fi
  pkill -f "autocutsel -selection CLIPBOARD" 2>/dev/null || true
  if [ -n "${XVFB_PID:-}" ]; then kill "$XVFB_PID" 2>/dev/null || true; fi
  pulseaudio --kill >/dev/null 2>&1 || true
}
trap cleanup_inside EXIT

install_packages
# Force update check into the offline error path (no real GitHub calls).
if ! grep -qE '(^|[[:space:]])api\.github\.com([[:space:]]|$)' /etc/hosts 2>/dev/null; then
  echo "127.0.0.1 api.github.com" >>/etc/hosts 2>/dev/null || true
fi
setup_display || { echo "display setup failed" >&2; exit 2; }

if [ "$INFRA_ONLY" -eq 1 ]; then
  setup_audio || fail "infra: audio setup" "PulseAudio null-sink setup failed"
  skip "all app checks" "--infra-only: no voice binary exercised"
  print_summary
  exit $?
fi

if [ -n "$VERSION" ] && [ ! -x "$VOICE_BIN" ]; then
  section "Downloading Voxis release v$VERSION"
  url="${VOXIS_RELEASE_URL:-https://github.com/axelbaumlisto/voxis/releases/download/v${VERSION}/voxis-linux-x64-gui}"
  mkdir -p /opt/voxis
  if ! curl -fsSL "$url" -o "$VOICE_BIN"; then
    echo "FAIL: could not download $url" >&2
    exit 2
  fi
  chmod +x "$VOICE_BIN"
fi
if [ ! -x "$VOICE_BIN" ]; then
  echo "FAIL: no executable voice binary at $VOICE_BIN" >&2
  exit 2
fi

# Phase 1 (no audio device): no-device and unconfigured hotkey checks.
check_no_device_hotkey
check_unconfigured_hotkey

# Phase 2: PulseAudio null-sink + TTS fixture, then recording-backed checks.
if ! setup_audio; then
  fail "infra: audio setup" "PulseAudio null-sink setup failed; recording checks will fail"
fi
start_fake_http

check_fresh_cloud_provider_and_sections
check_retention_zero_preserves_rows
check_corrupt_config_save
check_overlay_and_cloud_401
check_overlay_click_through
check_preview_grips
check_auto_type_guard_and_clipboard
check_history_disabled
check_onboarding_locales
check_llm_api_key_placeholder
check_vad_legacy_toggle
check_settings_advanced_suite
check_local_models_and_provider
check_confirm_dialogs_history_dictionary
check_ru_copy_pluralization
check_tray_single_instance_quit
check_x_button_close
check_update_check_online

print_summary
