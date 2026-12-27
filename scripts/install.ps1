[CmdletBinding()]
param(
    [string]$InstallDir = (Join-Path $env:LOCALAPPDATA "Programs\TaskbarWidgets"),
    [switch]$EnableStartup,
    [switch]$DesktopShortcut,
    [switch]$LaunchAfterInstall
)

$ErrorActionPreference = "Stop"

$ProjectRoot = Split-Path -Parent $PSScriptRoot
$SetupExe = Join-Path $ProjectRoot "dist\TaskbarWidgets-Setup.exe"

if (-not (Test-Path $SetupExe)) {
    Write-Host "Setup executable not found; building via scripts\build-setup.ps1..." -ForegroundColor Cyan
    & (Join-Path $PSScriptRoot "build-setup.ps1")
}

# Only elevate if installing into a protected directory like Program Files.
$needsAdmin = $InstallDir.StartsWith("C:\Program Files", [StringComparison]::OrdinalIgnoreCase)
$isAdmin = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole(
    [Security.Principal.WindowsBuiltInRole]::Administrator
)

$setupArgs = @("--install", "--silent", "--no-launch", "--dir", "`"$InstallDir`"")
if (-not $EnableStartup) { $setupArgs += "--no-startup" }
if ($DesktopShortcut) { $setupArgs += "--desktop" }

if ($needsAdmin -and -not $isAdmin) {
    Write-Host "Requesting elevation to install into '$InstallDir'..." -ForegroundColor Yellow
    $p = Start-Process -FilePath $SetupExe -Verb RunAs -ArgumentList $setupArgs -Wait -PassThru
    if ($p.ExitCode -ne 0) {
        exit $p.ExitCode
    }
} else {
    $p = Start-Process -FilePath $SetupExe -ArgumentList $setupArgs -Wait -PassThru
    if ($p.ExitCode -ne 0) {
        throw "Setup exited with code $($p.ExitCode)"
    }
}
Write-Host "Installed Taskbar Widgets to $InstallDir" -ForegroundColor Green

if ($LaunchAfterInstall) {
    $DestExe = Join-Path $InstallDir "taskbar-widgets.exe"
    Start-Process -FilePath $DestExe -ArgumentList "--startup" -WorkingDirectory $InstallDir
    Write-Host "Launched Taskbar Widgets." -ForegroundColor Green
}
