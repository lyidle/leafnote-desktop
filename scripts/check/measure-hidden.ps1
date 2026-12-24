#Requires -Version 7.4
# Offscreen, debug-only GPUI samples. The wizard preview never installs files.
[CmdletBinding()]
param(
    [ValidateSet('welcome','sticky','pictures','long','tabs','setup','folded','restored')][string[]]$Cases=@('welcome','sticky','pictures'),
    [ValidatePattern('^leafnote(?:-[a-z0-9-]+)?\.exe$')][string]$Binary='leafnote.exe'
)
$ErrorActionPreference='Stop'
if (!$env:NATIVE_QA_DESKTOP) {
    . "$PSScriptRoot/../dev/direct.ps1"
    Start-DirectCheck $PSCommandPath $PSBoundParameters
    return
}
& "$PSScriptRoot/../dev/desktop.ps1" -Probe
if (!$IsWindows) { throw 'Windows process counters required' }
. "$PSScriptRoot/../lib/window.ps1"
. "$PSScriptRoot/../lib/window-metrics.ps1"
$root=(Resolve-Path -LiteralPath "$PSScriptRoot/../..").Path
$program=Join-Path $root "target/debug/$Binary"
foreach ($path in "$root/target","$root/target/debug",$program) {
    if ((Get-Item -LiteralPath $path -Force).Attributes -band [IO.FileAttributes]::ReparsePoint) {
        throw "Redirected path $path"
    }
}
node -e "let b=require('fs').readFileSync(process.argv[1]); if(!b.includes('LEAFNOTE_IDLE_READY') || !b.includes('LEAFNOTE_QA_IDLE')) process.exit(1)" $program
if ($LASTEXITCODE) { throw 'Run cargo build --locked --features qa --bin leafnote first' }
$id='idle-'+[guid]::NewGuid().ToString('N')
$out=Join-Path $root "target/$id"
[void][IO.Directory]::CreateDirectory($out)

function Assert-LeafNoteOffscreen([Diagnostics.Process]$App) {
    $frames=@([LeafNoteWindowProbe]::Owned($App.Id) | Where-Object {
        [LeafNoteWindowProbe]::Class($_) -eq 'Zed::Window'
    })
    if ($App.Path -ne $program -or $frames.Count -ne 1 -or [LeafNoteWindowProbe]::IsWindowVisible($frames[0])) {
        throw 'Expected a single hidden QA window'
    }
}

foreach ($case in $Cases) {
    $log=Join-Path $out "$case.log"
    $options=@{
        FilePath=$program
        WorkingDirectory=$out
        ArgumentList=if ($case -eq 'setup') { '--snap-setup' } else { '--snapshots' }
        WindowStyle='Hidden'
        RedirectStandardError=$log
        RedirectStandardOutput="$log.out"
        Environment=@{
            LEAFNOTE_NO_ACTIVATE='1'
            LEAFNOTE_QA_IDLE=$case
            LEAFNOTE_QA_RUN="$id-$case"
            LEAFNOTE_QA_LOCALE='zh-CN'
            LEAFNOTE_DATA="$out/$case"
            TMP=$out
            TEMP=$out
        }
        PassThru=$true
    }
    $app=Start-Process @options
    try {
        $timer=[Diagnostics.Stopwatch]::StartNew()
        do {
            if ($app.WaitForExit(100) -or $timer.Elapsed.TotalSeconds -gt 45) {
                throw "Idle scene did not load. Inspect $log"
            }
        } until (Select-String -LiteralPath $log -SimpleMatch 'LEAFNOTE_IDLE_READY' -Quiet)
        Assert-LeafNoteOffscreen $app
        $a=Get-LeafNoteGpuTime $app.Id
        $app.Refresh()
        $cpu=$app.TotalProcessorTime.TotalMilliseconds
        $timer.Restart()
        if ($app.WaitForExit(10000)) { throw 'Unexpected exit during idle sample' }
        $app.Refresh()
        $elapsed=$timer.Elapsed.TotalSeconds
        $ms=$app.TotalProcessorTime.TotalMilliseconds-$cpu
        $b=Get-LeafNoteGpuTime $app.Id
        $gpu=$null
        foreach ($name in $a.Keys) {
            if ($b.ContainsKey($name)) {
                $load=100*($b[$name]-$a[$name])/1e7/$timer.Elapsed.TotalSeconds
                if ($null -eq $gpu -or $load -gt $gpu) { $gpu=[Math]::Round($load,4) }
            }
        }
        $memory=Get-LeafNoteVideoMemory $app.Id
        $private=Get-CimInstance Win32_PerfRawData_PerfProc_Process -Filter "IDProcess=$($app.Id)"
        Assert-LeafNoteOffscreen $app
        $sample=[ordered]@{
            Binary=$Binary; Case=$case; Visible=$false; Seconds=[Math]::Round($elapsed,3)
            CPUms=[Math]::Round($ms,2)
            CpuMachinePct=[Math]::Round($ms/10/$elapsed/[Environment]::ProcessorCount,4)
            GpuBusiestPct=$gpu; GpuDedicatedMiB=$memory.Dedicated; GpuSharedMiB=$memory.Shared
            WorkingSetMiB=[Math]::Round($app.WorkingSet64/1MB,2)
            PrivateWorkingSetMiB=if($null -ne $private.WorkingSetPrivate){[Math]::Round($private.WorkingSetPrivate/1MB,2)}
            PrivateMiB=[Math]::Round($app.PrivateMemorySize64/1MB,2)
            PeakWorkingSetMiB=[Math]::Round($app.PeakWorkingSet64/1MB,2)
        }
    } finally {
        # The QA scene requests a normal shutdown on its own after 16 seconds.
        if (!$app.WaitForExit(24000)) { throw "QA did not shut down. Inspect $log" }
    }
    if ($app.ExitCode) { throw "QA failed. Inspect $log" }
    $sample | ConvertTo-Json -Compress | Tee-Object -FilePath "$out/report.jsonl" -Append
}
"Report $out/report.jsonl"
