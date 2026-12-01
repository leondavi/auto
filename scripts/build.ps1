<#
.SYNOPSIS
  Build the auto Windows installer (setup .exe) and portable .zip into dist\.

.DESCRIPTION
  Run on Windows. Builds the release binary with Cargo, then packages:
    dist\auto_<version>_x64-setup.exe          NSIS installer (per-user, adds auto to PATH)
    dist\auto-x86_64-pc-windows-msvc.zip       portable binary, used by scripts\install.ps1

  Needs Rust (https://rustup.rs) and NSIS (winget install NSIS.NSIS, or
  choco install nsis). GitHub's Windows runners ship with NSIS.

  macOS .dmg and Linux .deb files are built with scripts/build.sh on those
  systems, or all at once by .github/workflows/release.yml from one tag.

.EXAMPLE
  .\scripts\build.ps1
#>

[CmdletBinding()]
param()

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

$root = Split-Path -Parent $PSScriptRoot
Push-Location $root

function Write-Step($msg) { Write-Host "==> $msg" -ForegroundColor Yellow }

try {
  if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
    throw 'Rust is not installed. Install it from https://rustup.rs and reopen this terminal.'
  }

  $version = (Select-String -Path Cargo.toml -Pattern '^version\s*=\s*"(.+)"' | Select-Object -First 1).Matches[0].Groups[1].Value
  $triple = 'x86_64-pc-windows-msvc'
  $dist = Join-Path $root 'dist'
  New-Item -ItemType Directory -Force -Path $dist | Out-Null

  Write-Step "Building auto $version ($triple)"
  cargo build --release --locked --target $triple
  if ($LASTEXITCODE -ne 0) { throw 'cargo build failed.' }
  $exe = Join-Path $root "target\$triple\release\auto.exe"

  # Staging folder with everything the installer ships.
  $stage = Join-Path $env:TEMP "auto-stage-$PID"
  Remove-Item -Recurse -Force $stage -ErrorAction SilentlyContinue
  New-Item -ItemType Directory -Path $stage | Out-Null
  Copy-Item $exe $stage
  Copy-Item README.md $stage
  Copy-Item LICENSE (Join-Path $stage 'LICENSE.txt')
  Copy-Item assets\icons\auto.ico $stage

  Write-Step 'Packaging the portable .zip'
  $zip = Join-Path $dist "auto-$triple.zip"
  Remove-Item $zip -ErrorAction SilentlyContinue
  Compress-Archive -Path (Join-Path $stage 'auto.exe'), (Join-Path $stage 'README.md'), (Join-Path $stage 'LICENSE.txt') -DestinationPath $zip

  # Strict mode forbids reading .Source off a $null result, so check first.
  $found = Get-Command makensis -ErrorAction SilentlyContinue
  $makensis = if ($found) { $found.Source } else { $null }
  if (-not $makensis) {
    $candidate = Join-Path ${env:ProgramFiles(x86)} 'NSIS\makensis.exe'
    if (Test-Path $candidate) { $makensis = $candidate }
  }
  if (-not $makensis) {
    throw 'NSIS is not installed (needed for the setup .exe). Install it with: winget install NSIS.NSIS'
  }

  Write-Step 'Building the setup .exe'
  $setup = Join-Path $dist "auto_${version}_x64-setup.exe"
  & $makensis /V2 "/DVERSION=$version" "/DSRCDIR=$stage" "/DOUTFILE=$setup" (Join-Path $root 'packaging\windows\auto.nsi')
  if ($LASTEXITCODE -ne 0) { throw 'makensis failed. See the output above.' }

  Remove-Item -Recurse -Force $stage
  Write-Step 'Artifacts'
  Get-ChildItem $dist -File | Where-Object { $_.Extension -in '.exe', '.zip' } | ForEach-Object {
    Write-Host ("   {0}  ({1} MB)" -f $_.Name, [math]::Round($_.Length / 1MB, 1)) -ForegroundColor Green
  }
  Write-Host "`nDone." -ForegroundColor Green
}
finally {
  Pop-Location
}
