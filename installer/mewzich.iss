; MewZich Windows installer (Inno Setup 6.5+).
; Built by scripts/package.ps1, which passes:
;   /DAppVersion=<workspace version>  /DSourceDir=<folder with both executables>
; Installs per user (no UAC prompt). User data under %LOCALAPPDATA%\MewZich
; (settings, plugins, cache) is never touched by install or uninstall.

#ifndef AppVersion
  #error AppVersion must be defined
#endif
#ifndef SourceDir
  #error SourceDir must be defined
#endif

#define AppName "MewZich"
#define AppExe "mewzich.exe"
#define CodecHostExe "mewzich-codec-host.exe"

[Setup]
; Never change AppId: upgrades and uninstall entries are keyed on it.
AppId={{2CE54822-436D-4360-956F-7ED09CEA26F9}
AppName={#AppName}
AppVersion={#AppVersion}
AppVerName={#AppName} {#AppVersion}
AppPublisher=MewZich
AppPublisherURL=https://github.com/adoin/MewZich
AppSupportURL=https://github.com/adoin/MewZich/issues
VersionInfoVersion={#AppVersion}
DefaultDirName={localappdata}\Programs\{#AppName}
DefaultGroupName={#AppName}
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.17763
SetupIconFile=..\crates\mewzich-desktop\assets\mewzich.ico
UninstallDisplayIcon={app}\{#AppExe}
UninstallDisplayName={#AppName}
WizardStyle=modern
Compression=lzma2/max
SolidCompression=yes
; The player keeps a tray icon; let Restart Manager close it before replacing files.
CloseApplications=force
CloseApplicationsFilter={#AppExe},{#CodecHostExe}
RestartApplications=no

[Languages]
Name: "chinesesimplified"; MessagesFile: "languages\ChineseSimplified.isl"
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"

[Files]
; The player launches the codec host from its own directory; keep them together.
Source: "{#SourceDir}\{#AppExe}"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#SourceDir}\{#CodecHostExe}"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\{#AppName}"; Filename: "{app}\{#AppExe}"
Name: "{autodesktop}\{#AppName}"; Filename: "{app}\{#AppExe}"; Tasks: desktopicon

[Run]
Filename: "{app}\{#AppExe}"; Description: "{cm:LaunchProgram,{#AppName}}"; Flags: nowait postinstall skipifsilent
