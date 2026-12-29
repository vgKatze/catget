[CmdletBinding()]
param(
    [string]$InstallDir = (Join-Path $env:LOCALAPPDATA "Programs\Catget"),
    [switch]$PurgeData
)

$ErrorActionPreference = "Stop"

$ProjectRoot = Split-Path -Parent $PSScriptRoot
$UninstallExe = Join-Path $InstallDir "uninstall.exe"
if (-not (Test-Path $UninstallExe)) {
    $UninstallExe = Join-Path $ProjectRoot "dist\Catget-Setup.exe"
}

if (Test-Path $UninstallExe) {
    $uArgs = @("--uninstall", "--silent", "--dir", "`"$InstallDir`"")
    if ($PurgeData) { $uArgs += "--purge-data" }
    $p = Start-Process -FilePath $UninstallExe -ArgumentList $uArgs -Wait -PassThru
    if ($p.ExitCode -ne 0) {
        throw "Uninstall exited with code $($p.ExitCode)"
    }
    Write-Host "Uninstall complete." -ForegroundColor Cyan
    exit 0
}

# Fallback manual cleanup if no setup/uninstall binary exists.
Get-Process -Name "catget" -ErrorAction SilentlyContinue | Stop-Process -Force
Get-Process -Name "catget-settings" -ErrorAction SilentlyContinue | Stop-Process -Force
Get-Process -Name "taskbar-widgets" -ErrorAction SilentlyContinue | Stop-Process -Force
Start-Sleep -Milliseconds 300
Remove-ItemProperty -Path "HKCU:\Software\Microsoft\Windows\CurrentVersion\Run" -Name "Catget" -ErrorAction SilentlyContinue
Remove-ItemProperty -Path "HKCU:\Software\Microsoft\Windows\CurrentVersion\Run" -Name "TaskbarWidgets" -ErrorAction SilentlyContinue
Remove-Item -Path "HKCU:\Software\Microsoft\Windows\CurrentVersion\App Paths\catget.exe" -Force -ErrorAction SilentlyContinue
Remove-Item -Path "HKCU:\Software\Microsoft\Windows\CurrentVersion\App Paths\taskbar-widgets.exe" -Force -ErrorAction SilentlyContinue
Remove-Item -Path "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Catget" -Force -ErrorAction SilentlyContinue
Remove-Item -Path "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\TaskbarWidgets" -Force -ErrorAction SilentlyContinue
Remove-Item -Path (Join-Path $env:APPDATA "Microsoft\Windows\Start Menu\Programs\Catget.lnk") -Force -ErrorAction SilentlyContinue
Remove-Item -Path (Join-Path $env:APPDATA "Microsoft\Windows\Start Menu\Programs\Taskbar Widgets.lnk") -Force -ErrorAction SilentlyContinue
Remove-Item -Path (Join-Path $env:USERPROFILE "Desktop\Catget.lnk") -Force -ErrorAction SilentlyContinue
Remove-Item -Path (Join-Path $env:USERPROFILE "Desktop\Taskbar Widgets.lnk") -Force -ErrorAction SilentlyContinue
foreach ($dir in @(
    $InstallDir,
    (Join-Path $env:LOCALAPPDATA "Programs\TaskbarWidgets")
)) {
    if (Test-Path $dir) {
        Remove-Item -Path $dir -Recurse -Force
    }
}
if ($PurgeData) {
    foreach ($dir in @(
        (Join-Path $env:APPDATA "catget"),
        (Join-Path $env:LOCALAPPDATA "catget"),
        (Join-Path $env:APPDATA "taskbar-widgets"),
        (Join-Path $env:LOCALAPPDATA "taskbar-widgets")
    )) {
        if (Test-Path $dir) {
            Remove-Item -Path $dir -Recurse -Force
        }
    }
}
Write-Host "Uninstall complete." -ForegroundColor Cyan
