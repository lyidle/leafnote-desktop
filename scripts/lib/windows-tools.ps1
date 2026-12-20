# Resolve each Windows build in isolation. Leave VS, rustup and PATH unchanged.
. "$PSScriptRoot/build-tools.ps1"

function Get-LeafNoteWindowsTarget([ValidateSet('x64','arm64','x86')][string]$Arch) {
    $cpu = @{ x64='x86_64'; arm64='aarch64'; x86='i686' }[$Arch]
    return "$cpu-pc-windows-msvc"
}

function Test-LeafNoteWindowsHost([ValidateSet('x64','arm64','x86')][string]$Arch) {
    $hostArch = [Runtime.InteropServices.RuntimeInformation]::OSArchitecture.ToString()
    # Only test a native CPU or WOW64 on x64. Do not assume ARM emulation.
    return $hostArch -eq $Arch -or ($hostArch -eq 'x64' -and $Arch -eq 'x86')
}

function Get-LeafNoteArmLinkFlags([string]$Dir,[string]$Sysroot) {
    # A normal VS installation with ARM64 build tools needs no override.
    $where = Join-Path "${env:ProgramFiles(x86)}" 'Microsoft Visual Studio/Installer/vswhere.exe'
    if (Test-Path -LiteralPath $where) {
        $vs = & $where -latest -products '*' -requires Microsoft.VisualStudio.Component.VC.Tools.ARM64 -property installationPath
        if ($vs -and (Test-Path -Path "$vs/VC/Tools/MSVC/*/lib/arm64/libcmt.lib")) { return }
    }
    # Windows x64 fallback with the local Windows SDK and Rust's LLVM linker.
    # Only unpack the static desktop CRT libraries from the VS 18.12 catalog.
    $kits = (Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows Kits\Installed Roots').KitsRoot10
    $sdk = Get-ChildItem -LiteralPath "$kits/Lib" -Directory | Where-Object {
        $_.Name -match '^\d+\.\d+\.\d+\.\d+$' -and
        (Test-Path -LiteralPath "$($_.FullName)/um/arm64/kernel32.lib") -and
        (Test-Path -LiteralPath "$($_.FullName)/ucrt/arm64/libucrt.lib")
    } | Sort-Object { [version]$_.Name } -Descending | Select-Object -First 1 -ExpandProperty FullName
    if (!$sdk) { throw 'Install Windows SDK with ARM64 UM and UCRT libraries' }
    $lld = "$Sysroot/lib/rustlib/x86_64-pc-windows-msvc/bin/rust-lld.exe"
    if (!(Test-Path -LiteralPath $lld)) { throw 'Missing Rust LLVM linker' }
    $sha = '54c0cfbe40939e96b7c82d0671608e04b431e3cc5e9d0bd778b8640f598ade0c'
    $name = 'Microsoft.VC.14.52.CRT.ARM64.Desktop.base.vsix'
    $url = "https://download.visualstudio.microsoft.com/download/pr/aad09a18-fd5d-45d3-91e5-9fc87e932d9f/$sha/$name"
    $version = 'VC/Tools/MSVC/14.52.37025/lib/arm64'
    $lib = Join-Path $Dir $version
    Get-VerifiedBuildFile $url $sha "$Dir/$name"
    if (!(Test-Path -LiteralPath "$lib/ready") -or
        (Get-Content -LiteralPath "$lib/ready" -First 1) -ne $sha -or
        !(Test-Path -LiteralPath "$lib/libcmt.lib") -or
        !(Test-Path -LiteralPath "$lib/libvcruntime.lib")) {
        tar.exe -xf "$Dir/$name" -C $Dir --strip-components 1 --include "Contents/$version/*.lib" --exclude '*/enclave/*'
        if ($LASTEXITCODE) { throw 'Cannot unpack ARM64 CRT' }
        foreach ($item in 'libcmt.lib','libvcruntime.lib','libcpmt.lib') {
            if (!(Test-Path -LiteralPath "$lib/$item")) { throw "Missing $item" }
        }
        Set-Content -LiteralPath "$lib/ready" -Value $sha
    }
    return @('-C',"linker=$lld",'-C','linker-flavor=lld-link',"-Lnative=$lib","-Lnative=$sdk/um/arm64","-Lnative=$sdk/ucrt/arm64")
}

function Get-LeafNoteWindowsFlags([string]$Root,[ValidateSet('x64','arm64','x86')][string]$Arch) {
    if (!$IsWindows -or (rustc -vV) -notcontains 'host: x86_64-pc-windows-msvc') { throw 'Requires Windows x64 Rust MSVC' }
    $flags = node "$PSScriptRoot/release-flags.mjs" windows
    if ($LASTEXITCODE -or !$flags) { throw 'Cannot prepare Windows release flags' }
    $dir = Join-Path $Root 'target/windows-cross'
    [void][IO.Directory]::CreateDirectory($dir)
    foreach ($path in "$Root/target",$dir) {
        if ((Get-Item -LiteralPath $path -Force).Attributes -band [IO.FileAttributes]::ReparsePoint) { throw "Redirected build directory: $path" }
    }
    $sysroot = rustc --print sysroot
    $triple = Get-LeafNoteWindowsTarget $Arch
    $std = Get-LeafNoteRustStd $dir $sysroot $triple
    $extra = @($flags)
    if ($sysroot -ne $std) { $extra += "--sysroot=$std" }
    if ($Arch -eq 'arm64') { $extra += @(Get-LeafNoteArmLinkFlags $dir $sysroot) }
    return $extra -join [char]31
}
