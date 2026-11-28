# =============================================================
#  Pc4 — PS4 Emulator — Installer for Windows (PowerShell 5+)
#  Usage: .\install.ps1 [-NoJit] [-Prefix "C:\Pc4"] [-Debug]
# =============================================================
#Requires -Version 5.0
param(
    [switch]$NoJit,
    [switch]$DebugBuild,
    [string]$Prefix = "$env:LOCALAPPDATA\Pc4",
    [switch]$Help
)

Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"

# ── Colors / helpers ──────────────────────────────────────────
function Write-Header {
    Write-Host ""
    Write-Host "╔══════════════════════════════════════════╗" -ForegroundColor Cyan
    Write-Host "║   🎮  Pc4  PS4 Emulator  Installer      ║" -ForegroundColor Cyan
    Write-Host "╚══════════════════════════════════════════╝" -ForegroundColor Cyan
    Write-Host ""
}

function Write-Info  { param($msg) Write-Host "[Pc4] $msg" -ForegroundColor Cyan }
function Write-Ok    { param($msg) Write-Host "[OK]  $msg" -ForegroundColor Green }
function Write-Warn  { param($msg) Write-Host "[WARN] $msg" -ForegroundColor Yellow }
function Write-Err   { param($msg) Write-Host "[ERR]  $msg" -ForegroundColor Red; exit 1 }

function Test-Command { param($cmd) return [bool](Get-Command $cmd -ErrorAction SilentlyContinue) }

if ($Help) {
    Write-Host "Uso: .\install.ps1 [-NoJit] [-DebugBuild] [-Prefix <dir>]"
    exit 0
}

Write-Header

# ── Admin check ───────────────────────────────────────────────
$isAdmin = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole(
    [Security.Principal.WindowsBuiltInRole]::Administrator)
if (-not $isAdmin) {
    Write-Warn "Non amministratore. Alcune dipendenze potrebbero richiedere i permessi di admin."
}

# ── 1. Winget check ───────────────────────────────────────────
$hasWinget = Test-Command "winget"
if (-not $hasWinget) {
    Write-Warn "winget non trovato. Scarica App Installer da Microsoft Store."
    Write-Warn "In alternativa installa manualmente: Rust, CMake, Vulkan SDK, Git"
}

# ── 2. Git ────────────────────────────────────────────────────
Write-Info "Verifica Git..."
if (-not (Test-Command "git")) {
    if ($hasWinget) {
        Write-Info "Installazione Git..."
        winget install -e --id Git.Git --accept-source-agreements --accept-package-agreements
        # Ricarica PATH
        $env:Path = [System.Environment]::GetEnvironmentVariable("Path","Machine") + ";" +
                    [System.Environment]::GetEnvironmentVariable("Path","User")
    } else {
        Write-Err "Git non trovato. Installa da https://git-scm.com/download/win"
    }
} else {
    $gitVer = git --version
    Write-Ok "$gitVer trovato"
}

# ── 3. Rust / Cargo ───────────────────────────────────────────
Write-Info "Verifica Rust..."
if (-not (Test-Command "cargo")) {
    Write-Info "Installazione Rust tramite rustup..."
    if ($hasWinget) {
        winget install -e --id Rustlang.Rustup --accept-source-agreements --accept-package-agreements
    } else {
        # Scarica rustup-init.exe
        $rustupUrl  = "https://win.rustup.rs/x86_64"
        $rustupPath = "$env:TEMP\rustup-init.exe"
        Write-Info "Download rustup-init.exe..."
        Invoke-WebRequest -Uri $rustupUrl -OutFile $rustupPath -UseBasicParsing
        Start-Process -FilePath $rustupPath -ArgumentList "-y","--default-toolchain","stable" -Wait
    }
    # Ricarica PATH
    $env:Path = "$env:USERPROFILE\.cargo\bin;" + $env:Path
    Write-Ok "Rust installato"
} else {
    $rustVer = rustc --version
    Write-Ok "$rustVer trovato"
}

# ── 4. CMake ──────────────────────────────────────────────────
Write-Info "Verifica CMake..."
if (-not (Test-Command "cmake")) {
    if ($hasWinget) {
        Write-Info "Installazione CMake..."
        winget install -e --id Kitware.CMake --accept-source-agreements --accept-package-agreements
        $env:Path = [System.Environment]::GetEnvironmentVariable("Path","Machine") + ";" + $env:Path
    } else {
        Write-Warn "CMake non trovato. Scarica da https://cmake.org/download/"
    }
} else {
    Write-Ok "CMake trovato: $(cmake --version | Select-Object -First 1)"
}

# ── 5. Visual Studio Build Tools / MSVC ───────────────────────
Write-Info "Verifica MSVC Build Tools..."
$vsWhere = "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe"
if (Test-Path $vsWhere) {
    $vsPath = & $vsWhere -latest -property installationPath 2>$null
    if ($vsPath) {
        Write-Ok "Visual Studio trovato: $vsPath"
    }
} else {
    if ($hasWinget) {
        Write-Info "Installazione Visual Studio Build Tools 2022..."
        winget install -e --id Microsoft.VisualStudio.2022.BuildTools `
            --override "--quiet --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended" `
            --accept-source-agreements --accept-package-agreements
        Write-Ok "Build Tools installati"
    } else {
        Write-Warn "MSVC non trovato. Installa Visual Studio Build Tools 2022 da:"
        Write-Warn "  https://visualstudio.microsoft.com/visual-cpp-build-tools/"
    }
}

# ── 6. Vulkan SDK ─────────────────────────────────────────────
Write-Info "Verifica Vulkan SDK..."
$vulkanSdk = $env:VULKAN_SDK
if (-not $vulkanSdk -or -not (Test-Path $vulkanSdk)) {
    Write-Warn "Vulkan SDK non trovato."
    if ($hasWinget) {
        Write-Info "Installazione LunarG Vulkan SDK..."
        winget install -e --id KhronosGroup.VulkanSDK --accept-source-agreements --accept-package-agreements
        # Dopo installazione, ricarica variabili d'ambiente
        $env:VULKAN_SDK = "C:\VulkanSDK\" + ((Get-ChildItem "C:\VulkanSDK" -ErrorAction SilentlyContinue |
            Sort-Object Name | Select-Object -Last 1).Name)
        Write-Ok "Vulkan SDK installato"
    } else {
        Write-Warn "Scarica Vulkan SDK da: https://vulkan.lunarg.com/sdk/home#windows"
        Write-Warn "Poi riesegui questo script."
    }
} else {
    Write-Ok "Vulkan SDK: $vulkanSdk"
}

# ── 7. Clona repo ─────────────────────────────────────────────
$srcDir = "$Prefix\src"
Write-Info "Preparazione sorgenti in $srcDir..."

if (-not (Test-Path "$srcDir\.git")) {
    New-Item -ItemType Directory -Force -Path $srcDir | Out-Null
    git clone https://github.com/ciao22king/Pc4.git $srcDir
} else {
    Write-Info "Aggiornamento repo..."
    git -C $srcDir pull --rebase
}
Write-Ok "Sorgenti pronti"

# ── 8. Build ──────────────────────────────────────────────────
Write-Info "Build Pc4..."
Push-Location $srcDir

$features = ""
if (-not $NoJit) {
    # Controlla LLVM
    if (Test-Command "llvm-config") {
        $features = "--features jit"
        Write-Info "JIT LLVM abilitato"
    } else {
        Write-Warn "LLVM non trovato — build senza JIT (più lento)"
    }
}

if ($DebugBuild) {
    Invoke-Expression "cargo build $features"
    $binary = "target\debug\pc4.exe"
} else {
    Invoke-Expression "cargo build --release $features"
    $binary = "target\release\pc4.exe"
}

Pop-Location
Write-Ok "Build completata"

# ── 9. Installa binario ───────────────────────────────────────
$binDir = "$Prefix\bin"
New-Item -ItemType Directory -Force -Path $binDir | Out-Null
Copy-Item "$srcDir\$binary" "$binDir\pc4.exe" -Force

# Directory dati e cache
$dataDir  = "$env:APPDATA\Pc4"
$cacheDir = "$env:LOCALAPPDATA\Pc4\cache"
New-Item -ItemType Directory -Force -Path "$dataDir\saves"       | Out-Null
New-Item -ItemType Directory -Force -Path "$cacheDir\shaders"    | Out-Null
Write-Ok "File installati in $binDir"

# ── 10. Aggiungi al PATH utente ───────────────────────────────
Write-Info "Aggiornamento PATH utente..."
$userPath = [System.Environment]::GetEnvironmentVariable("Path", "User")
if ($userPath -notlike "*$binDir*") {
    [System.Environment]::SetEnvironmentVariable("Path", "$userPath;$binDir", "User")
    $env:Path = "$env:Path;$binDir"
    Write-Ok "PATH aggiornato (riavvia il terminale per applicare)"
} else {
    Write-Ok "PATH già configurato"
}

# ── 11. Shortcut Desktop ─────────────────────────────────────
Write-Info "Creazione shortcut sul Desktop..."
try {
    $wsh     = New-Object -ComObject WScript.Shell
    $desktop = $wsh.SpecialFolders("Desktop")
    $link    = $wsh.CreateShortcut("$desktop\Pc4 Emulator.lnk")
    $link.TargetPath       = "$binDir\pc4.exe"
    $link.WorkingDirectory = $dataDir
    $link.Description      = "Pc4 PS4 Emulator"
    $link.Save()
    Write-Ok "Shortcut creato sul Desktop"
} catch {
    Write-Warn "Shortcut non creato: $_"
}

# ── Done ──────────────────────────────────────────────────────
Write-Host ""
Write-Host "╔══════════════════════════════════════════╗" -ForegroundColor Green
Write-Host "║  ✅  Pc4 installato con successo!        ║" -ForegroundColor Green
Write-Host "╚══════════════════════════════════════════╝" -ForegroundColor Green
Write-Host ""
Write-Host "  Uso:   pc4 path\al\gioco.elf" -ForegroundColor Cyan
Write-Host "  Help:  pc4 --help"            -ForegroundColor Cyan
Write-Host ""
Write-Host "  ⚖️  Ricorda: usa solo giochi di cui sei proprietario legittimo."
Write-Host ""
