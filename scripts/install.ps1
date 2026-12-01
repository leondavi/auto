<#
.SYNOPSIS
  Install auto on Windows from the latest GitHub release (no admin needed).

.DESCRIPTION
    irm https://raw.githubusercontent.com/leondavi/auto/main/scripts/install.ps1 | iex

  Installs auto.exe into %LOCALAPPDATA%\Programs\auto and adds it to your user
  PATH. Prefer a classic installer? Download auto_<version>_x64-setup.exe from
  the releases page instead.

  Options (environment variables): AUTO_VERSION (e.g. v0.2.0), AUTO_REPO.
#>

$ErrorActionPreference = 'Stop'
$repo = if ($env:AUTO_REPO) { $env:AUTO_REPO } else { 'leondavi/auto' }
$version = if ($env:AUTO_VERSION) { $env:AUTO_VERSION } else { 'latest' }
$asset = 'auto-x86_64-pc-windows-msvc.zip'
$url = if ($version -eq 'latest') {
  "https://github.com/$repo/releases/latest/download/$asset"
} else {
  "https://github.com/$repo/releases/download/$version/$asset"
}

$dir = Join-Path $env:LOCALAPPDATA 'Programs\auto'
$tmp = Join-Path $env:TEMP "auto-install-$PID"
New-Item -ItemType Directory -Force -Path $dir, $tmp | Out-Null

Write-Host "==> Downloading $asset ($version)" -ForegroundColor Yellow
Invoke-WebRequest -Uri $url -OutFile (Join-Path $tmp $asset) -UseBasicParsing
Expand-Archive -Path (Join-Path $tmp $asset) -DestinationPath $tmp -Force
Copy-Item (Join-Path $tmp 'auto.exe') $dir -Force
Remove-Item -Recurse -Force $tmp

$userPath = [Environment]::GetEnvironmentVariable('Path', 'User')
$parts = @()
if ($userPath) { $parts = $userPath.Split(';') | Where-Object { $_ -and $_ -ne $dir } }
[Environment]::SetEnvironmentVariable('Path', ((@($parts) + $dir) -join ';'), 'User')
$env:Path = "$env:Path;$dir"

Write-Host "==> Installed $(& (Join-Path $dir 'auto.exe') --version) to $dir" -ForegroundColor Yellow
Write-Host "`n  Next (in a new terminal):`n    auto --scan`n    auto ui`n"
