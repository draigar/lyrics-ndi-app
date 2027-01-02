param(
    [switch]$Silent
)

$ErrorActionPreference = "Stop"

$AppName = "Beacon"
$ExeName = "beacon.exe"
$Version = "0.2.0"
$Publisher = "Beacon"
$RegKey = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Beacon"

$SourceDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$InstallDir = Join-Path $env:LOCALAPPDATA "Programs\Beacon"

$ExeSrc = Join-Path $SourceDir $ExeName
if (-not (Test-Path $ExeSrc)) {
    throw "Cannot find $ExeName next to installer script ($SourceDir)."
}

Get-Process -Name "beacon" -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
Start-Sleep -Milliseconds 300

New-Item -ItemType Directory -Force -Path $InstallDir | Out-Null
Copy-Item -Path $ExeSrc -Destination (Join-Path $InstallDir $ExeName) -Force

foreach ($extra in @("icon.ico", "Processing.NDI.Lib.x64.dll", "uninstall.ps1", "Uninstall Beacon.bat")) {
    $src = Join-Path $SourceDir $extra
    if (Test-Path $src) {
        Copy-Item -Path $src -Destination (Join-Path $InstallDir $extra) -Force
    }
}

$InstalledExe = Join-Path $InstallDir $ExeName
$InstalledIcon = Join-Path $InstallDir "icon.ico"
$IconPath = if (Test-Path $InstalledIcon) { $InstalledIcon } else { $InstalledExe }

$WshShell = New-Object -ComObject WScript.Shell
foreach ($dir in @((Join-Path $env:APPDATA "Microsoft\Windows\Start Menu\Programs"), [Environment]::GetFolderPath("Desktop"))) {
    $Shortcut = $WshShell.CreateShortcut((Join-Path $dir "$AppName.lnk"))
    $Shortcut.TargetPath = $InstalledExe
    $Shortcut.WorkingDirectory = $InstallDir
    $Shortcut.IconLocation = $IconPath
    $Shortcut.Description = "Beacon — Live Worship & Scripture Projection over NDI"
    $Shortcut.Save()
}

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
        "$AppName v$Version has been installed.`n`nLaunch $AppName now to run the Welcome Setup Wizard?",
        "$AppName Installer",
        [System.Windows.Forms.MessageBoxButtons]::YesNo,
        [System.Windows.Forms.MessageBoxIcon]::Information
    )
    if ($res -eq [System.Windows.Forms.DialogResult]::Yes) {
        Start-Process -FilePath $InstalledExe -WorkingDirectory $InstallDir
    }
}
