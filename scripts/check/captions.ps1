#Requires -Version 7.4
# Validate a freshly built portable executable on a private Win32 desktop.
[CmdletBinding()]
param([ValidateSet('x64','x86','arm64')][string]$Arch = 'x64')
$ErrorActionPreference = 'Stop'
if (!$env:NATIVE_QA_DESKTOP) {
    . "$PSScriptRoot/../dev/direct.ps1"
    Start-DirectCheck $PSCommandPath $PSBoundParameters
    return
}
& "$PSScriptRoot/../dev/desktop.ps1" -Probe
Add-Type -Path "$PSScriptRoot/../dev/captions.cs"
$root = (Resolve-Path -LiteralPath "$PSScriptRoot/../..").Path
$product = 'LeafNote'
$qa = Join-Path $root 'target/qa'
foreach ($path in "$root/target", $qa) {
    if ((Get-Item -LiteralPath $path).Attributes -band [IO.FileAttributes]::ReparsePoint) {
        throw 'Redirected QA directory.'
    }
}
$run = (New-Item -ItemType Directory -Path "$qa/check-caption-$([guid]::NewGuid().ToString('N'))").FullName
$exe = Join-Path $run "$product.exe"
$zip = [IO.Compression.ZipFile]::OpenRead("$root/dist/$product-Windows-$Arch-Portable.zip")
try {
    foreach ($name in "$product.exe", 'data/portable.flag') {
        $item = $zip.GetEntry("$product/$name")
        if (!$item) { throw "Missing $name in the portable archive." }
        $file = Join-Path $run $name
        [void][IO.Directory]::CreateDirectory((Split-Path $file -Parent))
        [IO.Compression.ZipFileExtensions]::ExtractToFile($item, $file)
    }
} finally {
    $zip.Dispose()
}

function Wait-CaptionState([string]$Expected, [scriptblock]$Predicate) {
    $timer = [Diagnostics.Stopwatch]::StartNew()
    do {
        if ($child.HasExited) { throw "Unexpected exit before $Expected." }
        try { $ready = & $Predicate } catch { throw "$Expected failed. $($_.Exception.Message)" }
        if ($ready) {
            Start-Sleep -Milliseconds 320
            return
        }
        Start-Sleep -Milliseconds 100
    } while ($timer.ElapsedMilliseconds -lt 6000)
    throw "$product $Arch failed to reach $Expected."
}

$start = [Diagnostics.ProcessStartInfo]::new($exe)
$start.WorkingDirectory = $run
$start.UseShellExecute = $false
$start.CreateNoWindow = $true
$start.Environment[$product.ToUpperInvariant() + '_DATA'] = "$run/data"
$start.Environment[$product.ToUpperInvariant() + '_NO_ACTIVATE'] = '1'
$start.Environment['TEMP'] = $start.Environment['TMP'] = $run
$child = [Diagnostics.Process]::Start($start)
try {
    $owner = $child.Id
    $timer = [Diagnostics.Stopwatch]::StartNew()
    do {
        if ($child.WaitForExit(150)) { throw 'Portable app exited during startup.' }
        $window = [CaptionProbe]::Find($owner)
        if ($window -ne [IntPtr]::Zero) {
            Start-Sleep -Milliseconds 600
            $window = [CaptionProbe]::Find($owner)
        }
    } while ($window -eq [IntPtr]::Zero -and $timer.ElapsedMilliseconds -lt 30000)
    if ($window -eq [IntPtr]::Zero) { throw 'No visible GPUI window on the QA desktop.' }
    Wait-CaptionState 'close hit target' { [CaptionProbe]::Hit($window, $owner, 0) -eq 20 }
    if ([CaptionProbe]::IsZoomed($window)) {
        [CaptionProbe]::Restore($window, $owner)
        Wait-CaptionState 'normal size' { ![CaptionProbe]::IsZoomed($window) }
    }

    foreach ($client in $false, $true) {
        [void][CaptionProbe]::Hit($window, $owner, 1, $true, $client)
        Wait-CaptionState 'maximized' { [CaptionProbe]::IsZoomed($window) }
        [void][CaptionProbe]::Hit($window, $owner, 1, $true, $client)
        Wait-CaptionState 'restored' { ![CaptionProbe]::IsZoomed($window) }
        [void][CaptionProbe]::Hit($window, $owner, 2, $true, $client)
        Wait-CaptionState 'minimized' { [CaptionProbe]::IsIconic($window) }
        [CaptionProbe]::Restore($window, $owner)
        Wait-CaptionState 'visible' { ![CaptionProbe]::IsIconic($window) }
        [void][CaptionProbe]::Hit($window, $owner, 0, $true, $client)
        # The close dialog occludes the original caption buttons until cancelled.
        Wait-CaptionState 'close confirmation' { [CaptionProbe]::Hit($window, $owner, 0) -eq 1 }
        [CaptionProbe]::Escape($window, $owner)
        Wait-CaptionState 'close cancelled' { [CaptionProbe]::Hit($window, $owner, 0) -eq 20 }
        $route = if ($client) { 'client' } else { 'non-client' }
        Write-Output "$product $Arch $route caption controls passed."
    }
} finally {
    # Never enumerate or close existing application processes.
    if (!$child.HasExited -and $child.MainModule.FileName -eq $exe) {
        $child.Kill()
        [void]$child.WaitForExit(5000)
    }
    $child.Dispose()
}
