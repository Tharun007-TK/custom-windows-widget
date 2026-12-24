# Runs elevated (called by install.ps1). Configures LibreHardwareMonitor to start
# minimised to the tray and registers a logon task so it starts with Windows
# with the admin rights it needs to read CPU temperature.
param(
    [Parameter(Mandatory)] [string] $LhmExe,
    [Parameter(Mandatory)] [string] $UserName
)
$ErrorActionPreference = "Stop"
try {
    $lhmDir = Split-Path $LhmExe

    # Start minimised to the tray; closing the window hides it instead of quitting.
    # The widget reads sensors from LHM's JSON endpoint, bound to 127.0.0.1 only
    # so nothing is exposed to the network.
    $cfg = Join-Path $lhmDir "LibreHardwareMonitor.config"
    $settings = @{
        startMinMenuItem = "true"; minTrayMenuItem = "true"; minCloseMenuItem = "true"
        runWebServerMenuItem = "true"; listenerIp = "127.0.0.1"; listenerPort = "8085"
    }
    if (Test-Path $cfg) {
        [xml]$xml = Get-Content $cfg -Raw
    } else {
        [xml]$xml = '<?xml version="1.0" encoding="utf-8"?><configuration><appSettings /></configuration>'
    }
    $app = $xml.configuration.SelectSingleNode("appSettings")
    foreach ($k in $settings.Keys) {
        $node = $app.SelectSingleNode("add[@key='$k']")
        if (-not $node) {
            $node = $xml.CreateElement("add"); $node.SetAttribute("key", $k); $app.AppendChild($node) | Out-Null
        }
        $node.SetAttribute("value", $settings[$k])
    }
    $xml.Save($cfg)

    # Logon task, highest privileges => no UAC prompt at every login.
    $action    = New-ScheduledTaskAction -Execute $LhmExe -WorkingDirectory $lhmDir
    $trigger   = New-ScheduledTaskTrigger -AtLogOn -User $UserName
    $principal = New-ScheduledTaskPrincipal -UserId $UserName -LogonType Interactive -RunLevel Highest
    $set       = New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries -ExecutionTimeLimit ([TimeSpan]::Zero)
    Register-ScheduledTask -TaskName "MacWidget LibreHardwareMonitor" -Action $action -Trigger $trigger `
        -Principal $principal -Settings $set -Description "Starts LibreHardwareMonitor for Mac Widget's CPU temperature" -Force | Out-Null

    if (-not (Get-Process LibreHardwareMonitor -ErrorAction SilentlyContinue)) {
        Start-ScheduledTask -TaskName "MacWidget LibreHardwareMonitor"
    }
    Write-Host "LibreHardwareMonitor will start hidden at every login."
} catch {
    Write-Host "LibreHardwareMonitor setup failed: $_" -ForegroundColor Red
    Read-Host "Press Enter to close"
}
