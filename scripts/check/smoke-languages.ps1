#Requires -Version 7.4
# Test real command-line opens in one private profile. Never change OS defaults.
[CmdletBinding()]
param([ValidateSet('x64','x86','arm64')][string]$Arch='x64')
$ErrorActionPreference='Stop'
if (!$env:NATIVE_QA_DESKTOP) {
    . "$PSScriptRoot/../dev/direct.ps1"
    Start-DirectCheck $PSCommandPath $PSBoundParameters
    return
}
& "$PSScriptRoot/../dev/desktop.ps1" -Probe
. "$PSScriptRoot/../lib/windows-tools.ps1"
. "$PSScriptRoot/../lib/window.ps1"
if (!(Test-LeafNoteWindowsHost $Arch)) { throw "Test $Arch on matching hardware" }
$base=(Resolve-Path -LiteralPath "$PSScriptRoot/../../target").ProviderPath
if ((Get-Item -LiteralPath $base -Force).Attributes -band [IO.FileAttributes]::ReparsePoint) { throw 'Redirected target directory' }
$exe=(Resolve-Path -LiteralPath "$base/$(Get-LeafNoteWindowsTarget $Arch)/package/leafnote.exe").ProviderPath
$run=Join-Path $base ('languages-'+[Guid]::NewGuid().ToString('N'))
$data=Join-Path $run 'data'
$notes=Join-Path $data 'Notes'
$profile=$data
$prefs=Join-Path $profile 'leafnote.db'
[void][IO.Directory]::CreateDirectory($notes)
'{"minimize_to_tray":false}' | node --disable-warning=ExperimentalWarning "$PSScriptRoot/../lib/fixture.mjs" write "$data/leafnote.db"
if ($LASTEXITCODE) {throw 'Failed to seed isolated profile'}
$files=[ordered]@{}
foreach ($ext in 'md','markdown','mdown','mkd','txt') {
    $name='日本語 空格 {0} 提示.'+$ext
    $path=Join-Path $notes $name
    $text=("# "+$name+[Environment]::NewLine+'> [!TIP] 文字 · 変更なし · {1}')
    [IO.File]::WriteAllText($path,$text,[Text.UTF8Encoding]::new($true))
    $files[$name]=(Get-FileHash -LiteralPath $path).Hash
}
$parameters=@{
    FilePath=$exe
    WindowStyle='Hidden'
    WorkingDirectory=$run
    Environment=@{LEAFNOTE_DATA=$data; LEAFNOTE_NO_ACTIVATE='1'}
    PassThru=$true
}

function Get-LeafNoteLanguageViews {
    [LeafNoteWindowProbe]::Owned($app.Id) | Where-Object {
        [LeafNoteWindowProbe]::Class($_) -eq 'Zed::Window'
    }
}

function Wait-LeafNoteTitle([string]$Title,[switch]$System) {
    $clock=[Diagnostics.Stopwatch]::StartNew()
    do {
        if ($app.WaitForExit(70) -or $clock.ElapsedMilliseconds -gt 18000) {throw "No window matching $Title"}
        foreach ($h in Get-LeafNoteLanguageViews) {
            if ($h -eq [LeafNoteWindowProbe]::GetForegroundWindow()) {throw 'Unexpected foreground test window'}
            if (![LeafNoteWindowProbe]::NoActivate($h) -or ![LeafNoteWindowProbe]::IsWindowVisible($h)) {continue}
            $name=[LeafNoteWindowProbe]::Title($h)
            if ($name -ceq $Title -or ($System -and $name.Contains($Title))) {return}
        }
    } while ($true)
}

function Open-LeafNoteInSession([string]$Argument) {
    $request=Start-Process @parameters -ArgumentList $Argument
    if (!$request.WaitForExit(15000) -or $request.ExitCode) {throw "Could not open $Argument"}
}

$locales="$PSScriptRoot/../../locales"
$names=Import-Csv -LiteralPath "$locales/languages.tsv" -Delimiter ([char]9)
$title=Import-Csv -LiteralPath "$locales/shell.tsv" -Delimiter ([char]9) | Where-Object 'zh-CN' -CEQ '{0} · 墨页'
$sticky=Import-Csv -LiteralPath "$locales/storage.tsv" -Delimiter ([char]9) | Where-Object 'zh-CN' -CEQ '新建便签'
foreach ($locale in @([pscustomobject]@{variant='System'})+@($names)) {
    $system=$locale.variant -eq 'System'
    if (!$system) {
        $settings=node --disable-warning=ExperimentalWarning "$PSScriptRoot/../lib/fixture.mjs" read $prefs | ConvertFrom-Json -AsHashtable
        $settings.language=$locale.variant
        $settings | ConvertTo-Json -Depth 64 -Compress | node --disable-warning=ExperimentalWarning "$PSScriptRoot/../lib/fixture.mjs" write $prefs
        if ($LASTEXITCODE) {throw 'Failed to update isolated profile'}
        $tag=$locale.tag
        $template=$title.$tag
    }
    $app=$null
    try {
        foreach ($file in $files.Keys) {
            $argument='"'+(Join-Path $notes $file)+'"'
            if (!$app) { $app=Start-Process @parameters -ArgumentList $argument }
            else { Open-LeafNoteInSession $argument }
            if ($system) { Wait-LeafNoteTitle $file -System; break }
            Wait-LeafNoteTitle ($template.Replace('{0}',$file))
        }
        if (!$system) {
            Open-LeafNoteInSession '--sticky'
            Wait-LeafNoteTitle ($template.Replace('{0}',$sticky.$tag+'.md'))
        }
        if ($app.WaitForExit(500)) {throw 'Unexpected early exit'}
    } finally {
        if ($app -and !$app.HasExited -and $app.Path -eq $exe) {
            foreach ($h in Get-LeafNoteLanguageViews) { [void][LeafNoteWindowProbe]::Close($h,$app.Id) }
            if (!$app.WaitForExit(15000)) {throw "Test window still open: $run"}
        }
    }
    if ($app.ExitCode) {throw 'Unexpected exit code'}
    $saved=node --disable-warning=ExperimentalWarning "$PSScriptRoot/../lib/fixture.mjs" read $prefs | ConvertFrom-Json -AsHashtable
    if ($saved.language -cne $locale.variant -or $saved.startup -ne 'Off') {throw 'Profile changed'}
    foreach ($file in $files.Keys) {
        if ((Get-FileHash -LiteralPath (Join-Path $notes $file)).Hash -ne $files[$file]) {throw "File changed: $file"}
    }
    if ((Get-Content -LiteralPath "$profile/logs/events.log" -Raw) -match '_failed') {throw 'Unexpected log entry'}
    if ($system) {
        # Between launches, model the state written by Store::change_data.
        # The original settings and notebook must survive all three languages.
        $original=$prefs
        $savedHash=(Get-FileHash -LiteralPath $original).Hash
        $profile=Join-Path $run 'LeafNote Data'
        [void][IO.Directory]::CreateDirectory($profile)
        $prefs=Join-Path $profile 'leafnote.db'
        Copy-Item -LiteralPath $original -Destination $prefs
        ConvertTo-Json -InputObject $profile -Compress | Set-Content -LiteralPath "$data/profile-location.json" -Encoding utf8NoBOM
    } else {
        if ((Get-FileHash -LiteralPath $original).Hash -ne $savedHash) {throw 'Previous settings changed'}
        if ((Test-Path -LiteralPath "$profile/Notes") -or
            !(Test-Path -LiteralPath (Join-Path $notes ($sticky.$tag+'.md')) -PathType Leaf)) {
            throw 'A profile change must keep the original notebook'
        }
        "$tag verified redirected settings, original notebook, main and sticky titles, 5 extensions, exact names, BOM and SHA-256"
    }
}
"Verified build $((Get-FileHash -LiteralPath $exe).Hash)"
