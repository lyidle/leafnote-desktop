#Requires -Version 7.4
# Explicit entry names, bounded reads and memory-only plaintext. No path from the ZIP is extracted.
function Write-SigningBackup([string]$Archive, [string]$Ring, [string]$Code, [hashtable]$Files) {
    $stream = [IO.MemoryStream]::new()
    try {
        $zip = [IO.Compression.ZipArchive]::new($stream, 'Create', $true)
        try {
            foreach ($key in $Files.Keys) {
                $s = $zip.CreateEntry($key).Open()
                try { $s.Write($Files[$key]) } finally { $s.Dispose() }
            }
        } finally { $zip.Dispose() }
        $bytes = $stream.ToArray()
        try {
            $argsGpg = @('--no-symkey-cache','--symmetric','--cipher-algo','AES256','--output','-','-')
            $cipher = Invoke-SigningGpg -Directory $Ring -Options $argsGpg -Password $Code -Data $bytes -Bytes
            if (!$cipher.Length) { throw 'Empty backup.' }
            Write-SigningBytes $Archive $cipher
        } finally { [Array]::Clear($bytes) }
    } finally {
        [Array]::Clear($stream.GetBuffer())
        $stream.Dispose()
    }
}

function Read-SigningBackup([string]$Archive, [string]$Ring, [string]$Code, [string[]]$Names) {
    $file = Get-Item -LiteralPath $Archive
    if ($file.Length -gt 1MB -or $file.Attributes -band [IO.FileAttributes]::ReparsePoint) {
        throw 'Invalid backup file.'
    }
    $argsGpg = @('--no-symkey-cache','--max-output','1048576','--decrypt','--output','-','-')
    $bytes = Invoke-SigningGpg -Directory $Ring -Options $argsGpg -Password $Code -Data ([IO.File]::ReadAllBytes($Archive)) -Bytes
    $files = @{}
    try {
        $stream = [IO.MemoryStream]::new($bytes)
        $zip = [IO.Compression.ZipArchive]::new($stream, 'Read')
        try {
            if ($zip.Entries.Count -ne $Names.Count) { throw 'Unexpected backup content.' }
            foreach ($name in $Names) {
                $entry = $zip.GetEntry($name)
                if (!$entry -or $entry.Length -lt 1 -or $entry.Length -gt 131072) {
                    throw 'Missing or oversized backup entry.'
                }
                $s = $entry.Open()
                $buf = [byte[]]::new([int]$entry.Length)
                try { $s.ReadExactly($buf, 0, $buf.Length); $files[$name] = $buf } finally { $s.Dispose() }
            }
        } finally { $zip.Dispose(); $stream.Dispose() }
        return $files
    } finally { [Array]::Clear($bytes) }
}
