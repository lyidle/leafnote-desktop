#Requires -Version 7.4
# Inspect the output of the Windows dual-platform build. No untrusted ZIP paths
# are used when extracting files. Neither installer nor app is launched.
[CmdletBinding()]
param(
    [ValidateSet('Windows','arm64','x86_64')][string[]]$Platforms = @('Windows','arm64','x86_64'),
    [ValidateSet('x64','arm64','x86')][string[]]$WindowsArch = @('x64','arm64','x86'),
    [switch]$CheckManifest
)
. "$PSScriptRoot/../lib/windows-tools.ps1"
$ErrorActionPreference = 'Stop'
$root = (Resolve-Path -LiteralPath "$PSScriptRoot/../..").ProviderPath
$out = (Resolve-Path -LiteralPath "$root/dist").ProviderPath
$target = (Resolve-Path -LiteralPath "$root/target").ProviderPath
foreach ($dir in $out,$target) {
    if ((Get-Item -LiteralPath $dir -Force).Attributes -band [IO.FileAttributes]::ReparsePoint) {
        throw "Refusing redirected path $dir"
    }
}
if ($Platforms -ne 'Windows') {
    $manifest = node "$PSScriptRoot/../lib/mac-resources.mjs" --files
    if ($LASTEXITCODE -or !$manifest) { throw 'Cannot read macOS bundle file list' }
    $macFiles = $manifest | ConvertFrom-Json
}
$stage = Join-Path $target ('verify-' + [guid]::NewGuid().ToString('N'))
[void][IO.Directory]::CreateDirectory($stage)
$sizes = @()

function Get-LeafNotePackageSize([string]$Prefix, [string]$Suffix, [long]$ProgramBytes) {
    # Count distributable bytes independently of the build tree or user data.
    [pscustomobject]@{
        Platform = [IO.Path]::GetFileName($Prefix).Substring('LeafNote-'.Length)
        SetupBytes = (Get-Item -LiteralPath "$Prefix-Setup.$Suffix").Length
        PortableBytes = (Get-Item -LiteralPath "$Prefix-Portable.zip").Length
        ProgramBytes = $ProgramBytes
    }
}

function Test-LeafNoteArchive([string]$Archive, [string]$Prefix, [string[]]$Names, [bool]$Portable, [string]$Output) {
    $zip = [IO.Compression.ZipFile]::OpenRead($Archive)
    try {
        $sums = [ordered]@{}
        $entries = @($zip.Entries | Where-Object { !$_.FullName.EndsWith('/') })
        if ($entries.Count -ne $Names.Count + [int]$Portable) { throw "Unexpected ZIP entries in $Archive" }
        $executable = @($Names | Where-Object { $_ -clike 'MacOS/*' })
        if ($executable.Count) {
            if ($executable.Count -ne 1) { throw "Invalid executable list in $Archive" }
            # Allow only parent directories of named files. Reject symlinks and
            # non-regular entries even if their paths match the manifest.
            $dirs = [Collections.Generic.HashSet[string]]::new([StringComparer]::Ordinal)
            $paths = @($Names | ForEach-Object { $Prefix + $_ })
            if ($Portable) { $paths += 'LeafNote/data/portable.flag' }
            foreach ($path in $paths) {
                for ($i = $path.IndexOf('/'); $i -ge 0; $i = $path.IndexOf('/', $i + 1)) {
                    [void]$dirs.Add($path.Substring(0, $i + 1))
                }
            }
            foreach ($item in $zip.Entries) {
                $mode = ($item.ExternalAttributes -shr 16) -band 0xffff
                if ($item.FullName.EndsWith('/')) {
                    if ($mode -ne 0x41ed -or !$dirs.Remove($item.FullName)) { throw "Invalid ZIP directory $item" }
                } elseif ($item.FullName -ceq ($Prefix + $executable[0])) {
                    if ($mode -ne 0x81ed) { throw 'macOS executable permissions missing' }
                } elseif ($mode -ne 0x81a4) { throw "Invalid macOS file mode for $item" }
            }
        }
        foreach ($name in $Names) {
            $entry = $zip.GetEntry($Prefix + $name)
            if (!$entry -or $entry.Length -lt 1 -or $entry.Length -gt 128MB) { throw "Invalid entry $name" }
            $file = Join-Path $Output $name
            [void][IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName($file))
            [IO.Compression.ZipFileExtensions]::ExtractToFile($entry,$file,$false)
            $sums[$name] = (Get-FileHash -LiteralPath $file).Hash
        }
        if ($Portable) {
            $flag = $zip.GetEntry('LeafNote/data/portable.flag')
            if (!$flag -or $flag.Length -ne 1) { throw 'Missing portable flag' }
            $item = $flag.Open()
            try { if ($item.ReadByte() -ne 49) { throw 'Invalid portable marker' } }
            finally { $item.Dispose() }
        }
        return $sums
    } finally { $zip.Dispose() }
}

try {
    node "$PSScriptRoot/verify-native.mjs"
    if ($LASTEXITCODE) { throw 'Target dependency check failed' }
    foreach ($platform in $Platforms) {
        if ($platform -eq 'Windows') {
            foreach ($arch in $WindowsArch) {
                $prefix = Join-Path $out "LeafNote-Windows-$arch"
                $build = "$target/$(Get-LeafNoteWindowsTarget $arch)/package"
                $portable = Test-LeafNoteArchive "$prefix-Portable.zip" 'LeafNote/' @('LeafNote.exe') $true "$stage/win-$arch"
                if ($portable['LeafNote.exe'] -ne (Get-FileHash -LiteralPath "$build/leafnote.exe").Hash) {
                    throw 'Inconsistent Windows release binary'
                }
                if ((Get-FileHash -LiteralPath "$prefix-Setup.exe").Hash -ne
                    (Get-FileHash -LiteralPath "$build/leafnote-setup.exe").Hash) {
                    throw 'Windows installer does not match the build output'
                }
                node "$PSScriptRoot/verify-native.mjs" --windows $arch "$stage/win-$arch/LeafNote.exe" "$prefix-Setup.exe"
                if ($LASTEXITCODE) { throw 'Windows executable verification failed' }
                $sizes += Get-LeafNotePackageSize $prefix 'exe' (Get-Item -LiteralPath "$stage/win-$arch/LeafNote.exe").Length
            }
            continue
        }
        $prefix = Join-Path $out "LeafNote-macOS-$platform"
        $app = Test-LeafNoteArchive "$prefix-Portable.zip" 'LeafNote/LeafNote.app/Contents/' $macFiles.app $true "$stage/$platform/portable/Contents"
        $setup = "$stage/$platform/setup/Contents"
        $null = Test-LeafNoteArchive "$prefix-Setup.zip" 'LeafNote Setup.app/Contents/' $macFiles.setup $false $setup
        $wizard = Test-LeafNoteArchive "$setup/Resources/LeafNote.zip" 'LeafNote.app/Contents/' $macFiles.app $false "$stage/$platform/payload/Contents"
        $helper = "$stage/$platform/uninstall/Contents"
        $null = Test-LeafNoteArchive "$setup/Resources/Uninstall.zip" 'Uninstall.app/Contents/' $macFiles.uninstall $false $helper
        foreach ($name in $macFiles.app) {
            if ($wizard[$name] -ne $app[$name]) { throw "Unequal macOS package files $name" }
        }
        $total = (Get-ChildItem -LiteralPath "$stage/$platform/portable" -File -Recurse | Measure-Object -Property Length -Sum).Sum
        node "$PSScriptRoot/verify-native.mjs" --macos $platform "$stage/$platform/portable/Contents/MacOS/LeafNote" "$setup/MacOS/LeafNote" "$helper/MacOS/Uninstall"
        if ($LASTEXITCODE) { throw "macOS $platform verification failed" }
        $sizes += Get-LeafNotePackageSize $prefix 'zip' $total
    }
    $sizes | Format-Table -AutoSize
    if ($CheckManifest) {
        & "$PSScriptRoot/bundle-source.ps1" -VerifyOnly
    }
} finally {
    $actual = (Resolve-Path -LiteralPath $stage).ProviderPath
    if ($actual -eq $stage -and [IO.Path]::GetDirectoryName($actual) -eq $target -and
        [IO.Path]::GetFileName($actual) -match '^verify-[a-f0-9]{32}$' -and
        !((Get-Item -LiteralPath $actual -Force).Attributes -band [IO.FileAttributes]::ReparsePoint) -and
        !(Get-ChildItem -LiteralPath $actual -Recurse -Attributes ReparsePoint -Force)) {
        Remove-Item -LiteralPath $actual -Force -Recurse
    }
}
