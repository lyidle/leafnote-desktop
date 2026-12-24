#Requires -Version 5.1
<#
.SYNOPSIS
无参数时打开开发工具菜单。-Action dev 编译并启动开发版。
.PARAMETER Build
默认开启。-Build:$false 只启动 target/debug 下的已有开发版。
.PARAMETER Sticky
打开便签窗口。
.EXAMPLE
.\scripts\dev.ps1 -Sticky
.EXAMPLE
.\scripts\dev.ps1
#>
[CmdletBinding(SupportsShouldProcess)]
param([Parameter(Position=0)][string]$Action, [switch]$List, [switch]$Plan, [switch]$Build = $true, [switch]$Sticky)
$ErrorActionPreference = 'Stop'
$direct = @('Build','Sticky') | Where-Object { $PSBoundParameters.ContainsKey($_) }
if ($direct -and ($Action -or $List -or $Plan)) { throw '请使用命名命令或直接参数中的一种。' }
if (!$direct) {
    $entry = Join-Path $PSScriptRoot 'dev.mjs'
    $cli = @()
    if ($List) { $cli += '--list' }
    if ($Action) { $cli += $Action }
    if ($Plan -or $WhatIfPreference) { $cli += '--plan' }
    if ($WhatIfPreference -and !$Action -and !$List) { $cli = @('dev', '--plan') }
    & node $entry @cli
    if ($LASTEXITCODE) { throw "开发命令失败 ($LASTEXITCODE)" }
    return
}
$root = (Resolve-Path -LiteralPath "$PSScriptRoot/..").ProviderPath
$windows = [Environment]::OSVersion.Platform -eq [PlatformID]::Win32NT
$program = if ($windows) { 'leafnote.exe' } else { 'leafnote' }
$binary = Join-Path $root "target/debug/$program"

$data = if ($env:LEAFNOTE_DATA) { $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($env:LEAFNOTE_DATA) }
        else { Join-Path $root 'local/dev-data' }

if ($Build) {
    $buildArgs = 'build --locked --bin leafnote --target-dir target -j 4 --message-format=json-render-diagnostics'
    $command = "cargo $buildArgs"
    if (!$PSCmdlet.ShouldProcess("$root ($data)", $command)) { return }
    $cargo = (Get-Command cargo -CommandType Application | Select-Object -First 1).Source
    $cargoStart = [Diagnostics.ProcessStartInfo]::new($cargo, $buildArgs)
    $cargoStart.WorkingDirectory = $root
    $cargoStart.UseShellExecute = $false
    $cargoStart.RedirectStandardOutput = $true
    $cargoStart.StandardOutputEncoding = [Text.Encoding]::UTF8

    # A configured Cargo target changes the output path even for a native build.
    # Read UTF-8 directly so Windows PowerShell can handle non-ASCII checkouts.
    $compiler = [Diagnostics.Process]::Start($cargoStart)
    try {
        $outputs = @(
            while ($null -ne ($line = $compiler.StandardOutput.ReadLine())) {
                if ($line -notmatch '"executable"\s*:\s*"') { continue }
                $item = ConvertFrom-Json -InputObject $line
                if ($item.reason -ceq 'compiler-artifact' -and $item.target.name -ceq 'leafnote' -and $item.target.kind -contains 'bin') {
                    $item.executable
                }
            }
        )
        $compiler.WaitForExit()
        if ($compiler.ExitCode) { throw '开发版编译失败，未启动旧程序。' }
        if ($outputs.Count -ne 1) { throw '无法确定本次编译的开发程序，请检查 Cargo 的目标架构。' }
        $binary = $outputs[0]
    } finally { $compiler.Dispose() }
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
    $process = [Diagnostics.Process]::Start($start)
    try {
        if ($process.WaitForExit(2000) -and $process.ExitCode -ne 0) {
            throw "墨页开发版启动后退出，退出码 $($process.ExitCode)。请检查 $data 下的启动日志。"
        }
    } finally { $process.Dispose() }
}
