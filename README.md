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
| Kernel | Orbis OS HLE: syscalls reimplemented from public documentation, including `mmap`, `mprotect`, `munmap` and guest process exit |
| Audio | HLE libSceAudio (48 kHz stereo), resampled into a device-rate ring |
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
-f, --fullscreen     Start in fullscreen
    --no-jit         Use the software interpreter instead of the LLVM JIT
    --nogui          Run without the GUI (headless CLI mode)
    --opengl         Use the OpenGL backend
    --null-gpu       Use the null GPU backend (testing)
    --threads <N>    Number of CPU threads (default: physical cores, max 8)
    --render-scale <S> Render scale from 0.5 to 1.0 (default 1.0)
    --print-plan     Print detected hardware and the rendering plan, then exit
-h, --help           Show help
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

## Performance

Pc4 renders at a fraction of the display resolution and scales the frame up
before presenting it. The render scale is what buys frame rate; the filter and
the sharpening pass decide how much image quality survives it.

```
$ pc4 --print-plan
Pc4 performance report
  host       8 cores / 16 threads, 32 GB RAM, AMD (amdgpu), 16 GB VRAM
  tier       Mainstream
  render     1496x842 -> 1920x1080 (78%), Catmull-Rom
  target     60 fps (16.7 ms per frame)
  sharpness  30%
  dynamic    on
  threads    8
  DLSS       needs an NVIDIA GPU
```

Defaults follow the detected hardware:

| Tier | Condition | Render scale | Filter | Frame target |
|---|---|---|---|---|
| Entry | 4 physical cores or fewer, or under 8 GB of RAM | 67% | Bilinear | 30 fps |
| Mainstream | Up to 8 cores and up to 16 GB of RAM | 78% | Catmull-Rom | 60 fps |
| High end | More than 8 cores and more than 16 GB of RAM | 100% | Lanczos-2 | 60 fps |

`pc4 --print-plan` shows the same table for the machine it runs on. The Graphics
tab has a "Recommend for this PC" button that writes those values into the
settings, and every control stays editable afterwards.

Dynamic resolution reacts to the frame budget:

- three frames in a row over the budget drop the scale by 5%;
- ninety frames in a row under 85% of the budget raise it by 5%;
- changes are 30 frames apart;
- the scale never goes below 50% or above the value you configured.

Compatibility mode caps the scale at 75% and forces the cheapest filter, which
is what you want on an older laptop. All of the above lives in `src/perf/` and is
covered by unit tests (`cargo test`).

### The C++ and Rust split

Be clear about the proportions: **the emulator is Rust, and C++ is deliberately
limited to the pixel kernels**. Scaling 1286x724 to 1920x1080 every frame is a
tight loop over pixels, so that loop is written twice and the fast copy runs
when the CPU supports it. By line count C++ is under 1% of the project, and the
language bar on GitHub reflects that.

- Rust builds the resampling tables, splits the frame into row bands, owns the
  threading, and holds the loader, the CPU, the kernel, the HLE and the GUI.
- C++ (`cpp/perf/upscale_kernels.*`) runs both resampling passes and the
  sharpen with AVX2 intrinsics, one call per row.
- `src/perf/native.rs` is the FFI layer. When the library is missing or the CPU
  has no AVX2, the Rust reference kernels take over, so the build never depends
  on a particular CPU.
- `PC4_UPSCALE=rust` forces the reference path; `PC4_UPSCALE=native` refuses to
  fall back, which is how the equivalence test is kept honest.

Both paths are tested against each other byte for byte: `cargo test` renders the
same frame with both implementations for every filter and both sharpen
variants, and fails if a single byte differs.

`cargo bench` measures the pair on the host. On a 4-thread container CPU
(1286x724 to 1920x1080, both passes plus sharpening, 4 row bands):

| Filter | Rust reference | C++ AVX2 | Speed-up |
|---|---|---|---|
| Bilinear | 37.2 ms | 5.4 ms | 6.9x |
| Catmull-Rom | 42.9 ms | 6.1 ms | 7.1x |
| Lanczos-2 | 43.6 ms | 5.8 ms | 7.5x |
| Sharpen 1920x1080 (alone) | 25.5 ms | 2.4 ms | 10.4x |

The numbers include the Rust side of the pipeline, so they describe the real
frame cost rather than an isolated kernel. The C++ half is built by `build.rs`
through `cc`; `CMakeLists.txt` builds the same sources on their own for
profiling. `pc4 --print-plan` reports which path
this machine will use, and so does the Graphics tab.

### DLSS and FSR

Neither is implemented, and the interface says so instead of pretending:

- DLSS is proprietary NVIDIA code. It needs the NGX runtime plus per-frame
  depth, motion vectors and an optical-flow buffer supplied by the title. Pc4
  does not produce those buffers yet, so the Graphics tab probes for the NGX
  runtime, reports what it found, and keeps the option disabled.
- FSR 2 and 3 are temporal upscalers with the same requirements: motion vectors
  and a jittered projection matrix. The renderer has neither.
- FSR 1 is spatial and MIT licensed, so it could be ported. The filters shipped
  here (bilinear, Catmull-Rom, Lanczos-2, then a sharpening pass clamped to the
  local 5-tap range) were written for this project and work today. A faithful
  EASU/RCAS port is future work, not something this release claims.

The filters run on the CPU because the Vulkan path does not produce frames yet.
`perf::Upscaler` documents the exact behaviour the GPU path has to reproduce.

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
│   ├── perf/                     Performance layer
│   │   ├── mod.rs                Glue: profile, settings, plan, statistics
│   │   ├── hardware.rs           CPU, RAM and GPU detection
│   │   ├── plan.rs               Render scale, filter choice, dynamic resolution
│   │   ├── upscale.rs            Resampling filters and sharpening
│   │   └── native.rs             FFI to the C++ kernels, Rust fallback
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
├── benches/upscale.rs            Criterion benchmark: backend and filter comparison
├── cpp/perf/                     The whole C++ half: AVX2 resampling and sharpen
├── Cargo.toml                    Rust dependencies
├── CMakeLists.txt                Standalone build of the C++ kernels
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
| Kernel HLE syscalls | In progress | read, write, mmap, munmap, mprotect, thr_self, thr_exit; guest exit stops the emulator instead of taking it down |
| Virtual file system | In progress | Works for homebrew paths |
| ELF loader | Working | PT_LOAD mapping |
| SELF loader | Partial | Inner ELF location is heuristic |
| PKG loader | Partial | Decrypted containers only |
| Upscaling and render scale | Working | CPU resampling with tests; the Vulkan path feeds it once frames exist |
| DLSS / FSR | Not implemented | Needs motion vectors; availability is detected and reported |
| Audio HLE | In progress | 48 kHz mixing, resampling and a drop-oldest ring with tests; the device callback is the next step |
| libc HLE | Working | malloc over a guest heap, memset, memcpy, strlen, printf and sprintf touch real guest memory |
| DualShock 4 input | In progress | scePadReadState copies the controller state into ScePadData; the GUI still has to publish it |
| GUI | Working | Library, settings, log and status bar |
| C++ kernels | Working | Both resampling passes and the sharpen, AVX2 with a scalar fallback; byte-identical to the Rust reference |

## Contributing

Pull requests are welcome. Read [LEGAL.md](LEGAL.md) before contributing.

Contributions are rejected if they contain:

- Sony firmware files;
- Sony cryptographic keys;
- code copied from decompiled Orbis OS binaries.

## License

GPL-2.0, see [LICENSE](LICENSE).
