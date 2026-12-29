; The installer, for Inno Setup 6. Built by package.ps1, which passes Version and Files.

[Setup]
; Never change these three: updates find the installed Yadda by its id, and AI apps and "Start with
; Windows" have the path saved.
AppId={{A2E4E8A7-95E7-4424-A15F-74C962E71624}
DefaultDirName={localappdata}\Programs\Yadda
DisableDirPage=yes
AppName=Yadda
AppVersion={#Version}
AppVerName=Yadda {#Version}
AppPublisher=Yadda
VersionInfoVersion={#Version}
; For the current user, so without an administrator prompt.
PrivilegesRequired=lowest
MinVersion=10.0
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
; Asks the user to quit Yadda first. From main.rs. yadda-mcp.exe quits along with it.
AppMutex=yadda-single-instance
DisableProgramGroupPage=yes
WizardStyle=modern
SetupIconFile=..\branding\kit\icons\yadda.ico
UninstallDisplayIcon={app}\yadda.exe
Compression=lzma2/max
SolidCompression=yes
OutputBaseFilename=Yadda-Setup

[Files]
Source: "{#Files}\*"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{userprograms}\Yadda"; Filename: "{app}\yadda.exe"

[Run]
Filename: "{app}\yadda.exe"; Description: "{cm:LaunchProgram,Yadda}"; Flags: nowait postinstall skipifsilent

[Code]
const
  RunKey = 'Software\Microsoft\Windows\CurrentVersion\Run';

{ Removes "Start with Windows", unless it starts a portable Yadda somewhere else. }
procedure RemoveAutostart;
var
  Command: String;
begin
  if RegQueryStringValue(HKCU, RunKey, 'Yadda', Command)
    and (CompareText(RemoveQuotes(Command), ExpandConstant('{app}\yadda.exe')) = 0) then
    RegDeleteValue(HKCU, RunKey, 'Yadda');
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  Data: String;
begin
  if CurUninstallStep <> usPostUninstall then
    exit;
  RemoveAutostart;
  Data := ExpandConstant('{userappdata}\Yadda');
  if DirExists(Data) and not UninstallSilent then
    MsgBox('Your snippets and settings were kept in:' + #13#10 + Data, mbInformation, MB_OK);
end;
