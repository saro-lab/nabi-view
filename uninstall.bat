@echo off
setlocal
powershell.exe -NoLogo -NoProfile -ExecutionPolicy Bypass -File "%~dp0build\uninstall-windows.ps1" %*
exit /b %errorlevel%
