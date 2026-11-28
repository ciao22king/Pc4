# Pc4 - legality and compliance

## What this project does

Pc4 follows the same approach as established lawful emulators such as shadPS4,
RPCS3 and Dolphin: the hardware interfaces are reimplemented from public
documentation and reverse engineering, and no code or data from the original
console is redistributed.

### Included, and lawful

| Component | Reason |
|---|---|
| x86-64 CPU emulation (AMD Jaguar) | Reverse engineering for interoperability (Sega v. Accolade, 1992) |
| HLE of the system calls | Independent reimplementation; no Sony code is copied |
| Shader compiler (GCN to SPIR-V) | Translation of bytecode into the Vulkan pipeline model |
| PKG parser | Based on public specifications and reverse engineering |
| Virtual file system | Written for this project; no Sony code |
| Audio HLE | Reimplementation of the audio API surface |
| Controller input | Standard HID and gamepad APIs |

## What is never included

> The following items are not part of this project and never will be.

### Copyrighted files

| File | Reason for exclusion |
|---|---|
| `PS4UPDATE.PUP` | Sony firmware, copyright Sony Computer Entertainment |
| `PS4_BIOS.bin` | No separate BIOS exists; any Sony system file is off limits |
| `.pkg` files of retail games | Publisher copyright |
| Decryption certificates and keys | Sony property; redistribution is illegal |
| `sce_*` native libraries | Proprietary Sony libraries |
| System files from a retail console `system/` partition | Sony firmware; redistribution is illegal |

### Forbidden code

- No cryptographic key is hardcoded to decrypt Sony content.
- No PS4 kernel dump is included.
- No portion of Orbis OS code is copied.
- No certificate used to authenticate Sony content is included.

## User requirements

Anyone using Pc4 must:

1. legally own the PS4 games they intend to run;
2. create dumps of their own discs with their own hardware;
3. not download pirated games or unauthorised `.pkg` files.

## Legal references

- **Sega v. Accolade (1992)**: reverse engineering for interoperability is lawful
  in the United States.
- **Sony v. Connectix (2000)**: emulation itself is lawful.
- **17 U.S.C. § 107**: fair use for reverse engineering.
- **EU Directive 2009/24/EC**: decompilation for interoperability is lawful in the
  European Union.

## Cryptography notes

Pc4 does not include and does not require:

- metadek, IDPS or console-specific keys;
- Kirk or Spock engine keys;
- RIF or EXDATA license files.

For unencrypted content, such as homebrew or decrypted personal dumps, Pc4 runs the
files directly.
