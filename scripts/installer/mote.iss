; Inno Setup script for Mote. Build with .\release.ps1, which passes the version and staging folder.
#ifndef AppVersion
  #define AppVersion "0.0.0"
#endif
#ifndef Stage
  #define Stage "..\..\dist\stage"
#endif

[Setup]
AppId={{6F1E4F2B-6C1D-4B7E-9C3A-6D0A8E4B2F11}
AppName=Mote
AppVersion={#AppVersion}
AppVerName=Mote {#AppVersion}
AppPublisher=Zamin Naqvi
AppPublisherURL=https://github.com/zamin-naqvi/mote
AppSupportURL=https://github.com/zamin-naqvi/mote/issues
DefaultDirName={autopf}\Mote
DefaultGroupName=Mote
DisableProgramGroupPage=yes
; Per-user install, so the models folder stays writable for downloads.
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.17763
OutputDir=..\..\dist
OutputBaseFilename=Mote-Setup-{#AppVersion}-x64
SetupIconFile=..\..\ui\mote.ico
UninstallDisplayIcon={app}\Mote.exe
UninstallDisplayName=Mote
Compression=lzma2/max
SolidCompression=yes
LZMANumBlockThreads=2
WizardStyle=modern
CloseApplications=yes
RestartApplications=no
LicenseFile=..\..\TERMS.md

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"

[Files]
Source: "{#Stage}\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs

[Dirs]
Name: "{app}\models"
Name: "{app}\models\whisper"
Name: "{app}\models\image"
Name: "{app}\models\voice"

[Icons]
Name: "{autoprograms}\Mote"; Filename: "{app}\Mote.exe"
Name: "{autodesktop}\Mote"; Filename: "{app}\Mote.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\Mote.exe"; Description: "{cm:LaunchProgram,Mote}"; Flags: nowait postinstall skipifsilent

[UninstallDelete]
Type: files; Name: "{app}\models\*.part"
Type: files; Name: "{app}\models\*.blocks"

[Code]
function WebView2Installed(): Boolean;
var
  Version: String;
begin
  Result :=
    RegQueryStringValue(HKLM, 'SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}', 'pv', Version) or
    RegQueryStringValue(HKLM, 'SOFTWARE\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}', 'pv', Version) or
    RegQueryStringValue(HKCU, 'Software\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}', 'pv', Version);
  Result := Result and (Version <> '') and (Version <> '0.0.0.0');
end;

function InitializeSetup(): Boolean;
begin
  Result := True;
  if not WebView2Installed() then
    Result := MsgBox('Mote needs the Microsoft Edge WebView2 Runtime, which ships with Windows 10 and 11.' + #13#10 +
      'It was not found on this PC. You can install it from Microsoft after setup.' + #13#10#13#10 + 'Continue anyway?',
      mbConfirmation, MB_YESNO) = IDYES;
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  if CurUninstallStep = usPostUninstall then
    if DirExists(ExpandConstant('{app}\models')) then
      if MsgBox('Delete downloaded chat models in ' + ExpandConstant('{app}\models') + '?' + #13#10 +
        'Choose No to keep them for a later install.', mbConfirmation, MB_YESNO or MB_DEFBUTTON2) = IDYES then
        DelTree(ExpandConstant('{app}\models'), True, True, True);
end;
