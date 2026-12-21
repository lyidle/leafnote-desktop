#Requires -Version 7.4
[CmdletBinding()]
param([ValidateSet('x64','arm64','x86')][string]$Arch = 'x64', [Parameter(DontShow)][switch]$InBatch)
. "$PSScriptRoot/../lib/windows-tools.ps1"
Add-Type -AssemblyName System.IO.Compression
Add-Type -AssemblyName System.IO.Compression.FileSystem
$ErrorActionPreference = 'Stop'
if (!$IsWindows) { throw 'Windows x64 with Rust MSVC required' }
$Arch = $Arch.ToLowerInvariant()
$source = (Resolve-Path -LiteralPath "$PSScriptRoot/../..").Path
if (!$InBatch) { & "$PSScriptRoot/../lib/reset-package.ps1" }
function New-LeafNotePortable([string]$Binary,[string]$ZipFile) {
    # Both entries are whitelisted. Never package an existing data directory.
    $zip = [IO.Compression.ZipFile]::Open($ZipFile, [IO.Compression.ZipArchiveMode]::Create)
    try {
        [void][IO.Compression.ZipFileExtensions]::CreateEntryFromFile($zip, $Binary, 'LeafNote/LeafNote.exe', [IO.Compression.CompressionLevel]::SmallestSize)
        $flag = $zip.CreateEntry('LeafNote/data/portable.flag').Open()
        try { $flag.WriteByte(49) } finally { $flag.Dispose() }
    } finally { $zip.Dispose() }
    $zip = [IO.Compression.ZipFile]::OpenRead($ZipFile)
    try {
        $file = $zip.GetEntry('LeafNote/LeafNote.exe').Open()
        try {
            if ((Get-FileHash -InputStream $file).Hash -ne (Get-FileHash -LiteralPath $Binary).Hash) { throw 'Invalid executable in portable archive' }
        } finally { $file.Dispose() }
        if ($zip.Entries.Count -ne 2 -or $zip.GetEntry('LeafNote/data/portable.flag').Length -ne 1) { throw 'Unexpected ZIP contents' }
    } finally { $zip.Dispose() }
}
Push-Location -LiteralPath $source
$priorFlags = $env:CARGO_ENCODED_RUSTFLAGS
try {
    # Scope the C runtime setting to distributed executables. A clean Windows
    # machine can run the launcher, wizard and portable app without VC Redist.
    $triple = Get-LeafNoteWindowsTarget $Arch
    $env:CARGO_ENCODED_RUSTFLAGS = Get-LeafNoteWindowsFlags $source $Arch
    $output = "target/$triple/release"
    $complete = Join-Path $source "target/$triple/package"
    foreach ($directory in "$source/target/$triple",$complete) {
        [void][IO.Directory]::CreateDirectory($directory)
        if ((Get-Item -LiteralPath $directory -Force).Attributes -band [IO.FileAttributes]::ReparsePoint) {
            throw "Refusing redirected package directory $directory"
        }
    }
    cargo build --locked --release --features packed-setup --bins --target $triple --target-dir target -j 4
    if ($LASTEXITCODE) { throw 'Cannot build Windows application or launcher' }
    $out = Join-Path $source 'dist'
    [void][IO.Directory]::CreateDirectory($out)
    if ((Get-Item -LiteralPath $out -Force).Attributes -band [IO.FileAttributes]::ReparsePoint) { throw 'Refusing redirected dist folder' }
    $stage = Join-Path $source ('target\win-' + [guid]::NewGuid().ToString('N'))
    [void][IO.Directory]::CreateDirectory($stage)
    $packages = @("LeafNote-Windows-$Arch-Setup.exe","LeafNote-Windows-$Arch-Portable.zip")
    $binary = Join-Path $stage 'LeafNote.exe'
    $setup = Join-Path $stage $packages[0]
    node "$PSScriptRoot/../lib/windows-payload.mjs" "$output/leafnote.exe" "$output/leafnote-setup.exe" $binary $setup
    if ($LASTEXITCODE) { throw 'Cannot assemble Windows packages' }
    node "$PSScriptRoot/verify-native.mjs" --windows $Arch $binary $setup
    if ($LASTEXITCODE) { throw 'Native application import check failed' }
    if (Test-LeafNoteWindowsHost $Arch) {
        $check = Start-Process -FilePath $setup -ArgumentList '--verify-package' -Wait -WindowStyle Hidden -PassThru -Environment @{ LEAFNOTE_DATA = $null; TEMP = $stage; TMP = $stage }
        if ($check.ExitCode -ne 0) { throw 'Unable to extract and verify the packaged executable' }
    } else {
        Write-Output "Cross-build $Arch — PE and payload verified without running foreign code"
    }
    New-LeafNotePortable $binary (Join-Path $stage $packages[1])
    foreach ($name in 'leafnote.exe','leafnote-setup.exe') {
        $file = Join-Path $complete $name
        if ((Test-Path -LiteralPath $file) -and ((Get-Item -LiteralPath $file -Force).Attributes -band ([IO.FileAttributes]::Directory -bor [IO.FileAttributes]::ReparsePoint))) {
            throw "Unexpected package target $file"
        }
    }
    Move-Item -LiteralPath $binary -Destination (Join-Path $complete 'leafnote.exe') -Force
    Copy-Item -LiteralPath $setup -Destination (Join-Path $complete 'leafnote-setup.exe') -Force
    foreach ($name in $packages) {
        $file = Join-Path $out $name
        if ((Test-Path -LiteralPath $file) -and ((Get-Item -LiteralPath $file -Force).Attributes -band ([IO.FileAttributes]::Directory -bor [IO.FileAttributes]::ReparsePoint))) { throw "Not a regular file: $name" }
        Move-Item -LiteralPath (Join-Path $stage $name) -Destination $file -Force
        Write-Output "$((Get-FileHash -LiteralPath $file).Hash)  $file"
    }
    [IO.Directory]::Delete($stage, $false)
} finally {
    $env:CARGO_ENCODED_RUSTFLAGS = $priorFlags
    Pop-Location
}
