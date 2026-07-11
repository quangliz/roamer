#!/usr/bin/env bash
set -euo pipefail

root_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." >/dev/null 2>&1 && pwd)"
roamer_bin="${ROAMER_BIN:-$root_dir/target/release/roamer}"

if [ -z "${OPENAI_API_KEY:-}" ]; then
    echo "OPENAI_API_KEY is required for the opt-in live smoke test." >&2
    exit 1
fi

runtime_home="$(mktemp -d)"
trap 'rm -rf "$runtime_home"' EXIT
ROAMER_HOME="$runtime_home" "$roamer_bin" agent --mode chat --query "Reply with exactly: roamer live smoke ok"
