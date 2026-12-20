function Get-LeafNoteGpuTime([int]$ProcessId) {
    $map = @{}
    try {
        $items = Get-CimInstance Win32_PerfRawData_GPUPerformanceCounters_GPUEngine -Filter "Name LIKE 'pid_$($ProcessId)_%'"
        foreach ($item in $items) {
            if ($item.Name.StartsWith("pid_$($ProcessId)_")) { $map[$item.Name] = [double]$item.RunningTime }
        }
    } catch { Write-Warning 'GPU engine counter unavailable' }
    return $map
}
function Get-LeafNoteVideoMemory([int]$ProcessId) {
    try {
        $memory = @(Get-CimInstance Win32_PerfRawData_GPUPerformanceCounters_GPUProcessMemory -Filter "Name LIKE 'pid_$($ProcessId)_%'" |
            Where-Object { $_.Name.StartsWith("pid_$($ProcessId)_") })
        if (!$memory.Count) { return $null }
        $dedicated = ($memory | Measure-Object -Property DedicatedUsage -Sum).Sum
        $shared = ($memory | Measure-Object -Property SharedUsage -Sum).Sum
        return [pscustomobject]@{
            Dedicated = [Math]::Round($dedicated / 1MB,2)
            Shared = [Math]::Round($shared / 1MB,2)
        }
    } catch { return $null }
}
