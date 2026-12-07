; Tide — Windows installer (Inno Setup 6)
; Installs the standalone app to {autopf}\Tide and the CLAP plugin to
; {commoncf}\CLAP (C:\Program Files\Common Files\CLAP in 64-bit mode).
; Compiled by ISCC.exe under Wine on the Linux build host (see build-windows-installer.sh).

#define MyAppName "Tide"
#define MyAppVersion "0.1.0"
#define MyAppPublisher "Tide Instruments"
#define MyAppExeName "Tide.exe"
#define MyCLAPName "Tide.clap"

[Setup]
; Fixed AppId so upgrades/uninstall stay consistent across versions.
AppId={{BF865D2F-45C2-4660-BFBB-BE2E1837394B}
AppName={#MyAppName}
AppVersion={#MyAppVersion}
AppVerName={#MyAppName} {#MyAppVersion}
AppPublisher={#MyAppPublisher}
DefaultDirName={autopf}\{#MyAppName}
DefaultGroupName={#MyAppName}
UninstallDisplayIcon={app}\{#MyAppExeName}
UninstallDisplayName={#MyAppName} {#MyAppVersion}
LicenseFile=payload\LICENSE.txt
OutputDir=..\work\release-candidate\windows\installer
OutputBaseFilename=Tide-{#MyAppVersion}-win64-setup
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
PrivilegesRequired=admin
ArchitecturesAllowed=x64
ArchitecturesInstallIn64BitMode=x64
MinVersion=10.0
CloseApplications=yes
RestartApplications=no
DisableProgramGroupPage=yes
VersionInfoVersion={#MyAppVersion}
VersionInfoCompany={#MyAppPublisher}
VersionInfoDescription={#MyAppName} Setup
VersionInfoProductName={#MyAppName}

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"

[Dirs]
; Ensure the shared CLAP folder exists (do not touch other plugins inside it).
Name: "{commoncf}\CLAP"

[Files]
Source: "payload\Tide.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "payload\tide-engine-worker.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "payload\Tide.clap"; DestDir: "{commoncf}\CLAP"; Flags: ignoreversion
Source: "payload\LICENSE.txt"; DestDir: "{app}"; Flags: ignoreversion
Source: "payload\NOTICE.txt"; DestDir: "{app}"; Flags: ignoreversion
Source: "payload\licenses\*"; DestDir: "{app}\licenses"; Flags: ignoreversion recursesubdirs

[Icons]
Name: "{group}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"
Name: "{group}\{cm:UninstallProgram,{#MyAppName}}"; Filename: "{uninstallexe}"
Name: "{autodesktop}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"; Tasks: desktopicon

[Run]
Filename: "{app}\{#MyAppExeName}"; Description: "{cm:LaunchProgram,{#MyAppName}}"; Flags: nowait postinstall skipifsilent unchecked