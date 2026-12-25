# Local Windows desktop development build (debug/dev channel only).
#
# Usage (from the repository root or anywhere):
#   powershell -NoProfile -ExecutionPolicy Bypass -File scripts\desktop-release\dev-local.ps1
#   powershell -NoProfile -ExecutionPolicy Bypass -File scripts\desktop-release\dev-local.ps1 -NoLaunch
#   powershell -NoProfile -ExecutionPolicy Bypass -File scripts\desktop-release\dev-local.ps1 -NoInstall
#
# Builds the unsigned debug/dev NSIS bundle with the project-local Node 24 and Rust toolchain,
# installs it into the current-user location (%LOCALAPPDATA%\Atrium), and launches it. It never
# touches GitHub, CI/CD, signing keys or the updater: debug/dev builds stay fail-closed
# (`updater_not_configured`) and do not emit updater artifacts. All PATH changes are process-local.

param(
    [switch]$NoInstall,
    [switch]$NoLaunch
)

$ErrorActionPreference = "Stop"

$Root = [System.IO.Path]::GetFullPath((Join-Path $PSScriptRoot "..\.."))
$NodeDir = Join-Path $Root ".tools\win-x64\node"
$CargoBin = Join-Path $env:USERPROFILE ".cargo\bin"

if (Test-Path (Join-Path $NodeDir "node.exe")) {
    $env:PATH = "$NodeDir;$env:PATH"
}
if (Test-Path $CargoBin) {
    $env:PATH = "$CargoBin;$env:PATH"
}

# Locate MSVC + Windows SDK through vswhere without changing global PATH/registry.
$vswhere = Join-Path ${env:ProgramFiles(x86)} "Microsoft Visual Studio\Installer\vswhere.exe"
if (Test-Path $vswhere) {
    $vsInstall = & $vswhere -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath | Select-Object -First 1
    if ($vsInstall) {
        $msvcRoot = Join-Path $vsInstall.Trim() "VC\Tools\MSVC"
        if (Test-Path $msvcRoot) {
            $msvc = Get-ChildItem $msvcRoot -Directory | Sort-Object Name -Descending | Select-Object -First 1
            if ($msvc) {
                $msvcBin = Join-Path $msvc.FullName "bin\Hostx64\x64"
                if (Test-Path (Join-Path $msvcBin "link.exe")) {
                    $env:PATH = "$msvcBin;$env:PATH"
                }
            }
        }
    }
}

$kitsRoot = Join-Path ${env:ProgramFiles(x86)} "Windows Kits\10\bin"
if (Test-Path $kitsRoot) {
    $kit = Get-ChildItem $kitsRoot -Directory |
        Where-Object { Test-Path (Join-Path $_.FullName "x64\link.exe") } |
        Sort-Object Name -Descending |
        Select-Object -First 1
    if ($kit) {
        $env:PATH = "$(Join-Path $kit.FullName 'x64');$env:PATH"
    }
}

# A local dev build must never embed updater endpoints/keys or signing material, even if those
# variables happen to exist in the shell environment.
foreach ($name in @(
    "ATRIUM_UPDATER_PUBKEY",
    "ATRIUM_UPDATER_PUBKEY_FILE",
    "ATRIUM_UPDATER_DEV_ENDPOINT",
    "ATRIUM_UPDATER_STABLE_ENDPOINT",
    "ATRIUM_UPDATER_DEV_ARTIFACT_BASE_URL",
    "ATRIUM_UPDATER_STABLE_ARTIFACT_BASE_URL",
    "TAURI_SIGNING_PRIVATE_KEY",
    "TAURI_SIGNING_PRIVATE_KEY_PATH",
    "TAURI_SIGNING_PRIVATE_KEY_PASSWORD"
)) {
    Remove-Item "Env:$name" -ErrorAction SilentlyContinue
}

Push-Location $Root
try {
    $node = Join-Path $NodeDir "node.exe"
    if (-not (Test-Path $node)) {
        $node = "node"
    }
    & $node (Join-Path $Root "scripts\desktop-release\build.mjs") --mode debug --channel dev
    if ($LASTEXITCODE -ne 0) {
        exit $LASTEXITCODE
    }

    $version = (Get-Content (Join-Path $Root "apps\desktop\package.json") -Raw | ConvertFrom-Json).version
    $installer = Join-Path $Root "apps\desktop\src-tauri\target\debug\bundle\nsis\Atrium_${version}_x64-setup.exe"
    if (-not (Test-Path $installer)) {
        throw "Installer was not produced: $installer"
    }
    Write-Host "Local dev installer: $installer"

    if (-not $NoInstall) {
        if (Get-Process atrium-desktop -ErrorAction SilentlyContinue) {
            throw "Save your work and use Quit Atrium from the tray before installing a development build."
        }
        $setup = Start-Process -FilePath $installer -ArgumentList "/S" -PassThru -Wait
        if ($setup.ExitCode -ne 0) {
            throw "Installer failed with exit code $($setup.ExitCode)"
        }
        Write-Host "Installed current-user dev build to $(Join-Path $env:LOCALAPPDATA 'Atrium')"
    }

    if (-not $NoInstall -and -not $NoLaunch) {
        $exe = Join-Path $env:LOCALAPPDATA "Atrium\atrium-desktop.exe"
        if (-not (Test-Path $exe)) {
            throw "Installed executable was not found: $exe"
        }
        if ((Get-Item -LiteralPath $exe).VersionInfo.ProductVersion -ne $version) {
            throw "Installed version does not match the development build."
        }
        Start-Process -FilePath $exe
        Write-Host "Launched local dev build."
    }
}
finally {
    Pop-Location
}
