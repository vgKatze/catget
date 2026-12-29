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
    Remove-Item Env:CATGET_PAYLOAD -ErrorAction SilentlyContinue
    Remove-Item Env:CATGET_SETTINGS_ZIP -ErrorAction SilentlyContinue

    # 1. Native WinUI 3 Settings UI (catget-settings.exe + WindowsAppSDK runtime)
    $SettingsProj = Join-Path $ProjectRoot "settings-winui\Catget.Settings.csproj"
    $SettingsPublish = Join-Path $ProjectRoot "settings-winui\publish"
    if (-not $SkipUi) {
        Write-Host "1/4 Publishing native WinUI 3 Settings (settings-winui/publish)..." -ForegroundColor Cyan
        dotnet publish $SettingsProj -c Release -r win-x64 --no-self-contained -o $SettingsPublish
        if ($LASTEXITCODE -ne 0) {
            throw "dotnet publish for Catget.Settings failed with exit code $LASTEXITCODE"
        }
    } else {
        Write-Host "1/4 Skipping WinUI 3 Settings publish (-SkipUi)." -ForegroundColor DarkGray
    }

    $SettingsExe = Join-Path $SettingsPublish "catget-settings.exe"
    if (-not (Test-Path $SettingsExe)) {
        throw "Expected WinUI 3 Settings executable not found: $SettingsExe"
    }

    # Remove debug symbols from publish payload to keep installer compact.
    Get-ChildItem -Path $SettingsPublish -Filter "*.pdb" -Recurse -ErrorAction SilentlyContinue | Remove-Item -Force

    # 2. Pack WinUI 3 Settings payload into settings-payload.zip
    $ReleaseDir = Join-Path $ProjectRoot "target\release"
    New-Item -ItemType Directory -Path $ReleaseDir -Force | Out-Null
    $SettingsZip = Join-Path $ReleaseDir "settings-payload.zip"
    if (Test-Path $SettingsZip) {
        Remove-Item $SettingsZip -Force
    }

    Write-Host "2/4 Packing WinUI 3 Settings payload into settings-payload.zip..." -ForegroundColor Cyan
    $TarExe = "C:\Windows\System32\tar.exe"
    if (Test-Path $TarExe) {
        & $TarExe -a -cf $SettingsZip -C $SettingsPublish .
        if ($LASTEXITCODE -ne 0) {
            throw "tar.exe failed to create $SettingsZip (exit code $LASTEXITCODE)"
        }
    } else {
        Compress-Archive -Path (Join-Path $SettingsPublish "*") -DestinationPath $SettingsZip -CompressionLevel Optimal -Force
    }

    if (-not (Test-Path $SettingsZip)) {
        throw "Expected settings archive was not created: $SettingsZip"
    }
    $ZipSizeMb = [Math]::Round((Get-Item $SettingsZip).Length / 1MB, 2)
    Write-Host "  Settings ZIP: $ZipSizeMb MB" -ForegroundColor DarkGray

    # 3. Main binary (release)
    Write-Host "3/4 Building catget (Release)..." -ForegroundColor Cyan
    cargo build --release --bin catget
    if ($LASTEXITCODE -ne 0) {
        throw "cargo build --release --bin catget failed with exit code $LASTEXITCODE"
    }

    $AppExe = Join-Path $ProjectRoot "target\release\catget.exe"
    if (-not (Test-Path $AppExe) -or -not (Test-PeX64 -Path $AppExe)) {
        throw "Expected valid x64 binary not found: $AppExe"
    }

    $AppHash = (Get-FileHash -Path $AppExe -Algorithm SHA256).Hash
    Write-Host "  App SHA256: $AppHash" -ForegroundColor DarkGray

    # 4. Self-contained Setup installer with embedded catget.exe + settings-payload.zip
    Write-Host "4/4 Building self-contained catget-setup..." -ForegroundColor Cyan
    $env:CATGET_PAYLOAD = $AppExe
    $env:CATGET_SETTINGS_ZIP = $SettingsZip
    cargo build --release --bin catget-setup
    if ($LASTEXITCODE -ne 0) {
        throw "cargo build --release --bin catget-setup failed with exit code $LASTEXITCODE"
    }

    $DistDir = Join-Path $ProjectRoot "dist"
    New-Item -ItemType Directory -Path $DistDir -Force | Out-Null
    $SetupSrc = Join-Path $ProjectRoot "target\release\catget-setup.exe"
    $SetupOut = Join-Path $DistDir "Catget-Setup.exe"
    Copy-Item -Path $SetupSrc -Destination $SetupOut -Force

    $SizeMb = [Math]::Round((Get-Item $SetupOut).Length / 1MB, 2)
    $SetupHash = (Get-FileHash -Path $SetupOut -Algorithm SHA256).Hash.ToLowerInvariant()
    $SumsOut = Join-Path $DistDir "SHA256SUMS.txt"
    [System.IO.File]::WriteAllText($SumsOut, "$SetupHash  Catget-Setup.exe`n", [System.Text.UTF8Encoding]::new($false))

    Write-Host ""
    Write-Host "Self-contained setup package ready:" -ForegroundColor Green
    Write-Host "  Path:   $SetupOut"
    Write-Host "  Size:   $SizeMb MB"
    Write-Host "  SHA256: $SetupHash"
    Write-Host "  Sums:   $SumsOut"

    if ($Install) {
        Write-Host ""
        Write-Host "Installing via Catget-Setup.exe --install --silent..." -ForegroundColor Cyan
        $setupArgs = @("--install", "--silent")
        if (-not $Launch) {
            $setupArgs += "--no-launch"
        }
        $proc = Start-Process -FilePath $SetupOut -ArgumentList $setupArgs -Wait -PassThru
        if ($proc.ExitCode -ne 0) {
            throw "Installer failed with exit code $($proc.ExitCode)"
        }
        Write-Host "Installation complete (app + WinUI 3 settings + stale-file cleanup)." -ForegroundColor Green
    }
} finally {
    Remove-Item Env:CATGET_PAYLOAD -ErrorAction SilentlyContinue
    Remove-Item Env:CATGET_SETTINGS_ZIP -ErrorAction SilentlyContinue
    Pop-Location
}
