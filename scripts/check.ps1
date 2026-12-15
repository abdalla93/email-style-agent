#Requires -Version 5.1
<#
.SYNOPSIS
  Run every automated gate for this repo: pipeline tests, Rust fmt/clippy/tests, frontend tests/build,
  portable package verification, ticket + vocabulary lints, release/docs contract check.
.DESCRIPTION
  Single source of truth for verification. Auto-bootstraps a fresh worktree once via scripts/setup-worktree.ps1
  unless -NoBootstrap is passed. Use -Skip* switches only for targeted local runs.
#>
[CmdletBinding()]
param(
    [switch]$SkipPipeline,
    [switch]$SkipRust,
    [switch]$SkipFrontend,
    [switch]$SkipPortable,
    [switch]$SkipLint,
    [switch]$NoBootstrap
)

$ErrorActionPreference = "Stop"
$root = (Resolve-Path (Join-Path $PSScriptRoot "..")).Path
Set-Location $root
$env:PATH = (Join-Path $env:USERPROFILE ".cargo\bin") + ";" + $env:PATH

$results = New-Object System.Collections.Generic.List[object]

function Write-Result([string]$Name, [bool]$Ok, [string]$Detail) {
    $tag = if ($Ok) { "PASS" } else { "FAIL" }
    Write-Host ("==> [{0}] {1} {2}" -f $tag, $Name, $Detail)
    $script:results.Add([pscustomobject]@{ Step = $Name; Result = $tag; Detail = $Detail }) | Out-Null
}

function Invoke-Check([string]$Name, [scriptblock]$Body) {
    Write-Host "==> $Name"
    $global:LASTEXITCODE = 0
    try {
        & $Body
        $code = $LASTEXITCODE
        if ($null -ne $code -and $code -ne 0) {
            Write-Result $Name $false "exit code $code"
        } else {
            Write-Result $Name $true ""
        }
    } catch {
        Write-Result $Name $false $_.Exception.Message
    }
}

$pythonExe = Join-Path $root "pipeline\vendor\python\python.exe"
$needBootstrap = (-not (Test-Path $pythonExe)) -or (-not $SkipFrontend -and -not (Test-Path (Join-Path $root "app\node_modules")))
if ($needBootstrap) {
    if ($NoBootstrap) {
        Write-Host "FAIL: missing vendored Python or app/node_modules. Run scripts\setup-worktree.ps1 first."
        exit 1
    }
    Write-Host "==> Bootstrapping worktree (scripts\setup-worktree.ps1)"
    & powershell.exe -NoProfile -ExecutionPolicy Bypass -File (Join-Path $root "scripts\setup-worktree.ps1")
    if ($LASTEXITCODE -ne 0) {
        Write-Host "FAIL: bootstrap failed (exit $LASTEXITCODE)"
        exit 1
    }
}

if (-not $SkipPipeline) {
    Invoke-Check "pipeline tests" {
        & $pythonExe (Join-Path $root "pipeline\run_tests.py")
    }
}

if (-not $SkipRust) {
    Push-Location (Join-Path $root "app\src-tauri")
    try {
        Invoke-Check "rust fmt --check" { & cargo fmt --check }
        Invoke-Check "rust clippy (all targets, -D warnings)" { & cargo clippy --all-targets -- -D warnings }
        Invoke-Check "rust tests" { & cargo test }
    } finally {
        Pop-Location
    }
}

if (-not $SkipFrontend) {
    Push-Location (Join-Path $root "app")
    try {
        Invoke-Check "frontend tests" { & npm test }
        Invoke-Check "frontend build (tsc + vite)" { & npm run build }
    } finally {
        Pop-Location
    }
}

if (-not $SkipPortable) {
    Invoke-Check "portable package verification" {
        & powershell.exe -NoProfile -ExecutionPolicy Bypass -File (Join-Path $root "scripts\verify-portable.ps1")
    }
}

if (-not $SkipLint) {
    Invoke-Check "ticket graph lint" { & node (Join-Path $root "scripts\check-tickets.mjs") }
    Invoke-Check "vocabulary lint" { & node (Join-Path $root "scripts\lint-vocabulary.mjs") }
    Invoke-Check "release contract check" { & node (Join-Path $root "scripts\check-release-contract.mjs") }
}

Write-Host ""
Write-Host "Summary:"
$results | Format-Table -AutoSize | Out-String | Write-Host
$failed = @($results | Where-Object { $_.Result -eq "FAIL" }).Count
if ($failed -gt 0) {
    Write-Host ("CHECK_FAILED ({0} failing)" -f $failed)
    exit 1
}
Write-Host "CHECK_OK"
exit 0
