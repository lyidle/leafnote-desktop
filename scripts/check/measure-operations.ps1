#Requires -Version 7.4
# Repeat the release tests on temporary libraries. All logs stay under target.
[CmdletBinding()]
param(
    [ValidateSet('x64','x86')][string[]]$Arch = @('x64','x86'),
    [ValidateRange(1,9)][int]$Trials = 5
)
$ErrorActionPreference = 'Stop'
if (!$env:NATIVE_QA_DESKTOP) {
    . "$PSScriptRoot/../dev/direct.ps1"
    Start-DirectCheck $PSCommandPath $PSBoundParameters
    return
}
& "$PSScriptRoot/../dev/desktop.ps1" -Probe
. "$PSScriptRoot/../lib/windows-tools.ps1"
$root = (Resolve-Path -LiteralPath "$PSScriptRoot/../..").ProviderPath
$target = Join-Path $root 'target'
if (!$IsWindows -or [Runtime.InteropServices.RuntimeInformation]::OSArchitecture -ne 'X64') {
    throw 'This measurement uses a Windows x64 build host'
}
if (!$Arch.Count -or @($Arch | Sort-Object -Unique).Count -ne $Arch.Count) { throw 'Choose each target once' }
foreach ($dir in $target,"$target/measure","$target/validation") {
    [void][IO.Directory]::CreateDirectory($dir)
    if ((Get-Item -LiteralPath $dir -Force).Attributes -band [IO.FileAttributes]::ReparsePoint) {
        throw "Redirected build directory $dir"
    }
}
$stage = Join-Path "$target/measure" ([guid]::NewGuid().ToString('N'))
[void][IO.Directory]::CreateDirectory($stage)
$report = [ordered]@{
    RequestsPerSearch=9
    Files=2000
    Trials=$Trials
    AppSha=[ordered]@{}
    Samples=@()
}

function ConvertTo-LeafNoteMilliseconds([string]$Time) {
    if ($Time -cnotmatch '^([\d.]+)(ns|µs|ms|s)$') { throw "Unexpected duration $Time" }
    $number = [double]::Parse($Matches[1],[Globalization.CultureInfo]::InvariantCulture)
    $factor = @{ns=0.000001;'µs'=0.001;ms=1;s=1000}[$Matches[2]]
    [Math]::Round($number*$factor,6)
}

function Read-LeafNoteOperations([string]$Label,[int]$Trial,[string]$Text,[long]$ProgramBytes) {
    if ($Text -notmatch 'test result: ok\. (\d+) passed; 0 failed; 0 ignored;') { throw 'Incomplete tests' }
    $sample=[ordered]@{ Arch=$Label;Trial=$Trial;TestsPassed=[int]$Matches[1] }
    $cpu = (Get-LeafNoteWindowsTarget $Label).Split('-')[0]
    if ($Text -notmatch "install $cpu · binary (\d+) B \+ receipt (\d+) B = (\d+) B") { throw "Missing $Label deployment result" }
    $sample.ReceiptBytes=[long]$Matches[2]
    $sample.InstalledBytes=[long]$Matches[3]
    if ([long]$Matches[1] -ne $ProgramBytes -or $sample.InstalledBytes -ne $sample.ReceiptBytes+$ProgramBytes) {
        throw 'Installed byte count and executable disagree'
    }
    if ($Text -notmatch 'file count 2000 · scan (\S+) · index (\S+) · (\d+) bytes') { throw 'Missing index result' }
    $sample.ScanMs=ConvertTo-LeafNoteMilliseconds $Matches[1]
    $sample.BuildMs=ConvertTo-LeafNoteMilliseconds $Matches[2]
    $sample.IndexBytes=[long]$Matches[3]
    foreach ($query in 'filename','stream','indexed') {
        if ($Text -notmatch "$query · median (\S+) · max (\S+)") { throw "Missing query $query" }
        $sample[$query+'MedianMs']=ConvertTo-LeafNoteMilliseconds $Matches[1]
        $sample[$query+'MaxMs']=ConvertTo-LeafNoteMilliseconds $Matches[2]
    }
    if ($Text -notmatch 'long note (\d+) bytes · first page (\d+) bytes · read \+ outline (\S+)') { throw 'Missing page result' }
    $sample.DocumentBytes=[long]$Matches[1]
    $sample.PageBytes=[int]$Matches[2]
    $sample.FirstPageMs=ConvertTo-LeafNoteMilliseconds $Matches[3]
    if ($Text -notmatch 'per edit/undo (\S+)') { throw 'Missing edit result' }
    $sample.EditUndoUs=[Math]::Round((ConvertTo-LeafNoteMilliseconds $Matches[1])*1000,4)
    if ($Text -notmatch 'scrub · first end (\S+) · indexed jump (\S+)') { throw 'Missing scrollbar result' }
    $sample.FirstSeekEndMs=ConvertTo-LeafNoteMilliseconds $Matches[1]
    $sample.RepeatSeekMs=ConvertTo-LeafNoteMilliseconds $Matches[2]
    if ($Text -notmatch 'mixed · 2000 files · index (\S+) · (\d+) bytes') { throw 'Missing second index result' }
    $sample.MixedBuildMs=ConvertTo-LeafNoteMilliseconds $Matches[1]
    $sample.MixedIndexBytes=[long]$Matches[2]
    $sample.MixedQueries=[ordered]@{}
    foreach ($row in [Regex]::Matches($Text,'mixed · (.+?) · (\d+) hits · (\d+) candidates · median (\S+)')) {
        $sample.MixedQueries[$row.Groups[1].Value]=[ordered]@{
            Matches=[int]$row.Groups[2].Value
            Candidates=[int]$row.Groups[3].Value
            MedianMs=ConvertTo-LeafNoteMilliseconds $row.Groups[4].Value
        }
    }
    if ($sample.MixedQueries.Count -ne 4) { throw 'Incomplete mixed-query measurements' }
    [pscustomobject]$sample
}
$prior = $env:CARGO_ENCODED_RUSTFLAGS
Push-Location -LiteralPath $root
try {
    $flags=@{}
    $binaries=@{}
    foreach ($label in $Arch) {
        $triple=Get-LeafNoteWindowsTarget $label
        $binaries[$label]="$target/$triple/package/leafnote.exe"
        $report.AppSha[$label]=(Get-FileHash -LiteralPath $binaries[$label]).Hash
        $flags[$label]=Get-LeafNoteWindowsFlags $root $label
    }
    foreach ($trial in 1..$Trials) {
        $order=$Arch.Clone()
        if ($trial % 2 -eq 0) { [Array]::Reverse($order) }
        foreach ($label in $order) {
            $triple=Get-LeafNoteWindowsTarget $label
            $env:CARGO_ENCODED_RUSTFLAGS=$flags[$label]
            $log=Join-Path $stage "$label-$trial.log"
            $suite=if ($trial -eq 1) {'--include-ignored'} else {'--ignored'}
            cargo test --offline --locked --release --target $triple --target-dir target/validation -j 3 -- $suite --nocapture --test-threads=1 *> $log
            if ($LASTEXITCODE) { throw "Release tests failed in $log" }
            $sample=Read-LeafNoteOperations $label $trial (Get-Content -LiteralPath $log -Raw) (Get-Item -LiteralPath $binaries[$label]).Length
            $report.Samples+=$sample
            $sample | ConvertTo-Json -Compress -Depth 5
            $report | ConvertTo-Json -Depth 6 | Set-Content -LiteralPath "$stage/report.json" -Encoding utf8NoBOM
        }
    }
    foreach ($label in $Arch) {
        if ((Get-FileHash -LiteralPath $binaries[$label]).Hash -ne $report.AppSha[$label]) { throw 'Program changed during measurement' }
    }
} finally {
    $env:CARGO_ENCODED_RUSTFLAGS=$prior
    Pop-Location
}
Write-Output "Report $stage/report.json"
