# Keep direct smoke/measurement calls on the same isolated path as the menu.
# Pass only data through the short-lived child environment, never a command line.
function Get-CheckScript([string]$Name) {
    if ($Name -cnotmatch '^(?:measure-(?:hidden|library|operations|windows)|smoke(?:-interactions|-languages|-setup|-windows)?|portable|captions)\.ps1$') {
        throw 'Unknown Windows check.'
    }
    $item = Get-Item -LiteralPath "$PSScriptRoot/../check/$Name"
    if ($item.Attributes -band [IO.FileAttributes]::ReparsePoint) { throw 'Redirected script.' }
    $item.FullName
}

function Start-DirectCheck([string]$Path, [Collections.IDictionary]$Arguments) {
    $name = Split-Path $Path -Leaf
    if ((Get-CheckScript $name) -ne $Path) { throw 'Invalid Windows check path.' }
    $options = @{}
    foreach ($pair in $Arguments.GetEnumerator()) {
        $value = $pair.Value
        if ($value -is [switch]) { $value = [bool]$value }
        $options[$pair.Key] = $value
    }
    $qa = Join-Path $PSScriptRoot '../../target/qa'
    foreach ($path in "$PSScriptRoot/../../target", $qa) {
        $item = [IO.Directory]::CreateDirectory($path)
        if ($item.Attributes -band [IO.FileAttributes]::ReparsePoint) { throw 'Redirected QA path.' }
    }
    $dir = [IO.Directory]::CreateDirectory((Join-Path $qa ('check-' + [guid]::NewGuid().ToString('N'))))
    $old = $env:NATIVE_QA_CHECK
    try {
        $env:NATIVE_QA_CHECK = @{ name=$name; arguments=$options; directory=$PWD.Path } | ConvertTo-Json -Compress -Depth 5
        & "$PSScriptRoot/desktop.ps1" -Action direct -Folder $dir.FullName
    } finally {
        $env:NATIVE_QA_CHECK = $old
    }
}

function Invoke-DirectCheck {
    $check = $env:NATIVE_QA_CHECK | ConvertFrom-Json -AsHashtable
    $env:NATIVE_QA_CHECK = $null
    $script = Get-CheckScript $check.name
    $parameters = $check.arguments
    Set-Location -LiteralPath $check.directory
    & $script @parameters
}
