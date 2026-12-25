# Project-local wrapper for P6-07 desktop debug/release builds (process-local PATH only).
$ErrorActionPreference = "Stop"
$Root = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
$NodeDir = Join-Path $Root ".tools\win-x64\node"
if (Test-Path (Join-Path $NodeDir "node.exe")) {
    $env:PATH = "$NodeDir;$env:PATH"
}
& node (Join-Path $Root "scripts\desktop-release\build.mjs") @args
exit $LASTEXITCODE
