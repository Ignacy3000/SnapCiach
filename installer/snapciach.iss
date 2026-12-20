; Instalator SnapCiach (Inno Setup 6).
; Instaluje dla bieżącego użytkownika (bez uprawnień administratora) — dzięki temu
; program może sam się aktualizować.
; Budowanie: iscc /DAppVersion=0.2.0 installer\snapciach.iss

#ifndef AppVersion
  #define AppVersion "0.0.0"
#endif

[Setup]
AppId={{6C3F0B5E-3D7A-4C2E-9B1F-5A7E2D8C4F10}
AppName=SnapCiach
AppVersion={#AppVersion}
AppVerName=SnapCiach {#AppVersion}
AppPublisher=Flint Studio
DefaultDirName={autopf}\SnapCiach
DefaultGroupName=SnapCiach
DisableProgramGroupPage=yes
DisableDirPage=yes
PrivilegesRequired=lowest
OutputDir=..\dist
OutputBaseFilename=SnapCiach-Setup
SetupIconFile=..\assets\snapciach.ico
UninstallDisplayIcon={app}\snapciach.exe
UninstallDisplayName=SnapCiach
Compression=lzma2/ultra
SolidCompression=yes
WizardStyle=modern
CloseApplications=force
RestartApplications=no
; Odśwież ikony w Windows po instalacji (pasek zadań, menu Start).
ChangesAssociations=yes

[Languages]
Name: "polish"; MessagesFile: "compiler:Languages\Polish.isl"

[Tasks]
Name: "autostart"; Description: "Uruchamiaj SnapCiach razem z Windows"; GroupDescription: "Dodatkowo:"
Name: "desktopicon"; Description: "Ikona na pulpicie"; GroupDescription: "Dodatkowo:"; Flags: unchecked

[Files]
Source: "..\target\release\snapciach.exe"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\SnapCiach"; Filename: "{app}\snapciach.exe"
Name: "{autodesktop}\SnapCiach"; Filename: "{app}\snapciach.exe"; Tasks: desktopicon

[Registry]
; Autostart: tylko program w tle (bez otwierania okna).
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "SnapCiach"; ValueData: """{app}\snapciach.exe"" --agent"; Tasks: autostart; Flags: uninsdeletevalue

[InstallDelete]
; Stary skrót autostartu z wersji 0.2.0.
Type: files; Name: "{userstartup}\SnapCiach.lnk"

[Run]
Filename: "{app}\snapciach.exe"; Description: "Uruchom SnapCiach"; Flags: nowait postinstall skipifsilent

[UninstallRun]
Filename: "{sys}\taskkill.exe"; Parameters: "/F /IM snapciach.exe"; Flags: runhidden; RunOnceId: "ZamknijSnapCiach"

[Code]
// Zamknij działającą kopię przed instalacją / aktualizacją.
function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  ResultCode: Integer;
begin
  Exec(ExpandConstant('{sys}\taskkill.exe'), '/F /IM snapciach.exe', '', SW_HIDE, ewWaitUntilTerminated, ResultCode);
  Result := '';
end;
