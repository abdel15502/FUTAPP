#Requires -Version 5.1
<#
.SYNOPSIS
  Builds FUTAPP release binary and stages distributable files into dist\staging.
#>
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

$version = (Select-String -Path 'Cargo.toml' -Pattern '^version = "([^"]+)"' | Select-Object -First 1).Matches.Groups[1].Value
if (-not $version) { $version = '1.0.0' }

Write-Host "==> Building release binary (this takes a while)..."
cargo build --release -p futapp-desktop
if ($LASTEXITCODE -ne 0) { throw "cargo build failed" }

$exe = Join-Path $root 'target\release\futapp-desktop.exe'
if (-not (Test-Path $exe)) { throw "release exe not found: $exe" }

$stage = Join-Path $root 'dist\staging'
New-Item -ItemType Directory -Force -Path $stage | Out-Null
Copy-Item $exe (Join-Path $stage 'FUTAPP.exe') -Force

# Bundled documentation / legal files
foreach ($f in @('README.md','THIRD_PARTY_LICENSES.md','LICENSE')) {
    $src = Join-Path $root $f
    if (Test-Path $src) { Copy-Item $src (Join-Path $stage ($f -replace '\.md$','.txt')) -Force }
}
if (-not (Test-Path (Join-Path $stage 'README.txt'))) {
    Set-Content (Join-Path $stage 'README.txt') "FUTAPP $version`nAll-in-one Windows desktop suite.`nhttps://futapp.local"
}
if (-not (Test-Path (Join-Path $stage 'THIRD_PARTY_LICENSES.txt'))) {
    Set-Content (Join-Path $stage 'THIRD_PARTY_LICENSES.txt') "See THIRD_PARTY_LICENSES.md in the source repository."
}

# Non-empty data dir marker -> enables portable mode automatically
# (Compress-Archive skips empty directories, so include a placeholder).
$dataDir = Join-Path $stage 'data'
New-Item -ItemType Directory -Force -Path $dataDir | Out-Null
if (-not (Get-ChildItem $dataDir -Force)) {
    Set-Content (Join-Path $dataDir '.keep') "Portable data directory - safe to delete contents, not the folder."
}

Write-Host "==> Staged in $stage"
Get-ChildItem $stage | Select-Object Name, Length
Write-Host "FUTAPP version: $version"
