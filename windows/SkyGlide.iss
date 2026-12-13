#ifndef AppVersion
  #error Run windows\build-installer.ps1 to set AppVersion
#endif
[Setup]
AppId=com.zoranmod.skyglide
AppName=SkyGlide
AppVersion={#AppVersion}
AppPublisher=zoranmod
AppPublisherURL=https://github.com/zoranmod/Skyglide
DefaultDirName={localappdata}\Programs\SkyGlide
UninstallDisplayIcon={app}\SkyGlide.exe
DefaultGroupName=SkyGlide
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
DisableProgramGroupPage=yes
DisableDirPage=yes
DisableWelcomePage=no
WizardStyle=modern
SetupIconFile=..\assets\SkyGlide.ico
OutputDir=..\target
OutputBaseFilename=SkyGlide-Setup
Compression=lzma2
SolidCompression=yes
CloseApplications=no
RestartApplications=no

[Files]
Source: "..\target\release\skyglide.exe"; DestDir: "{app}"; DestName: "SkyGlide.exe"
Source: "..\LICENSE"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\README.md"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{userprograms}\SkyGlide"; Filename: "{app}\SkyGlide.exe"; WorkingDir: "{app}"

[Run]
Filename: "{app}\SkyGlide.exe"; Description: "Open SkyGlide"; Flags: postinstall nowait skipifsilent

[Code]
function ReadyToInstall(): Boolean;
begin
  Result := FindWindowByClassName('SkyGlide.Panel') = 0;
  if not Result then
    MsgBox('Quit SkyGlide from the system tray and try again.', mbInformation, MB_OK);
end;

function InitializeSetup(): Boolean;
begin
  Result := ReadyToInstall();
end;

function InitializeUninstall(): Boolean;
begin
  Result := ReadyToInstall();
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  Entry, Expected, Key: String;
begin
  if CurUninstallStep = usUninstall then begin
    Key := 'Software\Microsoft\Windows\CurrentVersion\Run';
    Expected := '"' + ExpandConstant('{app}\SkyGlide.exe') + '" --login';
    if RegQueryStringValue(HKCU, Key, 'SkyGlide', Entry) and (CompareText(Entry, Expected) = 0) then
      RegDeleteValue(HKCU, Key, 'SkyGlide');
  end;
end;
