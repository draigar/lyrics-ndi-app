$ErrorActionPreference = "Stop"

$ScriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path
Set-Location $ScriptDir

if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
    throw "'cargo' not found in PATH. Install Rust via rustup first."
}

$CargoToml = Get-Content (Join-Path $ScriptDir "Cargo.toml") -Raw
$Version = if ($CargoToml -match '(?m)^version\s*=\s*"([^"]+)"') { $Matches[1] } else { "0.1.0" }
$AppName = "lyrics-ndi"

$DistWin = Join-Path $ScriptDir "dist\windows"
$StageDir = Join-Path $DistWin "LyricsNDI-Installer"
if (Test-Path $StageDir) { Remove-Item -Path $StageDir -Recurse -Force }
New-Item -ItemType Directory -Force -Path $DistWin, $StageDir | Out-Null

Write-Host "==> Building $AppName v$Version for Windows (GUI subsystem + embedded icon)..." -ForegroundColor Cyan
cargo build --release
if ($LASTEXITCODE -ne 0) { throw "cargo build --release failed." }

$ExeSrc = Join-Path $ScriptDir "target\release\$AppName.exe"
if (-not (Test-Path $ExeSrc)) { throw "Expected binary not found at $ExeSrc" }

Copy-Item -Path $ExeSrc -Destination (Join-Path $DistWin "$AppName.exe") -Force
Copy-Item -Path $ExeSrc -Destination (Join-Path $StageDir "$AppName.exe") -Force
Copy-Item -Path (Join-Path $ScriptDir "assets\icon.ico") -Destination (Join-Path $StageDir "icon.ico") -Force
Copy-Item -Path (Join-Path $ScriptDir "installer\windows\install.ps1") -Destination (Join-Path $StageDir "install.ps1") -Force
Copy-Item -Path (Join-Path $ScriptDir "installer\windows\uninstall.ps1") -Destination (Join-Path $StageDir "uninstall.ps1") -Force
Copy-Item -Path (Join-Path $ScriptDir "installer\windows\Install Lyrics NDI.bat") -Destination (Join-Path $StageDir "Install Lyrics NDI.bat") -Force
Copy-Item -Path (Join-Path $ScriptDir "installer\windows\Uninstall Lyrics NDI.bat") -Destination (Join-Path $StageDir "Uninstall Lyrics NDI.bat") -Force

$NdiDll = Join-Path $ScriptDir "assets\ndi\Processing.NDI.Lib.x64.dll"
if (Test-Path $NdiDll) {
    Copy-Item -Path $NdiDll -Destination (Join-Path $StageDir "Processing.NDI.Lib.x64.dll") -Force
    Copy-Item -Path $NdiDll -Destination (Join-Path $DistWin "Processing.NDI.Lib.x64.dll") -Force
}

$ZipPath = Join-Path $DistWin "$AppName-$Version-windows-installer.zip"
Compress-Archive -Path (Join-Path $StageDir "*") -DestinationPath $ZipPath -Force
Write-Host "    Created standalone installer: $ZipPath" -ForegroundColor Green

# Optional Inno Setup single-file .exe installer
$Iscc = (Get-Command iscc -ErrorAction SilentlyContinue | Select-Object -ExpandProperty Source -ErrorAction SilentlyContinue)
if (-not $Iscc -and (Test-Path "C:\Program Files (x86)\Inno Setup 6\ISCC.exe")) {
    $Iscc = "C:\Program Files (x86)\Inno Setup 6\ISCC.exe"
}
if ($Iscc) {
    Write-Host "==> Building Inno Setup .exe installer..." -ForegroundColor Cyan
    & $Iscc "/DAppVersion=$Version" (Join-Path $ScriptDir "installer\windows\lyrics-ndi.iss")
    if ($LASTEXITCODE -ne 0) { throw "ISCC failed." }
}

# Optional WiX .msi installer
$HasWix = $false
try {
    cargo wix --version *> $null
    if ($LASTEXITCODE -eq 0) { $HasWix = $true }
} catch {}

if ($HasWix) {
    Write-Host "==> Building Windows .msi installer via cargo-wix..." -ForegroundColor Cyan
    cargo wix --nocapture
    if ($LASTEXITCODE -eq 0) {
        Get-ChildItem (Join-Path $ScriptDir "target\wix\*.msi") -ErrorAction SilentlyContinue | ForEach-Object {
            Copy-Item -Path $_.FullName -Destination $DistWin -Force
            Write-Host "    Copied MSI: $($_.Name)" -ForegroundColor Green
        }
    } else {
        Write-Warning "cargo wix failed (ensure WiX Toolset v3.14+ is on PATH). Standalone installer is ready in $DistWin."
    }
}

Write-Host "==> Done! Artifacts are in: $DistWin" -ForegroundColor Green
