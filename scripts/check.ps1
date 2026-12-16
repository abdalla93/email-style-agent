#Requires -Version 5.1
<#
.SYNOPSIS
  Run the fast verification gate for this repo: pipeline tests, Rust fmt/clippy/tests, frontend tests/build,
  ticket + vocabulary lints, and the release/docs contract check.
.DESCRIPTION
  Single source of truth for the fast verification gate; see docs/DEVELOPMENT.md "Verification gate".
  Portable package verification (scripts/verify-portable.ps1) is intentionally separate because it builds
  the release binary, copies the portable folder, builds/extracts the zip, and runs the embedded pipeline
  suite. Pass -WithPortable to include it here (useful for packaging changes).
  Auto-bootstraps a fresh worktree once via scripts/setup-worktree.ps1 unless -NoBootstrap is passed.
  Use -Skip* switches only for targeted local runs. Use -Quiet in hooks/agent runs to print only step
  results and the summary; full output is written to -LogPath (defaults to a unique per-worktree/run
  temp file) and the tail is printed on failure. Cargo output defaults to this worktree's own
  subdirectory under the .cargo/config.toml base unless CARGO_TARGET_DIR is already set.
#>
[CmdletBinding()]
param(
    [switch]$SkipPipeline,
    [switch]$SkipRust,
    [switch]$SkipFrontend,
    [switch]$SkipLint,
    [switch]$NoBootstrap,
    [switch]$Quiet,
    [switch]$WithPortable,
    [string]$LogPath = ""
)

$ErrorActionPreference = "Stop"
$root = (Resolve-Path (Join-Path $PSScriptRoot "..")).Path
Set-Location $root
$env:PATH = (Join-Path $env:USERPROFILE ".cargo\bin") + ";" + $env:PATH
. (Join-Path $PSScriptRoot "worktree-env.ps1")

# Default Cargo output to this worktree's own subdirectory under the shared
# H: build root so parallel worktrees do not collide; explicit env wins.
if ([string]::IsNullOrWhiteSpace($env:CARGO_TARGET_DIR)) {
    $env:CARGO_TARGET_DIR = Get-WorktreeCargoTargetDir $root
}

if ([string]::IsNullOrWhiteSpace($LogPath)) {
    $LogPath = Get-WorktreeCheckLogPath $root
}
if ($Quiet) {
    Set-Content -LiteralPath $LogPath -Value "" -Encoding UTF8
}

$results = New-Object System.Collections.Generic.List[object]

function Write-Result([string]$Name, [bool]$Ok, [string]$Detail) {
    $tag = if ($Ok) { "PASS" } else { "FAIL" }
    Write-Host ("==> [{0}] {1} {2}" -f $tag, $Name, $Detail)
    $script:results.Add([pscustomobject]@{ Step = $Name; Result = $tag; Detail = $Detail }) | Out-Null
}

function Invoke-Check([string]$Name, [scriptblock]$Body) {
    if (-not $Quiet) {
        Write-Host "==> $Name"
    }
    $global:LASTEXITCODE = 0
    try {
        if ($Quiet) {
            $previousErrorAction = $ErrorActionPreference
            $ErrorActionPreference = "Continue"
            try {
                $output = @(& $Body 2>&1 | ForEach-Object { "$_" })
                $code = $LASTEXITCODE
            } finally {
                $ErrorActionPreference = $previousErrorAction
            }
            $entry = "==> $Name`n" + ($output -join "`n")
            Add-Content -LiteralPath $LogPath -Value $entry -Encoding UTF8
            if ($null -ne $code -and $code -ne 0) {
                Write-Host ("--- tail of '{0}' (full log: {1}) ---" -f $Name, $LogPath)
                $output | Select-Object -Last 60 | ForEach-Object { Write-Host $_ }
                Write-Result $Name $false "exit code $code"
            } else {
                Write-Result $Name $true ""
            }
        } else {
            & $Body
            $code = $LASTEXITCODE
            if ($null -ne $code -and $code -ne 0) {
                Write-Result $Name $false "exit code $code"
            } else {
                Write-Result $Name $true ""
            }
        }
    } catch {
        if ($Quiet) {
            Add-Content -LiteralPath $LogPath -Value ("==> $Name failed: " + $_.Exception.Message) -Encoding UTF8
        }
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

if (-not $SkipLint) {
    Invoke-Check "ticket graph lint" { & node (Join-Path $root "scripts\check-tickets.mjs") }
    Invoke-Check "vocabulary lint" { & node (Join-Path $root "scripts\lint-vocabulary.mjs") }
    Invoke-Check "release contract check" { & node (Join-Path $root "scripts\check-release-contract.mjs") }
}

if ($WithPortable) {
    Invoke-Check "portable package verification" {
        & powershell.exe -NoProfile -ExecutionPolicy Bypass -File (Join-Path $root "scripts\verify-portable.ps1")
    }
}

Write-Host ""
Write-Host "Summary:"
$results | Format-Table -AutoSize | Out-String | Write-Host
$failed = @($results | Where-Object { $_.Result -eq "FAIL" }).Count
if ($failed -gt 0) {
    if ($Quiet) { Write-Host "Full check log: $LogPath" }
    Write-Host ("CHECK_FAILED ({0} failing)" -f $failed)
    exit 1
}
if ($Quiet) { Write-Host "Full check log: $LogPath" }
Write-Host "CHECK_OK"
exit 0
