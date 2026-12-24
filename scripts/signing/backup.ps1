#Requires -Version 7.4
[CmdletBinding(DefaultParameterSetName='Check')]
param(
    [Parameter(ParameterSetName='Init',Mandatory)][switch]$Init,
    [Parameter(ParameterSetName='Create',Mandatory)][switch]$Create,
    [Parameter(ParameterSetName='Check')][switch]$Check,
    [Parameter(ParameterSetName='Restore',Mandatory)][switch]$Restore,
    [Parameter(ParameterSetName='Show',Mandatory)][switch]$ShowRecoveryCode
)
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot/vault.ps1"
. "$PSScriptRoot/archive.ps1"
$project = (Resolve-Path -LiteralPath "$PSScriptRoot/../..").Path
$vault = Initialize-SigningDirectory $project
$folder = "$vault/linux"
$backup = "$vault/backup"
$archive = "$backup/leafnote-desktop-recovery.zip.gpg"
$passFile = "$backup/recovery.dpapi"
if ($Init) { Write-Host "Private directory ready · $vault"; return }
if ($ShowRecoveryCode) {
    if ((Read-Host '仅限本人在私密窗口查看，关闭截图、共享和转录。确认请输入 SHOW') -ceq 'SHOW') {
        Write-Host (Read-ProtectedText $passFile)
    }
    return
}
if ($Restore -and (Test-Path -LiteralPath $folder)) { throw 'The destination already exists. Existing keys are never replaced.' }
if ($Create -and (Test-Path -LiteralPath $archive)) { throw 'Keep the existing archive and code offline before making another backup.' }
$code = if (Test-Path -LiteralPath $passFile) {
    Read-ProtectedText $passFile
} elseif ($Restore) {
    $inputCode = Read-Host '输入离线保存的恢复码，输入时隐藏' -AsSecureString
    try { [Net.NetworkCredential]::new('local', $inputCode).Password.Trim() } finally { $inputCode.Dispose() }
} elseif ($Create) {
    [Convert]::ToHexString([Security.Cryptography.RandomNumberGenerator]::GetBytes(32))
} else { throw 'Missing local recovery code.' }
if ($code -cnotmatch '^[0-9A-F]{64}$') { throw 'Check the recovery code.' }

$names = @('release.asc', 'private.asc', 'fingerprint.txt', 'revoke.rev', 'password.txt')
$public = (Get-Content -LiteralPath "$PSScriptRoot/linux.fingerprint" -Raw).Trim()
$ring = "$backup/gpg"
$null = [IO.Directory]::CreateDirectory($ring)
$files = @{}
try {
    if ($Create) {
        $password = Read-ProtectedText "$folder/password.dpapi"
        foreach ($name in $names) {
            $files[$name] = switch ($name) {
                'password.txt' { ,([Text.Encoding]::UTF8.GetBytes($password)) }
                'private.asc' { ,(Invoke-SigningGpg -Directory $folder -Options @('--armor','--export-secret-keys',$public) -Password $password -Bytes) }
                'revoke.rev' { ,([IO.File]::ReadAllBytes("$folder/openpgp-revocs.d/$public.rev")) }
                default { ,([IO.File]::ReadAllBytes("$folder/$name")) }
            }
        }
        if (!(Test-Path -LiteralPath $passFile)) { Save-ProtectedText $passFile $code }
        Write-SigningBackup $archive $ring $code $files
        foreach ($bytes in $files.Values) { [Array]::Clear($bytes) }
    }
    $files = Read-SigningBackup $archive $ring $code $names
    $password = [Text.Encoding]::UTF8.GetString($files['password.txt'])
    if (!$password) { throw 'Missing signing password.' }
    if ($public -cnotmatch '^[0-9A-F]{40}$' -or [Text.Encoding]::UTF8.GetString($files['fingerprint.txt']).Trim() -cne $public) {
        throw 'Unexpected Linux signing identity.'
    }
    foreach ($name in 'private.asc','release.asc') {
        $summary = Invoke-SigningGpg -Directory $ring -Options @('--with-colons','--show-keys','-') -Data $files[$name]
        $lines = $summary -split '\r?\n'
        if (($lines -match '^(sec|pub):').Count -ne 1 -or ($lines -match '^fpr:')[0].Split(':')[9] -cne $public -or
            ($name -eq 'private.asc' -and $summary -notmatch '(?m)^sec:')) {
            throw 'Check the OpenPGP fingerprint.'
        }
    }
    if ($Restore) {
        $null = [IO.Directory]::CreateDirectory($folder)
        $null = Invoke-SigningGpg -Directory $folder -Options @('--import','-') -Password $password -Data $files['private.asc']
        $null = [IO.Directory]::CreateDirectory("$folder/openpgp-revocs.d")
        foreach ($name in $names) {
            if ($name -eq 'password.txt' -or $name -eq 'private.asc') { continue }
            $dest = if ($name -eq 'revoke.rev') { "$folder/openpgp-revocs.d/$public.rev" } else { "$folder/$name" }
            Write-SigningBytes $dest $files[$name]
        }
        Save-ProtectedText "$folder/password.dpapi" $password
        if (!(Test-Path -LiteralPath $passFile)) { Save-ProtectedText $passFile $code }
    }
    if ($password -cne (Read-ProtectedText "$folder/password.dpapi")) { throw 'The protected password changed.' }
    foreach ($name in $names) {
        if ($name -eq 'password.txt' -or $name -eq 'private.asc') { continue }
        $path = if ($name -eq 'revoke.rev') { "$folder/openpgp-revocs.d/$public.rev" } else { "$folder/$name" }
        $hash = [Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($files[$name]))
        if ($hash -cne (Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash) { throw "Mismatch · $name" }
    }
    $live = Invoke-SigningGpg -Directory $folder -Options @('--with-colons','--list-secret-keys',$public)
    if (!$live.Contains($public)) { throw 'Live key not found.' }
    Write-Host "Verified leafnote-desktop · $($files.Count) protected backup entries · $archive"
} finally {
    foreach ($bytes in $files.Values) { [Array]::Clear($bytes) }
    $password = $code = $null
}
