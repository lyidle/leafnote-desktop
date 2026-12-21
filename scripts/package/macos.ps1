#Requires -Version 7.4
[CmdletBinding()]
param([ValidateSet('arm64','x86_64')][string]$Arch, [switch]$Lint, [Parameter(DontShow)][switch]$InBatch)
$ErrorActionPreference = 'Stop'
$root = (Resolve-Path -LiteralPath "$PSScriptRoot/../..").ProviderPath
if ($IsWindows) {
    if (!$Arch) { $Arch = 'arm64' }
    if (!$InBatch -and !$Lint) { & "$PSScriptRoot/../lib/reset-package.ps1" }
    $options = @()
    if ($Lint) { $options += '-Lint' }
    # Keep the cross compiler environment inside the child.
    & "$PSHOME/pwsh.exe" -NoProfile -File "$PSScriptRoot/../lib/apple-cross.ps1" -Arch $Arch @options
    if ($LASTEXITCODE) { throw "macOS $Arch cross-build failed." }
    return
}
if (!$IsMacOS) { throw 'Run on macOS with Xcode or on Windows x64 with Rust MSVC.' }

Push-Location -LiteralPath $root
$saved = @{}
foreach ($name in 'MACOSX_DEPLOYMENT_TARGET','CARGO_ENCODED_RUSTFLAGS','LEAFNOTE_MAC_ARCH','CARGO_TARGET_DIR') {
    $saved[$name] = [Environment]::GetEnvironmentVariable($name)
}
try {
    # The Rust host can differ from the architecture running PowerShell or Node.
    $rust = rustc -vV
    if ($LASTEXITCODE) { throw 'Cannot determine the Rust host' }
    if (!$Arch) {
        $Arch = if ($rust -contains 'host: aarch64-apple-darwin') { 'arm64' }
            elseif ($rust -contains 'host: x86_64-apple-darwin') { 'x86_64' }
            else { throw 'Unsupported Rust host' }
    }
    $triple = if ($Arch -eq 'arm64') { 'aarch64-apple-darwin' } else { 'x86_64-apple-darwin' }
    if (!$InBatch -and !$Lint) { & "$PSScriptRoot/../lib/reset-package.ps1" }
    $env:LEAFNOTE_MAC_ARCH = $Arch
    $env:MACOSX_DEPLOYMENT_TARGET = '12.0'
    $env:CARGO_TARGET_DIR = Join-Path $root 'target'
    if ((Test-Path -LiteralPath $env:CARGO_TARGET_DIR) -and
        (Get-Item -LiteralPath $env:CARGO_TARGET_DIR -Force).LinkType) { throw 'Refusing redirected build directory' }
    $flags = node "$PSScriptRoot/../lib/release-flags.mjs" macos
    if ($LASTEXITCODE -or !$flags) { throw 'Cannot prepare macOS release flags' }
    $env:CARGO_ENCODED_RUSTFLAGS = $flags
    if ($Lint) {
        cargo clippy --locked --release --features mac-setup --target $triple -j 4 -- -D warnings
        if ($LASTEXITCODE) { throw "macOS $Arch lint failed" }
        return
    }
    cargo build --locked --release --features mac-setup --target $triple -j 4
    if ($LASTEXITCODE) { throw "macOS $Arch release build failed" }
    $release = Join-Path $env:CARGO_TARGET_DIR "$triple/release"
    $icons = (Get-ChildItem -Path "$release/build/leafnote-desktop*" -Filter LeafNote.iconset -Recurse -Directory |
        Sort-Object LastWriteTime -Descending | Select-Object -First 1).FullName
    if (!$icons) { throw 'Missing LeafNote.iconset in the Cargo build output' }
    node "$PSScriptRoot/../lib/mac-bundle.mjs" "$release/leafnote" "$release/leafnote-mac-setup" $icons
    if ($LASTEXITCODE) { throw 'macOS bundle checks failed' }
} finally {
    foreach ($name in $saved.Keys) { [Environment]::SetEnvironmentVariable($name, $saved[$name]) }
    Pop-Location
}
