[CmdletBinding()]
param(
    [switch]$SkipUi,
    [switch]$Install,
    [switch]$Launch
)

$ErrorActionPreference = "Stop"

function Test-PeX64 {
    param([Parameter(Mandatory)][string]$Path)
    $bytes = [System.IO.File]::ReadAllBytes($Path)
    if ($bytes.Length -lt 64 -or $bytes[0] -ne 0x4D -or $bytes[1] -ne 0x5A) {
        return $false
    }
    $peOff = [System.BitConverter]::ToUInt32($bytes, 0x3C)
    if ($peOff + 6 -gt $bytes.Length) {
        return $false
    }
    if ($bytes[$peOff] -ne 0x50 -or $bytes[$peOff + 1] -ne 0x45 -or $bytes[$peOff + 2] -ne 0 -or $bytes[$peOff + 3] -ne 0) {
        return $false
    }
    $machine = [System.BitConverter]::ToUInt16($bytes, $peOff + 4)
    return ($machine -eq 0x8664)
}

$ProjectRoot = Split-Path -Parent $PSScriptRoot
$cargoBin = Join-Path $env:USERPROFILE ".cargo\bin"
if (Test-Path $cargoBin) {
    $env:PATH = "$cargoBin;$env:PATH"
}

Push-Location $ProjectRoot
try {
    Remove-Item Env:TASKBAR_WIDGETS_PAYLOAD -ErrorAction SilentlyContinue
    Remove-Item Env:TASKBAR_WIDGETS_WV2_LOADER -ErrorAction SilentlyContinue

    # 1. Settings UI (TypeScript check + Vite single-file bundle)
    if (-not $SkipUi) {
        Write-Host "1/4 Checking & building React Settings UI (settings-ui/dist/index.html)..." -ForegroundColor Cyan
        Push-Location (Join-Path $ProjectRoot "settings-ui")
        try {
            npx tsc --noEmit
            if ($LASTEXITCODE -ne 0) {
                throw "settings-ui npx tsc --noEmit failed with exit code $LASTEXITCODE"
            }
            npm run build
            if ($LASTEXITCODE -ne 0) {
                throw "settings-ui npm run build failed with exit code $LASTEXITCODE"
            }
        } finally {
            Pop-Location
        }
    } else {
        Write-Host "1/4 Skipping React Settings UI rebuild (-SkipUi)." -ForegroundColor DarkGray
    }

    $UiBundle = Join-Path $ProjectRoot "settings-ui\dist\index.html"
    if (-not (Test-Path $UiBundle)) {
        throw "Expected Settings UI bundle not found: $UiBundle"
    }

    # 2. Main binary (release)
    Write-Host "2/4 Building taskbar-widgets (Release)..." -ForegroundColor Cyan
    cargo build --release --bin taskbar-widgets
    if ($LASTEXITCODE -ne 0) {
        throw "cargo build --release --bin taskbar-widgets failed with exit code $LASTEXITCODE"
    }

    $AppExe = Join-Path $ProjectRoot "target\release\taskbar-widgets.exe"
    if (-not (Test-Path $AppExe) -or -not (Test-PeX64 -Path $AppExe)) {
        throw "Expected valid x64 binary not found: $AppExe"
    }

    # 3. Locate and validate x64 WebView2Loader.dll
    Write-Host "3/4 Validating x64 WebView2Loader.dll..." -ForegroundColor Cyan
    $Wv2Candidates = Get-ChildItem -Path (Join-Path $ProjectRoot "target\release\build") -Recurse -Filter "WebView2Loader.dll" -ErrorAction SilentlyContinue |
        Where-Object { $_.FullName -match 'webview2-com-sys' -and $_.FullName -match 'x64' } |
        Sort-Object LastWriteTime -Descending
    $Wv2Loader = $Wv2Candidates | Where-Object { Test-PeX64 -Path $_.FullName } | Select-Object -First 1
    if (-not $Wv2Loader) {
        throw "Could not find a valid x64 WebView2Loader.dll under target\release\build\webview2-com-sys*"
    }

    $Wv2BesideExe = Join-Path $ProjectRoot "target\release\WebView2Loader.dll"
    Copy-Item -Path $Wv2Loader.FullName -Destination $Wv2BesideExe -Force
    $AppHash = (Get-FileHash -Path $AppExe -Algorithm SHA256).Hash
    $Wv2Hash = (Get-FileHash -Path $Wv2BesideExe -Algorithm SHA256).Hash
    Write-Host "  App SHA256: $AppHash" -ForegroundColor DarkGray
    Write-Host "  WV2 SHA256: $Wv2Hash ($($Wv2Loader.FullName))" -ForegroundColor DarkGray

    # 4. Setup installer with fresh embedded app + x64 WebView2Loader.dll
    Write-Host "4/4 Building taskbar-widgets-setup with embedded payloads..." -ForegroundColor Cyan
    $env:TASKBAR_WIDGETS_PAYLOAD = $AppExe
    $env:TASKBAR_WIDGETS_WV2_LOADER = $Wv2BesideExe
    cargo build --release --bin taskbar-widgets-setup
    if ($LASTEXITCODE -ne 0) {
        throw "cargo build --release --bin taskbar-widgets-setup failed with exit code $LASTEXITCODE"
    }

    $DistDir = Join-Path $ProjectRoot "dist"
    New-Item -ItemType Directory -Path $DistDir -Force | Out-Null
    $SetupSrc = Join-Path $ProjectRoot "target\release\taskbar-widgets-setup.exe"
    $SetupOut = Join-Path $DistDir "TaskbarWidgets-Setup.exe"
    Copy-Item -Path $SetupSrc -Destination $SetupOut -Force

    $SizeMb = [Math]::Round((Get-Item $SetupOut).Length / 1MB, 2)
    $SetupHash = (Get-FileHash -Path $SetupOut -Algorithm SHA256).Hash
    Write-Host ""
    Write-Host "Setup package ready:" -ForegroundColor Green
    Write-Host "  Path:   $SetupOut"
    Write-Host "  Size:   $SizeMb MB"
    Write-Host "  SHA256: $SetupHash"

    # Optional clean install & verification
    if ($Install) {
        Write-Host ""
        Write-Host "Installing via TaskbarWidgets-Setup.exe --install --silent..." -ForegroundColor Cyan
        $setupArgs = @("--install", "--silent")
        if (-not $Launch) {
            $setupArgs += "--no-launch"
        }
        $proc = Start-Process -FilePath $SetupOut -ArgumentList $setupArgs -Wait -PassThru
        if ($proc.ExitCode -ne 0) {
            throw "Installer failed with exit code $($proc.ExitCode)"
        }

        $InstallDir = Join-Path $env:LOCALAPPDATA "Programs\TaskbarWidgets"
        $InstalledExe = Join-Path $InstallDir "taskbar-widgets.exe"
        $InstalledWv2 = Join-Path $InstallDir "WebView2Loader.dll"
        $InstAppHash = (Get-FileHash -Path $InstalledExe -Algorithm SHA256).Hash
        $InstWv2Hash = (Get-FileHash -Path $InstalledWv2 -Algorithm SHA256).Hash
        if ($InstAppHash -ne $AppHash) {
            throw "Installed taskbar-widgets.exe SHA256 mismatch! expected=$AppHash got=$InstAppHash"
        }
        if ($InstWv2Hash -ne $Wv2Hash) {
            throw "Installed WebView2Loader.dll SHA256 mismatch! expected=$Wv2Hash got=$InstWv2Hash"
        }

        $LnkPath = Join-Path $env:APPDATA "Microsoft\Windows\Start Menu\Programs\Taskbar Widgets.lnk"
        if (-not (Test-Path $LnkPath)) {
            throw "Start Menu shortcut missing: $LnkPath"
        }
        $sh = New-Object -ComObject WScript.Shell
        $sc = $sh.CreateShortcut($LnkPath)
        Write-Host "Installation verified:" -ForegroundColor Green
        Write-Host "  App:     $InstalledExe (SHA256 match)"
        Write-Host "  WV2:     $InstalledWv2 (SHA256 match)"
        Write-Host "  Start:   $LnkPath -> $($sc.TargetPath) (cwd: $($sc.WorkingDirectory))"
    }
} finally {
    Remove-Item Env:TASKBAR_WIDGETS_PAYLOAD -ErrorAction SilentlyContinue
    Remove-Item Env:TASKBAR_WIDGETS_WV2_LOADER -ErrorAction SilentlyContinue
    Pop-Location
}
