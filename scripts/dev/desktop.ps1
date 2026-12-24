#Requires -Version 7.4
# The worker and its descendants use a separate Win32 desktop and a scoped job.
[CmdletBinding(DefaultParameterSetName='Launch')]
param(
    [Parameter(Mandatory,ParameterSetName='Launch')]
    [ValidateSet('windows-qa','windows-release-qa','check','direct')]
    [string]$Action,
    [Parameter(Mandatory,ParameterSetName='Launch')][string]$Folder,
    [Parameter(ParameterSetName='Launch')][ValidatePattern('^NativeQA_[0-9a-f]{32}$')][string]$Worker,
    [Parameter(Mandatory,ParameterSetName='Probe')][switch]$Probe
)
$ErrorActionPreference = 'Stop'
if (!$IsWindows) { throw 'This runner requires Windows.' }
if (!('QaDesktop' -as [type])) { Add-Type -Path "$PSScriptRoot/desktop.cs" }
if ($Probe) {
    [QaDesktop]::RequireIsolated($env:NATIVE_QA_DESKTOP)
    return
}

$repo = (Resolve-Path -LiteralPath "$PSScriptRoot/../..").Path
$qa = Join-Path $repo 'target/qa'
$dir = (Resolve-Path -LiteralPath $Folder).Path
if ((Split-Path $dir -Parent) -ne $qa -or (Split-Path $dir -Leaf) -notmatch '^check-[\w-]+$') {
    throw 'Use a new directory under target/qa.'
}
foreach ($path in "$repo/target", $qa, $dir) {
    if ((Get-Item -LiteralPath $path -Force).Attributes -band [IO.FileAttributes]::ReparsePoint) {
        throw 'Redirected QA path.'
    }
}
$log = Join-Path $dir 'desktop.log'
if ($Worker) {
    try {
        [QaDesktop]::RequireIsolated($Worker)
        $env:NATIVE_QA_DESKTOP = $Worker
        [Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)
        if ($Action -eq 'direct') {
            . "$PSScriptRoot/direct.ps1"
            Invoke-DirectCheck *> $log
            exit 0
        }
        # Invoke the normal action after verifying the desktop again in a Node child.
        & node "$repo/scripts/dev.mjs" $Action *> $log
        exit $LASTEXITCODE
    } catch {
        $_.Exception.Message | Add-Content -LiteralPath $log -Encoding utf8NoBOM
        exit 1
    }
}

if (Get-ChildItem -LiteralPath $dir -Force) { throw 'Expected a new QA directory.' }
Write-Host "独立 Windows 桌面 · 日志 $log"
$session = [QaDesktop]::new($PSCommandPath, $Action, $dir, $repo)
$reader = $null
try {
    do {
        $finished = $session.Finished()
        if (!$reader -and (Test-Path -LiteralPath $log -PathType Leaf)) {
            $stream = [IO.File]::Open($log, 'Open', 'Read', 'ReadWrite,Delete')
            $reader = [IO.StreamReader]::new($stream, [Text.Encoding]::UTF8)
        }
        if ($reader) {
            $text = $reader.ReadToEnd()
            if ($text) { [Console]::Write($text) }
        }
    } until ($finished)
    if (!$reader) { throw '验收进程未生成日志，请检查隔离桌面权限。' }
    if ($session.SawWindows) { Write-Host '已确认测试窗口位于独立桌面。' }
    if ($session.ExitCode()) { throw '独立桌面验收失败。' }
} finally {
    if ($reader) { $reader.Dispose() }
    $session.Dispose()
}
