param(
    [switch]$Silent
)

$ErrorActionPreference = "SilentlyContinue"

$AppName = "Lyrics NDI"
$RegKey = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\LyricsNDI"
$InstallDir = Join-Path $env:LOCALAPPDATA "Programs\Lyrics NDI"
$StartMenuLnk = Join-Path $env:APPDATA "Microsoft\Windows\Start Menu\Programs\$AppName.lnk"
$DesktopLnk = Join-Path ([Environment]::GetFolderPath("Desktop")) "$AppName.lnk"

if (-not $Silent) {
    Add-Type -AssemblyName System.Windows.Forms
    $confirm = [System.Windows.Forms.MessageBox]::Show(
        "Remove $AppName and its shortcuts from this computer?",
        "Uninstall $AppName",
        [System.Windows.Forms.MessageBoxButtons]::YesNo,
        [System.Windows.Forms.MessageBoxIcon]::Question
    )
    if ($confirm -ne [System.Windows.Forms.DialogResult]::Yes) {
        exit 0
    }
}

Get-Process -Name "lyrics-ndi" -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
Start-Sleep -Milliseconds 300

Remove-Item -Path $StartMenuLnk -Force -ErrorAction SilentlyContinue
Remove-Item -Path $DesktopLnk -Force -ErrorAction SilentlyContinue
Remove-Item -Path $RegKey -Recurse -Force -ErrorAction SilentlyContinue

if (Test-Path $InstallDir) {
    # Defer directory removal slightly in case uninstall.ps1 is running from inside $InstallDir
    Start-Process -FilePath "cmd.exe" -ArgumentList "/c ping 127.0.0.1 -n 2 > nul & rmdir /s /q `"$InstallDir`"" -WindowStyle Hidden
}

if (-not $Silent) {
    Add-Type -AssemblyName System.Windows.Forms
    [System.Windows.Forms.MessageBox]::Show(
        "$AppName has been uninstalled.",
        "Uninstall $AppName",
        [System.Windows.Forms.MessageBoxButtons]::OK,
        [System.Windows.Forms.MessageBoxIcon]::Information
    ) | Out-Null
}
