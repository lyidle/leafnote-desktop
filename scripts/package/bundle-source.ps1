#Requires -Version 7.4
# Assemble an offline source snapshot without copying the development profile,
# build output, repository metadata or personal signing material.
[CmdletBinding()]
param([switch]$VerifyOnly, [switch]$SourceOnly)
$ErrorActionPreference = 'Stop'
$root = (Resolve-Path -LiteralPath "$PSScriptRoot/../..").ProviderPath
$target = Join-Path $root "target"
$dist = if ($SourceOnly) { Join-Path $target "source" } else { Join-Path $root "dist" }
$release = @(
    'LeafNote-Windows-x64-Setup.exe', 'LeafNote-Windows-x64-Portable.zip',
    'LeafNote-Windows-arm64-Setup.exe', 'LeafNote-Windows-arm64-Portable.zip',
    'LeafNote-Windows-x86-Setup.exe', 'LeafNote-Windows-x86-Portable.zip',
    'LeafNote-macOS-arm64-Setup.zip', 'LeafNote-macOS-arm64-Portable.zip',
    'LeafNote-macOS-x86_64-Setup.zip', 'LeafNote-macOS-x86_64-Portable.zip'
)
$archive = 'LeafNote-Source.zip'
$manifest = 'SHA256SUMS.txt'
function Assert-LeafNoteLocalItem([string]$Path,[bool]$Directory) {
    $item = Get-Item -LiteralPath $Path -Force
    if ($item.PSIsContainer -ne $Directory -or ($item.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
        throw "Invalid entry: $Path"
    }
}
if ($SourceOnly) { $release = @() }
foreach ($dir in $root, $target, $dist) {
    if ($SourceOnly -and !$VerifyOnly -and !(Test-Path -LiteralPath $dir)) { [void][IO.Directory]::CreateDirectory($dir) }
    Assert-LeafNoteLocalItem $dir $true
}
foreach ($name in $release) { Assert-LeafNoteLocalItem (Join-Path $dist $name) $false }
foreach ($name in $archive, $manifest) {
    $path = Join-Path $dist $name
    if (Test-Path -LiteralPath $path) { Assert-LeafNoteLocalItem $path $false }
}

$files = @('.gitattributes','.gitignore','.githooks/pre-commit','.githooks/commit-msg','AGENTS.md','README.md','LICENSE','sourcemap/INDEX.md','sourcemap/map.mjs','build.rs','Cargo.toml','Cargo.lock')
$trees = [ordered]@{
    docs = '^docs/(?:(?:build|plugins|performance|nesting|README_EN|README_JA)\.md|(?:badges|cover(?:-en|-ja)?)\.svg|(?:icon|plugins|tiles|setup-folders|setup-startup|theme|sticky-dark|sticky-sort|general-scroll|library-batch|(?:en|ja)(?:-sticky)?)\.png)$'
    plugins = '^plugins/catalog\.tsv$'
    locales = '^locales/[a-z_]+\.tsv$'
    src = '^src/(?:[a-z0-9_]+/)*[a-z0-9_]+\.(?:rs|ps1|sql)$'
    scripts = '^scripts/(?:(?:(?:lib|package|check|dev)/)?[a-z0-9-]+\.(?:mjs|ps1|psm1|rs|json|desktop)|dev/(?:desktop|captions)\.cs|signing/(?:linux\.asc|linux\.fingerprint|gpg\.mjs|(?:backup|vault|archive)\.ps1))$'
    assets = '^assets/(?:LXGWWenKai-Regular\.packed\.br|MochiMono-Regular\.otf\.br|OFL-(?:LXGW|Mochi)\.txt|THIRD-PARTY\.txt\.br|LICENSE-LUCIDE|notices/[\w.-]+\.txt)$'
}
Assert-LeafNoteLocalItem (Join-Path $root 'sourcemap') $true
Assert-LeafNoteLocalItem (Join-Path $root '.githooks') $true
foreach ($tree in $trees.Keys) {
    $dir = Join-Path $root $tree
    Assert-LeafNoteLocalItem $dir $true
    foreach ($item in Get-ChildItem -LiteralPath $dir -Recurse -Force) {
        if ($item.Attributes -band [IO.FileAttributes]::ReparsePoint) { throw "Redirected entry: $item" }
        if ($item.PSIsContainer) { continue }
        $name = [IO.Path]::GetRelativePath($root,$item.FullName).Replace('\','/')
        if ($name -cnotmatch $trees[$tree]) { throw "Review source inclusion for $name" }
        $files += $name
    }
}
. "$PSScriptRoot/../lib/harmony-source.ps1"
foreach ($name in Get-HarmonySourceFiles) {
    $parent = [IO.Path]::GetDirectoryName((Join-Path $root $name))
    while ($parent -cne $root) {
        Assert-LeafNoteLocalItem $parent $true
        $parent = [IO.Path]::GetDirectoryName($parent)
    }
    Assert-LeafNoteLocalItem (Join-Path $root $name) $false
    $files += $name
}
$files = @($files | Sort-Object -Culture en-US)
foreach ($name in 'LICENSE','AGENTS.md','README.md','sourcemap/INDEX.md','scripts/dev.ps1',
        'scripts/dev.mjs','scripts/dev/actions.mjs','scripts/dev/linux.mjs','scripts/dev/menu.mjs','scripts/dev/run.mjs','scripts/dev/test.mjs','scripts/dev/windows.mjs',
        'scripts/dev/desktop.ps1','scripts/dev/desktop.cs','scripts/dev/direct.ps1',
        'scripts/dev/captions.cs','scripts/check/captions.ps1',
        'sourcemap/map.mjs',
        'scripts/lib/reset-package.ps1','scripts/package/all.ps1','scripts/package/windows.ps1','scripts/package/macos.ps1',
        'scripts/package/verify-native.mjs','scripts/package/verify-release.ps1','scripts/package/bundle-source.ps1',
        'scripts/package/notices.mjs','scripts/lib/apple-cross.ps1','scripts/check/docs.mjs',
        'scripts/check/measure-hidden.ps1','scripts/lib/window-metrics.ps1','src/ui/qa/idle.rs',
        'scripts/lib/build-uninstall.rs','scripts/lib/uninstall.rs','src/installer/remove_task.ps1',
        'src/installer/mac_entry.rs','src/installer/mac_bundle.rs','scripts/check/mac-uninstall.mjs',
        'src/ui/lifecycle.rs','src/ui/path_field.rs','src/ui/tray.rs','locales/tray.tsv',
        'docs/cover.svg','docs/cover-en.svg','docs/cover-ja.svg','docs/performance.md',
        'docs/setup-folders.png','docs/setup-startup.png','docs/theme.png','docs/plugins.png',
        'src/ui/chrome.rs','src/storage/location.rs',
        'assets/LXGWWenKai-Regular.packed.br','assets/MochiMono-Regular.otf.br','assets/OFL-LXGW.txt','assets/OFL-Mochi.txt',
        'scripts/lib/font-pack.mjs','scripts/package/fonts.mjs',
        'assets/THIRD-PARTY.txt.br','assets/LICENSE-LUCIDE','src/platform/notices.rs',
        'src/domain/color.rs','src/ui/settings/color/library.rs','src/ui/settings/color/editor.rs',
        'src/ui/settings/color/editor/controls.rs','locales/appearance.tsv',
        'docs/README_EN.md','docs/README_JA.md','docs/badges.svg','docs/icon.png','docs/en.png','docs/ja.png',
        'docs/en-sticky.png','docs/ja-sticky.png',
        'locales/languages.tsv','locales/launcher.tsv','src/i18n/build.rs','src/i18n/mod.rs','src/i18n/common.rs',
        'src/i18n/launcher.rs','src/i18n/message.rs','scripts/check/locales.mjs','scripts/lib/catalog.mjs',
        'docs/build.md','docs/nesting.md','docs/tiles.png','docs/sticky-sort.png','docs/sticky-dark.png',
        'docs/general-scroll.png','docs/library-batch.png',
        'src/ui/sidebar.rs','src/ui/sidebar/directory.rs',
        'src/ui/sidebar/drag.rs','src/ui/sidebar/items.rs','src/ui/sidebar/sorting.rs','src/ui/sidebar/view.rs',
        'src/ui/session/library.rs','src/ui/session/transfer.rs','src/ui/settings/library.rs','src/ui/settings/about.rs',
        'src/ui/settings/color/picker.rs','src/ui/settings/color/value.rs','src/ui/settings/color/picker/fields.rs',
        'src/ui/settings/color/picker/spectrum.rs','src/ui/qa/positions.rs','src/ui/tests/color.rs',
        'src/domain/settings/library.rs','src/ui/tests/library.rs','src/ui/tests/library/dragging.rs',
        'src/storage/manage/rename.rs','src/storage/manage/transfer.rs',
        'src/ui/workspace/bars.rs','src/ui/tests/bars.rs','scripts/check/smoke-setup.ps1','scripts/check/smoke-languages.ps1',
        'src/ui/docking/grip.rs','src/ui/qa/edges.rs',
        'src/markdown/quotes.rs','src/ui/editor/caret.rs','src/ui/settings/associations.rs',
        'src/installer/integration.rs','src/installer/mac_entry.rs','scripts/lib/mac-types.mjs',
        'src/platform/associations/windows/handler.rs','src/platform/associations/windows/registration.rs',
        'src/platform/associations/macos.rs','src/platform/associations/windows.rs',
        'src/ui/editor/embeds.rs','src/storage/file/replace.rs','src/storage/file/seek.rs',
        'src/ui/editor/scroll.rs','src/ui/editor/callouts.rs','scripts/check/smoke-interactions.ps1','scripts/lib/caret-probe.ps1',
        'scripts/check/measure-operations.ps1','src/main.rs','src/ui/docking.rs',
        'src/platform/dock/windows.rs','src/platform/dock/macos.rs','scripts/lib/sticky-probe.ps1',
        'scripts/check/measure-library.ps1','scripts/check/measure-windows.ps1','scripts/check/smoke-windows.ps1',
        'scripts/package/sign-linux.mjs','scripts/signing/linux.asc','scripts/signing/linux.fingerprint',
        'scripts/signing/backup.ps1','scripts/signing/archive.ps1','scripts/signing/vault.ps1',
        'scripts/signing/gpg.mjs','scripts/package/linux.mjs','scripts/package/leafnote.desktop','plugins/catalog.tsv','scripts/lib/harmony-source.ps1') {
    if ($name -cnotin $files) { throw "Required source missing: $name" }
}
if ($VerifyOnly) {
    $stage = $dist
    $path = Join-Path $dist $archive
} else {
    $stage = Join-Path $target ('source-' + [guid]::NewGuid().ToString('N'))
    [void][IO.Directory]::CreateDirectory($stage)
    $path = Join-Path $stage $archive
    $zip = [IO.Compression.ZipFile]::Open($path,[IO.Compression.ZipArchiveMode]::Create)
    try {
        foreach ($name in $files) {
            $source = Join-Path $root $name
            Assert-LeafNoteLocalItem $source $false
            $level = if ($name -match '\.(?:br|png)$') { [IO.Compression.CompressionLevel]::NoCompression }
                     else { [IO.Compression.CompressionLevel]::SmallestSize }
            $entry = $zip.CreateEntry("leafnote-desktop/$name",$level)
            # Include only the public checker. Enabling it remains local to each clone.
            if ($name -cin '.githooks/pre-commit','.githooks/commit-msg','harmony/build.sh') { $entry.ExternalAttributes = 0x81ed0000 }
            $entry.LastWriteTime = [DateTimeOffset]::new(2000,1,1,0,0,0,[TimeSpan]::Zero)
            $inputFile = [IO.File]::OpenRead($source)
            try {
                $output = $entry.Open()
                try { $inputFile.CopyTo($output) } finally { $output.Dispose() }
            } finally { $inputFile.Dispose() }
        }
    } finally { $zip.Dispose() }
}

$zip = [IO.Compression.ZipFile]::OpenRead($path)
try {
    if ($files.Count -ne $zip.Entries.Count) { throw 'Archive entry count mismatch' }
    foreach ($name in $files) {
        $file = $zip.GetEntry("leafnote-desktop/$name").Open()
        try {
            if ((Get-FileHash -InputStream $file).Hash -ne (Get-FileHash -LiteralPath (Join-Path $root $name)).Hash) {
                throw "Source hash mismatch: $name"
            }
        } finally { $file.Dispose() }
    }
} finally { $zip.Dispose() }
Write-Output "Verified $($files.Count) source entries."
$hashes = foreach ($name in @($release + $archive | Sort-Object -Culture en-US)) {
    $file = if ($name -eq $archive) { $path } else { Join-Path $dist $name }
    (Get-FileHash -LiteralPath $file -Algorithm SHA256).Hash.ToLowerInvariant() + '  ' + $name
}
$expected = ($hashes -join [char]10) + [char]10
if ($VerifyOnly) {
    if ([IO.File]::ReadAllText((Join-Path $dist $manifest)) -cne $expected) {
        throw 'SHA256SUMS.txt does not match the complete release'
    }
    Write-Output "Verified all $($hashes.Count) SHA-256 entries and current sources."
    return
}
[IO.File]::WriteAllText((Join-Path $stage $manifest),$expected,[Text.UTF8Encoding]::new($false))
foreach ($name in $archive,$manifest) {
    [IO.File]::Move((Join-Path $stage $name),(Join-Path $dist $name),$true)
}
[IO.Directory]::Delete($stage,$false)
$hashes
