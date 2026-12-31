[CmdletBinding()]
param(
    [ValidateSet('release', 'diagnostics', 'profiling')]
    [string]$BuildProfile = 'release',
    [switch]$Offline
)

$ErrorActionPreference = 'Stop'
$cargoSyncFlag = if ($Offline) { '--offline' } else { '--locked' }
$root = Split-Path -Parent $PSScriptRoot
Push-Location $root
try {
    $tempDir = Join-Path (Split-Path -Parent $root) '_test_tmp'
    New-Item -ItemType Directory -Force -Path $tempDir | Out-Null
    $env:TEMP = $tempDir
    $env:TMP = $tempDir

    if (-not $env:HYPERPORT_BUILD_ID) {
        $stamp = (Get-Date).ToUniversalTime().ToString('yyyyMMddHHmmss')
        $env:HYPERPORT_BUILD_ID = "0.7.4-$stamp"
    }

    cargo +1.98.1 test $cargoSyncFlag --target x86_64-pc-windows-msvc -p larp-core -p larp-formats -p larp-gpu -p larp-hle -p larp-ultrawide -p hyperport-runtime
    if ($LASTEXITCODE -ne 0) { throw 'Runtime workspace tests failed' }

    $prevRustFlags = $env:RUSTFLAGS
    if ($BuildProfile -eq 'release') {
        $env:RUSTFLAGS = '-C link-arg=/Brepro -C link-arg=/GUARD:CF -C link-arg=/DEBUG:NONE -C target-feature=+crt-static'
    }
    cargo +1.98.1 build $cargoSyncFlag --target x86_64-pc-windows-msvc --profile $BuildProfile -p hyperport-runtime
    $buildExit = $LASTEXITCODE
    $env:RUSTFLAGS = $prevRustFlags
    if ($buildExit -ne 0) { throw 'Hyperport.exe build failed' }

    npm.cmd run build --prefix (Join-Path $root 'launcher')
    if ($LASTEXITCODE -ne 0) { throw 'Launcher frontend build failed' }

    $launcherCargoHome = Join-Path $root 'target\cargo-home-launcher'
    $env:CARGO_HOME = $launcherCargoHome
    cargo +1.98.1 test $cargoSyncFlag --target x86_64-pc-windows-msvc --manifest-path (Join-Path $root 'launcher\src-tauri\Cargo.toml')
    if ($LASTEXITCODE -ne 0) { throw 'HyperportLauncher tests failed' }

    $prevRustFlags = $env:RUSTFLAGS
    $env:RUSTFLAGS = '-C link-arg=/Brepro -C link-arg=/GUARD:CF -C link-arg=/DEBUG:NONE -C target-feature=+crt-static'
    cargo +1.98.1 build $cargoSyncFlag --release --target x86_64-pc-windows-msvc --manifest-path (Join-Path $root 'launcher\src-tauri\Cargo.toml')
    $launcherExit = $LASTEXITCODE
    $env:RUSTFLAGS = $prevRustFlags
    if ($launcherExit -ne 0) { throw 'HyperportLauncher.exe build failed' }

    if ($BuildProfile -eq 'release') {
        $dest = Join-Path $root 'dist\Hyperport'
        $shaderDest = Join-Path $dest 'shader-replace'
        if (Test-Path -LiteralPath $shaderDest) {
            Remove-Item -LiteralPath $shaderDest -Recurse -Force
        }
        New-Item -ItemType Directory -Force -Path (Join-Path $dest 'licenses'), (Join-Path $dest 'docs'), $shaderDest | Out-Null
        Copy-Item -LiteralPath (Join-Path $root 'target\x86_64-pc-windows-msvc\release\Hyperport.exe') -Destination (Join-Path $dest 'Hyperport.exe') -Force
        Copy-Item -LiteralPath (Join-Path $root 'launcher\src-tauri\target\x86_64-pc-windows-msvc\release\HyperportLauncher.exe') -Destination (Join-Path $dest 'HyperportLauncher.exe') -Force
        Copy-Item -Path (Join-Path $root 'target\shader-replace\*') -Destination (Join-Path $dest 'shader-replace\') -Recurse -Force
        Copy-Item -LiteralPath (Join-Path $root 'LICENSE') -Destination (Join-Path $dest 'licenses\LICENSE-GPL-3.0.txt') -Force
        Copy-Item -LiteralPath (Join-Path $root 'NOTICE') -Destination (Join-Path $dest 'licenses\NOTICE.txt') -Force
        Copy-Item -LiteralPath (Join-Path $root 'THIRD_PARTY_NOTICES.md') -Destination (Join-Path $dest 'THIRD_PARTY_NOTICES.txt') -Force
        Copy-Item -LiteralPath (Join-Path $root 'README.md') -Destination (Join-Path $dest 'README.md') -Force
        Copy-Item -LiteralPath (Join-Path $root 'scripts\get-runtimes.ps1') -Destination (Join-Path $dest 'get-runtimes.ps1') -Force
        Get-FileHash -LiteralPath (Join-Path $dest 'Hyperport.exe'), (Join-Path $dest 'HyperportLauncher.exe') -Algorithm SHA256
    }
} finally {
    if ($tempDir -and (Test-Path $tempDir)) {
        Remove-Item $tempDir -Recurse -Force -ErrorAction SilentlyContinue
    }
    Pop-Location
}
