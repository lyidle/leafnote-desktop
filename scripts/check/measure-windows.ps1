#Requires -Version 7.4
# A short, opt-in local measurement. Only the copy below target is launched.
[CmdletBinding()]
param(
    [ValidateSet('x64','arm64','x86')][string]$Arch = 'x64',
    [ValidateRange(3,120)][int]$Seconds = 8,
    [string[]]$Cases = @('welcome','long','tabs','sticky','typing','setup'),
    # Optional directory below target containing a trusted previous release.
    [string]$BaselineDir,
    # Open the measured window from a temporary sticky. Exiting the main
    # window would also ask the other windows to close.
    [switch]$SecondWindow,
    [switch]$IncludeFolded,
    [ValidateRange(1,32)][int]$ImageCount = 6
)
$ErrorActionPreference = 'Stop'
if (!$env:NATIVE_QA_DESKTOP) {
    . "$PSScriptRoot/../dev/direct.ps1"
    Start-DirectCheck $PSCommandPath $PSBoundParameters
    return
}
& "$PSScriptRoot/../dev/desktop.ps1" -Probe
if (!$IsWindows) { throw 'Requires Windows' }
if ($IncludeFolded -and 'folded' -notin $Cases) { $Cases += 'folded' }
if ('folded' -in $Cases -or 'pictures' -in $Cases) {
    if (!$SecondWindow) { throw 'Use -SecondWindow for the folded sample' }
    . "$PSScriptRoot/../lib/sticky-probe.ps1"
}
. "$PSScriptRoot/../lib/window.ps1"
. "$PSScriptRoot/../lib/windows-tools.ps1"
if (!(Test-LeafNoteWindowsHost $Arch)) { throw "Cannot sample $Arch on this host" }
$root = (Resolve-Path -LiteralPath "$PSScriptRoot/../..").Path
$out = Join-Path $root 'target/measure'
[void][IO.Directory]::CreateDirectory($out)
if ((Get-Item -LiteralPath $out -Force).Attributes -band [IO.FileAttributes]::ReparsePoint) { throw 'Redirected measurement path' }
$stage = Join-Path $out ([guid]::NewGuid().ToString('N'))
$products = Join-Path $root 'dist'
if ($BaselineDir) {
    $products = (Resolve-Path -LiteralPath $BaselineDir).ProviderPath
    $target = (Resolve-Path -LiteralPath "$root/target").ProviderPath
    if (!$products.StartsWith("$target\",[StringComparison]::OrdinalIgnoreCase) -or
        ((Get-Item -LiteralPath $products -Force).Attributes -band [IO.FileAttributes]::ReparsePoint)) {
        throw 'Use a trusted local package directory under target'
    }
}
$zip = Join-Path $products "LeafNote-Windows-$Arch-Portable.zip"
$setup = Join-Path $products "LeafNote-Windows-$Arch-Setup.exe"
$handle = [IO.Compression.ZipFile]::OpenRead($zip)
try {
    $items = $handle.Entries.FullName
    if ($items.Count -ne 2 -or 'LeafNote/LeafNote.exe' -notin $items -or 'LeafNote/data/portable.flag' -notin $items) { throw 'Unexpected package' }
} finally { $handle.Dispose() }
[IO.Compression.ZipFile]::ExtractToDirectory($zip,$stage)
'{"minimize_to_tray":false}' | node --disable-warning=ExperimentalWarning "$PSScriptRoot/../lib/fixture.mjs" write "$stage/LeafNote/data/leafnote.db"
if ($LASTEXITCODE) {throw 'Failed to seed isolated profile'}
$exe = (Resolve-Path -LiteralPath "$stage/LeafNote/LeafNote.exe").Path
if (!$exe.StartsWith([IO.Path]::GetFullPath($out) + '\',[StringComparison]::OrdinalIgnoreCase)) { throw 'Unexpected executable' }
$setupExe = Join-Path $stage 'LeafNote-Setup.exe'
Copy-Item -LiteralPath $setup -Destination $setupExe
$notes = Join-Path $stage 'LeafNote/data/Notes'
[void][IO.Directory]::CreateDirectory($notes)
. "$PSScriptRoot/../lib/window-metrics.ps1"
function Measure-LeafNotePictures([Diagnostics.Process]$App) {
    $video=Get-LeafNoteVideoMemory $App.Id
    $private=Get-CimInstance Win32_PerfRawData_PerfProc_Process -Filter "IDProcess=$($App.Id)"
    $io=[LeafNoteIoProbe+Counters]::new()
    if (![LeafNoteIoProbe]::GetProcessIoCounters($App.Handle,[ref]$io)) { throw 'No I/O counters' }
    $App.Refresh()
    [ordered]@{
        WorkingSetMiB=[Math]::Round($App.WorkingSet64/1MB,2)
        PrivateWorkingSetMiB=[Math]::Round($private.WorkingSetPrivate/1MB,2)
        PrivateMiB=[Math]::Round($App.PrivateMemorySize64/1MB,2)
        GpuDedicatedMiB=$video.Dedicated
        GpuSharedMiB=$video.Shared
        Reads=$io.Reads
    }
}
function Measure-LeafNoteCase([string]$Name) {
    $program = $exe
    $params = @{
        WindowStyle = 'Hidden'
        PassThru = $true
        WorkingDirectory = $stage
        Environment = @{ LEAFNOTE_DATA = $null; LEAFNOTE_NO_ACTIVATE = '1' }
    }
    if ($Name -eq 'setup') { $program = $setupExe }
    if ($Name -eq 'wizard') { $params.ArgumentList = '--install' }
    $isSticky = $Name -in 'sticky', 'typing', 'folded', 'pictures'
    if ($isSticky) { $params.ArgumentList = '--sticky' }
    if ($Name -eq 'pictures') {
        $pictureNote = Join-Path $notes 'pictures.md'
        $firstColor=0x35AB84
        $list = foreach ($n in 1..$ImageCount) {
            $filename = "sample-$n.svg"
            $color = ($firstColor+($n-1)*0x020100).ToString('X6')
            $xml = '<svg xmlns="http://www.w3.org/2000/svg" width="960" height="960"><rect width="960" height="960" fill="#' + $color + '"/></svg>'
            [IO.File]::WriteAllText((Join-Path $notes $filename),$xml)
            "![图$n]($filename)"
        }
        [IO.File]::WriteAllText($pictureNote,("图文便签`n"+($list -join ' ')+"`n"))
        $original=(Get-FileHash -LiteralPath $pictureNote).Hash
        $params.ArgumentList='--sticky "'+$pictureNote+'"'
    }
    $characters = 0
    if ($Name -eq 'typing') {
        $previous = @(Get-ChildItem -LiteralPath $notes -File -Filter '*.md' | ForEach-Object { $_.FullName })
    }
    if ($Name -eq 'long') {
        $file = Join-Path $notes 'long.md'
        $sample=if ($env:LEAFNOTE_TEST_MARKDOWN) { (Resolve-Path -LiteralPath $env:LEAFNOTE_TEST_MARKDOWN).ProviderPath } else { "$root/docs/nesting.md" }
        $body=[IO.File]::ReadAllText($sample,[Text.UTF8Encoding]::new($false,$true)).Replace("`r`n","`n").TrimEnd("`n")
        if (!$body.Trim()) { throw 'Empty benchmark document' }
        $block = [Text.Encoding]::UTF8.GetBytes($body + "`n`n")
        $stream = [IO.File]::Open($file, [IO.FileMode]::CreateNew)
        try { while ($stream.Length -lt 32MB) { $stream.Write($block,0,$block.Length) } }
        finally { $stream.Dispose() }
        $script:longHash = (Get-FileHash -LiteralPath $file).Hash
        $params.ArgumentList = '"' + $file + '"'
    }
    if ($Name -eq 'tabs') {
        $paths = foreach ($k in 1..36) {
            $path = Join-Path $notes "entry-$k.md"
            [IO.File]::WriteAllText($path,("# 记录 $k"+[Environment]::NewLine+"正文和 *笔记*"+[Environment]::NewLine)*1800)
            '"' + $path + '"'
        }
        $params.ArgumentList = $paths -join ' '
    }
    $timer = [Diagnostics.Stopwatch]::StartNew()
    $warm = $SecondWindow -and $Name -notin 'setup','wizard'
    $initial = $params.Clone()
    if ($warm) {
        $initial.ArgumentList = '--sticky'
    }
    $p = Start-Process -FilePath $program @initial
    $hwnd = $null
    $bootstrap = $null
    try {
        if ($Name -eq 'setup') {
            $bootstrap = $p
            $child = $null
            do {
                if ($bootstrap.WaitForExit(65)) { throw "Setup failed ($($bootstrap.ExitCode))" }
                $child = Get-CimInstance Win32_Process -Filter "ParentProcessId = $($bootstrap.Id) AND Name = 'LeafNote.exe'" | Select-Object -First 1
            } while (!$child -and $timer.Elapsed.TotalSeconds -lt 18)
            if (!$child) { throw 'Could not find setup wizard' }
            $candidate = [IO.Path]::GetFullPath($child.ExecutablePath)
            $tempRoot = [IO.Path]::GetFullPath([IO.Path]::GetTempPath())
            if (!$candidate.StartsWith($tempRoot,[StringComparison]::OrdinalIgnoreCase) -or
                [IO.Path]::GetRelativePath($tempRoot, $candidate) -notmatch '^LeafNoteSetup-[\w-]+\\LeafNote\.exe$' -or
                (Get-FileHash -LiteralPath $candidate).Hash -ne (Get-FileHash -LiteralPath $exe).Hash) {
                throw 'Unrecognized setup subprocess'
            }
            $program = $candidate
            $p = Get-Process -Id $child.ProcessId
        }
        do {
            if ($p.WaitForExit(40)) { throw "Unexpected exit $($p.ExitCode)" }
            $p.Refresh()
            $hwnd = [LeafNoteWindowProbe]::Owned($p.Id) | Where-Object { [LeafNoteWindowProbe]::Class($_) -eq 'Zed::Window' } | Select-Object -First 1
        } while (!$hwnd -and $timer.Elapsed.TotalSeconds -lt 25)
        if (!$hwnd) { throw 'No GPUI window handle' }
        if ($warm) {
            $first = $hwnd
            $next = Start-Process -FilePath $program @params
            if (!$next.WaitForExit(10000) -or $next.ExitCode -ne 0) { throw 'Window forwarding failed' }
            do {
                [void]$p.WaitForExit(60)
                $hwnd = [LeafNoteWindowProbe]::Owned($p.Id) | Where-Object { $_ -ne $first -and [LeafNoteWindowProbe]::Class($_) -eq 'Zed::Window' } | Select-Object -First 1
            } while (!$hwnd -and $timer.Elapsed.TotalSeconds -lt 28)
            if (!$hwnd) { throw 'No second window' }
            [void][LeafNoteWindowProbe]::Close($first,$p.Id)
        }
        $readyMs = $timer.ElapsedMilliseconds
        if ($p.WaitForExit(2400)) { throw 'Window closed during startup' }
        if ([LeafNoteWindowProbe]::Owned($p.Id) -contains [LeafNoteWindowProbe]::GetForegroundWindow()) { throw 'Measurement window took keyboard focus' }
        if ($Name -eq 'typing') {
            $fresh = @(Get-ChildItem -LiteralPath $notes -File -Filter '*.md' | Where-Object { $_.FullName -notin $previous })
            if ($fresh.Count -ne 1 -or $fresh[0].Length -ne 0 -or $p.Path -ne $exe -or
                ![LeafNoteWindowProbe]::Title($hwnd).Contains($fresh[0].Name)) {
                throw 'Expected a new empty private test note'
            }
            $example = '清晨沿湖散步，记下今天的第一篇 Markdown 笔记。' * $Seconds
        }
        if ($Name -eq 'pictures') {
            if ($p.Path -ne $exe -or ![LeafNoteWindowProbe]::Title($hwnd).Contains('pictures.md')) {
                throw 'Unexpected image test document'
            }
            [LeafNoteEdgeProbe]::Picture($p,$hwnd,$false,$firstColor)
            $startImageStats=Measure-LeafNotePictures $p
            $still = [Diagnostics.Stopwatch]::StartNew()
            $startCpu=$p.CPU
            for ($n=0; $n -lt 4; $n++) {
                if ($p.WaitForExit(500)) { throw 'Unexpected exit during the image check' }
                [LeafNoteEdgeProbe]::Picture($p,$hwnd,$false,$firstColor)
            }
            $p.Refresh()
            $stillCpu=$p.CPU-$startCpu
            $still.Stop()
            $before=Measure-LeafNotePictures $p
            $before.IdleReads=$before.Reads-$startImageStats.Reads
            $before.IdleSeconds=[Math]::Round($still.Elapsed.TotalSeconds,2)
            $before.IdleCpuMachinePct=[Math]::Round(100*$stillCpu/$still.Elapsed.TotalSeconds/[Environment]::ProcessorCount,4)
            if ($before.IdleReads -gt 25) { throw 'Image reads continued while the viewport was stationary' }
            [LeafNoteEdgeProbe]::PrepareFolded($p,$hwnd)
        }
        if ($Name -eq 'folded') {
            if ($p.Path -ne $exe -or ![LeafNoteWindowProbe]::Title($hwnd).Contains('新建便签')) {
                throw 'Unexpected test window'
            }
            [LeafNoteEdgeProbe]::PrepareFolded($p,$hwnd)
        }
        $a = Get-LeafNoteGpuTime $p.Id
        $p.Refresh()
        $cpu0 = $p.CPU
        if ($bootstrap) {
            $bootstrap.Refresh()
            $launcherCpu = $bootstrap.CPU
        }
        $watch = [Diagnostics.Stopwatch]::StartNew()
        if ($Name -eq 'typing') {
            while ($characters -lt 10 * $Seconds) {
                if (![LeafNoteWindowProbe]::SampleInput($hwnd,$p.Id,$example.Substring($characters,1))) {
                    throw 'Cannot enter measurement text'
                }
                $characters++
                $delay = [Math]::Max(0L, 100L * $characters - $watch.ElapsedMilliseconds)
                if ($p.WaitForExit([int]$delay)) { throw 'Window closed during typing sample' }
            }
        } elseif ($p.WaitForExit(1000 * $Seconds)) { throw 'Window closed during sample' }
        $p.Refresh()
        $cpu = $p.CPU - $cpu0
        if ($bootstrap) {
            $bootstrap.Refresh()
            $cpu += $bootstrap.CPU - $launcherCpu
        }
        $dt = $watch.Elapsed.TotalSeconds
        if ($Name -in 'folded','pictures' -and ![LeafNoteEdgeProbe]::Folded($p,$hwnd)) { throw 'Grip was expanded while sampling' }
        $b = Get-LeafNoteGpuTime $p.Id
        $gpu = $null
        foreach ($id in $a.Keys) {
            if (!$b.ContainsKey($id)) { continue }
            $busy = ($b[$id]-$a[$id]) / 1e7
            $load = 100 * $busy / $watch.Elapsed.TotalSeconds
            if ($null -eq $gpu -or $load -gt $gpu) { $gpu = [Math]::Round($load,4) }
        }
        $video = Get-LeafNoteVideoMemory $p.Id
        # Only inspect the PID created by this measurement and its own children.
        $libraries = @($p.Modules | ForEach-Object { $_.ModuleName })
        $children = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($p.Id)" | ForEach-Object { $_.Name })
        $runtimes = @(($libraries + $children) | Where-Object { $_ -match 'webview|webkit|libcef|electron|chrome_elf|chromium|mshtml' })
        if ($runtimes.Count) { throw "Browser engine detected: $runtimes" }
        if ('d3d11.dll' -notin $libraries -or 'dwrite.dll' -notin $libraries) { throw 'Native renderer not found' }
        $io = [LeafNoteIoProbe+Counters]::new()
        if (![LeafNoteIoProbe]::GetProcessIoCounters($p.Handle,[ref]$io)) { throw 'No I/O counters' }
        $resident = [LeafNoteWindowProbe]::ResidentImageBytes($p)
        $private = Get-CimInstance Win32_PerfRawData_PerfProc_Process -Filter "IDProcess=$($p.Id)" -ErrorAction SilentlyContinue
        $sample = [ordered]@{
            NativeRenderer='D3D11 + DirectWrite'
            BrowserEngines=$runtimes
            ChildProcesses=$children
            Case=$Name
            SecondWindow=[bool]$warm
            Title=[LeafNoteWindowProbe]::Title($hwnd)
            Visible=[LeafNoteWindowProbe]::IsWindowVisible($hwnd)
            HandleMs=$readyMs
            Seconds=[Math]::Round($dt,2)
            TypedChars=$characters
            ProcessReads=$io.Reads
            ProcessReadBytes=$io.ReadBytes
            ProcessWrittenBytes=$io.WrittenBytes
            CPUms=[Math]::Round($cpu*1000,2)
            CpuMachinePct=[Math]::Round($cpu/$dt*100/[Environment]::ProcessorCount,4)
            CpuSingleCorePct=[Math]::Round($cpu/$dt*100,4)
            GpuBusiestPct=$gpu
            GpuEngines=$a.Count
            GpuDedicatedMiB=$video.Dedicated
            GpuSharedMiB=$video.Shared
            WorkingSetMiB=[Math]::Round($p.WorkingSet64/1MB,2)
            PrivateMiB=[Math]::Round($p.PrivateMemorySize64/1MB,2)
            PrivateWorkingSetMiB=if ($null -ne $private.WorkingSetPrivate) { [Math]::Round($private.WorkingSetPrivate/1MB,2) }
            ResidentImageMiB=if ($resident -ge 0) { [Math]::Round($resident/1MB,2) }
            PeakWorkingSetMiB=[Math]::Round($p.PeakWorkingSet64/1MB,2)
            LauncherMiB=if ($bootstrap) { [Math]::Round($bootstrap.WorkingSet64/1MB,2) } else { 0 }
            TotalWorkingSetMiB=if ($bootstrap) { [Math]::Round(($p.WorkingSet64+$bootstrap.WorkingSet64)/1MB,2) } else { [Math]::Round($p.WorkingSet64/1MB,2) }
        }
        if ($Name -eq 'pictures') {
            $sample.ImageCount=$ImageCount
            $sample.Open=$before
            [LeafNoteEdgeProbe]::Picture($p,$hwnd,$true,$firstColor)
            $sample.Restored=Measure-LeafNotePictures $p
            if ($sample.Restored.Reads -le $sample.ProcessReads) { throw 'Missing image reload on expansion' }
        }
    } finally {
        if (!$p.HasExited -and $p.Path -eq $program) {
            foreach ($owned in [LeafNoteWindowProbe]::Owned($p.Id)) {
                if ([LeafNoteWindowProbe]::Class($owned) -eq 'Zed::Window') {
                    [void][LeafNoteWindowProbe]::Close($owned,$p.Id)
                }
            }
            if (!$p.WaitForExit(16000)) { throw "Measurement window did not close normally (PID $($p.Id))." }
        }
    }
    if ($bootstrap) {
        if (!$bootstrap.WaitForExit(14000) -or $bootstrap.ExitCode -ne 0 -or (Test-Path -LiteralPath $program)) { throw 'Setup cleanup failed' }
    }
    if ($Name -eq 'typing' -and [IO.File]::ReadAllText($fresh[0].FullName) -cne $example.Substring(0,$characters)) {
        throw 'Typing sample did not save the complete note'
    }
    if ($Name -eq 'pictures' -and (Get-FileHash -LiteralPath $pictureNote).Hash -ne $original) {
        throw 'The image document changed'
    }
    # PowerShell does not always expose ExitCode on Get-Process handles.
    # The launcher waits for the child and propagates a nonzero exit.
    $sample.ExitCode = if ($bootstrap) { $bootstrap.ExitCode } else { $p.ExitCode }
    if ($sample.ExitCode -ne 0) { throw "Unexpected exit $($sample.ExitCode)" }
    [pscustomobject]$sample
}
$report = [ordered]@{
    Arch=$Arch
    HostArch=[Runtime.InteropServices.RuntimeInformation]::OSArchitecture.ToString()
    OS=[Environment]::OSVersion.Version.ToString()
    AppSha=(Get-FileHash -LiteralPath $exe).Hash
    SetupSha=(Get-FileHash -LiteralPath $setup).Hash
    ArchiveSha=(Get-FileHash -LiteralPath $zip).Hash
    FileBytes=(Get-Item -LiteralPath $exe).Length
    SetupBytes=(Get-Item -LiteralPath $setup).Length
    ArchiveBytes=(Get-Item -LiteralPath $zip).Length
    Cpus=[Environment]::ProcessorCount
    Samples=@()
}
foreach ($case in $Cases) {
    if ($case -notin @('welcome','long','tabs','sticky','typing','setup','wizard','folded','pictures')) { throw 'Unknown sample type' }
    $stat = Measure-LeafNoteCase $case
    $report.Samples += $stat
    $stat | ConvertTo-Json -Depth 6 -Compress
    $report | ConvertTo-Json -Depth 6 | Set-Content -LiteralPath "$stage/report.json" -Encoding utf8NoBOM
}
# Only discard verified, reproducible binaries from this run. Keep the report.
if ((Resolve-Path -LiteralPath $stage).ProviderPath -eq $stage -and
    [IO.Path]::GetDirectoryName($stage) -eq $out -and [IO.Path]::GetFileName($stage) -match '^[a-f0-9]{32}$' -and
    !((Get-Item -LiteralPath $stage -Force).Attributes -band [IO.FileAttributes]::ReparsePoint) -and
    !(Get-ChildItem -LiteralPath $stage -Recurse -Attributes ReparsePoint -Force)) {
    if ((Get-FileHash -LiteralPath $exe).Hash -eq $report.AppSha) { Remove-Item -LiteralPath $exe }
    if ((Get-FileHash -LiteralPath $setupExe).Hash -eq (Get-FileHash -LiteralPath $setup).Hash) {
        Remove-Item -LiteralPath $setupExe
    }
    if ('long' -in $Cases) {
        $longFile = Join-Path $notes 'long.md'
        if ($script:longHash -and (Get-FileHash -LiteralPath $longFile).Hash -eq $script:longHash) {
            Remove-Item -LiteralPath $longFile
        }
    }
}
Write-Output "Report $stage/report.json"
