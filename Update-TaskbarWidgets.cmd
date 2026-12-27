@echo off
setlocal
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0scripts\update.ps1" %*
set "EXIT_CODE=%ERRORLEVEL%"
if not "%EXIT_CODE%"=="0" (
    echo.
    echo Guncelleme sirasinda bir hata olustu (Kod: %EXIT_CODE%).
    pause
)
exit /b %EXIT_CODE%
