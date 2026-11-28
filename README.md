# Pc4 - PlayStation 4 emulator

Pc4 is an open-source PlayStation 4 emulator written in Rust and C++. It contains no
Sony firmware, no Sony keys and no Sony libraries: everything is an independent
high-level emulation (HLE) of the PS4 interfaces.

See [LEGAL.md](LEGAL.md) for the full compliance notes.

## Features

| Component | Implementation |
|---|---|
| CPU | AMD Jaguar x86-64 (8 cores), interpreter with an LLVM JIT backend behind a feature flag |
| GPU | AMD GCN command processing translated to Vulkan, shaders recompiled from GCN to SPIR-V |
| Kernel | Orbis OS HLE: syscalls reimplemented from public documentation |
| Audio | HLE libSceAudio (48 kHz stereo) |
| Input | HLE libScePad for the DualShock 4, plus keyboard |
| Loader | Homebrew ELF, decrypted SELF, decrypted PKG |
| VFS | Virtual file system; PS4 paths map to directories you own |
| GUI | Native desktop interface built with egui/eframe |

## What is not included

These files are never bundled, downloaded or required:

```
PS4UPDATE.PUP          Sony firmware
PS4 BIOS               Does not exist separately; the firmware contains everything
Cryptographic keys     Sony property; distributing them is illegal
libSce*.prx            Proprietary Sony libraries
Sony certificates      Sony property
Orbis system files     Proprietary Sony kernel
```

What the project does contain, all written from scratch:

- an independent HLE implementation of the PS4 syscalls;
- a GCN to SPIR-V shader compiler;
- a virtual file system that maps PS4 paths onto local directories;
- an ELF loader for unencrypted homebrew.

Legal basis:

| Case | Principle |
|---|---|
| Sega v. Accolade (1992) | Reverse engineering for interoperability is lawful |
| Sony v. Connectix (2000) | Emulation itself is lawful |
| 17 U.S.C. § 107 | Fair use for reverse engineering |
| EU Directive 2009/24/EC | Decompilation for interoperability is lawful in the EU |

## Build

Requirements:

```bash
# Rust 1.75 or newer
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh

# C++ toolchain (GCC 12+ or Clang 15+)
sudo apt install build-essential clang cmake

# Vulkan
sudo apt install libvulkan-dev vulkan-tools

# Optional: LLVM, only for the JIT backend
sudo apt install llvm-17-dev
```

Compile:

```bash
cargo build              # debug build with symbols
cargo build --release    # optimised build
cargo build --release --features jit
```

Run:

```bash
./target/release/pc4 path/to/homebrew.elf
./target/release/pc4 --fullscreen game.elf
RUST_LOG=debug ./target/debug/pc4 --no-jit game.elf
./target/release/pc4 --null-gpu game.elf
```

Command line options:

```
-f, --fullscreen   Start in fullscreen
    --no-jit       Use the software interpreter instead of the LLVM JIT
    --nogui        Run without the GUI (headless CLI mode)
    --opengl       Use the OpenGL backend
    --null-gpu     Use the null GPU backend (testing)
    --threads <N>  Number of CPU threads
-h, --help         Show help
```

Installer scripts are provided for Linux and macOS (`install.sh`) and for Windows
(`install.ps1`).

## Graphical interface

The desktop interface opens when no game path is given. It is a dark theme with a
PlayStation-blue accent, built around the game library.

- Library with grid and list layouts, sorting, search and a compatibility filter.
- Game properties, launch and "show in folder" from the context menu.
- Settings window with the General, CPU, Graphics, Audio, Input, Folders and
  Advanced tabs.
- System log docked at the bottom, colour coded by level.
- Status bar with the emulator state and live frame metrics.
- Performance overlay, toggled from the View menu.

Keyboard shortcuts:

| Shortcut | Action |
|---|---|
| Ctrl+O | Open a game |
| F5 | Start |
| F6 | Pause or resume |
| F7 | Stop |
| F8 | Restart |
| F11 | Toggle fullscreen |
| F12 | Screenshot |

## Project layout

```
Pc4/
├── src/                          Rust core
│   ├── main.rs                   Entry point, wires CLI and GUI
│   ├── cli.rs                    Command line parsing
│   ├── lib.rs                    Emulator struct and subsystem wiring
│   ├── cpu/mod.rs                x86-64 interpreter and JIT front end
│   ├── gpu/                      AMD GCN GPU
│   │   ├── mod.rs                GPU orchestration
│   │   ├── vulkan.rs             Vulkan backend
│   │   ├── shader.rs             GCN to SPIR-V compiler
│   │   └── command_processor.rs  PM4 packet parser
│   ├── memory/mod.rs             Virtual memory, 8 GB user space
│   ├── kernel/                   Kernel HLE
│   │   ├── mod.rs                Syscall dispatcher
│   │   ├── file_system.rs        Virtual file system
│   │   ├── thread.rs             Thread HLE
│   │   ├── process.rs            Process HLE
│   │   └── ipc.rs                IPC stubs
│   ├── hle/                      High level emulation of the PS4 libraries
│   │   ├── mod.rs                HLE function registry
│   │   ├── libc.rs               malloc, memset, printf
│   │   ├── libkernel.rs          sceKernel* functions
│   │   ├── libscepad.rs          DualShock 4
│   │   ├── libsceavplayer.rs     Media player
│   │   └── libscengs.rs          NGS audio
│   ├── loader/mod.rs             ELF, SELF and PKG loader
│   ├── audio/mod.rs              Audio output
│   ├── input/mod.rs              Controller and keyboard input
│   ├── utils/                    Logging, timers, math helpers
│   └── ui/                       egui interface
│       ├── theme.rs              Design tokens: colours, type scale, spacing
│       ├── icons.rs              Vector icon set
│       ├── app.rs                Application state and frame loop
│       ├── menu_bar.rs           Menu bar and toolbar
│       ├── game_library.rs       Sidebar, search, grid and list views
│       ├── game_card.rs          Grid card, list row, performance overlay
│       ├── properties.rs         Game properties dialog
│       ├── settings.rs           Settings window
│       ├── log_panel.rs          Docked system log
│       ├── status_bar.rs         Status bar
│       └── about.rs              About dialog
├── cpp/                          C++ backends
│   ├── vulkan_backend/           Rendering, swapchain, pipelines, memory, GCN translation
│   ├── shader_compiler/          GCN decoder, SPIR-V emitter, shader cache
│   └── audio_backend/            Audio output and sample formats
├── Cargo.toml                    Rust dependencies
├── CMakeLists.txt                C++ build
├── build.rs                      Rust and C++ bridge
├── install.sh                    Installer for Linux and macOS
├── install.ps1                   Installer for Windows
└── LEGAL.md                      Legal compliance
```

## Implementation status

| Component | Status | Notes |
|---|---|---|
| CPU interpreter | In progress | Register file and loop in place; the x86-64 decoder is incomplete |
| CPU JIT (LLVM) | Not started | Feature flag and call sites exist |
| Vulkan backend | In progress | Instance and device setup stubbed |
| GCN to SPIR-V | In progress | SOP2, VOP2, SMEM and EXP are decoded; emission is partial |
| Kernel HLE syscalls | In progress | Basic read, write and mmap |
| Virtual file system | In progress | Works for homebrew paths |
| ELF loader | Working | PT_LOAD mapping |
| SELF loader | Partial | Inner ELF location is heuristic |
| PKG loader | Partial | Decrypted containers only |
| Audio HLE | Stub | cpal output not wired yet |
| DualShock 4 input | Stub | Reports as disconnected |
| GUI | Working | Library, settings, log and status bar |

## Contributing

Pull requests are welcome. Read [LEGAL.md](LEGAL.md) before contributing.

Contributions are rejected if they contain:

- Sony firmware files;
- Sony cryptographic keys;
- code copied from decompiled Orbis OS binaries.

## License

GPL-2.0, see [LICENSE](LICENSE).
