function Get-VerifiedBuildFile([string]$Url, [string]$Sha, [string]$File) {
    if ($Url -notmatch '^https://' -or $Sha -notmatch '^[0-9a-fA-F]{64}$') { throw 'Invalid build manifest' }
    if (Test-Path -LiteralPath $File) {
        $item = Get-Item -LiteralPath $File -Force
        if ($item.LinkType -or $item.PSIsContainer) { throw "Refusing redirected cache: $File" }
        if ((Get-FileHash -LiteralPath $File).Hash -eq $Sha) { return }
    }
    $parent = Split-Path -LiteralPath $File
    [void][IO.Directory]::CreateDirectory($parent)
    $tmp = Join-Path $parent ([IO.Path]::GetRandomFileName())
    curl.exe -fsSL --retry 3 --max-time 300 --proto '=https' -o $tmp $Url
    if ($LASTEXITCODE -or (Get-FileHash -LiteralPath $tmp).Hash -ne $Sha) {
        throw "Download or SHA256 validation failed for $Url"
    }
    Move-Item -LiteralPath $tmp -Destination $File -Force
}

function Get-LeafNoteRustStd([string]$Dir, [string]$Sysroot, [string]$Triple) {
    if ($Triple -notmatch '^(i686|aarch64|x86_64)-(pc-windows-msvc|apple-darwin)$') { throw "Unexpected target $Triple" }
    if (Test-Path -LiteralPath "$Sysroot/lib/rustlib/$Triple/lib") { return $Sysroot }
    $meta = Get-Content -LiteralPath "$Sysroot/lib/rustlib/multirust-channel-manifest.toml" -Raw
    $pkg = [regex]::Match($meta,('(?s)\[pkg\.rust-std\.target\.{0}\][^\[]*?xz_url = "(https://static.rust-lang.org/[^"]+)"[^\[]*?xz_hash = "([0-9a-f]{{64}})"' -f [regex]::Escape($Triple)))
    if (!$pkg.Success) { throw "Use an official rustup toolchain with a $Triple std component." }
    $archive = "$Dir/rust-std-$Triple.tar.xz"
    Get-VerifiedBuildFile $pkg.Groups[1].Value $pkg.Groups[2].Value $archive
    $std = Join-Path $Dir ('sysroot-' + $pkg.Groups[2].Value.Substring(0, 10))
    [void][IO.Directory]::CreateDirectory($std)
    if (!(Test-Path -LiteralPath "$std/ready") -or !(Test-Path -Path "$std/lib/rustlib/$Triple/lib/libstd-*.rlib")) {
        tar.exe -xf $archive -C $std --strip-components 2 --include "*/rust-std-$Triple/lib/*"
        if ($LASTEXITCODE -or !(Test-Path -LiteralPath "$std/lib/rustlib/$Triple/lib")) { throw 'Missing target Rust standard library' }
        Set-Content -LiteralPath "$std/ready" -Value '1'
    }
    return $std
}
