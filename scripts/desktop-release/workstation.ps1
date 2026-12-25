# Windows half of workstation.mjs. Only the explicit -Install switch starts a process.
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$Installer,
    [Parameter(Mandatory)][ValidatePattern('^\d{1,5}\.\d{1,5}\.\d{1,5}$')][string]$Version,
    [Parameter(Mandatory)][ValidatePattern('^[0-9a-f]{64}$')][string]$Sha256,
    [switch]$Install
)
$ErrorActionPreference = 'Stop'
$exe = Join-Path $env:LOCALAPPDATA 'Atrium\atrium-desktop.exe'
function Read-AtriumVersion([string]$File) {
    $item = Get-Item -LiteralPath $File
    if ($item.Attributes -band [IO.FileAttributes]::ReparsePoint -or
        $item.Directory.Attributes -band [IO.FileAttributes]::ReparsePoint) {
        throw 'A release path is redirected'
    }
    $info = $item.VersionInfo
    if ($info.ProductName -cne 'Atrium' -or $info.FileVersion -cne $info.ProductVersion -or
        $info.ProductVersion -notmatch '^\d+\.\d+\.\d+$') {
        throw 'Unexpected Atrium executable or version metadata'
    }
    return $info.ProductVersion
}
function Get-AtriumProcess {
    $instances = @(Get-Process -Name atrium-desktop -ErrorAction SilentlyContinue)
    if ($instances.Count -gt 1 -or ($instances.Count -eq 1 -and $instances[0].Path -ne $exe)) {
        throw 'Another copy of Atrium is running. Save your work and use Quit Atrium first.'
    }
    return $instances | Select-Object -First 1
}
if (-not [Environment]::Is64BitOperatingSystem -or [IO.Path]::GetFileName($Installer) -cne "Atrium_${Version}_x64-setup.exe") {
    throw 'Expected the exact Windows x64 Atrium installer'
}
# A read-only file handle prevents replacement between verification and process startup.
$handle = [IO.File]::Open($Installer, [IO.FileMode]::Open, [IO.FileAccess]::Read, [IO.FileShare]::Read)
try {
    if ((Get-FileHash -InputStream $handle -Algorithm SHA256).Hash -ne $Sha256) {
        throw 'Staged installer SHA-256 mismatch'
    }
    if ((Read-AtriumVersion $Installer) -cne $Version) { throw 'Installer version mismatch' }
    $previous = Read-AtriumVersion $exe
    $instance = Get-AtriumProcess
    if ([version]$Version -lt [version]$previous) { throw 'Refusing a desktop downgrade' }
    if (-not $Install) {
        [pscustomobject]@{
            current=$previous; path=$exe; running=[bool]$instance; verified=$false
            ready=(!$instance -and $Version -cne $previous); installerVerified=$true
        } | ConvertTo-Json -Compress
        return
    }
    if ($previous -ceq $Version) { throw 'This version is already installed' }
    if ($instance -or (Get-AtriumProcess)) {
        throw 'Save your work, finish transfers, then choose Quit Atrium from the tray.'
    }
    $setup = Start-Process -FilePath $Installer -ArgumentList '/P','/UPDATE' -PassThru -Wait
    if ($setup.ExitCode -ne 0) { throw "Atrium installer failed: $($setup.ExitCode)" }
} finally {
    $handle.Dispose()
}
if ((Read-AtriumVersion $exe) -cne $Version) { throw 'Installed Atrium version mismatch' }
$instance = Get-AtriumProcess
if (-not $instance) { $instance = Start-Process -FilePath $exe -PassThru }
if (-not $instance.WaitForInputIdle(30000) -or $instance.HasExited) { throw 'Atrium did not finish starting' }
$observed = Get-AtriumProcess
if (-not $observed -or $observed.Id -ne $instance.Id -or $observed.Path -ne $exe -or
    $observed.MainModule.FileVersionInfo.ProductVersion -cne $Version -or (Read-AtriumVersion $observed.Path) -cne $Version) {
    throw 'Could not verify the running Atrium executable and version'
}
[pscustomobject]@{
    previous=$previous; current=$Version; path=$observed.Path; processId=$observed.Id
    running=$true; verified=$true; installerVerified=$true
} | ConvertTo-Json -Compress
