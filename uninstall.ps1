# Removes what install.ps1 / the setup window added. Keeps your layout (%APPDATA%\MacWidget)
# and pixel art. Leaves LibreHardwareMonitor itself installed
# (remove it with: winget uninstall LibreHardwareMonitor.LibreHardwareMonitor).
Get-Process MacWidget -ErrorAction SilentlyContinue | Stop-Process -Force
Remove-ItemProperty "HKCU:\Software\Microsoft\Windows\CurrentVersion\Run" -Name "MacWidget" -ErrorAction SilentlyContinue
Remove-Item (Join-Path ([Environment]::GetFolderPath("Programs")) "Mac Widget.lnk") -ErrorAction SilentlyContinue
$dir = Join-Path $env:LOCALAPPDATA "Programs\MacWidget"
# Unlink the pixels junction first (rmdir removes only the link, never the folder it points to).
$link = Join-Path $dir "pixels"
if ((Test-Path $link) -and ((Get-Item $link -Force).Attributes -band [IO.FileAttributes]ReparsePoint)) { cmd /c rmdir "$link" }
Remove-Item (Join-Path $dir "MacWidget.exe") -Force -ErrorAction SilentlyContinue
# Remove the folder only if nothing of yours is left in it (e.g. a real pixels folder).
if ((Test-Path $dir) -and -not (Get-ChildItem $dir -Recurse -File -ErrorAction SilentlyContinue)) { Remove-Item $dir -Recurse -Force }

if (Get-ScheduledTask -TaskName "MacWidget LibreHardwareMonitor" -ErrorAction SilentlyContinue) {
    Write-Host "Removing the LibreHardwareMonitor logon task (needs admin)..."
    Start-Process powershell -Verb RunAs -Wait -ArgumentList "-NoProfile", "-Command",
        "Unregister-ScheduledTask -TaskName 'MacWidget LibreHardwareMonitor' -Confirm:`$false"
}
Write-Host "Mac Widget removed."
