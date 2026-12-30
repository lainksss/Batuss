#ifndef AppVersion
  #error AppVersion must be supplied by scripts/package.ps1
#endif

[Setup]
AppId=Batuss
AppName=Batuss
AppVersion={#AppVersion}
VersionInfoVersion={#AppVersion}.0
DefaultDirName={localappdata}\Programs\Batuss
DisableDirPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
UninstallDisplayIcon={app}\Batuss.exe
OutputDir=..\dist
OutputBaseFilename=Batuss-Setup
SetupIconFile=..\assets\Batuss.ico
WizardStyle=modern
Compression=lzma2
SolidCompression=yes
RestartApplications=no
UsePreviousTasks=no
CloseApplications=no

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"
Name: "french"; MessagesFile: "compiler:Languages\French.isl"

[CustomMessages]
english.Startup=Start Batuss when I sign in
french.Startup=Démarrer Batuss à l’ouverture de session
english.Updates=Check GitHub for updates automatically (at most once a day)
french.Updates=Rechercher les mises à jour sur GitHub (une fois par jour au maximum)
english.CloseError=Quit Batuss and try again.
french.CloseError=Quittez Batuss et réessayez.
english.RemoveData=Remove stable Batuss settings and imported icon copies?
french.RemoveData=Supprimer les préférences et copies des icônes de Batuss stable ?

[Tasks]
Name: "startup"; Description: "{cm:Startup}"; Check: FirstInstall
Name: "updates"; Description: "{cm:Updates}"; Check: FirstInstall

[Files]
Source: "..\target\release\Batuss.exe"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{userprograms}\Batuss"; Filename: "{app}\Batuss.exe"

[Registry]
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "Batuss"; ValueData: """{app}\Batuss.exe"" --startup"; Tasks: startup; Check: FirstInstall; Flags: uninsdeletevalue
Root: HKCU; Subkey: "Software\Batuss"; ValueType: dword; ValueName: "NoAutoUpdates"; ValueData: "1"; Tasks: not updates; Check: FirstInstall; Flags: uninsdeletevalue uninsdeletekeyifempty

[Run]
Filename: "{app}\Batuss.exe"; Description: "{cm:LaunchProgram,Batuss}"; Flags: postinstall nowait skipifsilent

[Code]
var
  IsNew: Boolean;
  RemoveData: Boolean;

function InitializeSetup(): Boolean;
begin
  IsNew := not RegKeyExists(HKCU, 'Software\Microsoft\Windows\CurrentVersion\Uninstall\Batuss_is1');
  Result := True;
end;

function FirstInstall(): Boolean;
begin
  Result := IsNew;
end;

function StopStable(): Boolean;
var
  I: Integer;
  Window: HWND;
begin
  Window := FindWindowByClassName('Batuss.Tray.1');
  if Window <> 0 then begin
    PostMessage(Window, $0010, 0, 0);
    for I := 1 to 50 do begin
      Sleep(100);
      if FindWindowByClassName('Batuss.Tray.1') = 0 then Break;
    end;
  end;
  Result := FindWindowByClassName('Batuss.Tray.1') = 0;
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  if not StopStable() then Result := CustomMessage('CloseError');
end;

function InitializeUninstall(): Boolean;
begin
  Result := StopStable();
  if not Result then begin
    SuppressibleMsgBox(CustomMessage('CloseError'), mbError, MB_OK, IDOK);
    exit;
  end;
  RemoveData := SuppressibleMsgBox(CustomMessage('RemoveData'), mbConfirmation,
    MB_YESNO or MB_DEFBUTTON2, IDNO) = IDYES;
end;

procedure CurUninstallStepChanged(Step: TUninstallStep);
var
  Dir: String;
  FileInfo: TFindRec;
  I: Integer;
  Numeric: Boolean;
begin
  if Step <> usPostUninstall then exit;
  RegDeleteValue(HKCU, 'Software\Microsoft\Windows\CurrentVersion\Run', 'Batuss');
  if not RemoveData then exit;
  Dir := ExpandConstant('{userappdata}\Batuss');
  DeleteFile(Dir + '\config.json');
  DeleteFile(Dir + '\config.tmp');
  if FindFirst(Dir + '\icons\*.png', FileInfo) then begin
    try
      repeat
        Numeric := Length(FileInfo.Name) > 4;
        for I := 1 to Length(FileInfo.Name) - 4 do
          if Pos(Copy(FileInfo.Name, I, 1), '0123456789') = 0 then Numeric := False;
        if Numeric then DeleteFile(Dir + '\icons\' + FileInfo.Name);
      until not FindNext(FileInfo);
    finally
      FindClose(FileInfo);
    end;
  end;
  RemoveDir(Dir + '\icons');
  RemoveDir(Dir);
end;
