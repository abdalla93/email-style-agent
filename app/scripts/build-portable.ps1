#Requires -Version 5.1
<#
.SYNOPSIS
  Build the portable Windows v1 folder and optional release zip for Email Style Agent (no installer).

.DESCRIPTION
  Builds the React frontend, compiles the Rust/Tauri release binary with the
  embedded Python pipeline resources copied next to it, and assembles a
  self-contained portable folder containing:
    - email-style-agent.exe
    - pipeline/ (scripts, tests, embedding_models.json, vendored CPython 3.13.17 + wheels)
    - Start Email Style Agent.cmd
    - README.md (user guide: usage, updates, reply intake, Restore, backups, limitations)
    - BUILD-INFO.txt
    - LICENSE, THIRD_PARTY_NOTICES.md, LICENSES/ (LGPL-3.0-or-later + GPL-3.0-or-later texts)

  Pass -Zip (optionally with -ZipPath) to also produce
  email-style-agent-portable-win-x64.zip with one top-level folder named
  email-style-agent-portable and report its SHA-256. The same script is used by
  local builds and CI.

  Requirements on the build machine only:
    - Node.js 22+ / npm
    - Rust 1.100+ with MSVC build tools
    - Vendored Python bundle in pipeline/vendor/python (gitignored):
        python pipeline/scripts/vendor_python.py
        python pipeline/scripts/vendor_wheels.py
  The portable folder never needs system Python, pip, or a network connection
  for local pipeline work. Model weights are NOT included; they are downloaded
  only after explicit approval in the Index screen.

.EXAMPLE
  $env:CARGO_TARGET_DIR = "H:\work\email-target\ticket-21"
  powershell -NoProfile -ExecutionPolicy Bypass -File app\scripts\build-portable.ps1 -Destination H:\work\email-portable\v1 -Zip
#>
[CmdletBinding()]
param(
    [string]$Destination = "H:\work\email-portable\v1",
    [string]$TargetDir = $env:CARGO_TARGET_DIR,
    [switch]$SkipFrontend,
    [switch]$SkipBuild,
    [switch]$Zip,
    [string]$ZipPath = ""
)

$ErrorActionPreference = "Stop"

$scriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$appDir = (Resolve-Path (Join-Path $scriptDir "..")).Path
$repoRoot = (Resolve-Path (Join-Path $appDir "..")).Path
$pipelineDir = Join-Path $repoRoot "pipeline"
$pythonExe = Join-Path $pipelineDir "vendor\python\python.exe"
$manifestPath = Join-Path $pipelineDir "vendor\python\Lib\site-packages\.vendor-manifest.json"
$portableReadme = Join-Path $appDir "portable\README.md"
$licenseFile = Join-Path $repoRoot "LICENSE"
$noticesFile = Join-Path $repoRoot "THIRD_PARTY_NOTICES.md"
$lgplFile = Join-Path $repoRoot "LICENSES\LGPL-3.0-or-later.txt"
$gplFile = Join-Path $repoRoot "LICENSES\GPL-3.0-or-later.txt"

# Validate the destination before doing any build work or touching disk.
if ([string]::IsNullOrWhiteSpace($Destination)) {
    throw "Refusing to use unsafe destination: (empty)"
}
$destFull = [System.IO.Path]::GetFullPath($Destination)
$destRoot = [System.IO.Path]::GetPathRoot($destFull)
if ([string]::IsNullOrWhiteSpace($destFull) -or $destFull.TrimEnd('\') -eq $destRoot.TrimEnd('\') -or $destFull -eq $repoRoot -or $destFull -eq $appDir) {
    throw "Refusing to use unsafe destination: $destFull"
}

$shouldZip = $Zip -or (-not [string]::IsNullOrWhiteSpace($ZipPath))
$zipFull = $null
if ($shouldZip) {
    if ([string]::IsNullOrWhiteSpace($ZipPath)) {
        $zipParent = Split-Path -Parent $destFull
        if ([string]::IsNullOrWhiteSpace($zipParent)) {
            $zipParent = (Get-Location).Path
        }
        $zipFull = Join-Path $zipParent "email-style-agent-portable-win-x64.zip"
    } else {
        $zipFull = [System.IO.Path]::GetFullPath($ZipPath)
    }
    $zipRoot = [System.IO.Path]::GetPathRoot($zipFull)
    $destPrefix = $destFull.TrimEnd('\') + '\'
    if ([string]::IsNullOrWhiteSpace($zipFull) -or $zipFull.TrimEnd('\') -eq $zipRoot.TrimEnd('\') -or $zipFull -eq $repoRoot -or $zipFull -eq $appDir -or $zipFull -eq $destFull -or $zipFull.StartsWith($destPrefix, [System.StringComparison]::OrdinalIgnoreCase)) {
        throw "Refusing to use unsafe zip path: $zipFull"
    }
}

if (-not (Test-Path $pythonExe) -or -not (Test-Path $manifestPath)) {
    throw "Bundled Python pipeline is missing. From the repository root run:`n  python pipeline/scripts/vendor_python.py`n  python pipeline/scripts/vendor_wheels.py"
}
if (-not (Test-Path $portableReadme)) {
    throw "Missing portable user guide: $portableReadme"
}
foreach ($legalFile in @($licenseFile, $noticesFile, $lgplFile, $gplFile)) {
    if (-not (Test-Path -LiteralPath $legalFile -PathType Leaf)) {
        throw "Missing required legal file: $legalFile"
    }
}

$cargoBin = Join-Path $env:USERPROFILE ".cargo\bin"
if ((Test-Path $cargoBin) -and (($env:PATH -split ';') -notcontains $cargoBin)) {
    $env:PATH = "$cargoBin;$env:PATH"
}

if ([string]::IsNullOrWhiteSpace($TargetDir)) {
    $cargoConfig = Join-Path $repoRoot ".cargo\config.toml"
    if (Test-Path -LiteralPath $cargoConfig -PathType Leaf) {
        $cargoLine = Select-String -LiteralPath $cargoConfig -Pattern '^\s*target-dir\s*=\s*"([^"]+)"' | Select-Object -First 1
        if ($cargoLine) {
            $TargetDir = $cargoLine.Matches[0].Groups[1].Value
        }
    }
}
if ([string]::IsNullOrWhiteSpace($TargetDir)) {
    $TargetDir = Join-Path $appDir "src-tauri\target"
}
$env:CARGO_TARGET_DIR = $TargetDir

if (-not $SkipFrontend) {
    Write-Host "Building frontend (npm run build)..."
    Push-Location $appDir
    try {
        & npm run build
        if ($LASTEXITCODE -ne 0) { throw "npm run build failed with exit code $LASTEXITCODE" }
    } finally {
        Pop-Location
    }
}

if (-not $SkipBuild) {
    Write-Host "Building release binary (cargo build --release --features tauri/custom-protocol) with CARGO_TARGET_DIR=$TargetDir..."
    Push-Location (Join-Path $appDir "src-tauri")
    try {
        # `tauri/custom-protocol` embeds the built frontend (`../dist`) instead of
        # pointing WebView2 at the Vite dev server URL (localhost:1420).
        & cargo build --release --features tauri/custom-protocol
        if ($LASTEXITCODE -ne 0) { throw "cargo build --release --features tauri/custom-protocol failed with exit code $LASTEXITCODE" }
    } finally {
        Pop-Location
    }
}

$releaseDir = Join-Path $TargetDir "release"
$builtExe = Join-Path $releaseDir "email-style-agent.exe"
$builtPipeline = Join-Path $releaseDir "pipeline"
if (-not (Test-Path $builtExe)) {
    throw "Release binary not found: $builtExe"
}
if (-not (Test-Path (Join-Path $builtPipeline "vendor\python\python.exe"))) {
    throw "Tauri did not copy pipeline resources next to the release binary: $builtPipeline"
}

if (Test-Path $destFull) {
    Write-Host "Replacing existing portable folder $destFull ..."
    Remove-Item -Recurse -Force $destFull
}
New-Item -ItemType Directory -Force -Path $destFull | Out-Null

Write-Host "Assembling portable folder at $destFull ..."
Copy-Item -LiteralPath $builtExe -Destination (Join-Path $destFull "email-style-agent.exe")
Copy-Item -LiteralPath $builtPipeline -Destination (Join-Path $destFull "pipeline") -Recurse
Copy-Item -LiteralPath $portableReadme -Destination (Join-Path $destFull "README.md")
Copy-Item -LiteralPath $licenseFile -Destination (Join-Path $destFull "LICENSE")
Copy-Item -LiteralPath $noticesFile -Destination (Join-Path $destFull "THIRD_PARTY_NOTICES.md")
$licensesDir = Join-Path $destFull "LICENSES"
New-Item -ItemType Directory -Force -Path $licensesDir | Out-Null
Copy-Item -LiteralPath $lgplFile -Destination (Join-Path $licensesDir "LGPL-3.0-or-later.txt")
Copy-Item -LiteralPath $gplFile -Destination (Join-Path $licensesDir "GPL-3.0-or-later.txt")

$startScript = @'
@echo off
setlocal
cd /d "%~dp0"
if not exist "%~dp0email-style-agent.exe" (
  echo email-style-agent.exe not found next to this script.
  pause
  exit /b 1
)
start "" "%~dp0email-style-agent.exe"
'@
Set-Content -LiteralPath (Join-Path $destFull "Start Email Style Agent.cmd") -Value $startScript -Encoding ASCII

# Remove bytecode caches left by any build-time runs; they are not needed at runtime.
Get-ChildItem -LiteralPath $destFull -Recurse -Force -Directory -Filter "__pycache__" -ErrorAction SilentlyContinue |
    Remove-Item -Recurse -Force -ErrorAction SilentlyContinue
Get-ChildItem -LiteralPath $destFull -Recurse -Force -File -ErrorAction SilentlyContinue |
    Where-Object { $_.Extension -in ".pyc", ".pyo" } |
    Remove-Item -Force -ErrorAction SilentlyContinue

$exeHash = (Get-FileHash -LiteralPath (Join-Path $destFull "email-style-agent.exe") -Algorithm SHA256).Hash.ToLowerInvariant()
$gitCommit = "unknown"
Push-Location $repoRoot
try {
    $gitCommit = (& git rev-parse HEAD 2>$null | Select-Object -First 1)
    if (-not $gitCommit) { $gitCommit = "unknown" }
} finally {
    Pop-Location
}

$buildInfoPath = Join-Path $destFull "BUILD-INFO.txt"
$builtUtc = [DateTime]::UtcNow.ToString("yyyy-MM-ddTHH:mm:ssZ", [System.Globalization.CultureInfo]::InvariantCulture)
$baseBytes = [int64]((Get-ChildItem -LiteralPath $destFull -Recurse -File -Force | Measure-Object -Property Length -Sum).Sum)
$totalBytes = $baseBytes
$totalMiB = "0.0"
for ($attempt = 0; $attempt -lt 12; $attempt++) {
    $totalMiB = ([math]::Round($totalBytes / 1MB, 1)).ToString([System.Globalization.CultureInfo]::InvariantCulture)
    $info = @(
        "Email Style Agent portable v1"
        "Built (UTC): $builtUtc"
        "Build commit: $gitCommit"
        "Executable: email-style-agent.exe"
        "Executable SHA-256: $exeHash"
        "Total size: $totalMiB MiB"
        "Total size bytes: $totalBytes"
        "Embedded Python: 3.13.17 (pipeline/vendor/python/python.exe)"
        "Model weights: not included (downloaded only after approval in the Index screen)"
    )
    Set-Content -LiteralPath $buildInfoPath -Value $info -Encoding UTF8
    $actualBytes = [int64]((Get-ChildItem -LiteralPath $destFull -Recurse -File -Force | Measure-Object -Property Length -Sum).Sum)
    if ($actualBytes -eq $totalBytes) {
        break
    }
    $totalBytes = $actualBytes
}
$finalBytes = [int64]((Get-ChildItem -LiteralPath $destFull -Recurse -File -Force | Measure-Object -Property Length -Sum).Sum)
if ($finalBytes -ne $totalBytes) {
    throw "Could not reconcile BUILD-INFO.txt total size ($totalBytes reported, $finalBytes actual)"
}

$zipHash = $null
if ($shouldZip) {
    $zipParentDir = Split-Path -Parent $zipFull
    if (-not [string]::IsNullOrWhiteSpace($zipParentDir) -and -not (Test-Path -LiteralPath $zipParentDir)) {
        New-Item -ItemType Directory -Force -Path $zipParentDir | Out-Null
    }
    if (Test-Path -LiteralPath $zipFull) {
        Remove-Item -LiteralPath $zipFull -Force
    }
    Write-Host "Creating portable zip $zipFull ..."
    Add-Type -AssemblyName System.IO.Compression
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $topName = "email-style-agent-portable"
    $destPrefix = $destFull.TrimEnd('\') + '\'
    $archive = [System.IO.Compression.ZipFile]::Open($zipFull, [System.IO.Compression.ZipArchiveMode]::Create)
    try {
        $files = @(Get-ChildItem -LiteralPath $destFull -Recurse -File -Force | Sort-Object FullName)
        foreach ($file in $files) {
            $rel = $file.FullName.Substring($destPrefix.Length).Replace('\', '/')
            $entryName = "$topName/$rel"
            $entry = $archive.CreateEntry($entryName, [System.IO.Compression.CompressionLevel]::Optimal)
            $entryStream = $entry.Open()
            try {
                $fileStream = [System.IO.File]::OpenRead($file.FullName)
                try {
                    $fileStream.CopyTo($entryStream)
                } finally {
                    $fileStream.Dispose()
                }
            } finally {
                $entryStream.Dispose()
            }
        }
    } finally {
        $archive.Dispose()
    }
    $zipHash = (Get-FileHash -LiteralPath $zipFull -Algorithm SHA256).Hash.ToLowerInvariant()
}

Write-Host ""
Write-Host "Portable build ready: $destFull"
Write-Host "  email-style-agent.exe  ($([math]::Round((Get-Item (Join-Path $destFull 'email-style-agent.exe')).Length / 1MB, 1)) MiB)"
Write-Host "  pipeline/              (embedded Python 3.13.17 + wheels + scripts + tests)"
Write-Host "  Start Email Style Agent.cmd"
Write-Host "  README.md"
Write-Host "  LICENSE"
Write-Host "  THIRD_PARTY_NOTICES.md"
Write-Host "  LICENSES\              (LGPL-3.0-or-later.txt, GPL-3.0-or-later.txt)"
Write-Host "  BUILD-INFO.txt"
Write-Host "  Total: $totalMiB MiB ($totalBytes bytes)"
Write-Host "  SHA-256: $exeHash"
if ($shouldZip) {
    Write-Host "  Zip: $zipFull"
    Write-Host "  Zip SHA-256: $zipHash"
}
