#!/usr/bin/env bash
# Roamer Installer Script
# Installs Roamer as compiled binaries, setting up ~/.roamer without source code files.
# Usage: curl -fsSL <url> | bash   OR   ./install.sh (from local repo)

set -euo pipefail

INSTALL_DIR="${HOME}/.roamer"
BIN_DIR="${INSTALL_DIR}/bin"
LOCAL_BIN_DIR="${HOME}/.local/bin"

echo "🐾 Starting Roamer installation..."

# 1. Dependency Checks
MISSING_DEPS=()
for cmd in cargo rustc python3 pkg-config; do
    if ! command -v "$cmd" >/dev/null 2>&1; then
        MISSING_DEPS+=("$cmd")
    fi
done

if [ ${#MISSING_DEPS[@]} -ne 0 ]; then
    echo "❌ Error: Missing required build commands: ${MISSING_DEPS[*]}" >&2
    echo "Please install Rust/Cargo, Python 3, and build utilities first." >&2
    exit 1
fi

# Check native headers/libraries via pkg-config
NATIVE_LIBS=("x11" "xext" "xfixes" "xrender" "cairo" "pango" "pangocairo" "librsvg-2.0")
MISSING_LIBS=()
for lib in "${NATIVE_LIBS[@]}"; do
    if ! pkg-config --exists "$lib" >/dev/null 2>&1; then
        MISSING_LIBS+=("$lib")
    fi
done

if [ ${#MISSING_LIBS[@]} -ne 0 ]; then
    echo "❌ Error: Missing required native development libraries: ${MISSING_LIBS[*]}" >&2
    echo "On Debian/Ubuntu, please run:" >&2
    echo "  sudo apt install libx11-dev libxext-dev libxfixes-dev libxrender-dev libcairo2-dev libpango1.0-dev librsvg2-dev" >&2
    exit 1
fi

# 2. Determine Source Location
TEMP_DIR=""
cleanup() {
    if [ -n "$TEMP_DIR" ] && [ -d "$TEMP_DIR" ]; then
        echo "🧹 Cleaning up temporary build directory..."
        rm -rf "$TEMP_DIR"
    fi
}
trap cleanup EXIT

# Check if we are running inside the repository directory
if [ -f "Cargo.toml" ] && [ -d "src" ] && [ -d "agent" ]; then
    SRC_DIR="$(pwd)"
    echo "📂 Installing from local directory: $SRC_DIR"
else
    # We are running via curl. Clone/download the repository.
    echo "📥 Downloading Roamer source code..."
    TEMP_DIR="$(mktemp -d -t roamer-build-XXXXXX)"
    if command -v git >/dev/null 2>&1; then
        git clone --depth 1 https://github.com/quangliz/roamer.git "$TEMP_DIR"
    else
        # Fallback to downloading zip archive
        echo "📥 Git not found, downloading zip..."
        python3 -c "import urllib.request, zipfile, io; r = urllib.request.urlopen('https://github.com/quangliz/roamer/archive/refs/heads/main.zip'); z = zipfile.ZipFile(io.BytesIO(r.read())); z.extractall('$TEMP_DIR')"
        # Move extracted contents to root of TEMP_DIR
        EXTRACTED_DIR=$(find "$TEMP_DIR" -maxdepth 1 -type d -name "roamer-*" | head -n 1)
        mv "$EXTRACTED_DIR"/* "$TEMP_DIR"/ || true
        mv "$EXTRACTED_DIR"/.* "$TEMP_DIR"/ || true 2>/dev/null
    fi
    SRC_DIR="$TEMP_DIR"
fi

# 3. Build Rust pet binary
echo "🦀 Building Rust pet binary (release mode)..."
(
    cd "$SRC_DIR"
    cargo build --release
)

# 4. Compile Python agent and UI dialog with PyInstaller
echo "🐍 Compiling Python agent and UI prompt into standalone binaries..."
BUILD_VENV="$SRC_DIR/build_venv"
python3 -m venv "$BUILD_VENV"
"$BUILD_VENV/bin/pip" install --upgrade pip
"$BUILD_VENV/bin/pip" install -r "$SRC_DIR/agent/requirements.txt"
"$BUILD_VENV/bin/pip" install pyinstaller

(
    cd "$SRC_DIR"
    # Find sqlite-vec's shared library extension (vec0.so) dynamically in the build virtual environment
    SQLITE_VEC_SO=$(find "$BUILD_VENV" -name "vec0.so" | head -n 1)
    if [ -n "$SQLITE_VEC_SO" ]; then
        echo "🔍 Found sqlite-vec shared extension: $SQLITE_VEC_SO"
        "$BUILD_VENV/bin/pyinstaller" --onefile --paths=agent agent/agent.py --name=roamer-agent --add-binary "${SQLITE_VEC_SO}:sqlite_vec" --clean
    else
        echo "⚠️ Warning: sqlite-vec extension (vec0.so) not found, compiling agent without it."
        "$BUILD_VENV/bin/pyinstaller" --onefile --paths=agent agent/agent.py --name=roamer-agent --clean
    fi
    "$BUILD_VENV/bin/pyinstaller" --onefile --paths=agent agent/gui_input.py --name=roamer-gui-input --clean
)

# 5. Create Target Directory Structure
echo "📁 Setting up installation directories under $INSTALL_DIR..."
mkdir -p "$BIN_DIR"
mkdir -p "$INSTALL_DIR/settings"
mkdir -p "$INSTALL_DIR/skills"
mkdir -p "$INSTALL_DIR/mcp"
mkdir -p "$INSTALL_DIR/assets"

# 6. Copy Files
echo "🚀 Copying compiled binaries and assets..."
install -m755 "$SRC_DIR/target/release/roamer" "$BIN_DIR/roamer"
install -m755 "$SRC_DIR/dist/roamer-agent" "$BIN_DIR/roamer-agent"
install -m755 "$SRC_DIR/dist/roamer-gui-input" "$BIN_DIR/roamer-gui-input"
install -m755 "$SRC_DIR/roamer-ask" "$BIN_DIR/roamer-ask"

# Copy default skills
echo "📚 Installing default skills..."
cp -r "$SRC_DIR/agent/skills"/* "$INSTALL_DIR/skills/"

# Copy assets
echo "🎨 Installing asset files..."
cp -r "$SRC_DIR/assets/pets" "$INSTALL_DIR/assets/"

# 7. Initialize default config
echo "⚙️ Initializing configuration..."
"$BUILD_VENV/bin/python" -c "import sys; sys.path.insert(0, '$SRC_DIR/agent'); import config; config.load_config()"


# 8. Create symlinks in ~/.local/bin
echo "🔗 Creating symlinks in $LOCAL_BIN_DIR..."
mkdir -p "$LOCAL_BIN_DIR"
ln -sf "$BIN_DIR/roamer" "$LOCAL_BIN_DIR/roamer"
ln -sf "$BIN_DIR/roamer-ask" "$LOCAL_BIN_DIR/roamer-ask"

echo "🎉 Installation complete!"
echo "--------------------------------------------------------"
echo "Roamer has been installed successfully!"
echo "Directories created:"
echo " - Settings & config:  $INSTALL_DIR"
echo " - Executables:        $BIN_DIR"
echo " - Symlinks created:   $LOCAL_BIN_DIR/roamer"
echo "                       $LOCAL_BIN_DIR/roamer-ask"
echo ""
echo "To run Roamer as a daemon:"
echo "  roamer --daemon"
echo ""
echo "To ask the companion a question:"
echo "  roamer-ask"
echo "--------------------------------------------------------"
