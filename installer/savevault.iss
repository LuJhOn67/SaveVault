; Windows installer (Inno Setup 6). CI builds it: ISCC /DAppVersion=v1.2 installer\savevault.iss
; Installs for the current user only (no admin), so the helper and the scheduled task work as before.

#ifndef AppVersion
  #define AppVersion "dev"
#endif

[Setup]
AppId={{7B1E5C2A-3F4D-4E8B-9C61-5A2D8F0E4B17}
AppName=SaveVault
AppVersion={#AppVersion}
AppPublisher=SaveVault
AppPublisherURL=https://github.com/LuJhOn67/SaveVault
DefaultDirName={localappdata}\Programs\SaveVault
DefaultGroupName=SaveVault
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
OutputDir=..
OutputBaseFilename=SaveVault-{#AppVersion}-setup
SetupIconFile=..\ui\icon.ico
UninstallDisplayIcon={app}\SaveVault.exe
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
; The helper next to the clock runs from these files; Setup asks to close it before replacing them.
CloseApplications=yes

[Languages]
Name: "en"; MessagesFile: "compiler:Default.isl"
Name: "ar"; MessagesFile: "compiler:Languages\Arabic.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"

[Files]
Source: "..\pkg\SaveVault.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\pkg\savevault-cli.exe"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{group}\SaveVault"; Filename: "{app}\SaveVault.exe"
Name: "{group}\Uninstall SaveVault"; Filename: "{uninstallexe}"
Name: "{autodesktop}\SaveVault"; Filename: "{app}\SaveVault.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\SaveVault.exe"; Description: "{cm:LaunchProgram,SaveVault}"; Flags: nowait postinstall skipifsilent

; Before the files go: stop the helper and remove its startup entry and the scheduled task,
; so nothing points at the deleted program. Backups and settings stay.
[UninstallRun]
Filename: "{app}\savevault-cli.exe"; Parameters: "watch off"; Flags: runhidden waituntilterminated; RunOnceId: "WatchOff"
Filename: "{app}\savevault-cli.exe"; Parameters: "hotkey false"; Flags: runhidden waituntilterminated; RunOnceId: "HotkeyOff"
Filename: "{app}\savevault-cli.exe"; Parameters: "auto off"; Flags: runhidden waituntilterminated; RunOnceId: "AutoOff"
