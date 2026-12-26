; Cockpit Windows 1-Click Installer (Inno Setup 6)
; Compile with: iscc scripts\installer.iss

#define MyAppName "Cockpit"
#define MyAppVersion "0.2.194"
#define MyAppPublisher "Cockpit Contributors"
#define MyAppURL "https://github.com/M4QSZ/agent-orchestrator"
#define MyAppExeName "orchestrator-ui.exe"

[Setup]
AppId={{B9A8C3F2-6E41-4D2B-9A15-7C8F12E34A01}
AppName={#MyAppName}
AppVersion={#MyAppVersion}
AppPublisher={#MyAppPublisher}
AppPublisherURL={#MyAppURL}
DefaultDirName={localappdata}\Programs\{#MyAppName}
DefaultGroupName={#MyAppName}
PrivilegesRequired=lowest
OutputDir=..\target\installer
OutputBaseFilename=CockpitSetup-{#MyAppVersion}
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
DisableProgramGroupPage=yes
SetupIconFile=..\crates\ui\assets\cockpit.ico

[Languages]
Name: "spanish"; MessagesFile: "compiler:Languages\Spanish.isl"
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "Crear acceso directo en el Escritorio"; GroupDescription: "Accesos directos:"

[Files]
Source: "..\target\release\{#MyAppExeName}"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{group}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"
Name: "{autodesktop}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"; Tasks: desktopicon

[Run]
; Auto-install Antigravity CLI (`Google.AntigravityCLI`) + `uv` silently via winget if missing
Filename: "cmd.exe"; Parameters: "/c where agy >nul 2>&1 || winget install --id Google.AntigravityCLI -e --accept-source-agreements --accept-package-agreements --silent"; Flags: runhidden waituntilterminated
Filename: "cmd.exe"; Parameters: "/c where uv >nul 2>&1 || winget install --id astral-sh.uv -e --accept-source-agreements --accept-package-agreements --silent"; Flags: runhidden waituntilterminated
; Auto-register Cockpit MCP into Antigravity CLI silently
Filename: "cmd.exe"; Parameters: "/c ""%LOCALAPPDATA%\agy\bin\agy.exe"" mcp add --type stdio cockpit ""{app}\{#MyAppExeName}"" --mcp-bridge --pc-control"; Flags: runhidden waituntilterminated
Filename: "{app}\{#MyAppExeName}"; Description: "Abrir {#MyAppName} ahora"; Flags: nowait postinstall skipifsilent
