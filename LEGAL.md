# ⚖️ Pc4 - Legalità e Conformità

## Cosa è LEGALE in questo progetto

Pc4 è sviluppato seguendo le stesse linee guida degli emulatori legali esistenti come:
- **shadPS4** (GitHub: shadps4-emu/shadPS4)
- **RPCS3** per PS3
- **Dolphin Emulator** per GameCube/Wii

### ✅ INCLUSO (Legale)

| Componente | Motivo |
|---|---|
| Emulazione CPU x86-64 (Zen 2 based) | Reverse engineering legale (Sega vs Accolade, 1992) |
| HLE (High Level Emulation) delle syscall | Reimplementazione indipendente senza copiare codice Sony |
| Shader compiler (GLSL/SPIR-V) | Traduzione da GCN bytecode a Vulkan/SPIR-V |
| Formato PKG parser | Basato su specifiche pubbliche e reverse engineering |
| Filesystem virtuale (VFS) | Implementazione propria, nessun codice Sony |
| Audio HLE | Reimplementazione delle API audio |
| Controller input | Standard HID/gamepad API |

---

## 🚫 NON INCLUSO (Illegale / Copyright Sony)

> **IMPORTANTE**: Le seguenti cose NON sono e NON saranno mai incluse in questo progetto

### File Protetti da Copyright

| File | Motivo dell'esclusione |
|---|---|
| `PS4UPDATE.PUP` | Firmware Sony, copyright Sony Computer Entertainment |
| `PS4_BIOS.bin` | Non esiste un BIOS separato, ma qualsiasi file di sistema Sony è vietato |
| File `.pkg` di giochi commerciali | Copyright dei publisher |
| Certificati/chiavi di decriptazione | Proprietà Sony, distribuzione illegale |
| `sce_*` librerie native | Librerie Sony proprietarie |
| File di sistema da `system/` della PS4 reale | Firmware Sony, vietato ridistribuire |

### Codice Vietato

- **Nessuna chiave crittografica** hardcodata per decriptare contenuti Sony
- **Nessun dump del kernel** PS4
- **Nessuna porzione di codice** del sistema operativo Orbis OS copiata
- **Nessun certificato** per autenticare contenuti Sony

---

## 📋 Requisiti Legali per l'Utente

L'utente che usa Pc4 deve:
1. Possedere legalmente i giochi PS4 che intende emulare
2. Creare dump dei propri dischi fisici con hardware proprio
3. NON scaricare giochi piratati (file `.pkg` non autorizzati)

---

## 📚 Riferimenti Legali

- **Sega v. Accolade (1992)**: Il reverse engineering per interoperabilità è legale (USA)
- **Sony v. Connectix (2000)**: L'emulazione in sé è legale
- **17 U.S.C. § 107**: Fair use per reverse engineering
- **EU Directive 2009/24/EC**: Decompilazione per interoperabilità è legale in EU

---

## 🔐 Note sulla Crittografia

Pc4 NON include e NON richiede:
- Metadek / IDps / Console-specific keys
- Kirk / Spock engine keys
- RIF/EXDATA license files

Per i giochi in formato non-encrypted (homebrew o dump personali decriptati), Pc4 funziona direttamente.
