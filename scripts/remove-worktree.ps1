#Requires -Version 5.1
<#
.SYNOPSIS
  Remove a merged git worktree safely, tolerating Windows "Permission denied" leftovers.
.EXAMPLE
  powershell -NoProfile -ExecutionPolicy Bypass -File scripts\remove-worktree.ps1 -Path C:\Users\me\.t3\worktrees\repo\t3-abc -Force -DeleteBranch
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)][string]$Path,
    [switch]$Force,
    [switch]$DeleteBranch
)

$ErrorActionPreference = "Stop"
$root = (Resolve-Path (Join-Path $PSScriptRoot "..")).Path
$target = [System.IO.Path]::GetFullPath($Path)
if (-not (Test-Path $target)) {
    Write-Host "remove-worktree: path already gone: $target"
    & git -C $root worktree prune | Out-Null
    exit 0
}

$branch = $null
try {
    $b = (& git -C $target rev-parse --abbrev-ref HEAD 2>$null)
    if ($LASTEXITCODE -eq 0 -and $b -and $b.Trim() -ne "HEAD") { $branch = $b.Trim() }
} catch { }

$removeArgs = @("-C", $root, "worktree", "remove")
if ($Force) { $removeArgs += "--force" }
$removeArgs += $target
$previousErrorAction = $ErrorActionPreference
$ErrorActionPreference = "Continue"
try {
    $removeOutput = & git @removeArgs 2>&1
    $removeCode = $LASTEXITCODE
} finally {
    $ErrorActionPreference = $previousErrorAction
}
if ($removeCode -ne 0) {
    Write-Host "remove-worktree: git worktree remove reported exit $removeCode; attempting direct cleanup"
}
& git -C $root worktree prune | Out-Null

if (Test-Path $target) {
    if ($Force) {
        try {
            Get-ChildItem -LiteralPath $target -Recurse -Force -ErrorAction SilentlyContinue | ForEach-Object {
                try { $_.Attributes = $_.Attributes -band (-bnot [System.IO.FileAttributes]::ReadOnly) } catch { }
            }
            Remove-Item -LiteralPath $target -Recurse -Force -ErrorAction SilentlyContinue
        } catch { }
    }
    if (Test-Path $target) {
        Write-Host "remove-worktree: directory still locked (close shells/agents using it and re-run): $target"
        exit 1
    }
}

if ($DeleteBranch -and $branch) {
    if ($branch -match '^(ticket|fix|t3)/') {
        $previousErrorAction = $ErrorActionPreference
        $ErrorActionPreference = "Continue"
        try {
            $branchOut = & git -C $root branch -d $branch 2>&1
            $branchCode = $LASTEXITCODE
        } finally {
            $ErrorActionPreference = $previousErrorAction
        }
        if ($branchCode -ne 0) { Write-Host "remove-worktree: branch not deleted (not merged?): $branch" }
        else { Write-Host "remove-worktree: deleted merged branch $branch" }
    }
}

Write-Host "remove-worktree: removed $target"
exit 0
