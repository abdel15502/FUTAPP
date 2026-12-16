#Requires -Version 5.1
<#
.SYNOPSIS
  Downloads the portable NSIS compiler into tools\nsis (no admin needed).
#>
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$dest = Join-Path $root 'tools\nsis'
$zip = Join-Path $env:TEMP 'nsis-3.11.zip'

if (Test-Path (Join-Path $dest 'nsis-3.11\makensis.exe')) {
    Write-Host "NSIS already present."
    exit 0
}

Write-Host "Downloading NSIS 3.11..."
curl.exe -sL -o $zip "https://downloads.sourceforge.net/project/nsis/NSIS%203/3.11/nsis-3.11.zip" --max-time 300
if ($LASTEXITCODE -ne 0) { throw "download failed" }

New-Item -ItemType Directory -Force -Path $dest | Out-Null
Expand-Archive $zip $dest -Force

$mk = Join-Path $dest 'nsis-3.11\makensis.exe'
if (-not (Test-Path $mk)) { throw "makensis.exe not found after extract" }
& $mk /VERSION
Write-Host "NSIS ready at $mk"
