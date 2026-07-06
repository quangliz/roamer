#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." >/dev/null 2>&1 && pwd)"
TMP_HOME="$(mktemp -d)"
ROAMER_PID=""
ROAMER_LOG="$TMP_HOME/roamer.log"

cleanup() {
    if [ -n "$ROAMER_PID" ] && kill -0 "$ROAMER_PID" 2>/dev/null; then
        kill "$ROAMER_PID" 2>/dev/null || true
        wait "$ROAMER_PID" 2>/dev/null || true
    fi
    rm -rf "$TMP_HOME"
}
trap cleanup EXIT

if [ -z "${DISPLAY:-}" ]; then
    echo "smoke: DISPLAY is not set; skipping live X11 loop smoke test."
    exit 0
fi

HOME="$TMP_HOME" "$ROOT_DIR/roamer" >"$ROAMER_LOG" 2>&1 &
ROAMER_PID="$!"

SOCKET_PATH="$TMP_HOME/.roamer/roamer.sock"

for _ in $(seq 1 40); do
    if [ -S "$SOCKET_PATH" ]; then
        break
    fi
    if ! kill -0 "$ROAMER_PID" 2>/dev/null; then
        if grep -qi "Cannot open X display" "$ROAMER_LOG"; then
            echo "smoke: DISPLAY is set but cannot be opened; skipping live X11 loop smoke test."
            exit 0
        fi
        echo "smoke: roamer exited before creating socket." >&2
        cat "$ROAMER_LOG" >&2
        exit 1
    fi
    sleep 0.1
done

if [ ! -S "$SOCKET_PATH" ]; then
    echo "smoke: timed out waiting for $SOCKET_PATH." >&2
    cat "$ROAMER_LOG" >&2
    exit 1
fi

PYTHONDONTWRITEBYTECODE=1 python3 "$ROOT_DIR/scripts/roamerctl.py" \
    --socket "$SOCKET_PATH" state thinking
PYTHONDONTWRITEBYTECODE=1 python3 "$ROOT_DIR/scripts/roamerctl.py" \
    --socket "$SOCKET_PATH" state streaming
PYTHONDONTWRITEBYTECODE=1 python3 "$ROOT_DIR/scripts/roamerctl.py" \
    --socket "$SOCKET_PATH" text "smoke test"
PYTHONDONTWRITEBYTECODE=1 python3 "$ROOT_DIR/scripts/roamerctl.py" \
    --socket "$SOCKET_PATH" text "Tóm tắt tiếng Việt ổn chứ? 🌊🦀"
PYTHONDONTWRITEBYTECODE=1 python3 "$ROOT_DIR/scripts/roamerctl.py" \
    --socket "$SOCKET_PATH" emote happy --seconds 1
PYTHONDONTWRITEBYTECODE=1 python3 "$ROOT_DIR/scripts/roamerctl.py" \
    --socket "$SOCKET_PATH" state done

sleep 0.2

if ! kill -0 "$ROAMER_PID" 2>/dev/null; then
    echo "smoke: roamer exited during socket command test." >&2
    exit 1
fi

echo "smoke: live X11 loop and socket protocol passed."
