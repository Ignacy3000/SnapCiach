; Stały instalator SnapCiach: przy instalacji sam pobiera NAJNOWSZĄ wersję z GitHuba.
; Ten sam plik działa zawsze — nie trzeba go wymieniać przy nowych wersjach.
; Budowanie: iscc /DRepo=Ignacy3000/SnapCiach installer\online.iss  (Inno Setup 6.1+)

#ifndef Repo
  #define Repo "Ignacy3000/SnapCiach"
#endif

[Setup]
AppId={{6C3F0B5E-3D7A-4C2E-9B1F-5A7E2D8C4F10}
AppName=SnapCiach
AppVersion=najnowsza
AppVerName=SnapCiach
AppPublisher=Flint Studio
DefaultDirName={autopf}\SnapCiach
DefaultGroupName=SnapCiach
DisableProgramGroupPage=yes
DisableDirPage=yes
PrivilegesRequired=lowest
OutputDir=..\dist
OutputBaseFilename=SnapCiach-Instalator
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

[Messages]
polish.WelcomeLabel2=Instalator pobierze najnowszą wersję SnapCiach z internetu i zainstaluje ją na tym komputerze.

[Tasks]
Name: "autostart"; Description: "Uruchamiaj SnapCiach razem z Windows"; GroupDescription: "Dodatkowo:"
Name: "desktopicon"; Description: "Ikona na pulpicie"; GroupDescription: "Dodatkowo:"; Flags: unchecked

[Files]
Source: "{tmp}\snapciach.exe"; DestDir: "{app}"; Flags: external ignoreversion

[Icons]
Name: "{autoprograms}\SnapCiach"; Filename: "{app}\snapciach.exe"
Name: "{autodesktop}\SnapCiach"; Filename: "{app}\snapciach.exe"; Tasks: desktopicon

[Registry]
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "SnapCiach"; ValueData: """{app}\snapciach.exe"" --agent"; Tasks: autostart; Flags: uninsdeletevalue

[InstallDelete]
Type: files; Name: "{userstartup}\SnapCiach.lnk"

[Run]
Filename: "{app}\snapciach.exe"; Description: "Uruchom SnapCiach"; Flags: nowait postinstall skipifsilent

[UninstallRun]
Filename: "{sys}\taskkill.exe"; Parameters: "/F /IM snapciach.exe"; Flags: runhidden; RunOnceId: "ZamknijSnapCiach"

[Code]
var
  DownloadPage: TDownloadWizardPage;

function OnDownloadProgress(const Url, FileName: String; const Progress, ProgressMax: Int64): Boolean;
begin
  Result := True;
end;

procedure InitializeWizard;
begin
  DownloadPage := CreateDownloadPage('Pobieranie SnapCiach', 'Pobieram najnowszą wersję z GitHuba…', @OnDownloadProgress);
end;

function NextButtonClick(CurPageID: Integer): Boolean;
begin
  Result := True;
  if CurPageID = wpReady then begin
    DownloadPage.Clear;
    DownloadPage.Add('https://github.com/{#Repo}/releases/latest/download/snapciach.exe', 'snapciach.exe', '');
    DownloadPage.Show;
    try
      try
        DownloadPage.Download;
      except
        if not DownloadPage.AbortedByUser then
          SuppressibleMsgBox('Nie udało się pobrać SnapCiach. Sprawdź internet i spróbuj ponownie.' + #13#10#13#10 + GetExceptionMessage, mbCriticalError, MB_OK, IDOK);
        Result := False;
      end;
    finally
      DownloadPage.Hide;
    end;
  end;
end;

// Zamknij działającą kopię przed instalacją.
function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  ResultCode: Integer;
begin
  Exec(ExpandConstant('{sys}\taskkill.exe'), '/F /IM snapciach.exe', '', SW_HIDE, ewWaitUntilTerminated, ResultCode);
  Result := '';
end;
