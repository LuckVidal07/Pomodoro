; Instalador do Windows (Inno Setup). Só para o usuário atual, sem administrador.
#define Name "Pomodoro"

[Setup]
AppId={{6E0C5B0E-7A55-4B0B-9C39-6B8A6E1D2F47}
AppName={#Name}
AppVersion={#Version}
AppPublisher=Lucas Renan Cardoso Vidal
AppPublisherURL=https://github.com/LuckVidal07/Pomodoro
DefaultDirName={localappdata}\Programs\{#Name}
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.17763
LicenseFile=..\..\LICENSE
SetupIconFile=pomodoro.ico
UninstallDisplayIcon={app}\pomodoro.exe
OutputDir=..\..\saida
OutputBaseFilename=Pomodoro-{#Version}-windows-x64-instalador
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
CloseApplications=no

[Languages]
Name: "en"; MessagesFile: "compiler:Default.isl"
Name: "pt"; MessagesFile: "compiler:Languages\BrazilianPortuguese.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; Flags: unchecked

[Files]
Source: "..\..\target\release\pomodoro.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\LICENSE"; DestDir: "{app}"; DestName: "LICENSE.txt"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\{#Name}"; Filename: "{app}\pomodoro.exe"
Name: "{autodesktop}\{#Name}"; Filename: "{app}\pomodoro.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\pomodoro.exe"; Description: "{cm:LaunchProgram,{#Name}}"; Flags: nowait postinstall skipifsilent

[Registry]
; O app cria estas chaves; aqui só são apagadas ao desinstalar.
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: none; ValueName: "{#Name}"; Flags: uninsdeletevalue
Root: HKCU; Subkey: "Software\Classes\AppUserModelId\LucasVidal.Pomodoro"; ValueType: none; Flags: uninsdeletekey

[Code]
const
  WM_CLOSE = $0010;

function IsWindow(Wnd: HWND): Boolean;
  external 'IsWindow@user32.dll stdcall';

{ Pede ao app aberto que saia, o que guarda o foco em andamento, e espera. }
procedure CloseApp;
var
  Wnd: HWND;
  I: Integer;
begin
  Wnd := FindWindowByClassName('PomodoroTray');
  if Wnd = 0 then
    Exit;
  PostMessage(Wnd, WM_CLOSE, 0, 0);
  for I := 1 to 50 do
  begin
    if not IsWindow(Wnd) then
      Break;
    Sleep(100);
  end;
  Sleep(1500);
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  CloseApp;
  Result := '';
end;

function InitializeUninstall: Boolean;
begin
  CloseApp;
  Result := True;
end;
