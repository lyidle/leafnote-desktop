# Only inspect the first line of this process's disposable test document.
# PrintWindow addresses one owned HWND. No desktop image or bitmap is saved.
function Test-LeafNoteCaretBlink([Diagnostics.Process]$App,[IntPtr]$Handle) {
    $period=[LeafNoteWindowProbe]::GetCaretBlinkTime()
    if ($period -eq [UInt32]::MaxValue -or $period -lt 100 -or $period -gt 2500) {
        throw 'Use -CheckCaret with ordinary Windows cursor blinking enabled'
    }
    [LeafNoteEdgeProbe]::Tap($App,$Handle,353,175)
    $previous=[LeafNoteWindowProbe]::SetThreadDpiAwarenessContext([IntPtr]::new(-4))
    $bitmap=$graphics=$null
    try {
        $scale=[LeafNoteWindowProbe]::GetDpiForWindow($Handle)/96
        $bitmap=[Drawing.Bitmap]::new([int](1216*$scale),[int](782*$scale))
        $graphics=[Drawing.Graphics]::FromImage($bitmap)
        $y=[int](174*$scale)
        $left=[int](315*$scale)
        $width=[int](78*$scale)
        $states=@{}
        $transitions=0
        $last=$null
        $clock=[Diagnostics.Stopwatch]::StartNew()
        do {
            if ($App.HasExited -or $Handle -notin [LeafNoteWindowProbe]::Owned($App.Id) -or
                [LeafNoteWindowProbe]::GetForegroundWindow() -ne $Handle) {
                throw 'The test note needs to stay in the foreground for -CheckCaret'
            }
            $dc=$graphics.GetHdc()
            try {
                if (![LeafNoteWindowProbe]::PrintWindow($Handle,$dc,3)) {throw 'Cannot read the test window'}
            } finally { $graphics.ReleaseHdc($dc) }
            $pixels=for ($i=0; $i -lt $width; $i++) { $bitmap.GetPixel($left+$i,$y).ToArgb() }
            $key=$pixels -join ','
            if ($null -ne $last -and $last -cne $key) { $transitions++ }
            $states[$key]=$pixels
            $last=$key
            Start-Sleep -Milliseconds ([Math]::Min(100,[int]($period/4)))
        } while ($clock.ElapsedMilliseconds -lt 5*$period)
        if ($states.Count -ne 2 -or $transitions -lt 3) {
            throw "Unexpected blink phases $($states.Count), transitions $transitions. Check reduced motion and visibility."
        }
        $keys=@($states.Keys)
        $on=$states[$keys[0]]
        $off=$states[$keys[1]]
        $changed=@(for ($i=0; $i -lt $width; $i++) { if ($on[$i] -ne $off[$i]) { $i } })
        if ($changed.Count -lt 1 -or ($changed[-1]-$changed[0]+1) -gt [Math]::Ceiling(3*$scale)) {
            throw 'Changes extend beyond the caret'
        }
        "Caret interval $period ms, $transitions transitions in $($clock.ElapsedMilliseconds) ms, $($changed.Count) pixels changed"
    } finally {
        if ($graphics) { $graphics.Dispose() }
        if ($bitmap) { $bitmap.Dispose() }
        if ($previous -ne [IntPtr]::Zero) { [void][LeafNoteWindowProbe]::SetThreadDpiAwarenessContext($previous) }
    }
}
