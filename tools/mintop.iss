[Setup]
AppId=mintop
AppName=mintop
AppVersion={#Version}
ArchitecturesAllowed={#Arch}
ArchitecturesInstallIn64BitMode={#Arch}
DefaultDirName={localappdata}\Programs\mintop
DisableDirPage=yes
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
ChangesEnvironment=yes
UninstallDisplayIcon={app}\mintop.exe

[Files]
Source: "{#Source}\mintop.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Source}\THIRD-PARTY.txt"; DestDir: "{app}"; Flags: ignoreversion

[Code]
const
  StateKey = 'Software\mintop\Installer';

procedure CurStepChanged(Step: TSetupStep);
var
  Path, Dir: String;
begin
  if Step <> ssPostInstall then Exit;
  Dir := ExpandConstant('{app}');
  Path := '';
  if RegValueExists(HKCU, 'Environment', 'Path') and
     not RegQueryStringValue(HKCU, 'Environment', 'Path', Path) then
    RaiseException('Could not read the user PATH.');
  if Pos(';' + Lowercase(Dir) + ';', ';' + Lowercase(Path) + ';') <> 0 then Exit;
  if (Path <> '') and (Copy(Path, Length(Path), 1) <> ';') then Path := Path + ';';
  if not RegWriteExpandStringValue(HKCU, 'Environment', 'Path', Path + Dir) then
    RaiseException('Could not add mintop to the user PATH.');
  RegWriteStringValue(HKCU, StateKey, 'Added', Dir);
end;

procedure CurUninstallStepChanged(Step: TUninstallStep);
var
  Path, Dir: String;
  P: Integer;
begin
  if Step <> usUninstall then Exit;
  if not RegQueryStringValue(HKCU, StateKey, 'Added', Dir) then Exit;
  if RegQueryStringValue(HKCU, 'Environment', 'Path', Path) then begin
    Path := ';' + Path + ';';
    P := Pos(';' + Lowercase(Dir) + ';', Lowercase(Path));
    if P > 0 then begin
      Delete(Path, P, Length(Dir) + 1);
      Path := Copy(Path, 2, Length(Path) - 2);
      if Path = '' then RegDeleteValue(HKCU, 'Environment', 'Path')
      else RegWriteExpandStringValue(HKCU, 'Environment', 'Path', Path);
    end;
  end;
  RegDeleteValue(HKCU, StateKey, 'Added');
  RegDeleteKeyIfEmpty(HKCU, StateKey);
end;
