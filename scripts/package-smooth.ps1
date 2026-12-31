param(
    [string]$Version = "",
    [switch]$SkipBuild
)

$ErrorActionPreference = "Stop"
$RepoRoot = Split-Path -Parent $PSScriptRoot
Push-Location $RepoRoot

try {
    if ([string]::IsNullOrWhiteSpace($Version)) {
        $cargoToml = Get-Content (Join-Path $RepoRoot "Cargo.toml") -Raw
        if ($cargoToml -match '(?m)^version\s*=\s*"([^"]+)"') {
            $Version = $Matches[1]
        } else {
            throw "Could not determine workspace version from Cargo.toml"
        }
        $releaseRsPath = Join-Path $RepoRoot "crates\core\src\release.rs"
        if (Test-Path $releaseRsPath) {
            $releaseRs = Get-Content $releaseRsPath -Raw
            if ($releaseRs -match '(?m)^pub const EDITION_REV:\s*u32\s*=\s*(\d+);') {
                $rev = [int]$Matches[1]
                if ($rev -eq 1) {
                    $Version = "$Version-nototasks"
                } elseif ($rev -gt 1) {
                    $Version = "$Version-nototasks.$rev"
                }
            }
        }
    }

    if (-not $SkipBuild) {
        Write-Host "[1/5] Building Smooth in release profile..." -ForegroundColor Cyan
        cargo build --release -p smooth-shell
        if ($LASTEXITCODE -ne 0) {
            throw "cargo build --release failed with exit code $LASTEXITCODE"
        }
    } else {
        Write-Host "[1/5] Skipping cargo build (-SkipBuild)." -ForegroundColor DarkGray
    }

    $smoothBin = Join-Path $RepoRoot "target\release\smooth.exe"
    if (-not (Test-Path $smoothBin)) {
        throw "Missing release binary: $smoothBin"
    }

    $distRoot = Join-Path $RepoRoot "dist"
    $stageDir = Join-Path $distRoot "smooth-win64"
    $zipPath = Join-Path $distRoot "Smooth-v$Version-win64-portable.zip"
    $sumsPath = Join-Path $distRoot "SHA256SUMS.txt"

    if (Test-Path $stageDir) { Remove-Item -Recurse -Force $stageDir }
    New-Item -ItemType Directory -Force -Path $stageDir | Out-Null

    Write-Host "[2/5] Staging release bundle at $stageDir..." -ForegroundColor Cyan
    Copy-Item -Force $smoothBin (Join-Path $stageDir "smooth.exe")

    $readme = @"
Smooth v$Version (Win64)
========================

Files:
- smooth.exe : Native Windows 11 glass taskbar, pill, Quick Settings, NotoTasks integration & system optimizer

Usage:
- smooth.exe            : Start Smooth (or open Settings if already running)
- smooth.exe --try      : Try beside the Windows taskbar without hiding it
- smooth.exe --install  : Install to %LOCALAPPDATA%\Programs\Smooth with Start Menu shortcut
- smooth.exe --quit     : Stop Smooth cleanly and restore the Windows taskbar
- smooth.exe --restore  : Restore the Windows taskbar
"@
    [System.IO.File]::WriteAllText((Join-Path $stageDir "README.txt"), $readme, [System.Text.UTF8Encoding]::new($false))

    Write-Host "[3/5] Creating Portable ZIP ($zipPath)..." -ForegroundColor Cyan
    if (Test-Path $zipPath) { Remove-Item -Force $zipPath }
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    [System.IO.Compression.ZipFile]::CreateFromDirectory(
        $stageDir,
        $zipPath,
        [System.IO.Compression.CompressionLevel]::Optimal,
        $false
    )

    $artifacts = @(
        (Join-Path $stageDir "smooth.exe"),
        $zipPath
    )

    Write-Host "[4/5] Checking NSIS installer compiler..." -ForegroundColor Cyan
    $makensisExe = $null
    $makensisCmd = Get-Command makensis -ErrorAction SilentlyContinue
    if ($null -ne $makensisCmd) {
        $makensisExe = $makensisCmd.Source
    } else {
        $nsisCandidates = @(
            "C:\Program Files (x86)\NSIS\makensis.exe",
            "C:\Program Files\NSIS\makensis.exe",
            (Join-Path $env:LOCALAPPDATA "Programs\NSIS\makensis.exe"),
            (Join-Path $env:LOCALAPPDATA "NSIS\makensis.exe")
        )
        $makensisExe = $nsisCandidates | Where-Object { Test-Path $_ } | Select-Object -First 1
    }
    if ($null -ne $makensisExe) {
        $nsiPath = Join-Path $RepoRoot "installer\smooth.nsi"
        & $makensisExe "/DVERSION=$Version" $nsiPath
        if ($LASTEXITCODE -ne 0) {
            throw "makensis failed with exit code $LASTEXITCODE"
        }
        $setupExe = Join-Path $distRoot "Smooth-v$Version-setup.exe"
        if (Test-Path $setupExe) { $artifacts += $setupExe }
    } else {
        Write-Warning "makensis not found in PATH or standard NSIS directories. Portable ZIP is ready; to build the NSIS installer later, install NSIS and run: makensis /DVERSION=$Version installer\smooth.nsi"
    }

    Write-Host "[5/5] Writing SHA-256 checksums ($sumsPath)..." -ForegroundColor Cyan
    $sumLines = foreach ($item in $artifacts) {
        $h = (Get-FileHash -Path $item -Algorithm SHA256).Hash.ToLowerInvariant()
        $name = Split-Path -Leaf $item
        $bytes = (Get-Item $item).Length
        Write-Host ("  - {0}: {1:N2} MB (SHA256: {2})" -f $name, ($bytes / 1MB), $h)
        "$h  $name"
    }
    [System.IO.File]::WriteAllText($sumsPath, ($sumLines -join "`n") + "`n", [System.Text.UTF8Encoding]::new($false))
    Write-Host "Packaging complete." -ForegroundColor Green
}
finally {
    Pop-Location
}
