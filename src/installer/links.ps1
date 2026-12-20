$ErrorActionPreference = 'Stop'
$shell = New-Object -ComObject WScript.Shell
$program = [IO.Path]::GetFullPath($env:LEAFNOTE_PROGRAM)
if ([IO.Path]::GetFileName($program) -ne 'LeafNote.exe') { throw 'Unexpected program' }
$name = $env:LEAFNOTE_LINK_NAME
if (!$name -or $name.IndexOfAny([IO.Path]::GetInvalidFileNameChars()) -ge 0) { throw 'Invalid shortcut name' }
$targets = @()
if ($env:LEAFNOTE_MENU -eq '1') { $targets += [Environment]::GetFolderPath('Programs') }
if ($env:LEAFNOTE_DESKTOP -eq '1') { $targets += [Environment]::GetFolderPath('DesktopDirectory') }
function Test-OwnedShortcut([string]$path) {
    $info = Get-Item -LiteralPath $path -Force
    if ($info.PSIsContainer -or ($info.Attributes -band [IO.FileAttributes]::ReparsePoint)) { throw 'Redirected shortcut' }
    $shortcut = $shell.CreateShortcut($path)
    return $shortcut.TargetPath -eq $program -and !$shortcut.Arguments -and $shortcut.WorkingDirectory -eq [IO.Path]::GetDirectoryName($program)
}
$created = @()
try {
    foreach ($dir in $targets) {
        if (![IO.Path]::IsPathRooted($dir)) { throw 'Missing shortcut directory' }
        for ($parent = [IO.DirectoryInfo]$dir; $null -ne $parent; $parent = $parent.Parent) {
            if ($parent.Attributes -band [IO.FileAttributes]::ReparsePoint) { throw 'Redirected folder' }
        }
        $path = Join-Path $dir ($name + '.lnk')
        if ($env:LEAFNOTE_ADD_LINKS -eq '1') {
            if (Test-Path -LiteralPath $path) { throw 'Shortcut already exists' }
            $shortcut = $shell.CreateShortcut($path)
            $shortcut.TargetPath = $program
            $shortcut.WorkingDirectory = [IO.Path]::GetDirectoryName($program)
            $shortcut.Save()
            $created += $path
        } elseif (Test-Path -LiteralPath $path -PathType Leaf) {
            if (Test-OwnedShortcut $path) { Remove-Item -LiteralPath $path }
        }
    }
} catch {
    foreach ($path in $created) {
        if (Test-OwnedShortcut $path) { Remove-Item -LiteralPath $path }
    }
    throw
}
