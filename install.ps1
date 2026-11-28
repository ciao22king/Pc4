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
    Write-Host "Pc4 installer" -ForegroundColor Cyan
    Write-Host "PlayStation 4 emulator for Windows" -ForegroundColor Cyan
    Write-Host ""
}

function Write-Info  { param($msg) Write-Host "[Pc4] $msg" -ForegroundColor Cyan }
function Write-Ok    { param($msg) Write-Host "[OK]  $msg" -ForegroundColor Green }
function Write-Warn  { param($msg) Write-Host "[WARN] $msg" -ForegroundColor Yellow }
function Write-Err   { param($msg) Write-Host "[ERR]  $msg" -ForegroundColor Red; exit 1 }

function Test-Command { param($cmd) return [bool](Get-Command $cmd -ErrorAction SilentlyContinue) }

if ($Help) {
    Write-Host "Usage: .\install.ps1 [-NoJit] [-DebugBuild] [-Prefix <dir>]"
    exit 0
}

Write-Header

# ── Admin check ───────────────────────────────────────────────
$isAdmin = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole(
    [Security.Principal.WindowsBuiltInRole]::Administrator)
if (-not $isAdmin) {
    Write-Warn "Not running as administrator. Some dependencies may need admin rights."
}

# ── 1. Winget check ───────────────────────────────────────────
$hasWinget = Test-Command "winget"
if (-not $hasWinget) {
    Write-Warn "winget not found. Install App Installer from the Microsoft Store."
    Write-Warn "Alternatively install manually: Rust, CMake, Vulkan SDK, Git"
}

# ── 2. Git ────────────────────────────────────────────────────
Write-Info "Checking for Git..."
if (-not (Test-Command "git")) {
    if ($hasWinget) {
        Write-Info "Installing Git..."
        winget install -e --id Git.Git --accept-source-agreements --accept-package-agreements
        # Reload PATH
        $env:Path = [System.Environment]::GetEnvironmentVariable("Path","Machine") + ";" +
                    [System.Environment]::GetEnvironmentVariable("Path","User")
    } else {
        Write-Err "Git not found. Install it from https://git-scm.com/download/win"
    }
} else {
    $gitVer = git --version
    Write-Ok "$gitVer found"
}

# ── 3. Rust / Cargo ───────────────────────────────────────────
Write-Info "Checking for Rust..."
if (-not (Test-Command "cargo")) {
    Write-Info "Installing Rust through rustup..."
    if ($hasWinget) {
        winget install -e --id Rustlang.Rustup --accept-source-agreements --accept-package-agreements
    } else {
        # Download rustup-init.exe
        $rustupUrl  = "https://win.rustup.rs/x86_64"
        $rustupPath = "$env:TEMP\rustup-init.exe"
        Write-Info "Downloading rustup-init.exe..."
        Invoke-WebRequest -Uri $rustupUrl -OutFile $rustupPath -UseBasicParsing
        Start-Process -FilePath $rustupPath -ArgumentList "-y","--default-toolchain","stable" -Wait
    }
    # Reload PATH
    $env:Path = "$env:USERPROFILE\.cargo\bin;" + $env:Path
    Write-Ok "Rust installed"
} else {
    $rustVer = rustc --version
    Write-Ok "$rustVer found"
}

# ── 4. CMake ──────────────────────────────────────────────────
Write-Info "Checking for CMake..."
if (-not (Test-Command "cmake")) {
    if ($hasWinget) {
        Write-Info "Installing CMake..."
        winget install -e --id Kitware.CMake --accept-source-agreements --accept-package-agreements
        $env:Path = [System.Environment]::GetEnvironmentVariable("Path","Machine") + ";" + $env:Path
    } else {
        Write-Warn "CMake not found. Download it from https://cmake.org/download/"
    }
} else {
    Write-Ok "CMake found: $(cmake --version | Select-Object -First 1)"
}

# ── 5. Visual Studio Build Tools / MSVC ───────────────────────
Write-Info "Checking for MSVC build tools..."
$vsWhere = "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe"
if (Test-Path $vsWhere) {
    $vsPath = & $vsWhere -latest -property installationPath 2>$null
    if ($vsPath) {
        Write-Ok "Visual Studio found: $vsPath"
    }
} else {
    if ($hasWinget) {
        Write-Info "Installing Visual Studio Build Tools 2022..."
        winget install -e --id Microsoft.VisualStudio.2022.BuildTools `
            --override "--quiet --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended" `
            --accept-source-agreements --accept-package-agreements
        Write-Ok "Build tools installed"
    } else {
        Write-Warn "MSVC not found. Install Visual Studio Build Tools 2022 from:"
        Write-Warn "  https://visualstudio.microsoft.com/visual-cpp-build-tools/"
    }
}

# ── 6. Vulkan SDK ─────────────────────────────────────────────
Write-Info "Checking for the Vulkan SDK..."
$vulkanSdk = $env:VULKAN_SDK
if (-not $vulkanSdk -or -not (Test-Path $vulkanSdk)) {
    Write-Warn "Vulkan SDK not found."
    if ($hasWinget) {
        Write-Info "Installing the LunarG Vulkan SDK..."
        winget install -e --id KhronosGroup.VulkanSDK --accept-source-agreements --accept-package-agreements
        # Reload environment variables after the install
        $env:VULKAN_SDK = "C:\VulkanSDK\" + ((Get-ChildItem "C:\VulkanSDK" -ErrorAction SilentlyContinue |
            Sort-Object Name | Select-Object -Last 1).Name)
        Write-Ok "Vulkan SDK installed"
    } else {
        Write-Warn "Download the Vulkan SDK from https://vulkan.lunarg.com/sdk/home#windows"
        Write-Warn "Then run this script again."
    }
} else {
    Write-Ok "Vulkan SDK: $vulkanSdk"
}

# ── 7. Clone the repository ─────────────────────────────────────────────
$srcDir = "$Prefix\src"
Write-Info "Preparing sources in $srcDir..."

if (-not (Test-Path "$srcDir\.git")) {
    New-Item -ItemType Directory -Force -Path $srcDir | Out-Null
    git clone https://github.com/ciao22king/Pc4.git $srcDir
} else {
    Write-Info "Updating the repository..."
    git -C $srcDir pull --rebase
}
Write-Ok "Sources ready"

# ── 8. Build ──────────────────────────────────────────────────
Write-Info "Building Pc4..."
Push-Location $srcDir

$features = ""
if (-not $NoJit) {
    # Check for LLVM
    if (Test-Command "llvm-config") {
        $features = "--features jit"
        Write-Info "LLVM JIT enabled"
    } else {
        Write-Warn "LLVM not found - building without JIT (slower)"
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
Write-Ok "Build finished"

# ── 9. Install the binary ───────────────────────────────────────
$binDir = "$Prefix\bin"
New-Item -ItemType Directory -Force -Path $binDir | Out-Null
Copy-Item "$srcDir\$binary" "$binDir\pc4.exe" -Force

# Data and cache directories
$dataDir  = "$env:APPDATA\Pc4"
$cacheDir = "$env:LOCALAPPDATA\Pc4\cache"
New-Item -ItemType Directory -Force -Path "$dataDir\saves"       | Out-Null
New-Item -ItemType Directory -Force -Path "$cacheDir\shaders"    | Out-Null
Write-Ok "Files installed into $binDir"

# ── 10. Add to the user PATH ───────────────────────────────
Write-Info "Updating the user PATH..."
$userPath = [System.Environment]::GetEnvironmentVariable("Path", "User")
if ($userPath -notlike "*$binDir*") {
    [System.Environment]::SetEnvironmentVariable("Path", "$userPath;$binDir", "User")
    $env:Path = "$env:Path;$binDir"
    Write-Ok "PATH updated (restart the terminal to apply it)"
} else {
    Write-Ok "PATH already configured"
}

# ── 11. Desktop shortcut ─────────────────────────────────────
Write-Info "Creating the desktop shortcut..."
try {
    $wsh     = New-Object -ComObject WScript.Shell
    $desktop = $wsh.SpecialFolders("Desktop")
    $link    = $wsh.CreateShortcut("$desktop\Pc4 Emulator.lnk")
    $link.TargetPath       = "$binDir\pc4.exe"
    $link.WorkingDirectory = $dataDir
    $link.Description      = "Pc4 PS4 Emulator"
    $link.Save()
    Write-Ok "Desktop shortcut created"
} catch {
    Write-Warn "Shortcut not created: $_"
}

# ── Done ──────────────────────────────────────────────────────
Write-Host ""
Write-Host "Pc4 installed successfully." -ForegroundColor Green
Write-Host ""
Write-Host "  Usage: pc4 path\to\game.elf" -ForegroundColor Cyan
Write-Host "  Help:  pc4 --help" -ForegroundColor Cyan
Write-Host ""
Write-Host "  Use only games you legally own."
Write-Host ""
