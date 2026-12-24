#Requires -Version 7.4
# Only step through a fresh wizard. Do not press Install or change this user's defaults.
[CmdletBinding()]
param([ValidateSet('x64','x86','arm64')][string]$Arch='x64',[switch]$Snapshot)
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
if (!(Test-LeafNoteWindowsHost $Arch)) {throw "Test $Arch on matching hardware"}
$base=(Resolve-Path -LiteralPath "$PSScriptRoot/../../target").ProviderPath
if ((Get-Item -LiteralPath $base -Force).Attributes -band [IO.FileAttributes]::ReparsePoint) {throw 'Unexpected target path'}
$package=(Resolve-Path -LiteralPath "$PSScriptRoot/../../dist/LeafNote-Windows-$Arch-Setup.exe").ProviderPath
$editor=Join-Path $base "$(Get-LeafNoteWindowsTarget $Arch)/package/leafnote.exe"
$hash=(Get-FileHash -LiteralPath $editor).Hash
$reference=Join-Path ([IO.Path]::GetDirectoryName($editor)) 'leafnote-setup.exe'
if ((Get-FileHash -LiteralPath $package).Hash -ne (Get-FileHash -LiteralPath $reference).Hash) {
    throw 'Installer changed since packaging'
}
$run=Join-Path $base ('wizard-'+[guid]::NewGuid().ToString('N'))
[void][IO.Directory]::CreateDirectory($run)
if ((Get-Item -LiteralPath $run -Force).Attributes -band [IO.FileAttributes]::ReparsePoint) {
    throw 'Unexpected wizard test folder'
}

function Read-LeafNoteWizard {
    if (!$app -or $app.HasExited -or $app.Path -ne $childPath -or
        $handle -notin [LeafNoteWindowProbe]::Owned($app.Id) -or
        ![LeafNoteWindowProbe]::IsWindowVisible($handle)) { throw 'Not our setup window' }
    $dc=$graphics.GetHdc()
    try {
        if (![LeafNoteWindowProbe]::PrintWindow($handle,$dc,3)) { throw 'Cannot read the wizard' }
    } finally { $graphics.ReleaseHdc($dc) }
}
function Assert-LeafNoteSetupCaption {
    Read-LeafNoteWizard
    $background=$frame.GetPixel([int](220*$scale),[int](16*$scale)).ToArgb()
    # Look at the content inside the top and bottom rules. This is independent
    # of the language and of the light or dark background chosen by the OS.
    foreach ($zone in @(
        @(9,34,'icon'), @(39,165,'name'), @(170,606,'blank'),
        @(614,642,'minimize'), @(648,676,'maximize'), @(682,710,'close')
    )) {
        $hits=0
        for ($x=[int]($zone[0]*$scale);$x -lt [int]($zone[1]*$scale);$x++) {
            for ($y=[int](5*$scale);$y -lt [int](28*$scale);$y++) {
                if ($frame.GetPixel($x,$y).ToArgb() -ne $background) { $hits++ }
            }
        }
        if (($zone[2] -eq 'blank' -and $hits) -or ($zone[2] -ne 'blank' -and $hits -lt 5)) {
            throw "Unexpected $($zone[2]) region in setup caption ($hits pixels)"
        }
    }
    "Verified setup caption, left icon and name, only three system controls"
}
# Checkbox centers for the five extensions in the bundled typeface.
$formatCenters = @(58,125,238,331,405)
$formatY = 310
function Get-LeafNoteWizardChoice {
    Read-LeafNoteWizard
    # Count the blue area inside each checkbox, excluding text and edges.
    $bits=foreach ($x in $formatCenters) {
        $fill=0
        foreach ($dx in -5..5) {
            foreach ($dy in -5..5) {
                $pixel=$frame.GetPixel([int](($x+$dx)*$scale),[int](($formatY+$dy)*$scale))
                if (($pixel.B-$pixel.R) -gt 40) { $fill++ }
            }
        }
        if ($fill -gt 45) { '1' } else { '0' }
    }
    $bits -join ''
}
$startupCenters = @(456,520,611)
function Assert-LeafNoteStartupChoice([int]$Expected) {
    Read-LeafNoteWizard
    $tint=$first.GetPixel([int]($startupCenters[0]*$scale),[int](163*$scale)).ToArgb()
    $active=@(for ($index=0; $index -lt $startupCenters.Count; $index++) {
        # Sample the fill above the captions, clear of the rounded ends.
        $hits=0
        foreach ($dx in -12..12) {
            $dot=$frame.GetPixel([int](($startupCenters[$index]+$dx)*$scale),[int](163*$scale)).ToArgb()
            if ($tint -eq $dot) { $hits++ }
        }
        if ($hits -gt 16) { $index }
    })
    if ($active.Count -ne 1 -or $active[0] -ne $Expected) {throw "Unexpected startup selection $active, expected $Expected"}
    "Startup $Expected"
}
function Assert-LeafNoteWizard([string]$Expected) {
    $actual=Get-LeafNoteWizardChoice
    if ($actual -ne $Expected) {throw "Unexpected format selection $actual, expected $Expected"}
    "Selected $actual"
}

$bootstrap=Start-Process -FilePath $package -WorkingDirectory $run -PassThru -WindowStyle Hidden -Environment @{
    LEAFNOTE_NO_ACTIVATE='1'; LEAFNOTE_DATA=$null; TMP=$run; TEMP=$run
}
$app=$handle=$graphics=$frame=$dpi=$null
try {
    $timer=[Diagnostics.Stopwatch]::StartNew()
    do {
        if ($bootstrap.WaitForExit(80)) { throw "Setup exited $($bootstrap.ExitCode)" }
        $child=Get-CimInstance Win32_Process -Filter "ParentProcessId = $($bootstrap.Id) AND Name = 'LeafNote.exe'" | Select-Object -First 1
    } while (!$child -and $timer.Elapsed.TotalSeconds -lt 20)
    if (!$child) {throw 'Could not find our setup child'}
    $childPath=[IO.Path]::GetFullPath($child.ExecutablePath)
    if ([IO.Path]::GetRelativePath($run,$childPath) -notmatch '^LeafNoteSetup-[\w-]+\\LeafNote\.exe$' -or
        (Get-FileHash -LiteralPath $childPath).Hash -ne $hash) {throw 'Unexpected setup child'}
    $app=Get-Process -Id $child.ProcessId
    do {
        if ($app.WaitForExit(80)) { throw 'Unexpected wizard exit' }
        $handle=[LeafNoteWindowProbe]::Owned($app.Id) | Where-Object {
            [LeafNoteWindowProbe]::Class($_) -eq 'Zed::Window' -and [LeafNoteWindowProbe]::IsWindowVisible($_)
        } | Select-Object -First 1
    } while (!$handle -and $timer.Elapsed.TotalSeconds -lt 25)
    if (!$handle -or [LeafNoteWindowProbe]::Title($handle) -cnotin @('墨页','LeafNote','リーフノート') -or $app.Path -ne $childPath) {
        throw "Missing fresh wizard $([LeafNoteWindowProbe]::Title($handle))"
    }
    $dpi=[LeafNoteWindowProbe]::SetThreadDpiAwarenessContext([IntPtr]::new(-4))
    $scale=[LeafNoteWindowProbe]::GetDpiForWindow($handle)/96
    $frame=[Drawing.Bitmap]::new([int][Math]::Ceiling(714*$scale),[int][Math]::Ceiling(539*$scale))
    $graphics=[Drawing.Graphics]::FromImage($frame)
    if ($app.WaitForExit(1000)) {throw 'Wizard not ready'}
    if ($handle -eq [LeafNoteWindowProbe]::GetForegroundWindow()) {throw 'Wizard took keyboard focus'}
    Assert-LeafNoteSetupCaption
    # Advance to the integration page. Never submit the install step.
    [LeafNoteEdgeProbe]::Tap($app,$handle,645,505)
    if ($Snapshot) {
        Read-LeafNoteWizard
        $out=Join-Path $base ("setup-options-$Arch-"+[guid]::NewGuid().ToString('N')+'.png')
        $frame.Save($out,[Drawing.Imaging.ImageFormat]::Png)
        "Locations snapshot $out"
    }
    [LeafNoteEdgeProbe]::Tap($app,$handle,645,505)
    Assert-LeafNoteWizard '00000'
    Assert-LeafNoteSetupCaption
    $first=$frame.Clone()
    try {
        Assert-LeafNoteStartupChoice 0
        foreach ($choice in 1,2,0) {
            $x=$startupCenters[$choice]
            [LeafNoteEdgeProbe]::Tap($app,$handle,$x,173)
            [LeafNoteEdgeProbe]::Tap($app,$handle,310,168)
            Assert-LeafNoteStartupChoice $choice
        }
        [LeafNoteEdgeProbe]::Tap($app,$handle,$formatCenters[0],$formatY)
        Assert-LeafNoteWizard '10000'
        [LeafNoteEdgeProbe]::Tap($app,$handle,585,268)
        Assert-LeafNoteWizard '11110'
        [LeafNoteEdgeProbe]::Tap($app,$handle,$formatCenters[-1],$formatY)
        Assert-LeafNoteWizard '11111'
        [LeafNoteEdgeProbe]::Tap($app,$handle,585,268)
        Assert-LeafNoteWizard '00001'
        [LeafNoteEdgeProbe]::Tap($app,$handle,$formatCenters[-1],$formatY)
        Assert-LeafNoteWizard '00000'
        if ($Snapshot) {
            $out=Join-Path $base ("setup-$Arch-"+[guid]::NewGuid().ToString('N')+'.png')
            $first.Save($out,[Drawing.Imaging.ImageFormat]::Png)
            "Setup snapshot $out"
        }
    } finally { $first.Dispose() }
} finally {
    if ($graphics) {$graphics.Dispose()}
    if ($frame) {$frame.Dispose()}
    if ($dpi) {[void][LeafNoteWindowProbe]::SetThreadDpiAwarenessContext($dpi)}
    if ($handle -and $app -and !$app.HasExited -and $app.Path -eq $childPath) {
        [void][LeafNoteWindowProbe]::Close($handle,$app.Id)
        if (!$bootstrap.WaitForExit(15000)) {throw 'Wizard still open'}
    }
}
if ($bootstrap.ExitCode -ne 0 -or (Test-Path -LiteralPath $childPath) -or
    (Get-ChildItem -LiteralPath $run -Directory -Filter 'LeafNoteSetup-*')) {throw 'Setup did not clean up normally'}
"Verified $Arch $hash. Cancelled before installation."
