# MSVC links the loader statically. Windows GNU builds import the x64 DLL
# produced by the locked webview2-com-sys dependency during this Cargo build.
param(
    [Parameter(Mandatory)][string]$Executable,
    [Parameter(Mandatory)][string]$Destination
)
$ErrorActionPreference = 'Stop'
$exe = Get-Item -LiteralPath $Executable
$name = 'WebView2Loader.dll'
if ([Text.Encoding]::ASCII.GetString([IO.File]::ReadAllBytes($exe.FullName)).IndexOf(
        "$name`0", [StringComparison]::OrdinalIgnoreCase) -lt 0) { return }
$build = Join-Path $exe.Directory.FullName 'build'
$loaders = @(Get-ChildItem -LiteralPath $build -Directory -Filter 'webview2-com-sys*' |
    Get-ChildItem -Recurse -File -Filter $name |
    Where-Object { $_.Directory.Name -eq 'x64' -and $_.Directory.Parent.Name -eq 'out' })
if (!$loaders.Count) { throw "Missing x64 $name in $build" }
$hashes = @($loaders | ForEach-Object { (Get-FileHash -LiteralPath $_.FullName).Hash } | Select-Object -Unique)
if ($hashes.Count -ne 1) { throw "Multiple versions of $name in $build. Rebuild in a clean target directory." }
$to = Join-Path $Destination $name
Copy-Item -LiteralPath $loaders[0].FullName -Destination $to -Force
if ((Get-FileHash -LiteralPath $to).Hash -ne $hashes[0]) { throw "Incomplete $name" }
