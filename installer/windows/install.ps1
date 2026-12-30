param(
    [switch]$Silent
)

$ErrorActionPreference = "Stop"

$AppName = "Lyrics NDI"
$ExeName = "lyrics-ndi.exe"
$Version = "0.1.0"
$Publisher = "Lyrics NDI"
$RegKey = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\LyricsNDI"

$SourceDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$InstallDir = Join-Path $env:LOCALAPPDATA "Programs\Lyrics NDI"

$ExeSrc = Join-Path $SourceDir $ExeName
if (-not (Test-Path $ExeSrc)) {
    throw "Cannot find $ExeName next to installer script ($SourceDir)."
}

# Stop running instance if open
Get-Process -Name "lyrics-ndi" -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
Start-Sleep -Milliseconds 300

New-Item -ItemType Directory -Force -Path $InstallDir | Out-Null
Copy-Item -Path $ExeSrc -Destination (Join-Path $InstallDir $ExeName) -Force

$IconSrc = Join-Path $SourceDir "icon.ico"
$InstalledIcon = Join-Path $InstallDir "icon.ico"
if (Test-Path $IconSrc) {
    Copy-Item -Path $IconSrc -Destination $InstalledIcon -Force
}

$NdiDllSrc = Join-Path $SourceDir "Processing.NDI.Lib.x64.dll"
if (Test-Path $NdiDllSrc) {
    Copy-Item -Path $NdiDllSrc -Destination (Join-Path $InstallDir "Processing.NDI.Lib.x64.dll") -Force
}

$UninstallPs1 = Join-Path $SourceDir "uninstall.ps1"
if (Test-Path $UninstallPs1) {
    Copy-Item -Path $UninstallPs1 -Destination (Join-Path $InstallDir "uninstall.ps1") -Force
}

$UninstallBat = Join-Path $SourceDir "Uninstall Lyrics NDI.bat"
if (Test-Path $UninstallBat) {
    Copy-Item -Path $UninstallBat -Destination (Join-Path $InstallDir "Uninstall Lyrics NDI.bat") -Force
}

$InstalledExe = Join-Path $InstallDir $ExeName
$IconPath = if (Test-Path $InstalledIcon) { $InstalledIcon } else { $InstalledExe }

$WshShell = New-Object -ComObject WScript.Shell

# Start Menu shortcut
$StartMenuDir = Join-Path $env:APPDATA "Microsoft\Windows\Start Menu\Programs"
$StartMenuLnk = Join-Path $StartMenuDir "$AppName.lnk"
$Shortcut = $WshShell.CreateShortcut($StartMenuLnk)
$Shortcut.TargetPath = $InstalledExe
$Shortcut.WorkingDirectory = $InstallDir
$Shortcut.IconLocation = $IconPath
$Shortcut.Description = "Worship Lower Third — Lyrics NDI"
$Shortcut.Save()

# Desktop shortcut
$DesktopDir = [Environment]::GetFolderPath("Desktop")
$DesktopLnk = Join-Path $DesktopDir "$AppName.lnk"
$DeskShortcut = $WshShell.CreateShortcut($DesktopLnk)
$DeskShortcut.TargetPath = $InstalledExe
$DeskShortcut.WorkingDirectory = $InstallDir
$DeskShortcut.IconLocation = $IconPath
$DeskShortcut.Description = "Worship Lower Third — Lyrics NDI"
$DeskShortcut.Save()

# Register in Windows Settings -> Apps -> Installed Apps
New-Item -Path $RegKey -Force | Out-Null
$UninstallCmd = "powershell.exe -NoProfile -ExecutionPolicy Bypass -File `"$InstallDir\uninstall.ps1`""
$SizeKB = [int]((Get-ChildItem $InstallDir -Recurse -File | Measure-Object -Property Length -Sum).Sum / 1KB)

Set-ItemProperty -Path $RegKey -Name "DisplayName" -Value $AppName
Set-ItemProperty -Path $RegKey -Name "DisplayVersion" -Value $Version
Set-ItemProperty -Path $RegKey -Name "Publisher" -Value $Publisher
Set-ItemProperty -Path $RegKey -Name "InstallLocation" -Value $InstallDir
Set-ItemProperty -Path $RegKey -Name "DisplayIcon" -Value $IconPath
Set-ItemProperty -Path $RegKey -Name "UninstallString" -Value $UninstallCmd
Set-ItemProperty -Path $RegKey -Name "QuietUninstallString" -Value "$UninstallCmd -Silent"
Set-ItemProperty -Path $RegKey -Name "EstimatedSize" -Value $SizeKB -Type DWord
Set-ItemProperty -Path $RegKey -Name "NoModify" -Value 1 -Type DWord
Set-ItemProperty -Path $RegKey -Name "NoRepair" -Value 1 -Type DWord

Write-Host "Installed $AppName to $InstallDir" -ForegroundColor Green
if (-not $Silent) {
    Add-Type -AssemblyName System.Windows.Forms
    $res = [System.Windows.Forms.MessageBox]::Show(
        "$AppName v$Version has been installed.`n`nLaunch $AppName now?",
        "$AppName Installer",
        [System.Windows.Forms.MessageBoxButtons]::YesNo,
        [System.Windows.Forms.MessageBoxIcon]::Information
    )
    if ($res -eq [System.Windows.Forms.DialogResult]::Yes) {
        Start-Process -FilePath $InstalledExe -WorkingDirectory $InstallDir
    }
}
