#Requires -Version 5.1
<#
.SYNOPSIS
直接启动墨页。只有指定 -Build 才会调用 Cargo。
.PARAMETER Build
根据当前源码增量构建开发版并启动。
.PARAMETER Sticky
打开便签窗口。
.EXAMPLE
.\scripts\dev.ps1 -Sticky
.EXAMPLE
.\scripts\dev.ps1 -Build
#>
[CmdletBinding(SupportsShouldProcess)]
param([switch]$Build, [switch]$Sticky)
$ErrorActionPreference = 'Stop'
$root = (Resolve-Path -LiteralPath "$PSScriptRoot/..").ProviderPath
$windows = [Environment]::OSVersion.Platform -eq [PlatformID]::Win32NT
$program = if ($windows) { 'leafnote.exe' } else { 'leafnote' }
$binary = Join-Path $root "target/debug/$program"

if ($Build) {
    if (!$PSCmdlet.ShouldProcess($root, 'cargo build --locked --bin leafnote --target-dir target')) { return }
    Push-Location -LiteralPath $root
    try {
        cargo build --locked --bin leafnote --target-dir target -j 4
        if ($LASTEXITCODE) { throw '开发版编译失败，未启动旧程序。' }
    } finally {
        Pop-Location
    }
} elseif ($windows -and !(Test-Path -LiteralPath $binary -PathType Leaf)) {
    # Only the assembled Windows executable contains all embedded resources.
    . "$PSScriptRoot/lib/windows-tools.ps1"
    $arch = [Runtime.InteropServices.RuntimeInformation]::OSArchitecture.ToString()
    $target = Get-LeafNoteWindowsTarget $arch
    $binary = Join-Path $root "target/$target/package/leafnote.exe"
}

if (!(Test-Path -LiteralPath $binary -PathType Leaf)) {
    throw '未找到已编译的墨页。请在项目根目录运行 .\scripts\dev.ps1 -Build。'
}

# Keep the development profile isolated even when using a packaged build.
$start = [Diagnostics.ProcessStartInfo]::new($binary)
$start.WorkingDirectory = $root
$start.UseShellExecute = $false
$start.CreateNoWindow = $true
if (!$env:LEAFNOTE_DATA) {
    $start.EnvironmentVariables['LEAFNOTE_DATA'] = Join-Path $root 'local/dev-data'
}
if ($Sticky) { $start.Arguments = '--sticky' }
if ($PSCmdlet.ShouldProcess($binary, "启动墨页 $($start.Arguments)".TrimEnd())) {
    Write-Host "启动墨页  $binary"
    [Diagnostics.Process]::Start($start).Dispose()
}
