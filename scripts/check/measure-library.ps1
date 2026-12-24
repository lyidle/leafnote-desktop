#Requires -Version 7.4
# Compare opening a single sticky or the default file list after an offline
# import. No existing data is used. Run only trusted LeafNote builds.
[CmdletBinding()]
param(
    [ValidateSet('x64','arm64','x86')][string]$Arch = 'x64',
    [ValidateRange(1,10000)][int]$Count = 2000,
    [ValidateRange(1,9)][int]$Trials = 3,
    [ValidateRange(3,30)][int]$Seconds = 5,
    [string]$Baseline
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
if (!$IsWindows -or !(Test-LeafNoteWindowsHost $Arch)) { throw "Cannot run $Arch on this host" }
$root = (Resolve-Path -LiteralPath "$PSScriptRoot/../..").ProviderPath
$target = (Resolve-Path -LiteralPath "$root/target").ProviderPath
$out = Join-Path $target 'measure'
foreach ($path in $target,$out) {
    [void][IO.Directory]::CreateDirectory($path)
    if ((Get-Item -LiteralPath $path -Force).Attributes -band [IO.FileAttributes]::ReparsePoint) { throw "Redirected path $path" }
}
$builds = [ordered]@{ Current = "$target/$(Get-LeafNoteWindowsTarget $Arch)/package/leafnote.exe" }
if ($Baseline) {
    $path = (Resolve-Path -LiteralPath $Baseline).ProviderPath
    if (!$path.StartsWith("$target\",[StringComparison]::OrdinalIgnoreCase) -or
        [IO.Path]::GetFileName($path) -ine 'leafnote.exe') {
        throw 'Compare a trusted copy of the earlier LeafNote.exe below target only'
    }
    $builds.Baseline = $path
}
$hashes = [ordered]@{}
foreach ($label in $builds.Keys) {
    $hashes[$label] = (Get-FileHash -LiteralPath $builds[$label]).Hash
}
$stage = Join-Path $out ([guid]::NewGuid().ToString('N'))
[void][IO.Directory]::CreateDirectory($stage)
# The store contains a valid index of an empty library. Simulate adding the
# notes while the app is closed. Neither mode has requested a content search.
$header = [Text.Encoding]::ASCII.GetBytes('LEAFIDX1')
$initial = [byte[]]($header + [Security.Cryptography.SHA256]::HashData($header))
$sample = "2026 年的第一份笔记 **风景** 与落叶，一条新观察。`n" * 20
$report = [ordered]@{
    Arch=$Arch
    HostArch=[Runtime.InteropServices.RuntimeInformation]::OSArchitecture.ToString()
    OS=[Environment]::OSVersion.Version.ToString()
    AppSha=$hashes
    ImportedFiles=$Count
    InitialIndexBytes=$initial.Length
    Trials=$Trials
    SecondsAfterHandle=$Seconds
    Samples=@()
}
function Measure-LeafNoteImport([string]$Label,[string]$Mode,[int]$Trial) {
    $fixture = Join-Path $stage ([guid]::NewGuid().ToString('N'))
    $profileDir = Join-Path $fixture 'data'
    $notes = Join-Path $profileDir 'Notes'
    [void][IO.Directory]::CreateDirectory($notes)
    [void][IO.Directory]::CreateDirectory("$profileDir/cache")
    [IO.File]::WriteAllText("$profileDir/portable.flag",'1')
    '{"minimize_to_tray":false}' | node --disable-warning=ExperimentalWarning "$PSScriptRoot/../lib/fixture.mjs" write "$profileDir/leafnote.db"
if ($LASTEXITCODE) {throw 'Failed to seed isolated profile'}
    $index = Join-Path $profileDir 'cache/search.lni'
    [IO.File]::WriteAllBytes($index,$initial)
    for ($i = 0; $i -lt $Count; $i++) {
        [IO.File]::WriteAllText((Join-Path $notes ('sample-{0:d4}.md' -f $i)), "# 观察笔记 $i`n`n$sample")
    }
    $exe = Join-Path $fixture 'LeafNote.exe'
    Copy-Item -LiteralPath $builds[$Label] -Destination $exe
    if ((Get-FileHash -LiteralPath $exe).Hash -ne $hashes[$Label]) { throw 'Binary changed during sampling' }
    $params = @{
        WindowStyle = 'Hidden'
        WorkingDirectory = $fixture
        PassThru = $true
        Environment = @{ LEAFNOTE_DATA = $profileDir; LEAFNOTE_NO_ACTIVATE = '1' }
    }
    if ($Mode -eq 'sticky') { $params.ArgumentList = '--sticky' }
    $timer = [Diagnostics.Stopwatch]::StartNew()
    $p = Start-Process -FilePath $exe @params
    try {
        do {
            if ($p.WaitForExit(35)) { throw "Unexpected exit $($p.ExitCode)" }
            $hwnd = [LeafNoteWindowProbe]::Owned($p.Id) | Where-Object {
                [LeafNoteWindowProbe]::Class($_) -eq 'Zed::Window'
            } | Select-Object -First 1
        } while (!$hwnd -and $timer.Elapsed.TotalSeconds -lt 20)
        if (!$hwnd) { throw 'No GPUI window handle' }
        $readyMs = $timer.ElapsedMilliseconds
        if ($p.WaitForExit(1000 * $Seconds)) { throw 'Window closed during sampling' }
        $p.Refresh()
        $io = [LeafNoteIoProbe+Counters]::new()
        if (![LeafNoteIoProbe]::GetProcessIoCounters($p.Handle,[ref]$io)) { throw 'No I/O counters' }
        $sampled = [ordered]@{
            Build=$Label
            Mode=$Mode
            Trial=$Trial
            Visible=[LeafNoteWindowProbe]::IsWindowVisible($hwnd)
            HandleMs=$readyMs
            ElapsedMs=$timer.ElapsedMilliseconds
            CPUms=[Math]::Round(1000*$p.CPU,2)
            WorkingSetMiB=[Math]::Round($p.WorkingSet64/1MB,2)
            PeakWorkingSetMiB=[Math]::Round($p.PeakWorkingSet64/1MB,2)
            PrivateMiB=[Math]::Round($p.PrivateMemorySize64/1MB,2)
            Reads=$io.Reads
            Writes=$io.Writes
            ReadBytes=$io.ReadBytes
            WrittenBytes=$io.WrittenBytes
            IndexBytes=(Get-Item -LiteralPath $index).Length
        }
    } finally {
        if (!$p.HasExited -and $p.Path -eq $exe) {
            foreach ($owned in [LeafNoteWindowProbe]::Owned($p.Id)) {
                if ([LeafNoteWindowProbe]::Class($owned) -eq 'Zed::Window') {
                    [void][LeafNoteWindowProbe]::Close($owned,$p.Id)
                }
            }
            if (!$p.WaitForExit(16000)) { throw "Measurement window did not close normally (PID $($p.Id))." }
        }
    }
    $sampled.ExitCode = $p.ExitCode
    if ($p.ExitCode -ne 0) { throw "Failed to close $Label" }
    if ($Label -eq 'Current' -and ![Linq.Enumerable]::SequenceEqual([IO.File]::ReadAllBytes($index),$initial)) {
        throw 'Unexpected index update without a content search'
    }
    $actual = (Resolve-Path -LiteralPath $fixture).ProviderPath
    if ($actual -ne $fixture -or [IO.Path]::GetRelativePath($out,$actual) -notmatch '^[0-9a-f]{32}\\[0-9a-f]{32}$' -or
        ((Get-Item -LiteralPath $stage -Force).Attributes -band [IO.FileAttributes]::ReparsePoint) -or
        ((Get-Item -LiteralPath $actual -Force).Attributes -band [IO.FileAttributes]::ReparsePoint) -or
        (Get-ChildItem -LiteralPath $actual -Recurse -Attributes ReparsePoint -Force)) {
        throw 'Unexpected fixture directory'
    }
    Remove-Item -LiteralPath $actual -Recurse -Force
    [pscustomobject]$sampled
}
foreach ($trial in 1..$Trials) {
    $labels = @($builds.Keys)
    if ($trial % 2) { [array]::Reverse($labels) }
    foreach ($mode in 'sticky','home') {
        foreach ($label in $labels) {
            $result = Measure-LeafNoteImport $label $mode $trial
            $report.Samples += $result
            $result | ConvertTo-Json -Compress
            $report | ConvertTo-Json -Depth 4 | Set-Content -LiteralPath "$stage/report.json" -Encoding utf8NoBOM
        }
    }
}
Write-Output "Report $stage/report.json"
