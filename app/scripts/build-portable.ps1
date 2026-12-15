#Requires -Version 5.1
<#
.SYNOPSIS
  Build the portable Windows v1 folder for Email Style Agent (no installer).

.DESCRIPTION
  Builds the React frontend, compiles the Rust/Tauri release binary with the
  embedded Python pipeline resources copied next to it, and assembles a
  self-contained portable folder containing:
    - email-style-agent.exe
    - pipeline/ (scripts, tests, embedding_models.json, vendored CPython 3.13.17 + wheels)
    - Start Email Style Agent.cmd
    - README.md (user guide: usage, reply intake, Restore, backups, limitations)
    - BUILD-INFO.txt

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
  powershell -NoProfile -ExecutionPolicy Bypass -File app\scripts\build-portable.ps1 -Destination H:\work\email-portable\v1
#>
[CmdletBinding()]
param(
    [string]$Destination = "H:\work\email-portable\v1",
    [string]$TargetDir = $env:CARGO_TARGET_DIR,
    [switch]$SkipFrontend,
    [switch]$SkipBuild
)

$ErrorActionPreference = "Stop"

$scriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$appDir = (Resolve-Path (Join-Path $scriptDir "..")).Path
$repoRoot = (Resolve-Path (Join-Path $appDir "..")).Path
$pipelineDir = Join-Path $repoRoot "pipeline"
$pythonExe = Join-Path $pipelineDir "vendor\python\python.exe"
$manifestPath = Join-Path $pipelineDir "vendor\python\Lib\site-packages\.vendor-manifest.json"
$portableReadme = Join-Path $appDir "portable\README.md"

if (-not (Test-Path $pythonExe) -or -not (Test-Path $manifestPath)) {
    throw "Bundled Python pipeline is missing. From the repository root run:`n  python pipeline/scripts/vendor_python.py`n  python pipeline/scripts/vendor_wheels.py"
}
if (-not (Test-Path $portableReadme)) {
    throw "Missing portable user guide: $portableReadme"
}

$cargoBin = Join-Path $env:USERPROFILE ".cargo\bin"
if ((Test-Path $cargoBin) -and (($env:PATH -split ';') -notcontains $cargoBin)) {
    $env:PATH = "$cargoBin;$env:PATH"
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

$destFull = [System.IO.Path]::GetFullPath($Destination)
$destRoot = [System.IO.Path]::GetPathRoot($destFull)
if ([string]::IsNullOrWhiteSpace($destFull) -or $destFull.TrimEnd('\') -eq $destRoot.TrimEnd('\') -or $destFull -eq $repoRoot -or $destFull -eq $appDir) {
    throw "Refusing to use unsafe destination: $destFull"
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

$exeHash = (Get-FileHash -LiteralPath (Join-Path $destFull "email-style-agent.exe") -Algorithm SHA256).Hash.ToLowerInvariant()
$gitCommit = "unknown"
Push-Location $repoRoot
try {
    $gitCommit = (& git rev-parse HEAD 2>$null | Select-Object -First 1)
    if (-not $gitCommit) { $gitCommit = "unknown" }
} finally {
    Pop-Location
}
$totalBytes = (Get-ChildItem -LiteralPath $destFull -Recurse -File | Measure-Object -Property Length -Sum).Sum
$info = @(
    "Email Style Agent portable v1"
    "Built (UTC): $([DateTime]::UtcNow.ToString('yyyy-MM-ddTHH:mm:ssZ'))"
    "Build commit: $gitCommit"
    "Executable: email-style-agent.exe"
    "Executable SHA-256: $exeHash"
    "Total size: $([math]::Round($totalBytes / 1MB, 1)) MiB"
    "Embedded Python: 3.13.17 (pipeline/vendor/python/python.exe)"
    "Model weights: not included (downloaded only after approval in the Index screen)"
)
Set-Content -LiteralPath (Join-Path $destFull "BUILD-INFO.txt") -Value $info -Encoding UTF8

Write-Host ""
Write-Host "Portable build ready: $destFull"
Write-Host "  email-style-agent.exe  ($([math]::Round((Get-Item (Join-Path $destFull 'email-style-agent.exe')).Length / 1MB, 1)) MiB)"
Write-Host "  pipeline/              (embedded Python 3.13.17 + wheels + scripts + tests)"
Write-Host "  Start Email Style Agent.cmd"
Write-Host "  README.md"
Write-Host "  Total: $([math]::Round($totalBytes / 1MB, 1)) MiB"
Write-Host "  SHA-256: $exeHash"
