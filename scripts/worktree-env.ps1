#Requires -Version 5.1
<#
.SYNOPSIS
  Shared per-worktree environment defaults for repo scripts (dot-source after $root is set).
.DESCRIPTION
  Returns the Cargo target directory for this checkout/worktree:
  - An explicit $env:CARGO_TARGET_DIR always wins.
  - Otherwise the base target directory from .cargo/config.toml (or the
    H:\work\email-target\cargo fallback) gets the worktree leaf appended, so
    parallel worktrees never fight over the same Cargo build cache.
#>

function Get-WorktreeCargoTargetDir([string]$Root) {
    if (-not [string]::IsNullOrWhiteSpace($env:CARGO_TARGET_DIR)) {
        return $env:CARGO_TARGET_DIR
    }
    $leaf = Split-Path -Leaf ((Resolve-Path -LiteralPath $Root).Path)
    if ([string]::IsNullOrWhiteSpace($leaf)) {
        $leaf = "default"
    }
    $base = $null
    $configPath = Join-Path $Root ".cargo\config.toml"
    if (Test-Path -LiteralPath $configPath -PathType Leaf) {
        $match = Select-String -LiteralPath $configPath -Pattern '^\s*target-dir\s*=\s*"([^"]+)"' | Select-Object -First 1
        if ($match) {
            $base = $match.Matches[0].Groups[1].Value
        }
    }
    if ([string]::IsNullOrWhiteSpace($base)) {
        if (Test-Path -LiteralPath "H:\") {
            $base = "H:\work\email-target\cargo"
        } else {
            $base = Join-Path $Root "app\src-tauri\target"
        }
    }
    $base = $base.Replace("/", "\").TrimEnd("\")
    return (Join-Path $base $leaf)
}

function Get-WorktreeCheckLogPath([string]$Root) {
    $leaf = Split-Path -Leaf ((Resolve-Path -LiteralPath $Root).Path)
    if ([string]::IsNullOrWhiteSpace($leaf)) {
        $leaf = "default"
    }
    $stamp = Get-Date -Format "yyyyMMdd-HHmmssfff"
    return (Join-Path ([System.IO.Path]::GetTempPath()) ("email-style-agent-check-{0}-{1}-{2}.log" -f $leaf, $PID, $stamp))
}
