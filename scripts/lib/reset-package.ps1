#Requires -Version 7.2
# One clean start per binary packaging run. Never take a deletion path from
# an environment variable, an application profile, or the caller's directory.
[CmdletBinding(SupportsShouldProcess)]
param()
$ErrorActionPreference = 'Stop'
$root = (Resolve-Path -LiteralPath "$PSScriptRoot/../..").ProviderPath
$manifest = Join-Path $root 'Cargo.toml'
if (!(Select-String -LiteralPath $manifest -Pattern '^name = "leafnote-desktop"$' -CaseSensitive -Quiet)) {
    throw "Not the LeafNote source directory: $root"
}

function Assert-LeafNotePackageDirectory([string]$Path) {
    $info = Get-Item -LiteralPath $Path -Force
    if (!$info.PSIsContainer -or ($info.Attributes -band [IO.FileAttributes]::ReparsePoint) -or
        $info.FullName -cne $Path -or (Resolve-Path -LiteralPath $Path).ProviderPath -cne $Path) {
        throw "Refusing a redirected or unexpected package directory: $Path"
    }
}

Assert-LeafNotePackageDirectory $root
$local = Join-Path $root 'local'
if (Test-Path -LiteralPath $local) { Assert-LeafNotePackageDirectory $local }
$profiles = @('local/dev-data')
$directories = @($profiles) + 'dist'
# Validate the whole plan before removing anything, including old nested builds.
foreach ($relative in $directories) {
    $path = [IO.Path]::GetFullPath((Join-Path $root $relative))
    if ([IO.Path]::GetRelativePath($root, $path).Replace('\','/') -cne $relative) {
        throw "Unexpected cleanup path: $path"
    }
    if (!(Test-Path -LiteralPath $path)) { continue }
    Assert-LeafNotePackageDirectory $path
    $link = Get-ChildItem -LiteralPath $path -Recurse -Force -Attributes ReparsePoint | Select-Object -First 1
    if ($link) { throw "Refusing a link in the package workspace: $($link.FullName)" }
    if ($relative -eq 'dist') { continue }
    foreach ($file in 'leafnote.lock') {
        $lock = Join-Path $path $file
        if (Test-Path -LiteralPath $lock) {
            try {
                [IO.File]::Open($lock, [IO.FileMode]::Open, [IO.FileAccess]::ReadWrite, [IO.FileShare]::None).Dispose()
            } catch {
                throw "Close the LeafNote development instance before packaging. Cannot access $lock"
            }
        }
    }
}
foreach ($relative in $directories) {
    $path = [IO.Path]::GetFullPath((Join-Path $root $relative))
    if (!(Test-Path -LiteralPath $path)) { continue }
    if ($relative.StartsWith('local/')) { Assert-LeafNotePackageDirectory $local }
    Assert-LeafNotePackageDirectory $path
    if ($PSCmdlet.ShouldProcess($path, 'Clear previous packages or development data')) {
        Write-Host "Clearing $path"
        Remove-Item -LiteralPath $path -Recurse -Force -ErrorAction Stop
    }
}
