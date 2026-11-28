# 🎮 Pc4 - PS4 Emulator

**Pc4** è un emulatore PlayStation 4 open source scritto in **Rust** e **C++**.

> ⚖️ **Progetto legale**: nessun file Sony, nessun BIOS, implementazione HLE indipendente.  
> Vedi [LEGAL.md](LEGAL.md) per dettagli completi sulla conformità legale.

---

## 🚀 Caratteristiche

| Componente | Implementazione |
|---|---|
| **CPU** | AMD Jaguar x86-64 (8 core), JIT via LLVM |
| **GPU** | AMD GCN → Vulkan via shader recompiler |
| **Kernel** | Orbis OS HLE (syscall reimplementate) |
| **Audio** | HLE libSceAudio (48kHz stereo) |
| **Input** | DualShock 4 HLE + tastiera |
| **Loader** | ELF homebrew, SELF decriptati, PKG |
| **VFS** | Filesystem virtuale (nessun file Sony) |

---

## ⚖️ Legalità - COSA NON È INCLUSO

### ❌ File Sony VIETATI (non presenti, non richiesti)

```
PS4UPDATE.PUP         ← Firmware Sony, copyright Sony
PS4 BIOS              ← Non esiste separato, tutto è nel firmware
Chiavi crittografiche ← Proprietà Sony, distribuzione illegale  
libSce*.prx           ← Librerie Sony proprietarie
Certificati Sony      ← Proprietà Sony
File di sistema Orbis ← Kernel Sony proprietario
```

### ✅ INCLUSO (tutto originale)

- Implementazione **HLE indipendente** delle syscall PS4
- **Shader compiler** GCN→SPIR-V scritto da zero
- **VFS virtuale** (mappa path PS4 su directory locali)
- **ELF loader** per homebrew non criptati

### 📋 Basi Legali

| Caso | Principio |
|---|---|
| Sega v. Accolade (1992) | Reverse engineering per interoperabilità è legale |
| Sony v. Connectix (2000) | L'emulazione in sé è legale |
| 17 U.S.C. § 107 | Fair use per reverse engineering |
| EU Directive 2009/24/EC | Decompilazione per interoperabilità è legale in EU |

---

## 🛠️ Build

### Prerequisiti

```bash
# Rust (1.75+)
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh

# C++ (GCC 12+ o Clang 15+)
sudo apt install build-essential clang cmake

# Vulkan
sudo apt install libvulkan-dev vulkan-tools

# (Opzionale) LLVM per JIT
sudo apt install llvm-17-dev
```

### Compilazione

```bash
# Debug (veloce, con simboli)
cargo build

# Release (ottimizzato)
cargo build --release

# Con JIT LLVM
cargo build --release --features jit
```

### Avvio

```bash
# Avvia con un homebrew ELF
./target/release/pc4 path/to/homebrew.elf

# Con fullscreen e Vulkan
./target/release/pc4 --fullscreen game.elf

# Debug (senza JIT, con log dettagliati)
RUST_LOG=debug ./target/debug/pc4 --no-jit game.elf

# Senza GPU (testing)
./target/release/pc4 --null-gpu game.elf
```

---

## 🏗️ Architettura

```
Pc4/
├── src/                    # Rust - Core emulatore
│   ├── main.rs             # Entry point + CLI
│   ├── lib.rs              # Emulator struct principale
│   ├── cpu/                # CPU x86-64 (Jaguar)
│   │   └── mod.rs          # Interpreter + JIT
│   ├── gpu/                # GPU AMD GCN
│   │   ├── mod.rs          # GPU orchestrator
│   │   ├── vulkan.rs       # Vulkan backend
│   │   ├── shader.rs       # GCN→SPIR-V compiler
│   │   └── command_processor.rs  # PM4 parser
│   ├── memory/             # Sistema memoria (8GB)
│   │   └── mod.rs          # VirtualMemory + mmap
│   ├── kernel/             # Kernel HLE
│   │   ├── mod.rs          # Syscall dispatcher
│   │   ├── file_system.rs  # VFS virtuale
│   │   ├── thread.rs       # Thread HLE
│   │   ├── process.rs      # Process HLE
│   │   └── ipc.rs          # IPC stubs
│   ├── hle/                # High Level Emulation librerie
│   │   ├── mod.rs          # Registry funzioni HLE
│   │   ├── libc.rs         # malloc, memset, printf...
│   │   ├── libkernel.rs    # sceKernel* functions
│   │   ├── libscepad.rs    # DualShock 4 controller
│   │   ├── libsceavplayer.rs # Media player
│   │   └── libscengs.rs    # Audio NGS
│   ├── loader/             # Caricamento file
│   │   └── mod.rs          # ELF/SELF/PKG loader
│   ├── audio/              # Sistema audio
│   ├── input/              # Input controller
│   └── utils/              # Utilities
│
├── cpp/                    # C++ - Backend performance-critical
│   ├── vulkan_backend/     # Rendering Vulkan
│   │   ├── vulkan_renderer.cpp
│   │   ├── vulkan_swapchain.cpp
│   │   ├── vulkan_pipeline.cpp
│   │   ├── vulkan_memory.cpp
│   │   └── gcn_translator.cpp
│   ├── shader_compiler/    # Compilatore shader GCN
│   │   ├── gcn_decoder.cpp
│   │   ├── spirv_emitter.cpp
│   │   └── shader_cache.cpp
│   └── audio_backend/      # Audio output
│       ├── audio_output.cpp
│       └── snd_formats.cpp
│
├── assets/shaders/         # Shader GLSL/HLSL host
├── docs/                   # Documentazione tecnica
├── tests/                  # Test di integrazione
├── tools/                  # Strumenti sviluppo
├── Cargo.toml              # Dipendenze Rust
├── CMakeLists.txt          # Build C++
├── build.rs                # Build script Rust-C++ bridge
└── LEGAL.md                # Conformità legale
```

---

## 📊 Stato Implementazione

| Componente | Stato | Note |
|---|---|---|
| CPU Interpreter | 🟡 WIP | Base funzionante, x86 completo TODO |
| CPU JIT (LLVM) | 🔴 TODO | Struttura pronta |
| GPU Vulkan backend | 🟡 WIP | Stub Vulkan |
| Shader GCN→SPIR-V | 🟡 WIP | Decodifica parziale |
| Kernel HLE syscalls | 🟡 WIP | Base read/write/mmap |
| VFS Filesystem | 🟡 WIP | Funzionante per homebrew |
| ELF Loader | 🟢 Base OK | PT_LOAD loading |
| PKG Loader | 🔴 TODO | Solo estrazione manuale |
| Audio HLE | 🔴 TODO | Stub |
| Input DualShock 4 | 🔴 TODO | Stub |
| GUI | 🔴 TODO | Da implementare con egui |

---

## 🤝 Contributing

Pull request benvenute! Vedi [LEGAL.md](LEGAL.md) prima di contribuire.

**Non accettiamo contributi che includano:**
- File firmware Sony
- Chiavi crittografiche Sony
- Codice copiato da decompilazioni di Orbis OS

---

## 📄 Licenza

GPL-2.0 — vedi [LICENSE](LICENSE)
