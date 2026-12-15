#Requires -Version 5.1
<#
.SYNOPSIS
  Bootstrap a checkout or git worktree for development: vendored Python pipeline + frontend deps.
.DESCRIPTION
  Idempotent. Run once per fresh worktree (or after wiping caches):
    - Vendors the official CPython 3.13 embeddable runtime + pinned wheels into pipeline/vendor (gitignored).
    - Installs frontend dependencies with npm ci when app/node_modules is missing.
  Cargo build output is pinned to H: by the repo's .cargo/config.toml; nothing is written there by this script.
#>
[CmdletBinding()]
param(
    [switch]$SkipNpm,
    [switch]$ForceVendor
)

$ErrorActionPreference = "Stop"
$root = (Resolve-Path (Join-Path $PSScriptRoot "..")).Path
Set-Location $root

$pythonExe = Join-Path $root "pipeline\vendor\python\python.exe"
$nodeModules = Join-Path $root "app\node_modules"

if ($ForceVendor -or -not (Test-Path $pythonExe)) {
    Write-Host "==> Vendoring Python runtime + wheels into pipeline/vendor (gitignored)"
    & python (Join-Path $root "pipeline\scripts\vendor_python.py")
    if ($LASTEXITCODE -ne 0) { throw "vendor_python.py failed with exit code $LASTEXITCODE" }
    & python (Join-Path $root "pipeline\scripts\vendor_wheels.py")
    if ($LASTEXITCODE -ne 0) { throw "vendor_wheels.py failed with exit code $LASTEXITCODE" }
} else {
    & python (Join-Path $root "pipeline\scripts\vendor_wheels.py") --check
    if ($LASTEXITCODE -ne 0) {
        Write-Host "==> Vendor bundle check failed; re-installing wheels"
        & python (Join-Path $root "pipeline\scripts\vendor_wheels.py")
        if ($LASTEXITCODE -ne 0) { throw "vendor_wheels.py failed with exit code $LASTEXITCODE" }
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
Write-Host "  Checks:      powershell -NoProfile -ExecutionPolicy Bypass -File scripts\check.ps1"
Write-Host "  Model probe: powershell -NoProfile -ExecutionPolicy Bypass -File scripts\model-probe.ps1"
Write-Host "  Cargo target: H:\work\email-target\cargo (repo .cargo/config.toml)"
