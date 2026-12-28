@echo off
title KARMA DX12 - Installation simple Tequila
echo ===================================================
echo   KARMA DX12 - Installation simple sur Tequila
echo   (Aucun Rust requis : utilise le build officiel GitHub)
echo ===================================================
echo.
powershell.exe -NoProfile -ExecutionPolicy Bypass -File "%~dp0scripts\install-tequila-simple.ps1" %*
if errorlevel 1 (
  echo.
  echo [ERREUR] L'installation a echoue. Regarde le message rouge ci-dessus.
  pause
  exit /b 1
)
echo.
pause
