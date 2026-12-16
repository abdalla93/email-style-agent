#Requires -Version 5.1
<#
.SYNOPSIS
  Bootstrap a checkout or git worktree for development: vendored Python pipeline + frontend deps.
.DESCRIPTION
  Idempotent. Run once per fresh worktree (or after wiping caches):
    - Seeds the official CPython 3.13.17 embeddable runtime + pinned wheels into pipeline/vendor
      (gitignored) from the shared cache at %LOCALAPPDATA%\email-style-agent\vendor-cache when
      valid, otherwise vendors and refreshes that cache.
    - Installs frontend dependencies with npm ci when app/node_modules is missing.
  Cargo build output is pinned to H: by the repo's .cargo/config.toml; verification and packaging scripts
  default each worktree to H:\work\email-target\cargo\<worktree-leaf> unless CARGO_TARGET_DIR is set.
  This script writes nothing there.
#>
[CmdletBinding()]
param(
    [switch]$SkipNpm,
    [switch]$ForceVendor,
    [string]$VendorCache = (Join-Path $env:LOCALAPPDATA "email-style-agent\vendor-cache")
)

$ErrorActionPreference = "Stop"
$root = (Resolve-Path (Join-Path $PSScriptRoot "..")).Path
Set-Location $root
. (Join-Path $PSScriptRoot "worktree-env.ps1")

$pythonExe = Join-Path $root "pipeline\vendor\python\python.exe"
$manifestPath = Join-Path $root "pipeline\vendor\python\Lib\site-packages\.vendor-manifest.json"
$nodeModules = Join-Path $root "app\node_modules"
$cachePython = if ([string]::IsNullOrWhiteSpace($VendorCache)) { "" } else { Join-Path $VendorCache "python" }
$cacheManifest = if ([string]::IsNullOrWhiteSpace($cachePython)) { "" } else { Join-Path $cachePython "Lib\site-packages\.vendor-manifest.json" }

function Copy-TreeWithRobocopy([string]$Source, [string]$Destination, [string]$Mode) {
    & robocopy $Source $Destination $Mode /NFL /NDL /NJH /NJS /NP | Out-Null
    $code = $LASTEXITCODE
    $global:LASTEXITCODE = 0
    return $code
}

$vendorState = "existing"
if (-not $ForceVendor -and -not (Test-Path $pythonExe) -and -not [string]::IsNullOrWhiteSpace($cachePython) -and (Test-Path (Join-Path $cachePython "python.exe"))) {
    Write-Host "==> Seeding vendored Python runtime + wheels from shared cache $VendorCache"
    $vendorRoot = Join-Path $root "pipeline\vendor"
    if (-not (Test-Path $vendorRoot)) {
        New-Item -ItemType Directory -Force -Path $vendorRoot | Out-Null
    }
    if (Test-Path $pythonExe) {
        Remove-Item -LiteralPath (Join-Path $vendorRoot "python") -Recurse -Force
    }
    $copyCode = Copy-TreeWithRobocopy $cachePython (Join-Path $vendorRoot "python") "/E"
    $usable = $false
    if ($copyCode -lt 8 -and (Test-Path $pythonExe)) {
        & python (Join-Path $root "pipeline\scripts\vendor_wheels.py") --check
        if ($LASTEXITCODE -eq 0) {
            $usable = $true
            $vendorState = "seeded"
        } else {
            $global:LASTEXITCODE = 0
        }
    }
    if (-not $usable) {
        Write-Host "==> Shared vendor cache is stale or incomplete; vendoring normally"
        if (Test-Path (Join-Path $vendorRoot "python")) {
            Remove-Item -LiteralPath (Join-Path $vendorRoot "python") -Recurse -Force -ErrorAction SilentlyContinue
        }
    }
}

if ($ForceVendor -or -not (Test-Path $pythonExe)) {
    Write-Host "==> Vendoring Python runtime + wheels into pipeline/vendor (gitignored)"
    & python (Join-Path $root "pipeline\scripts\vendor_python.py")
    if ($LASTEXITCODE -ne 0) { throw "vendor_python.py failed with exit code $LASTEXITCODE" }
    & python (Join-Path $root "pipeline\scripts\vendor_wheels.py")
    if ($LASTEXITCODE -ne 0) { throw "vendor_wheels.py failed with exit code $LASTEXITCODE" }
    $vendorState = "fresh"
} elseif ($vendorState -ne "seeded") {
    & python (Join-Path $root "pipeline\scripts\vendor_wheels.py") --check
    if ($LASTEXITCODE -ne 0) {
        $global:LASTEXITCODE = 0
        Write-Host "==> Vendor bundle check failed; re-installing wheels"
        & python (Join-Path $root "pipeline\scripts\vendor_wheels.py")
        if ($LASTEXITCODE -ne 0) { throw "vendor_wheels.py failed with exit code $LASTEXITCODE" }
        $vendorState = "fresh"
    }
}

if (-not [string]::IsNullOrWhiteSpace($cachePython) -and $vendorState -ne "seeded") {
    $needsSync = $false
    if (-not (Test-Path $cacheManifest)) {
        $needsSync = $true
    } elseif ((Get-FileHash -LiteralPath $manifestPath -Algorithm SHA256).Hash -ne (Get-FileHash -LiteralPath $cacheManifest -Algorithm SHA256).Hash) {
        $needsSync = $true
    }
    if ($needsSync) {
        Write-Host "==> Updating shared vendor cache $VendorCache"
        $cacheParent = Split-Path -Parent $cachePython
        if (-not (Test-Path $cacheParent)) {
            New-Item -ItemType Directory -Force -Path $cacheParent | Out-Null
        }
        $syncCode = Copy-TreeWithRobocopy (Split-Path -Parent $pythonExe) $cachePython "/MIR"
        if ($syncCode -ge 8) {
            Write-Host "WARNING: shared vendor cache update failed (robocopy exit $syncCode); continuing without cache"
        }
    }
}

if (-not $SkipNpm) {
    if (-not (Test-Path $nodeModules)) {
        Write-Host "==> Installing frontend dependencies (npm ci)"
        Push-Location (Join-Path $root "app")
        try {
            & npm ci
            if ($LASTEXITCODE -ne 0) { throw "npm ci failed with exit code $LASTEXITCODE" }
        } finally {
            Pop-Location
        }
    } else {
        Write-Host "==> app/node_modules present; skipping npm ci"
    }
}

Write-Host "SETUP_OK"
Write-Host "  Checks:      powershell -NoProfile -ExecutionPolicy Bypass -File scripts\check.ps1 -Quiet"
Write-Host "  Model probe: powershell -NoProfile -ExecutionPolicy Bypass -File scripts\model-probe.ps1"
$cargoTarget = Get-WorktreeCargoTargetDir $root
$cargoTargetNote = if ([string]::IsNullOrWhiteSpace($env:CARGO_TARGET_DIR)) { "per-worktree default; override with CARGO_TARGET_DIR" } else { "from CARGO_TARGET_DIR" }
Write-Host "  Cargo target: $cargoTarget ($cargoTargetNote)"
