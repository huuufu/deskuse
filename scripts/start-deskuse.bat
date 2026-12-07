@echo off
chcp 65001 >nul
cd /d "%~dp0"
if exist "deskuse.exe" (
    deskuse.exe serve --open-ui
) else if exist "..\target\release\deskuse.exe" (
    ..\target\release\deskuse.exe serve --open-ui
) else (
    echo [ERROR] deskuse.exe not found. Run scripts\build-release.ps1 first.
    pause
)
