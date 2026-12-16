#Requires -Version 5.1
<#
.SYNOPSIS
  Builds the NSIS installer using the bundled portable makensis.
#>
param(
    [string]$Version = '1.0.0'
)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

& (Join-Path $PSScriptRoot 'build.ps1')
if ($LASTEXITCODE -ne 0) { throw "build.ps1 failed" }

# Locate makensis: bundled tools\nsis or PATH
$makensis = Join-Path $root 'tools\nsis\nsis-3.11\makensis.exe'
if (-not (Test-Path $makensis)) {
    $makensis = Join-Path $root 'tools\nsis\nsis-3.11\Bin\makensis.exe'
}
if (-not (Test-Path $makensis)) {
    $cmd = Get-Command makensis.exe -ErrorAction SilentlyContinue
    if ($cmd) { $makensis = $cmd.Source }
}
if (-not (Test-Path $makensis)) { throw "makensis.exe not found - run scripts\bootstrap-nsis.ps1 or install NSIS" }

$script = Join-Path $root 'installer\futapp.nsi'
& $makensis /V2 $script
if ($LASTEXITCODE -ne 0) { throw "makensis failed with code $LASTEXITCODE" }

$dist = Join-Path $root 'dist'
$exe = Join-Path $dist "FUTAPP_Setup_${Version}_x64.exe"
if (-not (Test-Path $exe)) { throw "installer not produced: $exe" }

# Refresh checksums + release notes for all artifacts
$checksums = Join-Path $dist 'FUTAPP_Checksums.txt'
$lines = Get-ChildItem $dist -File | Where-Object { $_.Name -ne 'FUTAPP_Checksums.txt' } | ForEach-Object {
    $h = (Get-FileHash $_.FullName -Algorithm SHA256).Hash.ToLower()
    "$h  $($_.Name)"
}
$lines | Set-Content $checksums -Encoding ascii

Write-Host "==> Installer: $exe"
Get-ChildItem $dist -File | Select-Object Name, @{n='MB';e={[math]::Round($_.Length/1MB,1)}}
