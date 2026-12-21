#Requires -Version 5.1
<#
.SYNOPSIS
默认增量编译当前源码并启动墨页。
.PARAMETER Build
默认开启。-Build:$false 只启动已有开发版。
.PARAMETER Sticky
打开便签窗口。
.EXAMPLE
.\scripts\dev.ps1 -Sticky
.EXAMPLE
.\scripts\dev.ps1
#>
[CmdletBinding(SupportsShouldProcess)]
param([switch]$Build = $true, [switch]$Sticky)
$ErrorActionPreference = 'Stop'
$root = (Resolve-Path -LiteralPath "$PSScriptRoot/..").ProviderPath
$windows = [Environment]::OSVersion.Platform -eq [PlatformID]::Win32NT
$program = if ($windows) { 'leafnote.exe' } else { 'leafnote' }
$binary = Join-Path $root "target/debug/$program"

$data = if ($env:LEAFNOTE_DATA) { $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($env:LEAFNOTE_DATA) }
        else { Join-Path $root 'local/dev-data' }

if ($Build) {
    $buildArgs = @('build','--locked','--bin','leafnote','--target-dir','target','-j','4')
    if (!$PSCmdlet.ShouldProcess("$binary ($data)", "cargo $($buildArgs -join ' ')")) { return }
    Push-Location -LiteralPath $root
    try {
        cargo @buildArgs
        if ($LASTEXITCODE) { throw '开发版编译失败，未启动旧程序。' }
    } finally {
        Pop-Location
    }
}

if (!(Test-Path -LiteralPath $binary -PathType Leaf)) {
    throw '未找到已编译的墨页。请在项目根目录运行 .\scripts\dev.ps1。'
}

$start = [Diagnostics.ProcessStartInfo]::new($binary)
$start.WorkingDirectory = $root
$start.UseShellExecute = $false
$start.CreateNoWindow = $true
$start.EnvironmentVariables['LEAFNOTE_DATA'] = $data
if ($Sticky) { $start.Arguments = '--sticky' }
if ($PSCmdlet.ShouldProcess("$binary ($data)", "启动墨页 $($start.Arguments)".TrimEnd())) {
    Write-Host "启动墨页  $binary  ($data)"
    [Diagnostics.Process]::Start($start).Dispose()
}
