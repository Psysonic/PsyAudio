; PsyAudio for Windows: Inno Setup installer, per user (no administrator rights).
;
;   ISCC.exe /DAppVersion=1.2.0 /DSourceDir=<folder> [/DOutputDir=<folder>] [/DSign] psyaudio.iss
;
; SourceDir holds PsyAudio.exe and the folder ffmpeg (ffmpeg.exe, ffprobe.exe, licenses), as
; .github/workflows/packages.yml puts them together. Without /DSign the CI builds it unsigned;
; with /DSign (on the PC, see the signing guide) the program, the setup and the uninstaller are
; signed with the "certum" SignTool given on the command line.
;
; The in-app updater starts this setup silently with /UPDATE after closing PsyAudio; the setup
; then starts PsyAudio again.

#ifndef AppVersion
  #define AppVersion "0.0.0"
#endif
#ifndef SourceDir
  #define SourceDir "..\target\release\setup"
#endif
#ifndef OutputDir
  #define OutputDir "..\target\release\inno"
#endif

; AppName and AppIdGuid are set from outside only for a test install beside the real one
#ifndef AppName
  #define AppName "PsyAudio"
#endif
#define AppExe "PsyAudio.exe"
; never change: Inno recognises an earlier installation by it and updates it in place
#ifndef AppIdGuid
  #define AppIdGuid "{{3C7E2A91-5B4D-4F86-9E1A-7D2C8B6F0A53}"
#endif
; the uninstall entry of the NSIS installer that PsyAudio 1.0 came with
#define NsisUninstallKey "Software\Microsoft\Windows\CurrentVersion\Uninstall\" + AppName

[Setup]
AppId={#AppIdGuid}
AppName={#AppName}
AppVersion={#AppVersion}
AppVerName={#AppName} {#AppVersion}
AppPublisher=Psychotoxical
AppPublisherURL=https://github.com/Psysonic/PsyAudio
VersionInfoVersion={#Copy(AppVersion, 1, Pos("-", AppVersion + "-") - 1)}
; the folder PsyAudio 1.0 was installed to: the Explorer menu entries keep pointing to the program
DefaultDirName={localappdata}\{#AppName}
DisableDirPage=auto
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
; Inno Setup 6.4 turns on Windows' RedirectionGuard for the setup, and PsyAudio started by it (after
; installing, after an in-app update) inherits it: a music folder that is a junction then fails
; with os error 448. The setup runs without elevation, so the guard protects nothing here.
#if Ver >= EncodeVer(6, 4, 0)
RedirectionGuard=no
#endif
; held while the setup runs: PsyAudio started meanwhile (from the Explorer, the Start menu) quits
; at once instead of loading half-copied files (crates/core/src/setup_guard.rs)
SetupMutex=PsyAudioSetupRunning,Global\PsyAudioSetupRunning
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
LicenseFile=..\LICENSE
SetupIconFile=..\src-tauri\icons\icon.ico
UninstallDisplayIcon={app}\{#AppExe}
UninstallDisplayName={#AppName}
WizardStyle=modern
ShowLanguageDialog=no
LanguageDetectionMethod=uilanguage
CloseApplications=yes
RestartApplications=no
Compression=lzma2/ultra64
SolidCompression=yes
OutputDir={#OutputDir}
OutputBaseFilename=PsyAudio-Setup-{#AppVersion}
#ifdef Sign
SignTool=certum
SignedUninstaller=yes
#endif

[Languages]
Name: "en"; MessagesFile: "compiler:Default.isl"
Name: "de"; MessagesFile: "compiler:Languages\German.isl"
Name: "es"; MessagesFile: "compiler:Languages\Spanish.isl"
Name: "fr"; MessagesFile: "compiler:Languages\French.isl"
Name: "nb"; MessagesFile: "compiler:Languages\Norwegian.isl"
Name: "nl"; MessagesFile: "compiler:Languages\Dutch.isl"
Name: "ru"; MessagesFile: "compiler:Languages\Russian.isl"
Name: "ja"; MessagesFile: "compiler:Languages\Japanese.isl"
Name: "hu"; MessagesFile: "compiler:Languages\Hungarian.isl"
Name: "pl"; MessagesFile: "compiler:Languages\Polish.isl"
Name: "bg"; MessagesFile: "compiler:Languages\Bulgarian.isl"
Name: "it"; MessagesFile: "compiler:Languages\Italian.isl"
Name: "uk"; MessagesFile: "compiler:Languages\Ukrainian.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
#ifdef Sign
Source: "{#SourceDir}\{#AppExe}"; DestDir: "{app}"; Flags: ignoreversion sign
; FFmpeg and the encoder programs (mac, mpcenc, sox) are signed as well
Source: "{#SourceDir}\ffmpeg\*.exe"; DestDir: "{app}\ffmpeg"; Flags: ignoreversion sign
Source: "{#SourceDir}\*"; Excludes: "\{#AppExe},\ffmpeg\*.exe"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs
#else
Source: "{#SourceDir}\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs
#endif

[Icons]
Name: "{autoprograms}\{#AppName}"; Filename: "{app}\{#AppExe}"; AppUserModelID: "app.psyaudio"
Name: "{autodesktop}\{#AppName}"; Filename: "{app}\{#AppExe}"; Tasks: desktopicon; AppUserModelID: "app.psyaudio"

[Run]
; --after-setup: all files are in place, so PsyAudio starts although the setup still holds its mutex
Filename: "{app}\{#AppExe}"; Parameters: "--after-setup"; Description: "{cm:LaunchProgram,{#AppName}}"; Flags: nowait postinstall skipifsilent
; an in-app update closed PsyAudio and runs this setup silently: start it again afterwards
Filename: "{app}\{#AppExe}"; Parameters: "--after-setup"; Flags: nowait postinstall; Check: StartedByUpdater

[Code]
const
  WEBVIEW2 = '{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}';

{ The in-app updater adds /UPDATE; Inno itself ignores it. }
function StartedByUpdater(): Boolean;
var
  I: Integer;
begin
  Result := False;
  for I := 1 to ParamCount do
    if CompareText(ParamStr(I), '/UPDATE') = 0 then
      Result := True;
end;

function HasVersion(Root: Integer; Key: String): Boolean;
var
  V: String;
begin
  Result := RegQueryStringValue(Root, Key, 'pv', V) and (V <> '') and (V <> '0.0.0.0');
end;

{ PsyAudio needs the WebView2 runtime; Windows 10 and 11 normally have it already. }
function WebView2Installed(): Boolean;
begin
  Result := HasVersion(HKLM, 'SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\' + WEBVIEW2)
    or HasVersion(HKLM, 'SOFTWARE\Microsoft\EdgeUpdate\Clients\' + WEBVIEW2)
    or HasVersion(HKCU, 'SOFTWARE\Microsoft\EdgeUpdate\Clients\' + WEBVIEW2);
end;

procedure EnsureWebView2();
var
  Rc: Integer;
begin
  if WebView2Installed() then
    Exit;
  try
    DownloadTemporaryFile('https://go.microsoft.com/fwlink/p/?LinkId=2124703', 'MicrosoftEdgeWebview2Setup.exe', '', nil);
  except
    SuppressibleMsgBox('PsyAudio needs the Microsoft WebView2 runtime, which could not be downloaded. ' +
      'Please install it from microsoft.com if PsyAudio does not start.', mbInformation, MB_OK, IDOK);
    Exit;
  end;
  Exec(ExpandConstant('{tmp}\MicrosoftEdgeWebview2Setup.exe'), '/silent /install', '', SW_HIDE, ewWaitUntilTerminated, Rc);
end;

{ PsyAudio 1.0 came with an NSIS installer: it is removed quietly first (settings stay). An NSIS
  uninstaller copies itself away and returns at once; with _?= it runs in place and is waited for,
  and is deleted afterwards. }
procedure RemoveNsisInstall();
var
  Uninstaller, Dir: String;
  Rc: Integer;
begin
  if not RegQueryStringValue(HKCU, '{#NsisUninstallKey}', 'UninstallString', Uninstaller) then
    Exit;
  Uninstaller := RemoveQuotes(Uninstaller);
  if not FileExists(Uninstaller) then
    Exit;
  Dir := ExtractFileDir(Uninstaller);
  Exec(Uninstaller, '/S _?=' + Dir, '', SW_HIDE, ewWaitUntilTerminated, Rc);
  DeleteFile(Uninstaller);
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  RemoveNsisInstall();
  Result := '';
end;

procedure CurStepChanged(CurStep: TSetupStep);
begin
  if CurStep = ssPostInstall then
    EnsureWebView2();
end;
