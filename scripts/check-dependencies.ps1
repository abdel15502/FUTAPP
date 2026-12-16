#Requires -Version 5.1
<#
.SYNOPSIS
  Checks that build tooling is present: rust toolchain, C compiler, NSIS.
#>
$ErrorActionPreference = 'Continue'
$ok = $true

function Check($name, $script) {
    $r = & $script 2>&1
    if ($LASTEXITCODE -eq 0 -or $r) {
        Write-Host "[OK]   $name : $r"
    } else {
        Write-Host "[FAIL] $name : $r"
        $script:ok = $false
    }
}

Write-Host "== Toolchain =="
Check "rustc" { rustc --version }
Check "cargo" { cargo --version }
Check "host target" { rustup show active-toolchain }
Check "C compiler (cc/gcc)" { (Get-Command gcc,cc,clang -ErrorAction SilentlyContinue | Select-Object -First 1).Source }

Write-Host "== Optional =="
$makensis = Join-Path (Split-Path -Parent $PSScriptRoot) 'tools\nsis\nsis-3.11\makensis.exe'
if (-not (Test-Path $makensis)) { $makensis = Join-Path (Split-Path -Parent $PSScriptRoot) 'tools\nsis\nsis-3.11\Bin\makensis.exe' }
if (Test-Path $makensis) { Write-Host "[OK]   makensis (bundled): $makensis" } else { Write-Host "[WARN] makensis not found - installer build will fail"; $ok = $false }
Check "ffmpeg (converter A/V/V)" { (Get-Command ffmpeg -ErrorAction SilentlyContinue).Source }
Check "git" { (Get-Command git -ErrorAction SilentlyContinue).Source }

if ($ok) { Write-Host "`nAll required tooling present."; exit 0 } else { Write-Host "`nMissing required tooling."; exit 1 }
