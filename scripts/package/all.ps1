#Requires -Version 7.4
[CmdletBinding()]
param(
    [switch]$MacOnly,
    [switch]$WindowsOnly,
    [ValidateSet('x64','arm64','x86')][string[]]$WindowsArch = @('x64','arm64','x86'),
    [ValidateSet('arm64','x86_64')][string[]]$MacArch = @('arm64', 'x86_64')
)
$ErrorActionPreference = 'Stop'
if ($MacOnly -and $WindowsOnly) { throw 'Choose a single OS or omit both switches to build everything' }
if ($IsMacOS) {
    if ($WindowsOnly -or $PSBoundParameters.ContainsKey('WindowsArch')) { throw 'Windows packaging requires Windows x64.' }
    $MacOnly = $true
    if (!$PSBoundParameters.ContainsKey('MacArch')) {
        & "$PSScriptRoot/macos.ps1"
        return
    }
} elseif (!$IsWindows) { throw 'Run this entry point on Windows x64 or macOS.' }

if ((!$MacOnly -and !$WindowsArch.Count) -or (!$WindowsOnly -and !$MacArch.Count)) { throw 'Specify at least one target architecture for each selected platform' }
$WindowsArch = @($WindowsArch.ToLowerInvariant() | Select-Object -Unique)
$MacArch = @($MacArch.ToLowerInvariant() | Select-Object -Unique)
& "$PSScriptRoot/../lib/reset-package.ps1"

# Child processes keep per-target linker and Cargo settings local.
if (!$MacOnly) {
    foreach ($arch in $WindowsArch) {
        & "$PSHOME/pwsh.exe" -NoProfile -File "$PSScriptRoot/windows.ps1" -Arch $arch -InBatch
        if ($LASTEXITCODE) { throw "Windows $arch build failed. See the error above." }
    }
}
if (!$WindowsOnly) {
    foreach ($arch in $MacArch) {
        & "$PSScriptRoot/macos.ps1" -Arch $arch -InBatch
    }
}
if (!$WindowsOnly -and !$MacOnly -and $WindowsArch.Count -eq 3 -and $MacArch.Count -eq 2) {
    & "$PSScriptRoot/bundle-source.ps1"
    & "$PSScriptRoot/verify-release.ps1" -CheckManifest
}
