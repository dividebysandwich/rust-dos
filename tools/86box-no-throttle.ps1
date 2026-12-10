# Exempts 86Box from Windows' power throttling, so a probe runs at full
# speed while its window is behind other windows. Without it, Windows 11
# slows the timers of a covered 86Box to 3-15% of real time, and a
# Windows 98 boot and probe run out of time (docs/guest-probes.md,
# "Power throttling on Windows").
#
# Run it once in an elevated PowerShell (Run as administrator), at the
# root of the checkout. -ExecutionPolicy Bypass lets it run where
# Windows' default policy blocks scripts:
#
#     powershell -ExecutionPolicy Bypass -File tools\86box-no-throttle.ps1 [-Path C:\path\to\86Box.exe]
#
# Without -Path it takes RUST_DOS_86BOX, as tools/guest_probe.py does.
# The setting is kept for that path until it is reset with
# `powercfg /powerthrottling reset /path <86Box.exe>`, so run the script
# again when 86Box moves to another folder.

param([string]$Path = $env:RUST_DOS_86BOX)

$ErrorActionPreference = 'Stop'

if (-not $Path) {
    throw 'Give -Path or set RUST_DOS_86BOX to the path of 86Box.exe.'
}
if (-not (Test-Path -LiteralPath $Path -PathType Leaf)) {
    throw "No file at $Path."
}
$exe = (Resolve-Path -LiteralPath $Path).ProviderPath

$identity = [Security.Principal.WindowsIdentity]::GetCurrent()
$principal = New-Object Security.Principal.WindowsPrincipal($identity)
if (-not $principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
    throw 'powercfg needs an elevated PowerShell: run this as administrator.'
}

powercfg /powerthrottling disable /path "$exe"
if ($LASTEXITCODE -ne 0) {
    throw "powercfg failed with exit code $LASTEXITCODE."
}
Write-Output "Power throttling is off for $exe. powercfg /powerthrottling list shows it."
