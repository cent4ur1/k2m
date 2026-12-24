param(
    [string]$Target = ""
)

$ErrorActionPreference = "Stop"

# Builds Key to Mouse (K2M) for Windows 11 — UNTESTED PREVIEW.
# Contains no secrets or personal paths.
# Usage: .\scripts\build-windows.ps1 [-Target x86_64-pc-windows-msvc|aarch64-pc-windows-msvc]

$RootDir = Split-Path -Parent $PSScriptRoot
Push-Location $RootDir

try {
    if ($Target -ne "") {
        cargo build --release --target $Target
        $BinPath = Join-Path $RootDir "target\$Target\release\k2m.exe"
        $ArchLabel = ($Target -split "-")[0]
    } else {
        cargo build --release
        $BinPath = Join-Path $RootDir "target\release\k2m.exe"
        $ArchLabel = $env:PROCESSOR_ARCHITECTURE.ToLowerInvariant()
    }

    $StageDir = Join-Path $RootDir "dist\k2m-windows-$ArchLabel-untested-preview"
    if (Test-Path $StageDir) {
        Remove-Item -Recurse -Force $StageDir
    }
    New-Item -ItemType Directory -Force -Path $StageDir | Out-Null

    Copy-Item $BinPath (Join-Path $StageDir "k2m.exe")
    Copy-Item (Join-Path $RootDir "assets\icons\k2m.ico") (Join-Path $StageDir "k2m.ico")
    Copy-Item (Join-Path $RootDir "LICENSE") (Join-Path $StageDir "LICENSE")

    @"
Key to Mouse (K2M) — Windows 11 Build (UNTESTED PREVIEW)

This Windows build has not yet been verified on a physical Windows 11 machine.
Note: Windows UIPI prevents non-elevated applications from clicking inside
Administrator windows unless K2M is also run elevated.
"@ | Set-Content -Encoding UTF8 (Join-Path $StageDir "PREVIEW.txt")

    Write-Host "Staged Windows preview build: $StageDir"
} finally {
    Pop-Location
}
