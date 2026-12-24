# Installs the freshly built widget for the current user, the same way the setup
# window does (no admin): %LOCALAPPDATA%\Programs\MacWidget, Start Menu entry,
# start at sign-in. Then (one UAC prompt) makes LibreHardwareMonitor start hidden
# at sign-in so the widget can show the real CPU temperature.
# Undo everything with uninstall.ps1.
$ErrorActionPreference = "Stop"

$src = Join-Path $PSScriptRoot "target\release\mac-widget.exe"
if (-not (Test-Path $src)) { throw "Build first: .\build.ps1" }
$dir = Join-Path $env:LOCALAPPDATA "Programs\MacWidget"

# Developer convenience: link <install dir>\pixels to this repo's pixels folder
# (a junction needs no admin) so art added here shows up without reinstalling.
$artSrc = Join-Path $PSScriptRoot "pixels"
$artLink = Join-Path $dir "pixels"
New-Item -ItemType Directory -Force $dir, $artSrc | Out-Null
if (-not (Test-Path $artLink)) { New-Item -ItemType Junction -Path $artLink -Target $artSrc | Out-Null }

# The exe installs itself: closes a running copy, copies, registers, starts.
$p = Start-Process $src -ArgumentList "--install" -PassThru
$p.WaitForExit()
if ($p.ExitCode -ne 0) { throw "Install failed (exit $($p.ExitCode))" }
Write-Host "Installed: $dir\MacWidget.exe  |  Start Menu: Mac Widget  |  Starts at sign-in"

$lhm = Get-ChildItem "$env:LOCALAPPDATA\Microsoft\WinGet\Packages" -Directory -Filter "LibreHardwareMonitor*" -ErrorAction SilentlyContinue |
    ForEach-Object { Join-Path $_.FullName "LibreHardwareMonitor.exe" } | Where-Object { Test-Path $_ } | Select-Object -First 1
if ($lhm -and -not $env:MACWIDGET_SKIP_LHM) {
    Write-Host "Setting up LibreHardwareMonitor for CPU temperature (Windows will ask for admin permission)..."
    Start-Process powershell -Verb RunAs -Wait -ArgumentList @(
        "-NoProfile", "-ExecutionPolicy", "Bypass", "-File", (Join-Path $PSScriptRoot "setup-lhm.ps1"), "-LhmExe", $lhm, "-UserName", "$env:USERDOMAIN\$env:USERNAME"
    )
} elseif (-not $lhm) {
    Write-Host "LibreHardwareMonitor not found; the thermal tile will show load heat instead of temperature."
}
