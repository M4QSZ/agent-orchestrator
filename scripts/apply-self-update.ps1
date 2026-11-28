param(
    [switch]$LaunchAfterBuild = $true,
    [switch]$SkipTests = $false,
    [switch]$SyncGlobalMcp = $true,
    [string]$RepoRoot = (Split-Path -Parent $PSScriptRoot)
)

$ErrorActionPreference = 'Continue'
$logDir = Join-Path $env:LOCALAPPDATA "agent-orchestrator"
New-Item -ItemType Directory -Force -Path $logDir | Out-Null
$logPath = Join-Path $logDir "self-update.log"

function Stop-RepoOrchestratorUi {
    param([string]$Root)
    $normRoot = [System.IO.Path]::GetFullPath($Root).TrimEnd('\').ToLowerInvariant()
    Get-Process -Name "orchestrator-ui*" -ErrorAction SilentlyContinue | ForEach-Object {
        try {
            $p = $_.Path
            if ($p -and $p.ToLowerInvariant().StartsWith($normRoot)) {
                Stop-Process -Id $_.Id -Force -ErrorAction SilentlyContinue
            }
        } catch {}
    }
}

"=== Cockpit Self-Update started $(Get-Date -Format o) ===" | Out-File -FilePath $logPath -Encoding utf8
Set-Location $RepoRoot

# Avoid hanging or failing builds if sccache daemon is stuck/unreachable.
if ($env:RUSTC_WRAPPER) {
    $env:RUSTC_WRAPPER = ""
    $env:CARGO_BUILD_RUSTC_WRAPPER = ""
}

Start-Sleep -Milliseconds 600

$freeRamGb = 4.0
try {
    $osInfo = Get-CimInstance Win32_OperatingSystem -ErrorAction Stop
    $freeRamGb = [math]::Round($osInfo.FreePhysicalMemory / 1MB, 1)
} catch {}
$cargoJobs = if ($freeRamGb -ge 6.0) {
    [Math]::Min(4, [Math]::Max(2, [Environment]::ProcessorCount - 2))
} else {
    2
}

if (-not $SkipTests) {
    "Running cargo test (-j $cargoJobs, --test-threads=2)..." | Add-Content -Path $logPath
    $testOut = cargo test -p orchestrator-core -p orchestrator-runtime --lib -j $cargoJobs -- --test-threads=2 2>&1
    $testExit = $LASTEXITCODE
    $testOut | Add-Content -Path $logPath
    "TEST_EXIT=$testExit" | Add-Content -Path $logPath
    if ($testExit -ne 0) {
        "ABORTED: tests failed." | Add-Content -Path $logPath
        exit $testExit
    }
} else {
    "Skipping cargo test (-SkipTests passed; already verified)." | Add-Content -Path $logPath
}

# Zero-downtime Windows trick: rename the running `.exe` BEFORE compiling so Cargo can link
# the brand-new `target\release\orchestrator-ui.exe` while Cockpit stays open, then swap in <1s.
$exePath = Join-Path $RepoRoot "target\release\orchestrator-ui.exe"
$oldExePath = Join-Path $RepoRoot "target\release\orchestrator-ui.old.exe"
$renamedOld = $false
if (Test-Path $oldExePath) {
    Remove-Item -Force -ErrorAction SilentlyContinue $oldExePath
}
if (Test-Path $exePath) {
    try {
        Move-Item -Force -Path $exePath -Destination $oldExePath -ErrorAction Stop
        $renamedOld = $true
        "Moved running exe to orchestrator-ui.old.exe for zero-downtime build." | Add-Content -Path $logPath
    } catch {
        "Could not rename running exe ($($_.Exception.Message)); falling back to stop-before-build (scoped to $RepoRoot)." | Add-Content -Path $logPath
        Stop-RepoOrchestratorUi -Root $RepoRoot
        Start-Sleep -Milliseconds 600
    }
}

"Building release binary (-j $cargoJobs, free RAM ${freeRamGb}GB)..." | Add-Content -Path $logPath
if (-not $env:CARGO_PROFILE_RELEASE_LTO) { $env:CARGO_PROFILE_RELEASE_LTO = "false" }
if (-not $env:CARGO_PROFILE_RELEASE_CODEGEN_UNITS) { $env:CARGO_PROFILE_RELEASE_CODEGEN_UNITS = "16" }
$buildOut = cargo build -p orchestrator-ui --release -j $cargoJobs 2>&1
$buildExit = $LASTEXITCODE
$buildOut | Add-Content -Path $logPath
"BUILD_EXIT=$buildExit" | Add-Content -Path $logPath
if ($buildExit -ne 0) {
    if ($renamedOld -and (Test-Path $oldExePath) -and -not (Test-Path $exePath)) {
        Move-Item -Force -Path $oldExePath -Destination $exePath -ErrorAction SilentlyContinue
    }
    "ABORTED: release build failed." | Add-Content -Path $logPath
    exit $buildExit
}

$exe = (Resolve-Path $exePath).Path

# Deploy a dedicated stable MCP binary outside `target\release\` so parallel AI sessions
# never hit "The system cannot find the file specified" while `cargo build --release` runs.
$mcpBinDir = Join-Path $logDir "bin"
New-Item -ItemType Directory -Force -Path $mcpBinDir | Out-Null
$stableMcpExe = Join-Path $mcpBinDir "cockpit-mcp.exe"
$stagingMcpExe = Join-Path $mcpBinDir ("cockpit-mcp.staging." + $PID + ".exe")
try {
    Copy-Item -Force -Path $exe -Destination $stagingMcpExe -ErrorAction Stop
    Get-ChildItem (Join-Path $mcpBinDir "cockpit-mcp.old.*.exe") -ErrorAction SilentlyContinue | Remove-Item -Force -ErrorAction SilentlyContinue
    $oldMcpBackup = $null
    if (Test-Path $stableMcpExe) {
        $oldMcpBackup = Join-Path $mcpBinDir ("cockpit-mcp.old." + (Get-Date -Format "yyyyMMddHHmmss") + ".exe")
        Move-Item -Force -Path $stableMcpExe -Destination $oldMcpBackup -ErrorAction Stop
    }
    try {
        Move-Item -Force -Path $stagingMcpExe -Destination $stableMcpExe -ErrorAction Stop
    } catch {
        if ($oldMcpBackup -and (Test-Path $oldMcpBackup) -and -not (Test-Path $stableMcpExe)) {
            Move-Item -Force -Path $oldMcpBackup -Destination $stableMcpExe -ErrorAction SilentlyContinue
        }
        throw
    }
    if ($oldMcpBackup) {
        Remove-Item -Force -ErrorAction SilentlyContinue $oldMcpBackup
    }
    "Deployed stable MCP binary -> $stableMcpExe" | Add-Content -Path $logPath
} catch {
    "Stable MCP deploy fallback to release exe ($($_.Exception.Message))" | Add-Content -Path $logPath
    Remove-Item -Force -ErrorAction SilentlyContinue $stagingMcpExe
    $stableMcpExe = $exe
}

"Stopping old orchestrator-ui* scoped to $RepoRoot (keeping cockpit-mcp alive)..." | Add-Content -Path $logPath
Stop-RepoOrchestratorUi -Root $RepoRoot
Start-Sleep -Milliseconds 800
Get-ChildItem (Join-Path $RepoRoot "target\release\orchestrator-ui.old*.exe") -ErrorAction SilentlyContinue | Remove-Item -Force -ErrorAction SilentlyContinue
if ($SyncGlobalMcp) {
$agyExe = Join-Path $env:LOCALAPPDATA "agy\bin\agy.exe"
if (-not (Test-Path $agyExe)) {
    $cmdAgy = Get-Command agy.exe -ErrorAction SilentlyContinue
    if ($cmdAgy) { $agyExe = $cmdAgy.Source }
}
if ($agyExe -and (Test-Path $agyExe)) {
    try {
        $psi = New-Object System.Diagnostics.ProcessStartInfo
        $psi.FileName = $agyExe
        $psi.Arguments = "mcp add --type stdio cockpit `"$stableMcpExe`" --mcp-bridge --pc-control"
        $psi.UseShellExecute = $false
        $psi.CreateNoWindow = $true
        $psi.RedirectStandardOutput = $true
        $psi.RedirectStandardError = $true
        $pAgy = [System.Diagnostics.Process]::Start($psi)
        $outAgy = $pAgy.StandardOutput.ReadToEnd()
        $errAgy = $pAgy.StandardError.ReadToEnd()
        $pAgy.WaitForExit(15000) | Out-Null
        if ($outAgy) { $outAgy.Trim() | Add-Content -Path $logPath }
        if ($errAgy) { $errAgy.Trim() | Add-Content -Path $logPath }
    } catch {
        "agy mcp add failed: $($_.Exception.Message)" | Add-Content -Path $logPath
    }
}
} else {
    "Skipped global agy mcp add in Beta (pass -SyncGlobalMcp to override)." | Add-Content -Path $logPath
}

# Refresh Windows shell icon cache so the taskbar never falls back to a white-paper icon after exe swap.
try {
    Add-Type -Namespace Win32 -Name ShellIcon -MemberDefinition '[DllImport("shell32.dll")] public static extern void SHChangeNotify(int wEventId, uint uFlags, IntPtr dwItem1, IntPtr dwItem2);' -ErrorAction SilentlyContinue
    [Win32.ShellIcon]::SHChangeNotify(0x08000000, 0, [IntPtr]::Zero, [IntPtr]::Zero)
} catch {}

if ($LaunchAfterBuild) {
    "Launching updated Cockpit GUI..." | Add-Content -Path $logPath
    Start-Process -FilePath $exe -WorkingDirectory $RepoRoot
}

"=== Cockpit Self-Update completed $(Get-Date -Format o) ===" | Add-Content -Path $logPath
exit 0
