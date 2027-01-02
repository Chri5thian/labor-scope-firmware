; Makes labor-scope-setup.exe, with Inno Setup: ISCC /DVersion=2.0.0 /DFiles=<folder> windows.iss
; It installs for the current user only, so it needs no administrator.
#ifndef Version
  #define Version "0.0.0"
#endif

[Setup]
AppId=labor-scope
AppName=Labor Scope
AppVersion={#Version}
AppPublisher=Christian van den Berg
AppPublisherURL=https://github.com/Chri5thian/labor-scope-firmware
; Only numbers, so without the end of 2.0.0-beta.1.
VersionInfoVersion={#Copy(Version, 1, Pos("-", Version + "-") - 1)}
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
DefaultDirName={autopf}\Labor Scope
DisableProgramGroupPage=yes
LicenseFile={#Files}\LICENSE
SetupIconFile=..\rust\labor-scope\icon.ico
UninstallDisplayIcon={app}\icon.ico
WizardStyle=modern dark
Compression=lzma2
SolidCompression=yes
ChangesEnvironment=yes
CloseApplications=yes
OutputDir=.
OutputBaseFilename=labor-scope-setup

[Tasks]
Name: desktop; Description: "Put an icon on the desktop"; Flags: unchecked
Name: plugin; Description: "Install ""Labor Scope In"" for music programs (a CLAP plugin)"
Name: path; Description: "Let ""labor-scope"" work in a terminal (adds the folder to PATH)"

[Files]
Source: "{#Files}\*"; DestDir: "{app}"; Excludes: "*.clap"; Flags: ignoreversion
Source: "{#Files}\Labor Scope In.clap"; DestDir: "{localappdata}\Programs\Common\CLAP"; Flags: ignoreversion; Tasks: plugin
Source: "..\rust\labor-scope\icon.ico"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\Labor Scope"; Filename: "{app}\labor-scope.exe"; IconFilename: "{app}\icon.ico"
Name: "{autoprograms}\Labor Scope (demo)"; Filename: "{app}\labor-scope.exe"; Parameters: "--demo"; IconFilename: "{app}\icon.ico"
Name: "{autodesktop}\Labor Scope"; Filename: "{app}\labor-scope.exe"; IconFilename: "{app}\icon.ico"; Tasks: desktop

[Run]
Filename: "{app}\labor-scope.exe"; Description: "Open Labor Scope"; Flags: nowait postinstall skipifsilent

[Code]
function UserPath: String;
begin
  if not RegQueryStringValue(HKCU, 'Environment', 'Path', Result) then
    Result := '';
end;

procedure CurStepChanged(Step: TSetupStep);
var
  Path: String;
begin
  if (Step <> ssPostInstall) or not WizardIsTaskSelected('path') then
    exit;
  Path := UserPath;
  if Pos(';' + Lowercase(ExpandConstant('{app}')) + ';', ';' + Lowercase(Path) + ';') > 0 then
    exit;
  if (Path <> '') and (Path[Length(Path)] <> ';') then
    Path := Path + ';';
  RegWriteExpandStringValue(HKCU, 'Environment', 'Path', Path + ExpandConstant('{app}'));
end;

procedure CurUninstallStepChanged(Step: TUninstallStep);
var
  Path: String;
  At: Integer;
begin
  if Step <> usPostUninstall then
    exit;
  Path := ';' + UserPath + ';';
  At := Pos(';' + Lowercase(ExpandConstant('{app}')) + ';', Lowercase(Path));
  if At = 0 then
    exit;
  Delete(Path, At, Length(ExpandConstant('{app}')) + 1);
  { Without the two that were put around it. }
  RegWriteExpandStringValue(HKCU, 'Environment', 'Path', Copy(Path, 2, Length(Path) - 2));
end;
