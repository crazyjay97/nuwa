# Install Nuwa, its adapters and the optional private Zig distribution.
[CmdletBinding()]
param([switch]$NoPath)

$ErrorActionPreference = 'Stop'
$nuwaRoot = if ($env:NUWA_HOME) { $env:NUWA_HOME } else { Join-Path $HOME '.nuwa' }
if ($nuwaRoot -notmatch '^[A-Za-z]:[\\/]') { throw 'NUWA_HOME must be a local absolute path.' }
$bin = [IO.Path]::GetFullPath((Join-Path $nuwaRoot 'bin'))
$source = $PSScriptRoot
if (!(Test-Path -LiteralPath (Join-Path $source 'nuwa.exe') -PathType Leaf)) {
    $source = Join-Path $PSScriptRoot 'target\release'
}
if (!(Test-Path -LiteralPath (Join-Path $source 'nuwa.exe') -PathType Leaf)) {
    throw 'Missing nuwa.exe. Extract the release ZIP or run cargo build --workspace --release --locked --bins.'
}
[IO.Directory]::CreateDirectory($bin) | Out-Null
$zig = Join-Path $source 'zig'
if (Test-Path -LiteralPath (Join-Path $zig 'zig.exe') -PathType Leaf) {
    if (!(Test-Path -LiteralPath (Join-Path $zig 'lib\std\std.zig') -PathType Leaf)) {
        throw 'Incomplete Zig distribution. Extract the full release ZIP.'
    }
    $zigDest = Join-Path $bin 'zig'
    if ([IO.Path]::GetFullPath($zig) -ne $zigDest) {
        [IO.Directory]::CreateDirectory($zigDest) | Out-Null
        foreach ($entry in Get-ChildItem -LiteralPath $zig -Force) {
            Copy-Item -LiteralPath $entry.FullName -Destination $zigDest -Recurse -Force
        }
    }
}
foreach ($item in Get-ChildItem -LiteralPath $source -File) {
    if ($item.Name -notmatch '^nuwa(-[a-z][a-z0-9-]*)?\.exe$') { continue }
    $dest = Join-Path $bin $item.Name
    if ($item.FullName -ne $dest) {
        Copy-Item -LiteralPath $item.FullName -Destination $dest -Force
    }
}

if (!$NoPath) {
    # Preserve raw entries such as %USERPROFILE% and the existing registry type.
    $key = [Microsoft.Win32.Registry]::CurrentUser.CreateSubKey('Environment')
    try {
        $raw = $key.GetValue('Path','',[Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames)
        if (($raw -split ';') -notcontains $bin) {
            $kind = if ($key.GetValueNames() -contains 'Path') { $key.GetValueKind('Path') } else { [Microsoft.Win32.RegistryValueKind]::ExpandString }
            $key.SetValue('Path', ("$bin;" + $raw).TrimEnd(';'), $kind)
        }
    } finally { $key.Dispose() }
    if (($env:Path -split ';') -notcontains $bin) { $env:Path = "$bin;$env:Path" }
}
Write-Host "Installed Nuwa in $bin"
& (Join-Path $bin 'nuwa.exe') help
if ($LASTEXITCODE) { throw 'Nuwa could not start.' }
