; Rektor Windows installer. Compile with Inno Setup 6: iscc installers\rektor.iss
; Release builds pass /DMyAppVersion=<semver> and expect target\release\rektor.exe.

#ifndef MyAppVersion
  #define MyAppVersion "0.1.5"
#endif

#define MyAppName "Rektor"
#define MyAppExeName "rektor.exe"
#define MyAppPublisher "Rektor"

[Setup]
AppId={{8F3C2A91-6B47-4E1D-9C50-2A7F1E8B4D63}
AppName={#MyAppName}
AppVersion={#MyAppVersion}
AppPublisher={#MyAppPublisher}
DefaultDirName={autopf}\{#MyAppName}
DefaultGroupName={#MyAppName}
DisableProgramGroupPage=yes
OutputDir=..\dist
OutputBaseFilename=rektor-setup-windows-x64
Compression=lzma
SolidCompression=yes
WizardStyle=modern
PrivilegesRequired=admin
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
UninstallDisplayIcon={app}\{#MyAppExeName}
CloseApplications=yes
RestartApplications=no
MinVersion=10.0

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "replacetm"; Description: "Use Rektor as the Task Manager"; GroupDescription: "Windows integration:"

[Files]
Source: "..\target\release\rektor.exe"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{group}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"
Name: "{group}\Restore Windows Task Manager"; Filename: "{app}\{#MyAppExeName}"; Parameters: "--restore-task-manager"

[Run]
Filename: "{app}\{#MyAppExeName}"; Parameters: "--replace-task-manager"; Tasks: replacetm; Flags: runhidden waituntilterminated
Filename: "{app}\{#MyAppExeName}"; Description: "Launch Rektor"; Flags: nowait postinstall skipifsilent unchecked

[UninstallRun]
Filename: "{app}\{#MyAppExeName}"; Parameters: "--restore-task-manager"; Flags: runhidden waituntilterminated; RunOnceId: "RestoreTaskManager"
