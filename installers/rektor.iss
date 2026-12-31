; Rektor Windows installer. Compile with Inno Setup 6: iscc installers\rektor.iss
; Release builds pass /DMyAppVersion=<semver>.
; The binary is taken from %CARGO_TARGET_DIR%\release\rektor.exe, or
; target\release\rektor.exe when that variable is unset.

#ifndef MyAppVersion
  #define MyAppVersion "0.1.7"
#endif

#define MyAppName "Rektor"
#define MyAppExeName "rektor.exe"
#define MyAppPublisher "Rektor"

#define CargoTargetDir GetEnv("CARGO_TARGET_DIR")
#if CargoTargetDir == ""
  #define CargoTargetDir "..\target"
#elif (Copy(CargoTargetDir, 2, 1) != ":") && (Copy(CargoTargetDir, 1, 1) != "\") && (Copy(CargoTargetDir, 1, 1) != "/")
  ; Cargo resolves a relative CARGO_TARGET_DIR from the process cwd (usually the repo root).
  ; Inno Source paths are relative to this script, so prefix the repo root.
  #define CargoTargetDir "..\" + CargoTargetDir
#endif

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
SetupIconFile=..\crates\desktop\assets\rektor.ico
UninstallDisplayIcon={app}\{#MyAppExeName}
CloseApplications=yes
RestartApplications=no
MinVersion=10.0

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "replacetm"; Description: "Use Rektor as the Task Manager"; GroupDescription: "Windows integration:"

[Files]
Source: "{#CargoTargetDir}\release\rektor.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\crates\desktop\assets\rektor.ico"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{group}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"; IconFilename: "{app}\rektor.ico"
Name: "{group}\Restore Windows Task Manager"; Filename: "{app}\{#MyAppExeName}"; Parameters: "--restore-task-manager"; IconFilename: "{app}\rektor.ico"

[Run]
Filename: "{app}\{#MyAppExeName}"; Parameters: "--replace-task-manager"; Tasks: replacetm; Flags: runhidden waituntilterminated
Filename: "{app}\{#MyAppExeName}"; Description: "Launch Rektor"; Flags: nowait postinstall skipifsilent unchecked

[UninstallRun]
Filename: "{app}\{#MyAppExeName}"; Parameters: "--restore-task-manager"; Flags: runhidden waituntilterminated; RunOnceId: "RestoreTaskManager"
