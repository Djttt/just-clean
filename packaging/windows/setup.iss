; SpacePilot AI — Inno Setup 6 脚本（Sprint 7 骨架，Windows 真机/CI 上执行）。
;
; 前置：
;   1. powershell ./scripts/build_windows.ps1
;      → apps/desktop/build/windows/x64/runner/Release/（exe + dlls，含 frb cdylib）
;   2. ISCC packaging\windows\setup.iss   （Inno Setup 6 编译器）
; 产物：dist\SpacePilotAI-<version>-win64-setup.exe
; 签名：CI 里在 ISCC 之前用 signtool 对 release 目录逐个签名，
;       再对安装包 signtool + timestamp（占位，真机流水线补）。

#define MyAppName "SpacePilot AI"
#define MyAppVersion "0.1.0"
#define MyAppPublisher "arkenage"
#define MyAppExeName "spacepilot_desktop.exe"

[Setup]
; AppId 固定 GUID（升级安装识别用），发布前用 GUID 生成器换成正式值。
AppId={{6E1A72C4-9B0D-4C1E-8F45-3A0D2E7B5C90}
AppName={#MyAppName}
AppVersion={#MyAppVersion}
AppPublisher={#MyAppPublisher}
DefaultDirName={autopf}\{#MyAppName}
DefaultGroupName={#MyAppName}
UninstallDisplayIcon={app}\{#MyAppExeName}
ArchitecturesInstallIn64BitMode=x64compatible
PrivilegesRequired=lowest
OutputDir=..\..\..\dist
OutputBaseFilename=SpacePilotAI-{#MyAppVersion}-win64-setup
Compression=lzma2
SolidCompression=yes
WizardStyle=modern

[Languages]
Name: "default"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"

[Files]
Source: "..\..\..\apps\desktop\build\windows\x64\runner\Release\*"; \
  DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs

[Icons]
Name: "{group}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"
Name: "{autodesktop}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"; Tasks: desktopicon

[Run]
Filename: "{app}\{#MyAppExeName}"; \
  Description: "{cm:LaunchProgram,{#MyAppName}}"; Flags: nowait postinstall skipifsilent
