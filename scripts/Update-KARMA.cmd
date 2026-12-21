@echo off
title KARMA DX12 - 1-Click Auto-Updater
(
    if exist "%~dp0scripts\install.ps1" (
        powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0scripts\install.ps1" -Update %*
    ) else if exist "%~dp0mods\karmaStuff\install.ps1" (
        powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0mods\karmaStuff\install.ps1" -Update -GameDir "%~dp0." %*
    ) else if exist "%~dp0karmaStuff\install.ps1" (
        powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0karmaStuff\install.ps1" -Update -GameDir "%~dp0." %*
    ) else if exist "%~dp0install.ps1" (
        powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0install.ps1" -Update %*
    ) else (
        echo.
        echo [!] Could not locate scripts\install.ps1 or karmaStuff\install.ps1 next to Update-KARMA.cmd.
        echo     Download the latest Release .zip from https://github.com/cxq9dev/KARMA/releases/latest
        cmd /c exit 1
    )
    if errorlevel 1 (
        echo.
        echo Updater stopped with an error. Check the message above.
        echo.
        if not defined KARMA_NO_PAUSE pause
        exit /b 1
    ) else (
        echo.
        if not defined KARMA_NO_PAUSE pause
        exit /b 0
    )
)
