<#
.SYNOPSIS
  Install auto on Windows from the latest GitHub release (no admin needed).

.DESCRIPTION
    irm https://raw.githubusercontent.com/leondavi/auto/main/scripts/install.ps1 | iex

  Installs auto.exe into %LOCALAPPDATA%\Programs\auto and adds it to your user
  PATH. The download is checked against the release's SHA256SUMS first.
  Prefer a classic installer? Download auto_<version>_x64-setup.exe from
  the releases page instead.

  Options (environment variables): AUTO_VERSION (e.g. v0.2.0), AUTO_REPO.
#>

$ErrorActionPreference = 'Stop'
$repo = if ($env:AUTO_REPO) { $env:AUTO_REPO } else { 'leondavi/auto' }
$version = if ($env:AUTO_VERSION) { $env:AUTO_VERSION } else { 'latest' }
$asset = 'auto-x86_64-pc-windows-msvc.zip'
$base = if ($version -eq 'latest') {
  "https://github.com/$repo/releases/latest/download"
} else {
  "https://github.com/$repo/releases/download/$version"
}
$url = "$base/$asset"

$dir = Join-Path $env:LOCALAPPDATA 'Programs\auto'
$tmp = Join-Path $env:TEMP "auto-install-$PID"
New-Item -ItemType Directory -Force -Path $dir, $tmp | Out-Null

Write-Host "==> Downloading $asset ($version)" -ForegroundColor Cyan
$zip = Join-Path $tmp $asset
Invoke-WebRequest -Uri $url -OutFile $zip -UseBasicParsing

# Every release publishes SHA256SUMS: refuse a file that doesn't match it.
$sums = Join-Path $tmp 'SHA256SUMS'
Invoke-WebRequest -Uri "$base/SHA256SUMS" -OutFile $sums -UseBasicParsing
$expected = $null
foreach ($line in Get-Content $sums) {
  $fields = $line.Trim() -split '\s+'
  if ($fields.Count -ge 2 -and $fields[1].TrimStart('*') -eq $asset) {
    $expected = $fields[0].ToLowerInvariant()
    break
  }
}
if (-not $expected) {
  Remove-Item -Recurse -Force $tmp
  throw "SHA256SUMS lists no checksum for $asset"
}
$actual = (Get-FileHash -Algorithm SHA256 -Path $zip).Hash.ToLowerInvariant()
if ($actual -ne $expected) {
  Remove-Item -Recurse -Force $tmp
  throw "checksum mismatch for $asset (expected $expected, got $actual) - try again; if it persists, report it"
}
Write-Host "==> Checksum verified" -ForegroundColor Cyan

Expand-Archive -Path $zip -DestinationPath $tmp -Force
Copy-Item (Join-Path $tmp 'auto.exe') $dir -Force
Remove-Item -Recurse -Force $tmp

$userPath = [Environment]::GetEnvironmentVariable('Path', 'User')
$parts = @()
if ($userPath) { $parts = $userPath.Split(';') | Where-Object { $_ -and $_ -ne $dir } }
[Environment]::SetEnvironmentVariable('Path', ((@($parts) + $dir) -join ';'), 'User')
$env:Path = "$env:Path;$dir"

Write-Host "==> Installed $(& (Join-Path $dir 'auto.exe') --version) to $dir" -ForegroundColor Cyan
Write-Host "`n  Next (in a new terminal):`n    auto --scan`n    auto ui`n"
