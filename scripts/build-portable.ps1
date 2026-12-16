#Requires -Version 5.1
<#
.SYNOPSIS
  Creates the portable ZIP distribution and checksums.
#>
param(
    [string]$Version = '1.0.0'
)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

& (Join-Path $PSScriptRoot 'build.ps1')
if ($LASTEXITCODE -ne 0) { throw "build.ps1 failed" }

$dist = Join-Path $root 'dist'
$stage = Join-Path $dist 'staging'
$zipName = "FUTAPP_Portable_${Version}_x64.zip"
$zipPath = Join-Path $dist $zipName

if (Test-Path $zipPath) { Remove-Item $zipPath -Force }
Compress-Archive -Path (Join-Path $stage '*') -DestinationPath $zipPath -CompressionLevel Optimal

# Checksums for all dist artifacts
$checksums = Join-Path $dist 'FUTAPP_Checksums.txt'
$lines = Get-ChildItem $dist -File | Where-Object { $_.Name -ne 'FUTAPP_Checksums.txt' } | ForEach-Object {
    $h = (Get-FileHash $_.FullName -Algorithm SHA256).Hash.ToLower()
    "$h  $($_.Name)"
}
$lines | Set-Content $checksums -Encoding ascii

# Release notes
$notes = Join-Path $dist 'FUTAPP_Release_Notes.md'
@"
# FUTAPP $Version - Release Notes

## Highlights
- All-in-one Windows desktop suite: files, media, storage, system, utilities, cloud.
- Rust + Slint, offline-first, no telemetry.

## Install
- EXE installer: FUTAPP_Setup_${Version}_x64.exe (per-user, no admin needed)
- Portable: FUTAPP_Portable_${Version}_x64.zip (data kept in .\data)

## Known limitations
See IMPLEMENTATION_STATUS.md in the source repository.
"@ | Set-Content $notes -Encoding utf8

Write-Host "==> Portable package: $zipPath"
Get-ChildItem $dist -File | Select-Object Name, @{n='MB';e={[math]::Round($_.Length/1MB,1)}}
