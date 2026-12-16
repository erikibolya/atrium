@echo off
rem Local Windows desktop dev build: build -> current-user install -> launch.
rem No GitHub/CI/CD, no signing keys, no auto-update.
powershell.exe -NoProfile -ExecutionPolicy Bypass -File "%~dp0dev-local.ps1" %*
exit /b %ERRORLEVEL%
