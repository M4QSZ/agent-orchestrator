& {
    $ErrorActionPreference = 'Stop'
    $repo = if ($env:COCKPIT_REPO) { $env:COCKPIT_REPO } else { 'M4QSZ/agent-orchestrator' }
    $asset = 'Cockpit-windows-x86_64.zip'
    $url = "https://github.com/$repo/releases/latest/download/$asset"
    $installDir = Join-Path $env:LOCALAPPDATA 'Cockpit'
    $stage = Join-Path $env:LOCALAPPDATA ('.cockpit-install-' + [Guid]::NewGuid().ToString('N'))
    $archive = Join-Path $stage $asset
    $package = Join-Path $stage 'package'
    $previous = Join-Path $stage 'previous'
    $securityProtocol = [Net.ServicePointManager]::SecurityProtocol

    New-Item -ItemType Directory -Path $stage | Out-Null
    try {
        if ($PSVersionTable.PSVersion.Major -eq 5) {
            [Net.ServicePointManager]::SecurityProtocol = $securityProtocol -bor [Net.SecurityProtocolType]::Tls12
        }
        Write-Host "Downloading $asset from $repo..."
        try {
            Invoke-WebRequest -Uri $url -UseBasicParsing -OutFile $archive
        }
        catch {
            if ($_.Exception.Response -and [int]$_.Exception.Response.StatusCode -eq 404) {
                throw "No matching asset in the latest release. Build Cockpit from source at https://github.com/$repo#build-from-source"
            }
            throw
        }

        Expand-Archive -LiteralPath $archive -DestinationPath $package
        if (-not (Test-Path -LiteralPath (Join-Path $package 'orchestrator-ui.exe') -PathType Leaf)) {
            throw 'The release archive is missing orchestrator-ui.exe.'
        }
        $shim = Join-Path $package 'cockpit.cmd'
        Set-Content -LiteralPath $shim -Encoding Ascii -Value '@start "" "%~dp0orchestrator-ui.exe" %*'

        if (Test-Path -LiteralPath $installDir) {
            Move-Item -LiteralPath $installDir -Destination $previous
        }
        Move-Item -LiteralPath $package -Destination $installDir

        $programs = [Environment]::GetFolderPath('Programs')
        New-Item -ItemType Directory -Force -Path $programs | Out-Null
        $shell = New-Object -ComObject WScript.Shell
        $shortcut = $shell.CreateShortcut((Join-Path $programs 'Cockpit.lnk'))
        $shortcut.TargetPath = Join-Path $installDir 'orchestrator-ui.exe'
        $shortcut.WorkingDirectory = $installDir
        $shortcut.Save()

        Write-Host "Installed Cockpit at $installDir. Open Cockpit from the Start menu."
        Write-Host 'Launch from PowerShell with & "$env:LOCALAPPDATA\Cockpit\cockpit.cmd".'
        Write-Host "Add $installDir to your user PATH to run cockpit from any terminal."
    }
    finally {
        [Net.ServicePointManager]::SecurityProtocol = $securityProtocol
        $keepStage = $false
        if ((Test-Path -LiteralPath $previous) -and -not (Test-Path -LiteralPath $installDir)) {
            try {
                Move-Item -LiteralPath $previous -Destination $installDir
            }
            catch {
                $keepStage = $true
                Write-Warning "Previous installation is still at $previous."
            }
        }
        if (-not $keepStage) {
            Remove-Item -LiteralPath $stage -Recurse -Force
        }
    }
}
