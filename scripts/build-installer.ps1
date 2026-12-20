<#
.SYNOPSIS
  Zero-config Windows installer & packager for Cockpit (agent-orchestrator).
  - Builds release binary (pass -EnableIrohP2P to embed 4G/5G iroh QUIC P2P)
  - Installs to %LOCALAPPDATA%\Cockpit\ (or builds dist\Cockpit-Setup.exe if Inno Setup iscc.exe is found)
  - Creates Desktop + Start Menu shortcuts
  - Adds Windows Firewall rules for TCP 47823 (Remote API) & UDP 47824 (Wi-Fi Auto-Discovery)
#>
param(
    [switch]$EnableIrohP2P,
    [switch]$InstallLocally = $true,
    [switch]$LaunchAfter
)

$ErrorActionPreference = 'Stop'
$RepoRoot = Split-Path -Parent $PSScriptRoot
Set-Location $RepoRoot

Write-Host "==> 1. Building Cockpit release binary..." -ForegroundColor Cyan
$cargoArgs = @("build", "-p", "orchestrator-ui", "--release")
if ($EnableIrohP2P) {
    $cargoArgs += @("--features", "orchestrator-runtime/p2p-iroh")
}
& cargo @cargoArgs
if ($LASTEXITCODE -ne 0) { throw "cargo build failed ($LASTEXITCODE)" }

$exeSrc = Join-Path $RepoRoot "target\release\orchestrator-ui.exe"
if (-not (Test-Path $exeSrc)) { throw "Missing $exeSrc" }

$distDir = Join-Path $RepoRoot "dist\Cockpit-Windows"
New-Item -ItemType Directory -Force -Path $distDir | Out-Null
Copy-Item -Force $exeSrc (Join-Path $distDir "Cockpit.exe")
& (Join-Path $PSScriptRoot 'copy-webview-loader.ps1') -Executable $exeSrc -Destination $distDir

# Stage portable install folder
if ($InstallLocally) {
    $installDir = Join-Path $env:LOCALAPPDATA "Cockpit"
    New-Item -ItemType Directory -Force -Path $installDir | Out-Null
    Get-Process orchestrator-ui, Cockpit -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
    Start-Sleep -Milliseconds 400
    Copy-Item -Force $exeSrc (Join-Path $installDir "Cockpit.exe")
    & (Join-Path $PSScriptRoot 'copy-webview-loader.ps1') -Executable $exeSrc -Destination $installDir

    Write-Host "==> 2. Creating Desktop & Start Menu shortcuts..." -ForegroundColor Cyan
    $wsh = New-Object -ComObject WScript.Shell
    foreach ($lnkDir in @(
        [Environment]::GetFolderPath("Desktop"),
        (Join-Path $env:APPDATA "Microsoft\Windows\Start Menu\Programs")
    )) {
        $lnk = $wsh.CreateShortcut((Join-Path $lnkDir "Cockpit.lnk"))
        $lnk.TargetPath = Join-Path $installDir "Cockpit.exe"
        $lnk.WorkingDirectory = $RepoRoot
        $lnk.Description = "Cockpit — Multi-Agent AI Orchestrator"
        $lnk.Save()
    }

    Write-Host "==> 3. Configuring Windows Firewall (LAN 47823 + UDP Discovery 47824)..." -ForegroundColor Cyan
    try {
        netsh advfirewall firewall show rule name="Cockpit Remote LAN" *> $null
        if ($LASTEXITCODE -ne 0) {
            netsh advfirewall firewall add rule name="Cockpit Remote LAN" dir=in action=allow protocol=TCP localport=47823 profile=private *> $null
            netsh advfirewall firewall add rule name="Cockpit Remote Discovery" dir=in action=allow protocol=UDP localport=47824 profile=private *> $null
        }
    } catch {
        Write-Warning "Firewall rule skipped (run elevated once if LAN devices cannot reach port 47823)."
    }

    Write-Host "==> Installed to $installDir\Cockpit.exe" -ForegroundColor Green
    if ($LaunchAfter) {
        Start-Process -FilePath (Join-Path $installDir "Cockpit.exe") -WorkingDirectory $RepoRoot
    }
}

$iscc = Get-Command iscc.exe -ErrorAction SilentlyContinue
if ($iscc) {
    Write-Host "==> Inno Setup detected: building Cockpit-Setup.exe..." -ForegroundColor Cyan
    $issPath = Join-Path $distDir "cockpit.iss"
    @"
[Setup]
AppName=Cockpit
AppVersion=0.2.139
DefaultDirName={localappdata}\Cockpit
DefaultGroupName=Cockpit
OutputDir=$RepoRoot\dist
OutputBaseFilename=Cockpit-Setup
Compression=lzma2
SolidCompression=yes
PrivilegesRequired=lowest

[Files]
Source: "$distDir\Cockpit.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "$distDir\WebView2Loader.dll"; DestDir: "{app}"; Flags: ignoreversion skipifsourcedoesntexist

[Icons]
Name: "{group}\Cockpit"; Filename: "{app}\Cockpit.exe"
Name: "{autodesktop}\Cockpit"; Filename: "{app}\Cockpit.exe"

[Run]
Filename: "{app}\Cockpit.exe"; Description: "Abrir Cockpit"; Flags: nowait postinstall skipifsilent
"@ | Set-Content -Encoding UTF8 $issPath
    & $iscc.Source $issPath
} else {
    Write-Host "==> Portable bundle ready at $distDir\Cockpit.exe (install Inno Setup for single-file Cockpit-Setup.exe)." -ForegroundColor Yellow
}
