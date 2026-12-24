#Requires -Version 7.4
# Windows-only helpers. Never pass passwords as arguments to child processes.
$ErrorActionPreference = 'Stop'

function Initialize-SigningDirectory([string]$Project) {
    if (!$IsWindows) { throw 'The local backup helper uses Windows DPAPI.' }
    $user = [Security.Principal.WindowsIdentity]::GetCurrent().User
    $system = [Security.Principal.SecurityIdentifier]::new('S-1-5-18')
    $local = Join-Path $Project 'local'
    $vault = Join-Path $local 'signing'
    $null = [IO.Directory]::CreateDirectory($local)
    if ((Get-Item -LiteralPath $local -Force).Attributes -band [IO.FileAttributes]::ReparsePoint) {
        throw 'Refusing a redirected local directory.'
    }
    if (!(Test-Path -LiteralPath $vault)) {
        $acl = [Security.AccessControl.DirectorySecurity]::new()
        $acl.SetAccessRuleProtection($true, $false)
        foreach ($id in $user, $system) {
            $acl.AddAccessRule([Security.AccessControl.FileSystemAccessRule]::new(
                $id, 'FullControl', 'ContainerInherit,ObjectInherit', 'None', 'Allow'))
        }
        [IO.FileSystemAclExtensions]::Create([IO.DirectoryInfo]::new($vault), $acl)
    }
    $entry = Get-Item -LiteralPath $vault -Force
    if (!$entry.PSIsContainer -or $entry.Attributes -band [IO.FileAttributes]::ReparsePoint) {
        throw 'Invalid signing directory.'
    }
    if (Get-ChildItem -LiteralPath $vault -Recurse -Force -Attributes ReparsePoint) {
        throw 'Remove redirected entries from the signing directory first.'
    }
    $acl = Get-Acl -LiteralPath $vault
    if (!$acl.AreAccessRulesProtected) { throw 'Check inheritance on local/signing.' }
    foreach ($ace in $acl.Access) {
        $sid = $ace.IdentityReference.Translate([Security.Principal.SecurityIdentifier]).Value
        if ($ace.AccessControlType -eq 'Allow' -and $sid -notin $user.Value, $system.Value) {
            throw 'Restrict local/signing to this user and SYSTEM.'
        }
    }
    $null = [IO.Directory]::CreateDirectory("$vault/backup")
    return $vault
}

function Write-SigningBytes([string]$File, [byte[]]$Bytes) {
    $stream = [IO.File]::Open($File, 'CreateNew', 'Write', 'None')
    try { $stream.Write($Bytes) } finally { $stream.Dispose() }
}

function Save-ProtectedText([string]$File, [string]$Text) {
    $data = [Text.Encoding]::UTF8.GetBytes($Text)
    try {
        $blob = [Security.Cryptography.ProtectedData]::Protect($data, $null, 'CurrentUser')
        Write-SigningBytes $File $blob
    } finally { [Array]::Clear($data) }
}

function Read-ProtectedText([string]$File) {
    $blob = [IO.File]::ReadAllBytes($File)
    $data = [Security.Cryptography.ProtectedData]::Unprotect($blob, $null, 'CurrentUser')
    try { [Text.Encoding]::UTF8.GetString($data) } finally { [Array]::Clear($data) }
}

function Invoke-SigningGpg {
    param([string]$Directory, [string[]]$Options, [string]$Password, [byte[]]$Data, [switch]$Bytes)
    $location = [IO.Path]::GetFullPath($Directory)
    if ($location -notmatch '^([A-Za-z]):\\(.+)$') { throw 'Use a local drive for signing.' }
    $homeArg = '/' + $Matches[1].ToLowerInvariant() + '/' + $Matches[2].Replace('\','/')
    $git = (Get-Command git.exe -CommandType Application | Select-Object -First 1).Source
    $bin = Join-Path (Split-Path (Split-Path $git)) 'usr/bin'
    $p = [Diagnostics.ProcessStartInfo]::new("$bin/gpg.exe")
    $p.UseShellExecute = $false
    $p.CreateNoWindow = $true
    $p.RedirectStandardInput = $true
    $p.RedirectStandardOutput = $true
    $p.RedirectStandardError = $true
    $p.Environment['LC_ALL'] = 'C'
    $argsGpg = @('--homedir', $homeArg, '--no-options', '--batch', '--no-tty')
    if ($Password) { $argsGpg += @('--pinentry-mode','loopback','--passphrase-fd','0') }
    foreach ($arg in $argsGpg + $Options) { $p.ArgumentList.Add($arg) }
    $child = [Diagnostics.Process]::Start($p)
    $result = [IO.MemoryStream]::new()
    try {
        $errorTask = $child.StandardError.ReadToEndAsync()
        $outputTask = $child.StandardOutput.BaseStream.CopyToAsync($result)
        $stdin = $child.StandardInput.BaseStream
        if ($Password) {
            $first = [Text.Encoding]::UTF8.GetBytes($Password + [char]10)
            try { $stdin.Write($first) } finally { [Array]::Clear($first) }
        }
        if ($null -ne $Data) { $stdin.Write($Data) }
        $child.StandardInput.Close()
        if (!$child.WaitForExit(90000)) { throw 'GnuPG operation timed out.' }
        $outputTask.GetAwaiter().GetResult() | Out-Null
        $null = $errorTask.GetAwaiter().GetResult()
        if ($child.ExitCode -ne 0) { throw 'GnuPG failed. Check the backup, identity and passphrase.' }
        if ($Bytes) { return ,$result.ToArray() }
        [Text.Encoding]::UTF8.GetString($result.ToArray())
    } finally {
        [Array]::Clear($result.GetBuffer())
        $result.Dispose()
        $child.Dispose()
    }
}
