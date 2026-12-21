@echo off
title KARMA Online - 1-Click Auto-Updater
setlocal
set "ROOT=%~dp0"
if "%ROOT:~-1%"=="\" set "ROOT=%ROOT:~0,-1%"
powershell -NoProfile -ExecutionPolicy Bypass -Command ^
  "$ErrorActionPreference = 'Stop';" ^
  "$root = '%ROOT%';" ^
  "Write-Host '=== KARMA Online Auto-Updater ===' -ForegroundColor Cyan;" ^
  "$curExe = Join-Path $root 'karma-online-launcher.exe';" ^
  "$curVer = if (Test-Path -LiteralPath $curExe) { (Get-Item -LiteralPath $curExe).VersionInfo.FileVersion } else { 'unknown' };" ^
  "Write-Host ('Installed launcher version: ' + $curVer);" ^
  "$rel = Invoke-RestMethod -Uri 'https://api.github.com/repos/cxq9dev/KARMA/releases/latest' -Headers @{ 'User-Agent' = 'KARMA-Online-Updater' };" ^
  "$tag = [string]$rel.tag_name;" ^
  "$asset = $rel.assets | Where-Object { $_.name -match '^KARMA-Online-.*-Windows-x64\.zip$' } | Select-Object -First 1;" ^
  "if (-not $asset) { throw 'Could not find KARMA-Online Windows x64 zip in latest release.' };" ^
  "Write-Host ('Latest release: ' + $tag + ' (' + $asset.name + ')') -ForegroundColor Green;" ^
  "$running = @(Get-Process -Name 'karma-online-launcher','karma-server' -ErrorAction SilentlyContinue);" ^
  "if ($running.Count -gt 0) { Write-Host 'Closing running KARMA Online launcher/server before replacing binaries...' -ForegroundColor Yellow; $running | Stop-Process -Force -ErrorAction SilentlyContinue; Start-Sleep -Milliseconds 700 };" ^
  "$tmp = Join-Path $env:TEMP ('karma_online_upd_' + [guid]::NewGuid().ToString('N'));" ^
  "$zip = Join-Path $tmp $asset.name;" ^
  "New-Item -ItemType Directory -Path $tmp -Force | Out-Null;" ^
  "try {" ^
  "  Write-Host 'Downloading update...' -ForegroundColor Cyan;" ^
  "  Invoke-WebRequest -Uri $asset.browser_download_url -OutFile $zip -Headers @{ 'User-Agent' = 'KARMA-Online-Updater' };" ^
  "  Expand-Archive -LiteralPath $zip -DestinationPath $tmp -Force;" ^
  "  $inner = Get-ChildItem -LiteralPath $tmp -Directory | Where-Object { Test-Path (Join-Path $_.FullName 'karma-online-launcher.exe') } | Select-Object -First 1;" ^
  "  if (-not $inner) { throw 'Extracted archive did not contain karma-online-launcher.exe.' };" ^
  "  New-Item -ItemType Directory -Path (Join-Path $root 'bins\online'), (Join-Path $root 'docs'), (Join-Path $root 'scripts') -Force | Out-Null;" ^
  "  foreach ($relPath in @('karma-online-launcher.exe','karma-server.exe','bins\online\dxgi.dll','LICENSE','README.txt')) {" ^
  "    $s = Join-Path $inner.FullName $relPath; if (Test-Path -LiteralPath $s) { Copy-Item -LiteralPath $s -Destination (Join-Path $root $relPath) -Force }" ^
  "  };" ^
  "  foreach ($dirName in @('docs','scripts')) {" ^
  "    $sd = Join-Path $inner.FullName $dirName; if (Test-Path -LiteralPath $sd) { Copy-Item -Path (Join-Path $sd '*') -Destination (Join-Path $root $dirName) -Recurse -Force }" ^
  "  };" ^
  "  Write-Host ('Updated KARMA Online to ' + $tag + '! Preserved profile.json, server.toml, player_data.db, and resources/.') -ForegroundColor Green;" ^
  "} finally { Remove-Item -LiteralPath $tmp -Recurse -Force -ErrorAction SilentlyContinue }"
if errorlevel 1 (
    echo.
    echo [!] Update failed. Check the message above or download from https://github.com/cxq9dev/KARMA/releases/latest
    if not defined KARMA_NO_PAUSE pause
    exit /b 1
)
echo.
if not defined KARMA_NO_PAUSE pause
exit /b 0
