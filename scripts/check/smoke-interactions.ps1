#Requires -Version 7.4
# Exercise only this process's native GPUI windows in an isolated notebook.
[CmdletBinding()]
param(
    [ValidateSet('x64','x86','arm64')][string]$Arch='x64',
    [switch]$DebugBinary,
    [switch]$CheckCaret
)
$ErrorActionPreference='Stop'
if (!$env:NATIVE_QA_DESKTOP) {
    . "$PSScriptRoot/../dev/direct.ps1"
    Start-DirectCheck $PSCommandPath $PSBoundParameters
    return
}
& "$PSScriptRoot/../dev/desktop.ps1" -Probe
. "$PSScriptRoot/../lib/windows-tools.ps1"
. "$PSScriptRoot/../lib/window.ps1"
. "$PSScriptRoot/../lib/sticky-probe.ps1"
if (-not (Test-LeafNoteWindowsHost $Arch)) { throw "Test $Arch on matching hardware" }
$base=(Resolve-Path -LiteralPath "$PSScriptRoot/../../target").ProviderPath
if ((Get-Item -LiteralPath $base -Force).Attributes -band [IO.FileAttributes]::ReparsePoint) { throw 'Unexpected target path' }
$source=if ($DebugBinary) { "$base/debug/leafnote.exe" } else { "$base/$(Get-LeafNoteWindowsTarget $Arch)/package/leafnote.exe" }
$exe=(Resolve-Path -LiteralPath $source).ProviderPath
$run=Join-Path $base ('interaction-'+[Guid]::NewGuid().ToString('N'))
$data=Join-Path $run 'data'
$notes=Join-Path $data 'Notes'
[void][IO.Directory]::CreateDirectory($notes)
'{"minimize_to_tray":false,"auto_save":[true,true]}' | node --disable-warning=ExperimentalWarning "$PSScriptRoot/../lib/fixture.mjs" write "$data/leafnote.db"
if ($LASTEXITCODE) {throw 'Failed to seed isolated profile'}
$note=Join-Path $notes '勾选和定位.md'
$initial="- [ ] 第一项" + [Environment]::NewLine + ("- [ ] 旅行手册里的另一项" + [Environment]::NewLine)*30000
[IO.File]::WriteAllText($note,$initial)
$initialHash=(Get-FileHash -LiteralPath $note).Hash
$parameters=@{
    FilePath=$exe
    WindowStyle='Hidden'
    Environment=@{LEAFNOTE_DATA=$data; LEAFNOTE_NO_ACTIVATE=$(if ($CheckCaret) {$null} else {'1'})}
    WorkingDirectory=$run
    PassThru=$true
}
function Get-LeafNoteOwnedView {
    [LeafNoteWindowProbe]::Owned($app.Id) | Where-Object {
        [LeafNoteWindowProbe]::Class($_) -eq 'Zed::Window'
    }
}
function Wait-LeafNoteView([string]$Title,[IntPtr]$Except) {
    $clock=[Diagnostics.Stopwatch]::StartNew()
    do {
        if ($app.WaitForExit(80) -or $clock.ElapsedMilliseconds -gt 20000) {throw "No test window matching $Title"}
        $match=@(Get-LeafNoteOwnedView | Where-Object {
            $_ -ne $Except -and [LeafNoteWindowProbe]::Title($_) -like $Title -and
            ($CheckCaret -or [LeafNoteWindowProbe]::NoActivate($_)) -and
            ($Title -eq '*' -or [LeafNoteWindowProbe]::IsWindowVisible($_))
        })
    } while (!$match.Count)
    if ($app.Path -ne $exe -or $match.Count -ne 1) {throw "Unexpected test windows: $Title"}
    if (!$CheckCaret -and (Get-LeafNoteOwnedView) -contains [LeafNoteWindowProbe]::GetForegroundWindow()) {
        throw "A background test window took keyboard focus at $Title"
    }
    $match[0]
}
function Open-LeafNoteExtraWindow([string]$Argument) {
    $request=Start-Process @parameters -ArgumentList $Argument
    if (!$request.WaitForExit(15000) -or $request.ExitCode) {throw 'Forwarding failed'}
}
function Wait-LeafNoteContent([scriptblock]$MatchesContent,[string]$File=$note) {
    $clock=[Diagnostics.Stopwatch]::StartNew()
    $share=[IO.FileShare]::ReadWrite -bor [IO.FileShare]::Delete
    do {
        if ($app.WaitForExit(85) -or $clock.ElapsedMilliseconds -gt 8000) { throw "Did not find expected note contents in $File" }
        $stream=[IO.File]::Open($File,[IO.FileMode]::Open,[IO.FileAccess]::Read,$share)
        try {
            $reader=[IO.StreamReader]::new($stream,[Text.Encoding]::UTF8)
            try { $text=$reader.ReadToEnd() } finally { $reader.Dispose() }
        } finally { $stream.Dispose() }
    } while (!(& $MatchesContent $text))
    $text
}
$app=Start-Process @parameters -ArgumentList '--sticky'
try {
    $first=Wait-LeafNoteView '*' ([IntPtr]::Zero)
    Open-LeafNoteExtraWindow ('"' + $note + '"')
    $main=Wait-LeafNoteView '*勾选和定位*' $first
    if (![LeafNoteWindowProbe]::Close($first,$app.Id) -or $app.WaitForExit(1000)) {throw 'Cannot isolate workspace'}
    [LeafNoteEdgeProbe]::StandardLayout($app,$main)
    if ($CheckCaret) {
        . "$PSScriptRoot/../lib/caret-probe.ps1"
        Test-LeafNoteCaretBlink $app $main
    }
    [LeafNoteEdgeProbe]::Tap($app,$main,300,175)
    $done=Wait-LeafNoteContent {param($text) $text.StartsWith('- [x]')}
    if ($done -cne ('- [x]' + $initial.Substring(5))) {throw 'Checkbox changed unrelated bytes'}
    [LeafNoteEdgeProbe]::Tap($app,$main,300,175)
    [void](Wait-LeafNoteContent {param($text) $text -ceq $initial})
    if ((Get-FileHash -LiteralPath $note).Hash -ne $initialHash) {throw 'First task file hash changed'}
    'Checked and unchecked the first task, CRLF file restored byte-for-byte'
    [LeafNoteEdgeProbe]::Scrub($app,$main)
    [LeafNoteEdgeProbe]::Tap($app,$main,300,374)
    $middle=Wait-LeafNoteContent {param($text) $text.Contains('[x]')}
    $index=$middle.IndexOf('[x]')+1
    $ratio=$index/$initial.Length
    if ($ratio -lt 0.60 -or $ratio -gt 0.66 -or $middle.Remove($index,1).Insert($index,' ') -cne $initial) {
        throw "Unexpected task or unrelated changes after drag: $ratio"
    }
    [LeafNoteEdgeProbe]::Tap($app,$main,300,374)
    [void](Wait-LeafNoteContent {param($text) $text -ceq $initial})
    if ((Get-FileHash -LiteralPath $note).Hash -ne $initialHash) {throw 'Distant task file hash changed'}
    "Distant checkbox at $([Math]::Round(100*$ratio,2)) percent toggled twice, SHA-256 restored"
    if (![LeafNoteWindowProbe]::SampleInput($main,$app.Id,'界')) {throw 'Cannot test new caret'}
    $moved=Wait-LeafNoteContent {param($text) $text.Contains('界')}
    $position=$moved.IndexOf('界') / $initial.Length
    if ([Math]::Abs($position-$ratio) -gt 0.001 -or $moved.Replace('界','') -cne $initial) {
        throw "Unexpected position or text after drag: $position"
    }
    "Drag to 63 percent verified, marker at $([Math]::Round($position*100,2)) percent"
    $callout=Join-Path $notes '类型切换.md'
    $sample="> [!TIP]+ 清晨的光线`r`n> 湖边散步`r`n> 阳光洒在水面。`r`n`r`n普通段落`r`n"
    [IO.File]::WriteAllText($callout,$sample)
    Open-LeafNoteExtraWindow ('"' + $callout + '"')
    if ((Wait-LeafNoteView '*类型切换*' ([IntPtr]::Zero)) -ne $main -or $app.WaitForExit(700)) {
        throw 'Expected a new tab in the test workspace'
    }
    [LeafNoteEdgeProbe]::Tap($app,$main,331,186)
    [LeafNoteEdgeProbe]::Tap($app,$main,331,186)
    if (![LeafNoteWindowProbe]::SampleInput($main,$app.Id,'WARNING')) {throw 'Cannot replace callout type'}
    [void](Wait-LeafNoteContent {param($text) $text -ceq $sample.Replace('TIP','WARNING')} $callout)
    'Double-clicked TIP, replaced only the type, preserved title, marker and body'

    $existing=@(Get-ChildItem -LiteralPath $notes -File -Filter '*.md').FullName
    Open-LeafNoteExtraWindow '--sticky'
    $sticky=Wait-LeafNoteView '*新建便签*' $main
    if ($app.WaitForExit(720)) {throw 'Missing visible sticky'}
    $fresh=@(Get-ChildItem -LiteralPath $notes -File -Filter '*.md' | Where-Object { $_.FullName -notin $existing })
    if ($fresh.Count -ne 1 -or $fresh[0].Length -ne 0) {throw 'Expected a new empty sticky'}
    $stickyFile=$fresh[0].FullName
    if (![LeafNoteWindowProbe]::SampleInput($sticky,$app.Id,'- [ ] 清点行李')) {throw 'Cannot type task'}
    [void](Wait-LeafNoteContent {param($text) $text -ceq '- [ ] 清点行李'} $stickyFile)
    [LeafNoteEdgeProbe]::Tap($app,$sticky,36,127)
    [void](Wait-LeafNoteContent {param($text) $text -ceq '- [x] 清点行李'} $stickyFile)
    [LeafNoteEdgeProbe]::Tap($app,$sticky,36,127)
    [void](Wait-LeafNoteContent {param($text) $text -ceq '- [ ] 清点行李'} $stickyFile)
    'Sticky checkbox checked and unchecked on disk'
    [LeafNoteEdgeProbe]::ResizeFolded($app,$main,$sticky)
} finally {
    if (!$app.HasExited -and $app.Path -eq $exe) {
        foreach ($h in Get-LeafNoteOwnedView) { [void][LeafNoteWindowProbe]::Close($h,$app.Id) }
        if (!$app.WaitForExit(15000)) {throw "Test window still open: $run"}
    }
}
if ($app.ExitCode) {throw 'Interaction test process failed'}
$cfg=node --disable-warning=ExperimentalWarning "$PSScriptRoot/../lib/fixture.mjs" read "$data/leafnote.db" | ConvertFrom-Json
if ($cfg.auto_hide -or $cfg.grip.length -ne 68 -or $cfg.grip.thickness -ne 14) {throw 'Settings were not saved'}
"Verified build $((Get-FileHash -LiteralPath $exe).Hash)"
'Checkbox, live drag, resizing a folded sticky, resetting and disabling auto-hide passed'
