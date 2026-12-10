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
                Write-Host "Latest release is still building $asset; checking recent releases..."
                $releases = Invoke-RestMethod -Uri "https://api.github.com/repos/$repo/releases?per_page=8" -Headers @{ 'User-Agent' = 'Cockpit-Installer' }
                $fallbackUrl = $null
                foreach ($rel in $releases) {
                    $hit = $rel.assets | Where-Object { $_.name -eq $asset -and $_.state -eq 'uploaded' } | Select-Object -First 1
                    if ($hit) {
                        $fallbackUrl = $hit.browser_download_url
                        Write-Host "Found $asset in $($rel.tag_name)..."
                        break
                    }
                }
                if (-not $fallbackUrl) {
                    throw "No matching asset in recent releases. Build Cockpit from source at https://github.com/$repo#build-from-source"
                }
                Invoke-WebRequest -Uri $fallbackUrl -UseBasicParsing -OutFile $archive
            }
            else {
                throw
            }
        }

        Expand-Archive -LiteralPath $archive -DestinationPath $package
        if (-not (Test-Path -LiteralPath (Join-Path $package 'orchestrator-ui.exe') -PathType Leaf)) {
            throw 'The release archive is missing orchestrator-ui.exe.'
        }
        $shim = Join-Path $package 'cockpit.cmd'
        Set-Content -LiteralPath $shim -Encoding Ascii -Value '@start "" "%~dp0orchestrator-ui.exe" %*'

        Get-Process -Name 'orchestrator-ui' -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
        Start-Sleep -Milliseconds 300

        if (Test-Path -LiteralPath $installDir) {
            Move-Item -LiteralPath $installDir -Destination $previous
        }
        Move-Item -LiteralPath $package -Destination $installDir

        $userPath = [Environment]::GetEnvironmentVariable('Path', 'User')
        if (-not $userPath) { $userPath = '' }
        $pathEntries = $userPath -split ';' | Where-Object { $_.Trim() -ne '' }
        if ($pathEntries -notcontains $installDir) {
            $newPath = if ($userPath.Trim().Length -gt 0) { "$userPath;$installDir" } else { $installDir }
            [Environment]::SetEnvironmentVariable('Path', $newPath, 'User')
        }

        $programs = [Environment]::GetFolderPath('Programs')
        New-Item -ItemType Directory -Force -Path $programs | Out-Null
        $shell = New-Object -ComObject WScript.Shell
        $shortcut = $shell.CreateShortcut((Join-Path $programs 'Cockpit.lnk'))
        $shortcut.TargetPath = Join-Path $installDir 'orchestrator-ui.exe'
        $shortcut.WorkingDirectory = $installDir
        $shortcut.Save()

        Write-Host "Installed Cockpit at $installDir and added it to your user PATH."
        Write-Host 'Open Cockpit from the Start menu or run `cockpit` in a new terminal.'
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
