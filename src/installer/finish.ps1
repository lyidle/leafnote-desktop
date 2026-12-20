$ErrorActionPreference = 'Stop'
$target = $env:LEAFNOTE_PROGRAM
$expected = $env:LEAFNOTE_INSTALL_HASH
$launcherHash = $env:LEAFNOTE_UNINSTALL_HASH
$recordHash = $env:LEAFNOTE_RECEIPT_HASH
if (![IO.Path]::IsPathRooted($target) -or [IO.Path]::GetFileName($target) -ne 'LeafNote.exe') { throw 'Unexpected target' }
$dir = [IO.Path]::GetDirectoryName($target)
if ([IO.Path]::GetFileName($dir) -ne 'LeafNote' -or [IO.Path]::GetFullPath($target) -cne $target) { throw 'Unexpected folder' }
$entry = Join-Path $dir '.leafnote-install.json'
$launcher = Join-Path $dir 'Uninstall.exe'
$proc = Get-Process -Id ([int]$env:LEAFNOTE_EXIT_PID) -ErrorAction SilentlyContinue
if ($proc) {
    if ($proc.Path -ne $target) { throw 'Unexpected process' }
    $proc.WaitForExit()
}

function Assert-InstallFolder {
    $parts = @()
    for ($parent = [IO.DirectoryInfo]$dir; $null -ne $parent; $parent = $parent.Parent) { $parts = @($parent) + $parts }
    foreach ($part in $parts) {
        if (!$part.Exists -or ($part.Attributes -band [IO.FileAttributes]::ReparsePoint)) { throw 'Redirected folder' }
    }
    $data = Join-Path $dir 'data'
    if (Test-Path -LiteralPath $data) {
        if ((Get-Item -LiteralPath $data -Force).Attributes -band [IO.FileAttributes]::ReparsePoint) { throw 'Redirected data' }
        if (Test-Path -LiteralPath (Join-Path $data 'portable.flag')) { throw 'Conflicting portable marker' }
    }
}
function Assert-InstallFile([string]$path, [string]$hash) {
    Assert-InstallFolder
    $info = Get-Item -LiteralPath $path -Force
    if ($info.PSIsContainer -or $info.FullName -cne $path -or ($info.Attributes -band [IO.FileAttributes]::ReparsePoint)) { throw 'Redirected file' }
    if ($hash -notmatch '^[0-9a-f]{64}$' -or (Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash -ne $hash) { throw 'File changed' }
}

Assert-InstallFile $entry $recordHash
$receipt = Get-Content -LiteralPath $entry -Raw -Encoding UTF8 | ConvertFrom-Json
if ($receipt.app -cne 'dev.leafnote.desktop' -or $receipt.spec.dir -cne $dir -or $receipt.sha256 -ne $expected) { throw 'Installation changed' }
Assert-InstallFile $target $expected
Assert-InstallFile $launcher $launcherHash
# Do not strand a partially removed installation if another handle is open.
foreach ($file in @($target, $launcher, $entry)) {
    $handle = [IO.File]::Open($file, 'Open', 'ReadWrite', 'None')
    $handle.Dispose()
}
Assert-InstallFile $launcher $launcherHash
[IO.File]::Delete($launcher)
Assert-InstallFile $target $expected
[IO.File]::Delete($target)
Assert-InstallFile $entry $recordHash
[IO.File]::Delete($entry)
if (!(Get-ChildItem -LiteralPath $dir -Force)) { [IO.Directory]::Delete($dir, $false) }
