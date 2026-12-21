@echo off
title KARMA DX12 - Universal Installer
(
    powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0scripts\install.ps1" -Interactive %*
    if errorlevel 1 (
        echo.
        echo Installer stopped with an error. Check the message above.
        echo.
        if not defined KARMA_NO_PAUSE pause
        exit /b 1
    ) else (
        echo.
        echo   Tip: Already using OptiScaler, ReShade, or another dxgi.dll mod? Pick [1] version.dll
        echo        when prompted -- never rename dxgi.dll to a random name, it will not load!
        echo   Tip: If your DirectX 12 runner binds F7 to First-Person, set open_key = F8 in
        echo        karmaStuff\karmaConfig.ini or press RB + D-Pad Down -^> Settings -^> Menu Open Key.
        echo.
        if not defined KARMA_NO_PAUSE pause
        exit /b 0
    )
)
