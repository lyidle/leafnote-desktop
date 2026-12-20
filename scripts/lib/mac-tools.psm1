# Windows-hosted macOS cross build. Only import libraries (TAPI metadata)
# are downloaded. No Apple framework binaries are included in the app.
. "$PSScriptRoot/build-tools.ps1"

function Install-AppleTools(
    [string]$Dir, [string]$Sysroot,
    [ValidateSet('aarch64-apple-darwin','x86_64-apple-darwin')][string]$Triple
) {
    $std = Get-LeafNoteRustStd $Dir $Sysroot $Triple
    $zig = 'https://files.pythonhosted.org/packages/9d/53/b15661c6f4442c0e1ec1223c17f7a47e5cc108cb171bbdadbc675479582d/ziglang-0.14.1-py3-none-win_amd64.whl'
    Get-VerifiedBuildFile $zig 'e4f7e089a44d5ce34181853a90cdb8456e63c6640f5d44b844a117055326c375' "$Dir/ziglang.zip"
    if (!(Test-Path -LiteralPath "$Dir/ziglang/ready")) {
        tar.exe -xf "$Dir/ziglang.zip" -C $Dir 'ziglang/zig.exe' 'ziglang/lib' 'ziglang/LICENSE'
        if ($LASTEXITCODE) { throw 'Cannot unpack Zig' }
        Set-Content -LiteralPath "$Dir/ziglang/ready" -Value '0.14.1'
    }
    $url = 'https://github.com/indygreg/apple-platform-rs/releases/download/apple-codesign%2F0.29.0/apple-codesign-0.29.0-x86_64-pc-windows-msvc.zip'
    Get-VerifiedBuildFile $url '54bb500e2da7a8de02fcae0f331d1cac6e6d7173b4281042ff9c528ba3159aaa' "$Dir/apple-codesign.zip"
    [void][IO.Directory]::CreateDirectory("$Dir/codesign")
    tar.exe -xf "$Dir/apple-codesign.zip" -C "$Dir/codesign"
    if ($LASTEXITCODE) { throw 'Cannot unpack rcodesign' }
    return $std
}

function Initialize-AppleImports([string]$Dir) {
    $sdk = "$Dir/MacOSX.sdk"
    [void][IO.Directory]::CreateDirectory("$sdk/usr/lib")
    $darwin = "$Dir/ziglang/lib/libc/darwin"
    Copy-Item -LiteralPath "$darwin/SDKSettings.json" -Destination $sdk -Force
    foreach ($aliasName in 'System','System.B','c','m') {
        Copy-Item -LiteralPath "$darwin/libSystem.tbd" -Destination "$sdk/usr/lib/lib$aliasName.tbd" -Force
    }
    $imports = Get-Content -LiteralPath "$PSScriptRoot/mac-imports.json" -Raw | ConvertFrom-Json -AsHashtable
    foreach ($path in $imports.sha256.Keys) {
        if ($path -notmatch '^(usr/lib|System/Library/Frameworks)/[a-zA-Z0-9_./]+\.tbd$' -or $path.Contains('..')) { throw 'Unexpected import path' }
        $file = Join-Path $sdk $path
        Get-VerifiedBuildFile ($imports.base + '/' + $path) $imports.sha256[$path] $file
        # ld64 reads both unversioned -framework names and versioned re-exports.
        $aliasName = $file -replace '[\\/]Versions[\\/][AC][\\/]', '/' -replace '\.(2|A)\.tbd$', '.tbd'
        if ($aliasName -ne $file) { Copy-Item -LiteralPath $file -Destination $aliasName -Force }
    }
}

Export-ModuleMember -Function Install-AppleTools,Initialize-AppleImports
