#!/usr/bin/env bash
# =============================================================
#  Pc4 — PS4 Emulator — Installer for Linux / macOS
#  Usage: bash install.sh [--no-jit] [--prefix /usr/local]
# =============================================================
set -euo pipefail

# ── Colors ────────────────────────────────────────────────────
RED='\033[0;31m'; GREEN='\033[0;32m'; YELLOW='\033[1;33m'
CYAN='\033[0;36m'; BOLD='\033[1m'; NC='\033[0m'

info()  { echo -e "${CYAN}[Pc4]${NC} $*"; }
ok()    { echo -e "${GREEN}[OK]${NC}  $*"; }
warn()  { echo -e "${YELLOW}[WARN]${NC} $*"; }
die()   { echo -e "${RED}[ERR]${NC}  $*" >&2; exit 1; }

# ── Defaults ──────────────────────────────────────────────────
PREFIX="${PREFIX:-$HOME/.local}"
ENABLE_JIT=true
INSTALL_DIR="$PREFIX/bin"
BUILD_TYPE="release"

# ── Parse args ────────────────────────────────────────────────
for arg in "$@"; do
    case "$arg" in
        --no-jit)        ENABLE_JIT=false ;;
        --debug)         BUILD_TYPE="debug" ;;
        --prefix=*)      PREFIX="${arg#*=}"; INSTALL_DIR="$PREFIX/bin" ;;
        --help|-h)
            echo "Usage: bash install.sh [--no-jit] [--debug] [--prefix=DIR]"
            exit 0 ;;
    esac
done

echo ""
echo -e "${BOLD}Pc4 installer${NC}"
echo -e "PlayStation 4 emulator for Linux and macOS"
echo ""

# ── Detect OS ─────────────────────────────────────────────────
OS="unknown"
PKG_MGR=""
if   [[ "$OSTYPE" == "linux-gnu"* ]]; then
    OS="linux"
    if command -v apt-get &>/dev/null; then PKG_MGR="apt";
    elif command -v dnf  &>/dev/null; then PKG_MGR="dnf";
    elif command -v pacman &>/dev/null; then PKG_MGR="pacman"; fi
elif [[ "$OSTYPE" == "darwin"* ]];    then OS="macos"; PKG_MGR="brew";
else die "Unsupported operating system: $OSTYPE"; fi

info "OS: $OS  |  Prefix: $PREFIX  |  JIT: $ENABLE_JIT"
echo ""

# ── 1. Rust ───────────────────────────────────────────────────
info "Checking for Rust..."
if ! command -v cargo &>/dev/null; then
    warn "Rust not found; installing through rustup..."
    curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --default-toolchain stable
    # shellcheck source=/dev/null
    source "$HOME/.cargo/env"
    ok "Rust installed"
else
    RUST_VER=$(rustc --version | awk '{print $2}')
    ok "Rust $RUST_VER found"
fi

# ── 2. System dependencies ──────────────────────────────────
info "Installing system dependencies..."

install_linux_apt() {
    sudo apt-get update -qq
    sudo apt-get install -y \
        build-essential cmake clang \
        libvulkan1 mesa-vulkan-drivers vulkan-tools \
        libasound2-dev \
        libsdl2-dev \
        pkg-config \
        git
    ok "apt dependencies installed"
}

install_linux_dnf() {
    sudo dnf install -y \
        gcc gcc-c++ cmake clang \
        vulkan-loader vulkan-tools \
        alsa-lib-devel \
        SDL2-devel \
        pkg-config \
        git
    ok "dnf dependencies installed"
}

install_linux_pacman() {
    sudo pacman -Sy --noconfirm \
        base-devel cmake clang \
        vulkan-icd-loader vulkan-tools \
        alsa-lib \
        sdl2 \
        pkg-config \
        git
    ok "pacman dependencies installed"
}

install_macos() {
    if ! command -v brew &>/dev/null; then
        warn "Homebrew not found; installing it..."
        /bin/bash -c "$(curl -fsSL https://raw.githubusercontent.com/Homebrew/install/HEAD/install.sh)"
    fi
    brew install cmake llvm sdl2 molten-vk pkg-config
    ok "Homebrew dependencies installed"
}

case "$PKG_MGR" in
    apt)    install_linux_apt ;;
    dnf)    install_linux_dnf ;;
    pacman) install_linux_pacman ;;
    brew)   install_macos ;;
    *)      warn "Unrecognised package manager. Install manually: cmake clang libvulkan1 libasound2-dev" ;;
esac

# ── 3. Vulkan check ────────────────────────────────────────
info "Checking for Vulkan..."
if command -v vulkaninfo &>/dev/null; then
    if vulkaninfo --summary 2>/dev/null | grep -q "GPU"; then
        ok "Vulkan is available"
    else
        warn "Vulkan is installed but no GPU was detected (fine for VMs and CI)"
    fi
else
    warn "vulkaninfo not found - continuing anyway"
fi

# ── 4. Clone or update the repository ──────────────────────────────────
PC4_SRC="${PC4_SRC:-$HOME/Pc4}"

if [[ ! -d "$PC4_SRC/.git" ]]; then
    info "Cloning Pc4 from GitHub..."
    git clone https://github.com/ciao22king/Pc4.git "$PC4_SRC" \
        || die "Clone failed. Set PC4_SRC if the sources are already on disk."
else
    info "Updating Pc4..."
    git -C "$PC4_SRC" pull --rebase
fi
ok "Sources ready in $PC4_SRC"

# ── 5. Build ──────────────────────────────────────────────────
info "Building Pc4 ($BUILD_TYPE)..."
cd "$PC4_SRC"

FEATURES=""
if $ENABLE_JIT; then
    # Check whether LLVM is available
    if command -v llvm-config &>/dev/null || command -v llvm-config-17 &>/dev/null; then
        FEATURES="--features jit"
        info "LLVM JIT enabled"
    else
        warn "LLVM not found - building without JIT"
    fi
fi

if [[ "$BUILD_TYPE" == "release" ]]; then
    cargo build --release $FEATURES
    BINARY="target/release/pc4"
else
    cargo build $FEATURES
    BINARY="target/debug/pc4"
fi

ok "Build finished"

# ── 6. Install ───────────────────────────────────────────────
info "Installing into $INSTALL_DIR..."
mkdir -p "$INSTALL_DIR"
install -m 755 "$BINARY" "$INSTALL_DIR/pc4"

# Create data directories
DATA_DIR="${XDG_DATA_HOME:-$HOME/.local/share}/pc4"
CACHE_DIR="${XDG_CACHE_HOME:-$HOME/.cache}/pc4"
mkdir -p "$DATA_DIR/saves" "$CACHE_DIR/shaders"

# ── 7. Desktop entry (Linux) ──────────────────────────────────
if [[ "$OS" == "linux" ]]; then
    DESKTOP_DIR="${XDG_DATA_HOME:-$HOME/.local/share}/applications"
    mkdir -p "$DESKTOP_DIR"
    cat > "$DESKTOP_DIR/pc4.desktop" << 'EOF'
[Desktop Entry]
Name=Pc4 PS4 Emulator
Comment=PlayStation 4 Emulator
Exec=pc4 %f
Icon=pc4
Terminal=false
Type=Application
Categories=Game;Emulator;
MimeType=application/x-elf;
EOF
    ok "Desktop entry created"
fi

# ── 8. PATH check ─────────────────────────────────────────────
if ! echo "$PATH" | grep -q "$INSTALL_DIR"; then
    echo ""
    warn "$INSTALL_DIR is not on your PATH."
    echo "  Add it to your ~/.bashrc or ~/.zshrc:"
    echo -e "  ${CYAN}export PATH=\"\$PATH:$INSTALL_DIR\"${NC}"
fi

# ── Done ──────────────────────────────────────────────────────
echo ""
echo -e "${GREEN}${BOLD}Pc4 installed successfully.${NC}"
echo ""
echo -e "  Usage: ${CYAN}pc4 path/to/game.elf${NC}"
echo -e "  Help:  ${CYAN}pc4 --help${NC}"
echo ""
echo -e "  Use only games you legally own."
echo ""
