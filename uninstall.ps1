# Removes what install.ps1 added. Leaves LibreHardwareMonitor itself installed
# (remove it with: winget uninstall LibreHardwareMonitor.LibreHardwareMonitor).
Get-Process MacWidget -ErrorAction SilentlyContinue | Stop-Process -Force
Remove-ItemProperty "HKCU:\Software\Microsoft\Windows\CurrentVersion\Run" -Name "MacWidget" -ErrorAction SilentlyContinue
Remove-Item (Join-Path ([Environment]::GetFolderPath("Programs")) "Mac Widget.lnk") -ErrorAction SilentlyContinue
Remove-Item (Join-Path $env:LOCALAPPDATA "Programs\MacWidget") -Recurse -Force -ErrorAction SilentlyContinue

if (Get-ScheduledTask -TaskName "MacWidget LibreHardwareMonitor" -ErrorAction SilentlyContinue) {
    Write-Host "Removing the LibreHardwareMonitor logon task (needs admin)..."
    Start-Process powershell -Verb RunAs -Wait -ArgumentList "-NoProfile", "-Command",
        "Unregister-ScheduledTask -TaskName 'MacWidget LibreHardwareMonitor' -Confirm:`$false"
}
Write-Host "Mac Widget removed."
