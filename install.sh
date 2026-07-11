#!/usr/bin/env bash
set -euo pipefail

INSTALL_DIR="${INSTALL_DIR:-${ROAMER_HOME:-$HOME/.roamer}}"
BIN_DIR="$INSTALL_DIR/bin"
LOCAL_BIN_DIR="${LOCAL_BIN_DIR:-$HOME/.local/bin}"

echo "🐾 Installing the single-runtime Roamer build..."

missing_commands=()
for command in cargo rustc pkg-config; do
    command -v "$command" >/dev/null 2>&1 || missing_commands+=("$command")
done
if [ "${#missing_commands[@]}" -ne 0 ]; then
    echo "Missing build commands: ${missing_commands[*]}" >&2
    exit 1
fi

native_libraries=(x11 xext xfixes xrender cairo pango pangocairo librsvg-2.0)
missing_libraries=()
for library in "${native_libraries[@]}"; do
    pkg-config --exists "$library" || missing_libraries+=("$library")
done
if [ "${#missing_libraries[@]}" -ne 0 ]; then
    echo "Missing native development libraries: ${missing_libraries[*]}" >&2
    echo "Debian/Ubuntu: sudo apt install build-essential cargo rustc pkg-config libx11-dev libxext-dev libxfixes-dev libxrender-dev libcairo2-dev libpango1.0-dev librsvg2-dev" >&2
    exit 1
fi

temporary_source=""
cleanup() {
    if [ -n "$temporary_source" ] && [ -d "$temporary_source" ]; then
        rm -rf "$temporary_source"
    fi
}
trap cleanup EXIT

if [ -f Cargo.toml ] && [ -d src ] && [ -d assets ]; then
    source_dir="$(pwd)"
else
    command -v git >/dev/null 2>&1 || { echo "git is required for a remote install." >&2; exit 1; }
    temporary_source="$(mktemp -d -t roamer-build-XXXXXX)"
    git clone --depth 1 https://github.com/quangliz/roamer.git "$temporary_source"
    source_dir="$temporary_source"
fi

(
    cd "$source_dir"
    cargo build --locked --release
)

mkdir -p "$BIN_DIR" "$LOCAL_BIN_DIR" "$INSTALL_DIR/skills" "$INSTALL_DIR/assets"
install -m755 "$source_dir/target/release/roamer" "$BIN_DIR/roamer"

for alias in roamer-ask roamer-agent roamerctl; do
    ln -sfn roamer "$BIN_DIR/$alias"
done
for alias in roamer roamer-ask roamer-agent roamerctl; do
    ln -sfn "$BIN_DIR/$alias" "$LOCAL_BIN_DIR/$alias"
done

if [ -d "$source_dir/skills" ]; then
    cp -a "$source_dir/skills/." "$INSTALL_DIR/skills/"
fi
mkdir -p "$INSTALL_DIR/assets/pets"
cp -a "$source_dir/assets/pets/." "$INSTALL_DIR/assets/pets/"

# This initializes/migrates schema v2 locally. It never requests an API key.
ROAMER_HOME="$INSTALL_DIR" "$BIN_DIR/roamer" config show >/dev/null

echo "Installed one executable with four names:"
echo "  $LOCAL_BIN_DIR/roamer"
echo "  $LOCAL_BIN_DIR/roamer-ask"
echo "  $LOCAL_BIN_DIR/roamer-agent"
echo "  $LOCAL_BIN_DIR/roamerctl"
echo "Run: roamer daemon"
