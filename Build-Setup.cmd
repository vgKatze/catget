@echo off
setlocal
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0scripts\build-setup.ps1" %*
if errorlevel 1 exit /b %errorlevel%
