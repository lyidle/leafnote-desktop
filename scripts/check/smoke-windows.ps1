#Requires -Version 7.4
# Run a copy with an empty private profile and verify forwarding and shutdown.
[CmdletBinding()]
param(
    [string]$Binary,
    [switch]$CheckInstaller,
    [switch]$PackageOnly,
    [switch]$CheckSticky,
    [ValidateSet('x64','arm64','x86')][string]$Arch = 'x64'
)
$ErrorActionPreference = 'Stop'
if (!$env:NATIVE_QA_DESKTOP) {
    . "$PSScriptRoot/../dev/direct.ps1"
    Start-DirectCheck $PSCommandPath $PSBoundParameters
    return
}
& "$PSScriptRoot/../dev/desktop.ps1" -Probe
. "$PSScriptRoot/../lib/window.ps1"
. "$PSScriptRoot/../lib/windows-tools.ps1"
if ($PackageOnly) {
    if ($CheckSticky) { throw 'Sticky windows require an interactive run' }
    $CheckInstaller=$true
}
if ($CheckInstaller -and $Binary) { throw 'Use -Arch with -CheckInstaller' }
if (!$Binary) {
    if (!(Test-LeafNoteWindowsHost $Arch)) { throw "Test $Arch on matching hardware" }
    $Binary = "$PSScriptRoot/../../target/$(Get-LeafNoteWindowsTarget $Arch)/package/leafnote.exe"
}
$base = Join-Path (Resolve-Path -LiteralPath "$PSScriptRoot/../..").Path 'target'
$run = Join-Path $base ('smoke-' + [guid]::NewGuid().ToString('N'))
if ((Get-Item -LiteralPath $base -Force).Attributes -band [IO.FileAttributes]::ReparsePoint) { throw 'Redirected build directory' }
$dir = Join-Path $run 'data'
[void][IO.Directory]::CreateDirectory($dir)
if ($CheckInstaller) {
    # Use only the matching build output and isolated copies. The launcher
    # extracts and verifies the application without invoking the wizard.
    $source = "$PSScriptRoot/../../dist/LeafNote-Windows-$Arch-Setup.exe"
    $reference = "$base/$(Get-LeafNoteWindowsTarget $Arch)/package/leafnote-setup.exe"
    $hash = (Get-FileHash -LiteralPath $reference).Hash
    if ((Get-FileHash -LiteralPath $source).Hash -ne $hash) { throw 'Installer changed' }
    foreach ($test in 'intact','incomplete','damaged') {
        $sample = Join-Path $run "$test-Setup.exe"
        Copy-Item -LiteralPath $source -Destination $sample
        if ((Get-FileHash -LiteralPath $sample).Hash -ne $hash) { throw 'Invalid test copy' }
        # Only change the final bytes of the compressed application, outside the PE.
        if ($test -ne 'intact') {
            $stream = [IO.File]::Open($sample,[IO.FileMode]::Open,[IO.FileAccess]::ReadWrite)
            try {
                if ($test -eq 'incomplete') { $stream.SetLength($stream.Length - 1) }
                else {
                    $stream.Position = $stream.Length - 128
                    $last = $stream.ReadByte()
                    $stream.Position--
                    $stream.WriteByte($last -bxor 1)
                }
            } finally { $stream.Dispose() }
        }
        $process = Start-Process -FilePath $sample -WindowStyle Hidden -WorkingDirectory $run -ArgumentList '--verify-package' -PassThru -Environment @{LEAFNOTE_NO_ACTIVATE='1';LEAFNOTE_DATA=$dir;TEMP=$run;TMP=$run}
        $expected = if ($test -eq 'intact') { 0 } else { 1 }
        if (!$process.WaitForExit(30000) -or $process.ExitCode -ne $expected) { throw "Setup test failed: $test" }
        if (Get-ChildItem -LiteralPath $run -Directory -Filter 'LeafNoteSetup-*') { throw 'Extraction not cleaned up' }
        if ([IO.Path]::GetDirectoryName((Resolve-Path -LiteralPath $sample).ProviderPath) -ne $run -or
            ((Get-Item -LiteralPath $sample -Force).Attributes -band [IO.FileAttributes]::ReparsePoint)) { throw 'Unexpected test path' }
        Remove-Item -LiteralPath $sample
    }
    'Installer verification accepted the intact copy and rejected incomplete and damaged copies.'
}
$exe = Join-Path $run 'LeafNote.exe'
Copy-Item -LiteralPath $Binary -Destination $exe
if ($PackageOnly) {
    # Both paths must return before GPUI starts. The invalid override also
    # prevents a window if the mixed-marker check ever regresses.
    $flag=Join-Path $dir 'portable.flag'
    $record=Join-Path $run '.leafnote-install.json'
    $row=Import-Csv -LiteralPath "$PSScriptRoot/../../locales/installer.tsv" -Delimiter ([char]9) |
        Where-Object { $_.'zh-CN' -clike '安装记录与便携标记冲突*' }
    $conflicts=@($row.PSObject.Properties.Value)
    foreach ($case in 'invalid-location','conflict') {
        if ($case -eq 'conflict') {
            [IO.File]::WriteAllText($flag,'1')
            [IO.File]::WriteAllText($record,'{}')
        }
        $log=Join-Path $run "$case.log"
        $p=Start-Process -FilePath $exe -WorkingDirectory $run -PassThru -WindowStyle Hidden -RedirectStandardError $log -Environment @{
            LEAFNOTE_NO_ACTIVATE='1'; LEAFNOTE_DATA='invalid-relative-path'; TEMP=$run; TMP=$run
        }
        if (!$p.WaitForExit(15000) -or $p.ExitCode -ne 1) { throw "Unexpected startup result for $case" }
        $detail=[IO.File]::ReadAllText($log).Trim()
        if (($case -eq 'invalid-location' -and !$detail.Contains('LEAFNOTE_DATA')) -or
            ($case -eq 'conflict' -and $detail -cnotin $conflicts)) {
            throw "Wrong startup error for $case"
        }
    }
    if ([IO.File]::ReadAllText($flag) -cne '1' -or [IO.File]::ReadAllText($record) -cne '{}' -or
        (Get-ChildItem -LiteralPath $dir -Force | Where-Object Name -ne 'portable.flag') -or
        (Test-Path -LiteralPath "$run/invalid-relative-path")) { throw 'Startup failure changed the fixture' }
    "Verified $Arch startup exit 1 for invalid location and mixed markers, no wizard launched."
    "Verified build $((Get-FileHash -LiteralPath $exe).Hash)"
    return
}
[IO.File]::WriteAllText((Join-Path $dir 'portable.flag'),'1')
'{"minimize_to_tray":false}' | node --disable-warning=ExperimentalWarning "$PSScriptRoot/../lib/fixture.mjs" write "$dir/leafnote.db"
if ($LASTEXITCODE) {throw 'Failed to seed isolated profile'}
$note = Join-Path $run '开窗测试 1.md'
[IO.File]::WriteAllText($note,'# 一份笔记')
$params = @{
    FilePath=$exe
    WindowStyle='Hidden'
    Environment=@{LEAFNOTE_NO_ACTIVATE='1';LEAFNOTE_DATA=$null}
    WorkingDirectory=$run
    PassThru=$true
}
$list = [Collections.Generic.List[Diagnostics.Process]]::new()
function Get-LeafNoteTestWindows([Diagnostics.Process]$App) {
    [LeafNoteWindowProbe]::Owned($App.Id) | Where-Object { [LeafNoteWindowProbe]::Class($_) -eq 'Zed::Window' }
}
function Read-LeafNoteTestNote([string]$Path) {
    # Keep Windows atomic replacement available while the test polls the
    # destination. File.ReadAllText opens without FILE_SHARE_DELETE.
    $share = [IO.FileShare]::ReadWrite -bor [IO.FileShare]::Delete
    $file = [IO.File]::Open($Path,[IO.FileMode]::Open,[IO.FileAccess]::Read,$share)
    try {
        $reader = [IO.StreamReader]::new($file,[Text.Encoding]::UTF8)
        try { $reader.ReadToEnd() } finally { $reader.Dispose() }
    } finally { $file.Dispose() }
}
try {
    $app = Start-Process @params
    $list.Add($app)
    $wait = [Diagnostics.Stopwatch]::StartNew()
    while (!(Get-LeafNoteTestWindows $app)) {
        if ($app.WaitForExit(80) -or $wait.Elapsed.TotalSeconds -gt 20) { throw 'No app window' }
    }
    $opened = Start-Process @params -ArgumentList ('"' + $note + '"')
    $list.Add($opened)
    if (!$opened.WaitForExit(15000) -or $opened.ExitCode -ne 0) { throw 'Second process failed to forward the file' }
    [void]$app.WaitForExit(1000)
    $titles = @(Get-LeafNoteTestWindows $app | ForEach-Object { [LeafNoteWindowProbe]::Title($_) })
    if ($titles.Count -ne 1 -or $titles[0] -notlike '*开窗测试 1.md*') { throw "Wrong primary window: $titles" }
    $memo = Start-Process @params -ArgumentList '--sticky'
    $list.Add($memo)
    if (!$memo.WaitForExit(15000) -or $memo.ExitCode -ne 0) { throw 'Could not open a sticky' }
    [void]$app.WaitForExit(1300)
    $titles = @(Get-LeafNoteTestWindows $app | ForEach-Object { [LeafNoteWindowProbe]::Title($_) })
    if ($titles.Count -ne 2 -or !($titles -like '*新建便签*')) { throw "Missing sticky: $titles" }
    $sticky = @(Get-LeafNoteTestWindows $app | Where-Object { [LeafNoteWindowProbe]::Title($_) -like '*新建便签*' })
    $files = @(Get-ChildItem -LiteralPath "$dir/Notes" -File -Filter '*.md')
    if ($sticky.Count -ne 1 -or $files.Count -ne 1 -or $files[0].Length -ne 0 -or $app.Path -ne $exe) {
        throw 'Expected a fresh sticky in the test profile'
    }
    if ($sticky -contains [LeafNoteWindowProbe]::GetForegroundWindow()) {throw 'Sticky took keyboard focus'}
    $text = '# 湖畔 · LeafNote 你好🍀'
    $inputTime = [Diagnostics.Stopwatch]::StartNew()
    if (![LeafNoteWindowProbe]::SampleInput($sticky[0],$app.Id,$text)) { throw 'Cannot enter test text' }
    do {
        if ($app.WaitForExit(60)) { throw 'Application exited while entering text' }
        try { $body = Read-LeafNoteTestNote $files[0].FullName } catch { $body = $null }
    } while ($body -cne $text -and $inputTime.Elapsed.TotalSeconds -lt 8)
    if ($body -cne $text) { throw 'The private test note did not autosave the expected UTF-8 text.' }
    if ([IO.File]::ReadAllText($note) -cne '# 一份笔记') { throw 'Unexpected main document change' }
    $inputTime.Stop()
    if ($CheckSticky) {
        . "$PSScriptRoot/../lib/sticky-probe.ps1"
        [LeafNoteEdgeProbe]::Exercise($app,$sticky[0])
        # After three round trips through the grip, the same editor must
        # still accept text at the same caret in the original file.
        # Simulate a short-lived reader without delete sharing over the
        # normal 900 ms autosave. Only the private test note is opened.
        $reader=[IO.File]::Open($files[0].FullName,[IO.FileMode]::Open,[IO.FileAccess]::Read,[IO.FileShare]::Read)
        try {
            if (![LeafNoteWindowProbe]::SampleInput($sticky[0],$app.Id,'。')) { throw 'Cannot edit restored note' }
            if ($app.WaitForExit(955)) { throw 'Unexpected exit with a concurrent reader' }
        } finally { $reader.Dispose() }
        $text+='。'
        $saveWatch=[Diagnostics.Stopwatch]::StartNew()
        do {
            if ($app.WaitForExit(65)) { throw 'Unexpected exit after restore' }
            try { $body=Read-LeafNoteTestNote $files[0].FullName } catch { $body=$null }
        } while ($body -cne $text -and $saveWatch.Elapsed.TotalSeconds -lt 10)
        if ($body -cne $text) { throw 'Caret or document changed after restore' }
        'The restored sticky autosaved after the temporary reader closed.'
        $second = Start-Process @params -ArgumentList '--sticky'
        $list.Add($second)
        if (!$second.WaitForExit(15000) -or $second.ExitCode -ne 0) { throw 'Second sticky failed' }
        $timeout = [Diagnostics.Stopwatch]::StartNew()
        do {
            if ($app.WaitForExit(90)) { throw 'Application closed while adding a sticky' }
            $other = @(Get-LeafNoteTestWindows $app | Where-Object {
                $_ -ne $sticky[0] -and [LeafNoteWindowProbe]::Title($_) -like '*新建便签*'
            })
        } while (!$other.Count -and $timeout.Elapsed.TotalSeconds -lt 12)
        if ($other.Count -ne 1) { throw 'Missing second sticky' }
        [void]$app.WaitForExit(700)
        [LeafNoteEdgeProbe]::Together($app,$sticky[0],$other[0])
        $cfg = node --disable-warning=ExperimentalWarning "$PSScriptRoot/../lib/fixture.mjs" read "$dir/leafnote.db" | ConvertFrom-Json
        if (!$cfg.sync_mode -or !$cfg.sync -or !$cfg.auto_hide -or $cfg.profiles.Count -ne 2 -or
            $cfg.profiles[0].mode -ne $cfg.profiles[1].mode -or $cfg.profiles[0].mode -notin 'Light','Dark') {
            throw 'The saved mode and sticky preferences do not match the windows'
        }
        $titles = @(Get-LeafNoteTestWindows $app | ForEach-Object { [LeafNoteWindowProbe]::Title($_) })
    }
    $app.Refresh()
    [pscustomobject]@{
        AppBytes=(Get-Item -LiteralPath $exe).Length
        Windows=$titles
        WorkingSetMiB=[Math]::Round($app.WorkingSet64/1MB,2)
        InputAndSaveMs=$inputTime.ElapsedMilliseconds
        Data=$dir
    } | ConvertTo-Json
} finally {
    foreach ($proc in $list) {
        if ($proc.HasExited -or $proc.Path -ne $exe) { continue }
        # A sticky may finish closing on a later turn than its owner. Recheck only this isolated copy.
        $end = [Diagnostics.Stopwatch]::StartNew()
        do {
            foreach ($h in [LeafNoteWindowProbe]::Owned($proc.Id)) {
                if ([LeafNoteWindowProbe]::Class($h) -in @('Zed::Window','#32770')) { [void][LeafNoteWindowProbe]::Close($h,$proc.Id) }
            }
        } until ($proc.WaitForExit(950) -or $end.ElapsedMilliseconds -ge 11000 -or $proc.Path -ne $exe)
        if (!$proc.HasExited) { throw "Could not close test process $($proc.Id)" }
    }
}
if ($app.ExitCode -ne 0) { throw "Unexpected shutdown $($app.ExitCode)" }
if (!(Test-Path -LiteralPath "$dir/leafnote.db")) { throw 'Missing private configuration' }
if (Get-ChildItem -LiteralPath "$dir/open-requests" -Filter '*.open') { throw 'Mailbox still has requests' }
if ([IO.File]::ReadAllText($files[0].FullName) -cne $text) { throw 'Saved note changed at shutdown' }
if ($CheckSticky) {
    # Exercise custom geometry and opt-out in a different private profile. A custom
    # sticky-only theme distinguishes mode sync from style sync.
    $profile = Join-Path $run 'custom'
    [void][IO.Directory]::CreateDirectory($profile)
    $settings = Join-Path $profile 'leafnote.db'
    $pref = node --disable-warning=ExperimentalWarning "$PSScriptRoot/../lib/fixture.mjs" read "$dir/leafnote.db" | ConvertFrom-Json -AsHashtable
    # The custom sticky palette below deliberately opts out of palette linking.
    $pref.sync = $false
    $pref.profiles[0].mode = 'Dark'
    $pref.profiles[1].mode = 'Dark'
    $accent = 0x73D7AC
    $paper = 0x273536
    $sub = 0xBCD123
    $pref.profiles[1].colors.active = 'Mint'
    $tune = @{
        tone=0; flip=$false; contrast=0; format=0
        overrides=@(
            @($null,$null,$null,$null,$null,$null),
            @($null,$null,$sub,$null,$null,$paper)
        )
    }
    $pref.profiles[1].colors.saved = @(@{name='Mint';color=$accent;tune=$tune})
    if ($pref.grip.length -ne 68 -or $pref.grip.thickness -ne 14 -or !$pref.sync_mode -or !$pref.auto_hide) {
        throw 'Incorrect default grip or display settings'
    }
    $pref.grip.length = 113
    $pref.grip.thickness = 19
    $params.Environment = @{LEAFNOTE_NO_ACTIVATE='1';LEAFNOTE_DATA=$profile}
    foreach ($enabled in $true,$false) {
        if (!$enabled) {
            $pref.sync_mode = $false
            $pref.auto_hide = $false
            $pref.profiles[0].mode = 'Light'
            $pref.profiles[1].mode = 'Light'
        }
        $pref | ConvertTo-Json -Depth 15 | node --disable-warning=ExperimentalWarning "$PSScriptRoot/../lib/fixture.mjs" write $settings
        if ($LASTEXITCODE) {throw 'Failed to update isolated profile'}
        $single = Start-Process @params -ArgumentList '--sticky'
        try {
            $wait = [Diagnostics.Stopwatch]::StartNew()
            do {
                if ($single.WaitForExit(80) -or $wait.Elapsed.TotalSeconds -gt 20) { throw 'No standalone sticky' }
                $windows = @(Get-LeafNoteTestWindows $single)
            } while (!$windows.Count)
            if ($windows.Count -ne 1 -or $single.Path -ne $exe) { throw 'Expected one isolated sticky' }
            # STARTF_USESHOWWINDOW hides the first window on Windows. Open a
            # second sticky via normal forwarding, then close only the first.
            $first = $windows[0]
            $next = Start-Process @params -ArgumentList '--sticky'
            if (!$next.WaitForExit(10000) -or $next.ExitCode -ne 0) { throw 'Standalone forwarding failed' }
            do {
                if ($single.WaitForExit(60) -or $wait.Elapsed.TotalSeconds -gt 30) { throw 'No visible sticky' }
                $windows = @(Get-LeafNoteTestWindows $single | Where-Object {
                    $_ -ne $first -and [LeafNoteWindowProbe]::IsWindowVisible($_)
                })
            } while (!$windows.Count)
            if ($windows.Count -ne 1 -or ![LeafNoteWindowProbe]::Close($first,$single.Id)) {
                throw 'Expected to keep the second standalone sticky open'
            }
            # Close posts WM_CLOSE. Wait for the first HWND to disappear and
            # the new note to acquire its document title after watch_dock.
            $ready = [Diagnostics.Stopwatch]::StartNew()
            do {
                if ($single.WaitForExit(80) -or $ready.ElapsedMilliseconds -gt 10000) {
                    throw 'Standalone sticky did not finish opening its test document'
                }
                $remaining = @(Get-LeafNoteTestWindows $single)
            } until ($remaining.Count -eq 1 -and $remaining[0] -eq $windows[0] -and
                [LeafNoteWindowProbe]::IsWindowVisible($windows[0]) -and
                [LeafNoteWindowProbe]::Title($windows[0]) -like '*.md · *')
            if ($windows -contains [LeafNoteWindowProbe]::GetForegroundWindow()) {throw 'Standalone sticky took keyboard focus'}
            [LeafNoteEdgeProbe]::Preferences($single,$windows[0],$enabled,$paper,$sub)
        } finally {
            if (!$single.HasExited -and $single.Path -eq $exe) {
                foreach ($h in Get-LeafNoteTestWindows $single) {
                    [void][LeafNoteWindowProbe]::Close($h,$single.Id)
                }
                if (!$single.WaitForExit(11000)) { throw 'Standalone sticky did not close' }
            }
        }
        if ($single.ExitCode -ne 0) { throw 'Standalone sticky failed' }
        $pref = node --disable-warning=ExperimentalWarning "$PSScriptRoot/../lib/fixture.mjs" read $settings | ConvertFrom-Json -AsHashtable
        $main = if ($enabled) { 'Dark' } else { 'Light' }
        if ($pref.grip.length -ne 113 -or $pref.grip.thickness -ne 19 -or
            $pref.sync_mode -ne $enabled -or $pref.auto_hide -ne $enabled -or $pref.sync -or
            $pref.profiles[0].mode -ne $main -or $pref.profiles[1].mode -ne 'Dark' -or
            $pref.profiles[0].colors.saved.Count -or $pref.profiles[1].colors.active -cne 'Mint' -or
            $pref.profiles[1].colors.saved[0].color -ne $accent) {
            throw "Incorrect saved mode or swatches after standalone launch (enabled=$enabled)"
        }
    }
    'Independent modes, custom paper and icon and disabled auto-hide passed'
}
if ([IO.Path]::GetDirectoryName($run) -eq $base -and [IO.Path]::GetFileName($run) -match '^smoke-[0-9a-f]{32}$' -and
    !((Get-Item -LiteralPath $run -Force).Attributes -band [IO.FileAttributes]::ReparsePoint) -and
    !((Get-Item -LiteralPath $exe -Force).Attributes -band [IO.FileAttributes]::ReparsePoint) -and
    (Get-FileHash -LiteralPath $exe).Hash -eq (Get-FileHash -LiteralPath $Binary).Hash) {
    Remove-Item -LiteralPath $exe
}
'Forwarding, CJK and emoji input, separate sticky autosave and graceful shutdown passed'
