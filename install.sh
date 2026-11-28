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
echo -e "${BOLD}╔══════════════════════════════════════════╗${NC}"
echo -e "${BOLD}║   🎮  Pc4  PS4 Emulator  Installer      ║${NC}"
echo -e "${BOLD}╚══════════════════════════════════════════╝${NC}"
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
else die "Sistema operativo non supportato: $OSTYPE"; fi

info "OS: $OS  |  Prefix: $PREFIX  |  JIT: $ENABLE_JIT"
echo ""

# ── 1. Rust ───────────────────────────────────────────────────
info "Verifica Rust..."
if ! command -v cargo &>/dev/null; then
    warn "Rust non trovato. Installazione tramite rustup..."
    curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --default-toolchain stable
    # shellcheck source=/dev/null
    source "$HOME/.cargo/env"
    ok "Rust installato"
else
    RUST_VER=$(rustc --version | awk '{print $2}')
    ok "Rust $RUST_VER trovato"
fi

# ── 2. Dipendenze di sistema ──────────────────────────────────
info "Installazione dipendenze di sistema..."

install_linux_apt() {
    sudo apt-get update -qq
    sudo apt-get install -y \
        build-essential cmake clang \
        libvulkan-dev vulkan-tools \
        libasound2-dev \
        libsdl2-dev \
        pkg-config \
        git
    ok "Dipendenze apt installate"
}

install_linux_dnf() {
    sudo dnf install -y \
        gcc gcc-c++ cmake clang \
        vulkan-devel vulkan-tools \
        alsa-lib-devel \
        SDL2-devel \
        pkg-config \
        git
    ok "Dipendenze dnf installate"
}

install_linux_pacman() {
    sudo pacman -Sy --noconfirm \
        base-devel cmake clang \
        vulkan-devel \
        alsa-lib \
        sdl2 \
        pkg-config \
        git
    ok "Dipendenze pacman installate"
}

install_macos() {
    if ! command -v brew &>/dev/null; then
        warn "Homebrew non trovato. Installazione..."
        /bin/bash -c "$(curl -fsSL https://raw.githubusercontent.com/Homebrew/install/HEAD/install.sh)"
    fi
    brew install cmake llvm sdl2 molten-vk pkg-config
    ok "Dipendenze brew installate"
}

case "$PKG_MGR" in
    apt)    install_linux_apt ;;
    dnf)    install_linux_dnf ;;
    pacman) install_linux_pacman ;;
    brew)   install_macos ;;
    *)      warn "Package manager non riconosciuto. Installa manualmente: cmake clang libvulkan-dev libasound2-dev" ;;
esac

# ── 3. Verifica Vulkan ────────────────────────────────────────
info "Verifica Vulkan..."
if command -v vulkaninfo &>/dev/null; then
    if vulkaninfo --summary 2>/dev/null | grep -q "GPU"; then
        ok "Vulkan disponibile"
    else
        warn "Vulkan installato ma nessuna GPU rilevata (OK per VM/CI)"
    fi
else
    warn "vulkaninfo non trovato — continua comunque"
fi

# ── 4. Clona o aggiorna repo ──────────────────────────────────
PC4_SRC="${PC4_SRC:-$HOME/Pc4}"

if [[ ! -d "$PC4_SRC/.git" ]]; then
    info "Clonazione Pc4 da GitHub..."
    git clone https://github.com/$(git config user.name 2>/dev/null || echo "pc4-emu")/Pc4.git "$PC4_SRC" \
        || die "Clonazione fallita. Imposta PC4_SRC se hai già i sorgenti."
else
    info "Aggiornamento Pc4..."
    git -C "$PC4_SRC" pull --rebase
fi
ok "Sorgenti pronti in $PC4_SRC"

# ── 5. Build ──────────────────────────────────────────────────
info "Build Pc4 ($BUILD_TYPE)..."
cd "$PC4_SRC"

FEATURES=""
if $ENABLE_JIT; then
    # Controlla se LLVM è disponibile
    if command -v llvm-config &>/dev/null || command -v llvm-config-17 &>/dev/null; then
        FEATURES="--features jit"
        info "JIT LLVM abilitato"
    else
        warn "LLVM non trovato — build senza JIT"
    fi
fi

if [[ "$BUILD_TYPE" == "release" ]]; then
    cargo build --release $FEATURES
    BINARY="target/release/pc4"
else
    cargo build $FEATURES
    BINARY="target/debug/pc4"
fi

ok "Build completata"

# ── 6. Installa ───────────────────────────────────────────────
info "Installazione in $INSTALL_DIR..."
mkdir -p "$INSTALL_DIR"
cp "$BINARY" "$INSTALL_DIR/pc4"
chmod +x "$INSTALL_DIR/pc4"

# Crea directory dati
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
    ok "Desktop entry creato"
fi

# ── 8. PATH check ─────────────────────────────────────────────
if ! echo "$PATH" | grep -q "$INSTALL_DIR"; then
    echo ""
    warn "$INSTALL_DIR non è nel PATH."
    echo "  Aggiungi al tuo ~/.bashrc o ~/.zshrc:"
    echo -e "  ${CYAN}export PATH=\"\$PATH:$INSTALL_DIR\"${NC}"
fi

# ── Done ──────────────────────────────────────────────────────
echo ""
echo -e "${GREEN}${BOLD}╔══════════════════════════════════════════╗${NC}"
echo -e "${GREEN}${BOLD}║  ✅  Pc4 installato con successo!        ║${NC}"
echo -e "${GREEN}${BOLD}╚══════════════════════════════════════════╝${NC}"
echo ""
echo -e "  Uso: ${CYAN}pc4 path/al/gioco.elf${NC}"
echo -e "  Help: ${CYAN}pc4 --help${NC}"
echo ""
echo -e "  ⚖️  Ricorda: usa solo giochi di cui sei proprietario legittimo."
echo ""
