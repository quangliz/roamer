#!/usr/bin/env bash
set -euo pipefail

root_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." >/dev/null 2>&1 && pwd)"
roamer_bin="${ROAMER_BIN:-$root_dir/target/release/roamer}"
test_root="$(mktemp -d)"
runtime_home="$test_root/runtime"
alias_dir="$test_root/bin"
renderer_pid=""
renderer_log="$test_root/renderer.log"

cleanup() {
    if [ -n "$renderer_pid" ] && kill -0 "$renderer_pid" 2>/dev/null; then
        kill "$renderer_pid" 2>/dev/null || true
        wait "$renderer_pid" 2>/dev/null || true
    fi
    rm -rf "$test_root"
}
trap cleanup EXIT

if [ ! -x "$roamer_bin" ]; then
    echo "smoke: missing executable: $roamer_bin" >&2
    exit 1
fi

mkdir -p "$alias_dir" "$runtime_home"
for alias in roamer roamer-ask roamer-agent roamerctl; do
    ln -s "$roamer_bin" "$alias_dir/$alias"
done

ROAMER_HOME="$runtime_home" "$alias_dir/roamer" config show >/dev/null
ROAMER_HOME="$runtime_home" "$alias_dir/roamer" memory list >/dev/null
ROAMER_HOME="$runtime_home" "$alias_dir/roamer" skills list >/dev/null
ROAMER_HOME="$runtime_home" "$alias_dir/roamer" mcp list >/dev/null
ROAMER_HOME="$runtime_home" "$alias_dir/roamer" traces recent >/dev/null
ROAMER_HOME="$runtime_home" "$alias_dir/roamer-agent" --help >/dev/null
ROAMER_HOME="$runtime_home" "$alias_dir/roamerctl" --help >/dev/null
printf '/help\n' | ROAMER_HOME="$runtime_home" ROAMER_INPUT_BACKEND=cli "$alias_dir/roamer-ask" --backend cli >/dev/null

# Prove maintained local/runtime paths do not depend on a Python executable.
env -u OPENAI_API_KEY PATH="$alias_dir" ROAMER_HOME="$runtime_home" "$alias_dir/roamer" config show >/dev/null

if [ -z "${DISPLAY:-}" ]; then
    echo "smoke: aliases, clean ROAMER_HOME, CLI fallback, and no-Python local paths passed; DISPLAY is unset, so live X11 was skipped."
    exit 0
fi

ROAMER_HOME="$runtime_home" "$alias_dir/roamer" >"$renderer_log" 2>&1 &
renderer_pid="$!"
socket_path="$runtime_home/roamer.sock"

for _ in $(seq 1 50); do
    [ -S "$socket_path" ] && break
    if ! kill -0 "$renderer_pid" 2>/dev/null; then
        if grep -Eqi "Cannot open X display|Window initialization error" "$renderer_log"; then
            echo "smoke: DISPLAY cannot be opened; local and alias checks passed, live X11 skipped."
            exit 0
        fi
        echo "smoke: renderer exited before creating its socket." >&2
        cat "$renderer_log" >&2
        exit 1
    fi
    sleep 0.1
done

[ -S "$socket_path" ] || { echo "smoke: timed out waiting for $socket_path" >&2; cat "$renderer_log" >&2; exit 1; }

ROAMER_HOME="$runtime_home" "$alias_dir/roamerctl" state thinking
ROAMER_HOME="$runtime_home" "$alias_dir/roamerctl" state streaming
ROAMER_HOME="$runtime_home" "$alias_dir/roamerctl" text "Tóm tắt tiếng Việt ổn chứ? 🌊🦀"
ROAMER_HOME="$runtime_home" "$alias_dir/roamerctl" emote happy --seconds 1
ROAMER_HOME="$runtime_home" "$alias_dir/roamerctl" state done

sleep 0.2
kill -0 "$renderer_pid" 2>/dev/null || { echo "smoke: renderer exited during socket checks." >&2; exit 1; }
echo "smoke: aliases, clean home, Unicode socket protocol, CLI fallback, no-Python paths, and live X11 passed."
