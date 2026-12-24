# Installs Mac Widget for the current user and makes it start at login.
#  - copies the exe to %LOCALAPPDATA%\Programs\MacWidget
#  - adds a Start Menu shortcut
#  - adds a per-user startup entry (HKCU\...\Run), no admin needed
#  - (admin, one UAC prompt) makes LibreHardwareMonitor start hidden at login so
#    the widget can show the real CPU temperature
# Undo everything with uninstall.ps1.
$ErrorActionPreference = "Stop"

$src = Join-Path $PSScriptRoot "target\release\mac-widget.exe"
if (-not (Test-Path $src)) { throw "Build first: .\build.ps1" }

$dir = Join-Path $env:LOCALAPPDATA "Programs\MacWidget"
$exe = Join-Path $dir "MacWidget.exe"
New-Item -ItemType Directory -Force $dir | Out-Null

# Stop a running copy so the exe can be replaced.
Get-Process MacWidget -ErrorAction SilentlyContinue | Stop-Process -Force
Start-Sleep -Milliseconds 300
Copy-Item $src $exe -Force

# Pixel art folder: the widget reads <install dir>\pixels. Link it to the project's
# pixels folder (a junction needs no admin) so new images show up without reinstalling.
$artSrc = Join-Path $PSScriptRoot "pixels"
$artLink = Join-Path $dir "pixels"
New-Item -ItemType Directory -Force $artSrc | Out-Null
if (-not (Test-Path $artLink)) { New-Item -ItemType Junction -Path $artLink -Target $artSrc | Out-Null }

# Start Menu shortcut.
$lnk = Join-Path ([Environment]::GetFolderPath("Programs")) "Mac Widget.lnk"
$shell = New-Object -ComObject WScript.Shell
$s = $shell.CreateShortcut($lnk)
$s.TargetPath = $exe
$s.WorkingDirectory = $dir
$s.Description = "macOS-style desktop system monitor"
$s.Save()

# Start at login (current user only).
Set-ItemProperty "HKCU:\Software\Microsoft\Windows\CurrentVersion\Run" -Name "MacWidget" -Value "`"$exe`""

Write-Host "Installed: $exe"
Write-Host "Start Menu: Mac Widget  |  Starts at login: yes"

# LibreHardwareMonitor (CPU temperature) needs admin, so that part runs elevated.
$lhm = Get-ChildItem "$env:LOCALAPPDATA\Microsoft\WinGet\Packages" -Directory -Filter "LibreHardwareMonitor*" -ErrorAction SilentlyContinue |
    ForEach-Object { Join-Path $_.FullName "LibreHardwareMonitor.exe" } | Where-Object { Test-Path $_ } | Select-Object -First 1
if ($lhm -and -not $env:MACWIDGET_SKIP_LHM) {
    Write-Host "Setting up LibreHardwareMonitor for CPU temperature (Windows will ask for admin permission)..."
    Start-Process powershell -Verb RunAs -Wait -ArgumentList @(
        "-NoProfile", "-ExecutionPolicy", "Bypass", "-File", (Join-Path $PSScriptRoot "setup-lhm.ps1"), "-LhmExe", $lhm, "-UserName", "$env:USERDOMAIN\$env:USERNAME"
    )
} elseif (-not $lhm) {
    Write-Host "LibreHardwareMonitor not found; the thermal card will show load heat instead of temperature."
}

Start-Process $exe -WorkingDirectory $dir
