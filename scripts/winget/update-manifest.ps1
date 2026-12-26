param(
    [string]$Version = "0.2.182",
    [string]$Repo = "M4QSZ/agent-orchestrator"
)

$ErrorActionPreference = "Stop"
$tag = if ($Version.StartsWith("v")) { $Version } else { "v$Version" }
$ver = $tag.TrimStart("v")
$url = "https://github.com/$Repo/releases/download/$tag/Cockpit-windows-x86_64.zip"
$tmp = Join-Path ([System.IO.Path]::GetTempPath()) "Cockpit-$ver-x64.zip"

Write-Host "Downloading $url to compute SHA256..."
Invoke-WebRequest -Uri $url -UseBasicParsing -OutFile $tmp
$sha = (Get-FileHash -Algorithm SHA256 -LiteralPath $tmp).Hash.ToUpperInvariant()
Remove-Item -LiteralPath $tmp -Force -ErrorAction SilentlyContinue

$manifestPath = Join-Path $PSScriptRoot "M4QSZ.Cockpit.yaml"
$content = Get-Content -LiteralPath $manifestPath -Raw
$content = $content -replace 'PackageVersion: .*', "PackageVersion: $ver"
$content = $content -replace 'releases/tag/v[^\r\n]+', "releases/tag/$tag"
$content = $content -replace 'releases/download/v[^/]+/', "releases/download/$tag/"
$content = $content -replace 'InstallerSha256: .*', "InstallerSha256: $sha"
Set-Content -LiteralPath $manifestPath -Value $content -Encoding UTF8 -NoNewline

Write-Host "Updated $manifestPath for $tag (SHA256: $sha)"
Write-Host "Validate locally with: winget validate --manifest `"$manifestPath`""
Write-Host "Install locally with:  winget install --manifest `"$manifestPath`""
