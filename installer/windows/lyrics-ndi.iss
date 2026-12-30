#ifndef AppVersion
  #define AppVersion "0.1.0"
#endif

[Setup]
AppId={{8C4E2B91-3D7A-4F12-9E6A-5B1C8D4F7A20}
AppName=Lyrics NDI
AppVersion={#AppVersion}
AppVerName=Lyrics NDI {#AppVersion}
AppPublisher=Lyrics NDI
DefaultDirName={autopf}\Lyrics NDI
DefaultGroupName=Lyrics NDI
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
OutputDir=..\..\dist\windows
OutputBaseFilename=LyricsNDI-{#AppVersion}-setup
SetupIconFile=..\..\assets\icon.ico
UninstallDisplayIcon={app}\lyrics-ndi.exe
UninstallDisplayName=Lyrics NDI
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"

[Files]
Source: "..\..\target\release\lyrics-ndi.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\assets\icon.ico"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\assets\ndi\Processing.NDI.Lib.x64.dll"; DestDir: "{app}"; Flags: ignoreversion skipifsourcedoesntexist

[Icons]
Name: "{autoprograms}\Lyrics NDI"; Filename: "{app}\lyrics-ndi.exe"; IconFilename: "{app}\icon.ico"; Comment: "Worship Lower Third — Lyrics NDI"
Name: "{autodesktop}\Lyrics NDI"; Filename: "{app}\lyrics-ndi.exe"; IconFilename: "{app}\icon.ico"; Tasks: desktopicon; Comment: "Worship Lower Third — Lyrics NDI"

[Run]
Filename: "{app}\lyrics-ndi.exe"; Description: "{cm:LaunchProgram,Lyrics NDI}"; Flags: nowait postinstall skipifsilent
