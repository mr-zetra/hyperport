param(
    [string]$DistDir = "$PSScriptRoot\..\dist\Hyperport",
    [string]$OutDir = "$PSScriptRoot\..\dist\release"
)

Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"
$ProgressPreference = "SilentlyContinue"

$ResolvedDist = (Resolve-Path $DistDir).Path
if (-not (Test-Path (Join-Path $ResolvedDist "Hyperport.exe")) -or
    -not (Test-Path (Join-Path $ResolvedDist "HyperportLauncher.exe"))) {
    throw "Hyperport.exe and HyperportLauncher.exe must both be staged in $ResolvedDist before packaging."
}

New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
$ResolvedOut = (Resolve-Path $OutDir).Path

$StageParent = Join-Path $env:TEMP ("hyperport-pkg-" + [guid]::NewGuid().ToString("N"))
$StageRoot = Join-Path $StageParent "Hyperport"
New-Item -ItemType Directory -Force -Path $StageRoot | Out-Null

try {
    $IncludeFiles = @(
        "Hyperport.exe",
        "HyperportLauncher.exe",
        "SDL3.dll",
        "sdl3-license.txt",
        "THIRD_PARTY_NOTICES.txt",
        "README.md",
        "get-runtimes.ps1"
    )
    $IncludeDirs = @(
        "D3D12",
        "dlss",
        "dlss-int8",
        "fsr",
        "mfg",
        "shader-replace",
        "streamline",
        "xess",
        "licenses",
        "configuration"
    )

    foreach ($RelFile in $IncludeFiles) {
        $Src = Join-Path $ResolvedDist $RelFile
        if (Test-Path $Src) {
            Copy-Item -LiteralPath $Src -Destination (Join-Path $StageRoot $RelFile) -Force
        }
    }

    foreach ($RelDir in $IncludeDirs) {
        $Src = Join-Path $ResolvedDist $RelDir
        if (Test-Path $Src) {
            Copy-Item -LiteralPath $Src -Destination (Join-Path $StageRoot $RelDir) -Recurse -Force
        }
    }

    $ZipPath = Join-Path $ResolvedOut "Hyperport-win64.zip"
    if (Test-Path $ZipPath) {
        Remove-Item -LiteralPath $ZipPath -Force
    }
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    [System.IO.Compression.ZipFile]::CreateFromDirectory($StageRoot, $ZipPath, [System.IO.Compression.CompressionLevel]::Optimal, $false)

    $ZipHash = (Get-FileHash -LiteralPath $ZipPath -Algorithm SHA256).Hash.ToLowerInvariant()
    $SumsPath = Join-Path $ResolvedOut "SHA256SUMS.txt"
    "$ZipHash  Hyperport-win64.zip`n" | Set-Content -LiteralPath $SumsPath -Encoding Ascii -NoNewline

    Write-Output "Packaged: $ZipPath ($ZipHash)"
    Write-Output "Checksums: $SumsPath"
}
finally {
    if (Test-Path $StageParent) {
        Remove-Item -LiteralPath $StageParent -Recurse -Force -ErrorAction SilentlyContinue
    }
}
