#Requires -Version 5.1
<#
.SYNOPSIS
  Prune stale git worktree registrations and delete empty orphan worktree directories.
.DESCRIPTION
  Prunes missing worktree registrations, prints registered worktrees, then removes empty directories left in the
  T3 worktree containers for this repo (including linked worktrees nested under .t3\worktrees\<project> or
  t3-worktrees\<project>). Non-empty directories that are not registered are reported, never deleted.
#>
[CmdletBinding()]
param(
    [switch]$DryRun
)

$ErrorActionPreference = "Stop"
$root = (Resolve-Path (Join-Path $PSScriptRoot "..")).Path

& git -C $root worktree prune | Out-Null
$registered = @()
$worktreePaths = @()
$current = $null
foreach ($line in (& git -C $root worktree list --porcelain)) {
    if ($line -like "worktree *") {
        $current = $line.Substring(9).Trim()
        $registered += [System.IO.Path]::GetFullPath($current)
        $worktreePaths += [System.IO.Path]::GetFullPath($current)
    }
}

$mainWorktree = if ($worktreePaths.Count -gt 0) { $worktreePaths[0] } else { $root }
$repoName = Split-Path $mainWorktree -Leaf
$bases = @(
    (Join-Path $env:USERPROFILE ".t3\worktrees\$repoName"),
    (Join-Path (Split-Path $mainWorktree -Parent) "t3-worktrees\$repoName")
)
foreach ($wt in $worktreePaths) {
    $parent = Split-Path -Parent $wt
    if ($parent -like "*\.t3\worktrees\*" -or $parent -like "*/t3-worktrees/*") {
        $bases += $parent
    }
}
$bases = @($bases | Where-Object { $_ } | Sort-Object -Unique)

$removed = 0
foreach ($base in $bases) {
    if (-not (Test-Path $base)) { continue }
    foreach ($dir in (Get-ChildItem -LiteralPath $base -Directory -Force -ErrorAction SilentlyContinue)) {
        $full = [System.IO.Path]::GetFullPath($dir.FullName)
        if ($registered -contains $full) { continue }
        $items = @(Get-ChildItem -LiteralPath $full -Recurse -Force -ErrorAction SilentlyContinue)
        if ($items.Count -eq 0) {
            if ($DryRun) {
                Write-Host "cleanup-worktrees: would remove empty orphan $full"
            } else {
                Remove-Item -LiteralPath $full -Recurse -Force -ErrorAction SilentlyContinue
                if (-not (Test-Path $full)) {
                    Write-Host "cleanup-worktrees: removed empty orphan $full"
                    $removed++
                } else {
                    Write-Host "cleanup-worktrees: empty orphan still locked: $full"
                }
            }
        } else {
            Write-Host "cleanup-worktrees: unregistered non-empty directory kept: $full"
        }
    }
}

Write-Host "cleanup-worktrees: $($registered.Count) registered worktree(s); $removed empty orphan(s) removed"
exit 0
