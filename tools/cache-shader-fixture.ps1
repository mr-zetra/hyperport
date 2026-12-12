[CmdletBinding()]
param()

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$runtime = Join-Path $root 'dist\Hyperport\Hyperport.exe'
$cache = Join-Path $root 'target\shader-fixtures'
$hex = & $runtime prepare-fixture --hex
if ($LASTEXITCODE -ne 0 -or $hex -notmatch '\A[0-9a-f]{64,}\z') {
    throw 'Compute fixture compilation did not return bytecode'
}
$bytes = [Convert]::FromHexString($hex)
$hash = [Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($bytes)).ToLowerInvariant()
New-Item -ItemType Directory -Path $cache -Force | Out-Null
$file = Join-Path $cache "$hash.dxbc"
if (!(Test-Path -LiteralPath $file -PathType Leaf)) {
    $temp = Join-Path $cache "$([Guid]::NewGuid()).tmp"
    try {
        [IO.File]::WriteAllBytes($temp, $bytes)
        try {
            [IO.File]::Move($temp, $file)
        } catch [IO.IOException] {
            if (!(Test-Path -LiteralPath $file -PathType Leaf)) { throw }
        }
    } finally {
        if (Test-Path -LiteralPath $temp -PathType Leaf) {
            Remove-Item -LiteralPath $temp
        }
    }
}
if ((Get-FileHash -LiteralPath $file -Algorithm SHA256).Hash -ne $hash) {
    throw 'Cached shader fixture failed integrity verification'
}
[pscustomobject]@{ Shader = 'compute_fixture'; Bytes = $bytes.Length; SHA256 = $hash; File = $file }
