# Builds the widget with the GNU Rust toolchain + WinLibs MinGW-w64 (provides as.exe/dlltool).
$ErrorActionPreference = "Stop"

$winlibs = Get-ChildItem "$env:LOCALAPPDATA\Microsoft\WinGet\Packages" -Directory -Filter "BrechtSanders.WinLibs*" -ErrorAction SilentlyContinue |
    ForEach-Object { Get-ChildItem $_.FullName -Recurse -Filter as.exe -ErrorAction SilentlyContinue } |
    Select-Object -First 1
if (-not $winlibs) { throw "WinLibs MinGW not found. Install it with: winget install BrechtSanders.WinLibs.POSIX.UCRT" }

$env:PATH = "$($winlibs.DirectoryName);$env:USERPROFILE\.cargo\bin;$env:PATH"
Set-Location $PSScriptRoot
cargo build --release
if ($LASTEXITCODE -eq 0) { Write-Host "Built: $PSScriptRoot\target\release\mac-widget.exe" }
