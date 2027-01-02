#ifndef AppVersion
  #define AppVersion "0.2.0"
#endif

[Setup]
AppId={{8C4E2B91-3D7A-4F12-9E6A-5B1C8D4F7A20}
AppName=Beacon
AppVersion={#AppVersion}
AppVerName=Beacon {#AppVersion}
AppPublisher=Beacon
DefaultDirName={autopf}\Beacon
DefaultGroupName=Beacon
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
OutputDir=..\..\dist\windows
OutputBaseFilename=Beacon-{#AppVersion}-setup
SetupIconFile=..\..\assets\icon.ico
UninstallDisplayIcon={app}\beacon.exe
UninstallDisplayName=Beacon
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
Source: "..\..\target\release\beacon.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\assets\icon.ico"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\assets\ndi\Processing.NDI.Lib.x64.dll"; DestDir: "{app}"; Flags: ignoreversion skipifsourcedoesntexist

[Icons]
Name: "{autoprograms}\Beacon"; Filename: "{app}\beacon.exe"; IconFilename: "{app}\icon.ico"; Comment: "Beacon — Live Worship & Scripture Projection"
Name: "{autodesktop}\Beacon"; Filename: "{app}\beacon.exe"; IconFilename: "{app}\icon.ico"; Tasks: desktopicon; Comment: "Beacon — Live Worship & Scripture Projection"

[Run]
Filename: "{app}\beacon.exe"; Description: "{cm:LaunchProgram,Beacon}"; Flags: nowait postinstall skipifsilent
