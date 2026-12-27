[CmdletBinding()]
param(
    [string]$Repo = "vgKatze/catget",
    [string]$Token = $env:GITHUB_TOKEN,
    [switch]$CheckOnly,
    [switch]$Force,
    [switch]$NoLaunch
)

$ErrorActionPreference = "Stop"

function Normalize-Version {
    param([string]$Value)
    if ([string]::IsNullOrWhiteSpace($Value)) {
        return $null
    }
    $clean = $Value.Trim().TrimStart('v', 'V')
    if ($clean -match '^(\d+)\.(\d+)\.(\d+)(?:\.(\d+))?') {
        if ($Matches[4]) {
            return [version]"$($Matches[1]).$($Matches[2]).$($Matches[3]).$($Matches[4])"
        }
        return [version]"$($Matches[1]).$($Matches[2]).$($Matches[3])"
    }
    return $null
}

function Get-InstalledVersion {
    foreach ($regPath in @(
        "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Catget",
        "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\TaskbarWidgets"
    )) {
        if (Test-Path $regPath) {
            $prop = Get-ItemProperty -Path $regPath -Name DisplayVersion -ErrorAction SilentlyContinue
            if ($prop -and $prop.DisplayVersion) {
                return [string]$prop.DisplayVersion
            }
        }
    }
    return $null
}

function Test-GhAuthenticated {
    $ghCmd = Get-Command gh -ErrorAction SilentlyContinue
    if (-not $ghCmd) {
        return $false
    }
    try {
        & gh auth status *> $null
        return ($LASTEXITCODE -eq 0)
    } catch {
        return $false
    }
}

$installedRaw = Get-InstalledVersion
$installedVer = Normalize-Version $installedRaw
if ($installedRaw) {
    Write-Host "Kurulu surum: $installedRaw" -ForegroundColor Cyan
} else {
    Write-Host "Kurulu surum bulunamadi (yeni kurulum yapilacak)." -ForegroundColor Yellow
}

$useGh = Test-GhAuthenticated
$latestTag = $null
$releaseUrl = $null
$releaseAssets = @()

if ($useGh) {
    Write-Host "GitHub CLI (gh) uzerinden en son surum kontrol ediliyor ($Repo)..." -ForegroundColor DarkGray
    $jsonText = & gh release view --repo $Repo --json tagName,url,assets
    if ($LASTEXITCODE -ne 0) {
        throw "gh release view basarisiz oldu. Repoya erisim yetkinizi ve en az bir yayinlanmis surum oldugunu kontrol edin."
    }
    $rel = $jsonText | ConvertFrom-Json
    $latestTag = [string]$rel.tagName
    $releaseUrl = [string]$rel.url
    $releaseAssets = @($rel.assets)
} else {
    Write-Host "GitHub REST API uzerinden en son surum kontrol ediliyor ($Repo)..." -ForegroundColor DarkGray
    $headers = @{
        "Accept" = "application/vnd.github+json"
        "User-Agent" = "Catget-Updater"
        "X-GitHub-Api-Version" = "2022-11-28"
    }
    if (-not [string]::IsNullOrWhiteSpace($Token)) {
        $headers["Authorization"] = "Bearer $Token"
    }
    try {
        $rel = Invoke-RestMethod -Uri "https://api.github.com/repos/$Repo/releases/latest" -Headers $headers -Method Get
    } catch {
        $statusCode = $null
        if ($_.Exception.Response -and $_.Exception.Response.StatusCode) {
            $statusCode = [int]$_.Exception.Response.StatusCode
        }
        if ($statusCode -eq 401 -or $statusCode -eq 404) {
            Write-Host ""
            Write-Host "Gizli (private) repoya erisilemedi (HTTP $statusCode)." -ForegroundColor Red
            Write-Host "Cozum secenekleri:" -ForegroundColor Yellow
            Write-Host "  1) GitHub CLI ile giris yapin: gh auth login"
            Write-Host "  2) Veya token verin: .\scripts\update.ps1 -Token <GITHUB_PAT>"
            Write-Host "     (Alternatif: `$env:GITHUB_TOKEN ayarlayip calistirin.)"
            exit 1
        }
        throw
    }
    $latestTag = [string]$rel.tag_name
    $releaseUrl = [string]$rel.html_url
    $releaseAssets = @($rel.assets)
}

$latestVer = Normalize-Version $latestTag
Write-Host "En son surum: $latestTag ($releaseUrl)" -ForegroundColor Cyan

if (-not $Force -and $installedVer -and $latestVer -and ($latestVer -le $installedVer)) {
    Write-Host "Catget zaten guncel (v$installedVer)." -ForegroundColor Green
    exit 0
}

if ($CheckOnly) {
    if (-not $installedVer) {
        Write-Host "Guncelleme/kurulum mevcut: $latestTag" -ForegroundColor Yellow
    } elseif ($latestVer -and $latestVer -gt $installedVer) {
        Write-Host "Yeni surum mevcut: $installedRaw -> $latestTag" -ForegroundColor Yellow
    } else {
        Write-Host "Durum kontrol edildi: kurulu=$installedRaw, son=$latestTag" -ForegroundColor Yellow
    }
    exit 0
}

$tempDir = Join-Path $env:TEMP ("catget-update-" + [Guid]::NewGuid().ToString("N"))
New-Item -ItemType Directory -Path $tempDir -Force | Out-Null

try {
    $assetName = "Catget-Setup.exe"
    if (-not ($releaseAssets | Where-Object { $_.name -eq "Catget-Setup.exe" } | Select-Object -First 1)) {
        if ($releaseAssets | Where-Object { $_.name -eq "TaskbarWidgets-Setup.exe" } | Select-Object -First 1) {
            $assetName = "TaskbarWidgets-Setup.exe"
        }
    }
    $setupPath = Join-Path $tempDir $assetName
    $sumsPath = Join-Path $tempDir "SHA256SUMS.txt"

    if ($useGh) {
        Write-Host "$assetName ve SHA256SUMS.txt indiriliyor..." -ForegroundColor Cyan
        & gh release download $latestTag --repo $Repo --pattern $assetName --pattern "SHA256SUMS.txt" --dir $tempDir --clobber
        if ($LASTEXITCODE -ne 0) {
            throw "Release dosyalari gh ile indirilemedi."
        }
    } else {
        $setupAsset = $releaseAssets | Where-Object { $_.name -eq $assetName } | Select-Object -First 1
        $sumsAsset = $releaseAssets | Where-Object { $_.name -eq "SHA256SUMS.txt" } | Select-Object -First 1
        if (-not $setupAsset) {
            throw "Release icinde Catget-Setup.exe (veya TaskbarWidgets-Setup.exe) bulunamadi."
        }
        $dlHeaders = @{
            "Accept" = "application/octet-stream"
            "User-Agent" = "Catget-Updater"
            "X-GitHub-Api-Version" = "2022-11-28"
        }
        if (-not [string]::IsNullOrWhiteSpace($Token)) {
            $dlHeaders["Authorization"] = "Bearer $Token"
        }
        Write-Host "$assetName indiriliyor..." -ForegroundColor Cyan
        Invoke-WebRequest -Uri $setupAsset.url -Headers $dlHeaders -OutFile $setupPath -UseBasicParsing
        if ($sumsAsset) {
            Invoke-WebRequest -Uri $sumsAsset.url -Headers $dlHeaders -OutFile $sumsPath -UseBasicParsing
        }
    }

    if (-not (Test-Path $setupPath)) {
        throw "Indirilen kurulum dosyasi bulunamadi: $setupPath"
    }

    # SHA-256 dogrulamasi
    if (-not (Test-Path $sumsPath)) {
        throw "SHA256SUMS.txt bulunamadi; guvenlik nedeniyle guncelleme durduruldu."
    }
    $escapedAssetName = [regex]::Escape($assetName)
    $sumLine = Get-Content -Path $sumsPath | Where-Object { $_ -match $escapedAssetName } | Select-Object -First 1
    if (-not $sumLine -or $sumLine -notmatch '^\s*([0-9a-fA-F]{64})\s+') {
        throw "SHA256SUMS.txt icinde gecerli $assetName ozeti bulunamadi."
    }
    $expectedHash = $Matches[1].ToLowerInvariant()
    $actualHash = (Get-FileHash -Path $setupPath -Algorithm SHA256).Hash.ToLowerInvariant()
    if ($actualHash -ne $expectedHash) {
        throw "SHA-256 dogrulamasi basarisiz! Beklenen=$expectedHash, Bulunan=$actualHash"
    }
    Write-Host "SHA-256 dogrulandi: $actualHash" -ForegroundColor Green

    $installArgs = @("--install", "--silent")
    if ($NoLaunch) {
        $installArgs += "--no-launch"
    }
    Write-Host "Catget $latestTag sessizce kuruluyor/guncelleniyor..." -ForegroundColor Cyan
    $proc = Start-Process -FilePath $setupPath -ArgumentList $installArgs -Wait -PassThru
    if ($proc.ExitCode -ne 0) {
        throw "Kurulum/guncelleme basarisiz oldu (cikis kodu: $($proc.ExitCode))."
    }

    Write-Host ""
    Write-Host "Basarili! Catget $latestTag surumune guncellendi." -ForegroundColor Green
} finally {
    if (Test-Path $tempDir) {
        Remove-Item -Path $tempDir -Recurse -Force -ErrorAction SilentlyContinue
    }
}
