param(
    [switch]$Silent
)

$ErrorActionPreference = "Stop"

$AppName = "Beacon"
$RegKey = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Beacon"
$InstallDir = Join-Path $env:LOCALAPPDATA "Programs\Beacon"

Get-Process -Name "beacon" -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
Start-Sleep -Milliseconds 300

foreach ($lnk in @(
    (Join-Path $env:APPDATA "Microsoft\Windows\Start Menu\Programs\$AppName.lnk"),
    (Join-Path ([Environment]::GetFolderPath("Desktop")) "$AppName.lnk")
)) {
    if (Test-Path $lnk) { Remove-Item -Path $lnk -Force -ErrorAction SilentlyContinue }
}

if (Test-Path $RegKey) { Remove-Item -Path $RegKey -Recurse -Force -ErrorAction SilentlyContinue }
if (Test-Path $InstallDir) { Remove-Item -Path $InstallDir -Recurse -Force -ErrorAction SilentlyContinue }

Write-Host "Uninstalled $AppName." -ForegroundColor Green
if (-not $Silent) {
    Add-Type -AssemblyName System.Windows.Forms
    [System.Windows.Forms.MessageBox]::Show(
        "$AppName has been uninstalled.`n`nLocal Bible imports and Whisper models remain in %LOCALAPPDATA%\beacon.",
        "$AppName Uninstaller",
        [System.Windows.Forms.MessageBoxButtons]::OK,
        [System.Windows.Forms.MessageBoxIcon]::Information
    ) | Out-Null
}
