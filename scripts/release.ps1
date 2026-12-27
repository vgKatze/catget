[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$Version,
    [string]$Notes = "",
    [switch]$LocalBuild,
    [switch]$SkipPush
)

$ErrorActionPreference = "Stop"

$CleanVersion = $Version.Trim().TrimStart('v', 'V')
if ($CleanVersion -notmatch '^\d+\.\d+\.\d+$') {
    throw "Gecersiz surum formati: '$Version'. Ornek: 0.2.1"
}
$Tag = "v$CleanVersion"

$ProjectRoot = Split-Path -Parent $PSScriptRoot
$cargoBin = Join-Path $env:USERPROFILE ".cargo\bin"
if (Test-Path $cargoBin) {
    $env:PATH = "$cargoBin;$env:PATH"
}
$gitCmd = "C:\Program Files\Git\cmd"
if (Test-Path $gitCmd) {
    $env:PATH = "$gitCmd;$env:PATH"
}

Push-Location $ProjectRoot
try {
    $cargoTomlPath = Join-Path $ProjectRoot "Cargo.toml"
    $pkgJsonPath = Join-Path $ProjectRoot "settings-ui\package.json"

    # 1. Cargo.toml surumunu guncelle
    $cargoText = [System.IO.File]::ReadAllText($cargoTomlPath)
    $updatedCargo = [regex]::Replace(
        $cargoText,
        '(?m)^version\s*=\s*"[^"]+"',
        "version = `"$CleanVersion`"",
        1
    )
    if ($updatedCargo -eq $cargoText) {
        Write-Host "Uyari: Cargo.toml zaten $CleanVersion veya version alani bulunamadi." -ForegroundColor Yellow
    } else {
        [System.IO.File]::WriteAllText($cargoTomlPath, $updatedCargo, [System.Text.UTF8Encoding]::new($false))
        Write-Host "Cargo.toml guncellendi -> $CleanVersion" -ForegroundColor Cyan
    }

    # 2. settings-ui/package.json surumunu guncelle
    $pkgText = [System.IO.File]::ReadAllText($pkgJsonPath)
    $updatedPkg = [regex]::Replace(
        $pkgText,
        '(?m)"version"\s*:\s*"[^"]+"',
        "`"version`": `"$CleanVersion`"",
        1
    )
    if ($updatedPkg -eq $pkgText) {
        Write-Host "Uyari: settings-ui/package.json zaten $CleanVersion veya version alani bulunamadi." -ForegroundColor Yellow
    } else {
        [System.IO.File]::WriteAllText($pkgJsonPath, $updatedPkg, [System.Text.UTF8Encoding]::new($false))
        Write-Host "settings-ui/package.json guncellendi -> $CleanVersion" -ForegroundColor Cyan
    }

    # 3. Settings UI derle
    Write-Host "Settings UI derleniyor..." -ForegroundColor Cyan
    Push-Location (Join-Path $ProjectRoot "settings-ui")
    try {
        npm run build
        if ($LASTEXITCODE -ne 0) {
            throw "settings-ui npm run build basarisiz oldu."
        }
    } finally {
        Pop-Location
    }

    # 4. Rust testleri ve Cargo.lock guncellemesi
    Write-Host "cargo test calistiriliyor..." -ForegroundColor Cyan
    cargo test
    if ($LASTEXITCODE -ne 0) {
        throw "cargo test basarisiz oldu."
    }

    Write-Host "Cargo.lock guncelleniyor..." -ForegroundColor Cyan
    cargo check --bin taskbar-widgets
    if ($LASTEXITCODE -ne 0) {
        throw "cargo check basarisiz oldu."
    }

    # 5. Git commit ve tag
    Write-Host "Git commit ve etiket olusturuluyor ($Tag)..." -ForegroundColor Cyan
    git add Cargo.toml Cargo.lock settings-ui/package.json
    if ($LASTEXITCODE -ne 0) {
        throw "git add basarisiz oldu."
    }
    git commit -m "chore(release): $Tag"
    if ($LASTEXITCODE -ne 0) {
        Write-Host "Commit olusturulamadi (degisiklik yok olabilir)." -ForegroundColor Yellow
    }
    git tag -a $Tag -m "Release $Tag"
    if ($LASTEXITCODE -ne 0) {
        throw "git tag $Tag basarisiz oldu."
    }

    # 6. Push
    if (-not $SkipPush) {
        Write-Host "main dali ve $Tag etiketi GitHub'a gonderiliyor..." -ForegroundColor Cyan
        git push origin main
        if ($LASTEXITCODE -ne 0) {
            throw "git push origin main basarisiz oldu."
        }
        git push origin $Tag
        if ($LASTEXITCODE -ne 0) {
            throw "git push origin $Tag basarisiz oldu."
        }
    } else {
        Write-Host "-SkipPush verildi; git push atlandi." -ForegroundColor DarkGray
    }

    # 7. Istege bagli yerel kurulum paketi derleme ve gh release yayinlama
    if ($LocalBuild) {
        Write-Host "Yerel kurulum paketi derleniyor..." -ForegroundColor Cyan
        & (Join-Path $ProjectRoot "scripts\build-setup.ps1") -SkipUi
        $setupPath = Join-Path $ProjectRoot "dist\TaskbarWidgets-Setup.exe"
        $hash = (Get-FileHash -Path $setupPath -Algorithm SHA256).Hash.ToLowerInvariant()
        $sumsPath = Join-Path $ProjectRoot "dist\SHA256SUMS.txt"
        [System.IO.File]::WriteAllText($sumsPath, "$hash  TaskbarWidgets-Setup.exe`n", [System.Text.UTF8Encoding]::new($false))

        $ghArgs = @(
            "release", "create", $Tag,
            $setupPath, $sumsPath,
            "--title", "Taskbar Widgets $Tag",
            "--latest"
        )
        if (-not [string]::IsNullOrWhiteSpace($Notes)) {
            $ghArgs += @("--notes", $Notes)
        } else {
            $ghArgs += "--generate-notes"
        }

        Write-Host "GitHub Release olusturuluyor ($Tag)..." -ForegroundColor Cyan
        & gh @ghArgs
        if ($LASTEXITCODE -ne 0) {
            throw "gh release create basarisiz oldu."
        }
    }

    Write-Host ""
    Write-Host "Surum hazirlandi: $Tag" -ForegroundColor Green
    if (-not $LocalBuild -and -not $SkipPush) {
        Write-Host "GitHub Actions release is akisi $Tag etiketini otomatik derleyip yayinlayacaktir." -ForegroundColor Cyan
    }
} finally {
    Pop-Location
}
