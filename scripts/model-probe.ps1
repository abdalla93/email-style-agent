#Requires -Version 5.1
<#
.SYNOPSIS
  Cheap preflight for the free OpenCode model: one minimal call, one-line result.
.DESCRIPTION
  Run before model-backed device-proof phases. Exit codes: 0 = ok, 2 = blocked (free limit/429/not signed in), 1 = unavailable/failed.
  Never prints prompt text or credentials. On 429/free-limit, record the phase as BLOCKED and use labelled fixtures.
#>
[CmdletBinding()]
param(
    [string]$Model = "opencode/deepseek-v4.1-flash-free",
    [int]$TimeoutSec = 120
)

$ErrorActionPreference = "Stop"

$cmd = Get-Command opencode.cmd -ErrorAction SilentlyContinue
if (-not $cmd) { $cmd = Get-Command opencode.exe -ErrorAction SilentlyContinue }
if (-not $cmd) { $cmd = Get-Command opencode -ErrorAction SilentlyContinue }
if (-not $cmd) {
    Write-Host "MODEL_PROBE unavailable reason=opencode_missing"
    exit 1
}

# On Windows npm installs a .cmd shim (plus an extensionless sh script); ProcessStartInfo can only launch
# the .cmd/.bat shim through cmd.exe.
$source = $cmd.Source
$runArgs = 'run --format json --model "' + $Model + '" --archived -- "Reply with exactly: OK"'
$psi = New-Object System.Diagnostics.ProcessStartInfo
if ($source -match '\.(cmd|bat)$') {
    $psi.FileName = $env:ComSpec
    $psi.Arguments = '/d /s /c ""' + $source + '" ' + $runArgs + '"'
} elseif ($source -match '\.exe$') {
    $psi.FileName = $source
    $psi.Arguments = $runArgs
} else {
    $psi.FileName = $env:ComSpec
    $psi.Arguments = '/d /s /c "opencode ' + $runArgs + '"'
}
$psi.RedirectStandardOutput = $true
$psi.RedirectStandardError = $true
$psi.UseShellExecute = $false
$psi.CreateNoWindow = $true

$proc = New-Object System.Diagnostics.Process
$proc.StartInfo = $psi
[void]$proc.Start()
$stdoutTask = $proc.StandardOutput.ReadToEndAsync()
$stderrTask = $proc.StandardError.ReadToEndAsync()
if (-not $proc.WaitForExit($TimeoutSec * 1000)) {
    try { $proc.Kill() } catch { }
    Write-Host "MODEL_PROBE failed reason=timeout timeoutSec=$TimeoutSec"
    exit 1
}
$stdout = $stdoutTask.GetAwaiter().GetResult()
$stderr = $stderrTask.GetAwaiter().GetResult()

$textSeen = $false
$errorType = $null
$status = $null
$cost = $null
foreach ($raw in ($stdout -split "`r?`n")) {
    $line = $raw.Trim()
    if (-not $line.StartsWith("{")) { continue }
    try { $ev = $line | ConvertFrom-Json } catch { continue }
    if ($ev.type -eq "text" -and $ev.part -and $ev.part.text) { $textSeen = $true }
    if ($ev.type -eq "step_finish" -and $ev.part -and $null -ne $ev.part.cost) { $cost = $ev.part.cost }
    if ($ev.type -eq "error" -and $ev.error) {
        $errorType = [string]$ev.error.type
        if ($null -ne $ev.error.status) { $status = [string]$ev.error.status }
        if ($null -ne $ev.error.data -and $null -ne $ev.error.data.statusCode) { $status = [string]$ev.error.data.statusCode }
    }
}

if ($textSeen -and -not $errorType) {
    if ($null -eq $cost) { $cost = 0 }
    Write-Host "MODEL_PROBE ok model=$Model cost=$cost"
    exit 0
}
$joined = ($stdout + "`n" + $stderr)
if ($errorType -match 'free-limit' -or $status -eq "429" -or $joined -match 'free usage limit' -or $joined -match 'rate.?limit') {
    $reason = if ($errorType) { $errorType } else { "rate_limit" }
    Write-Host "MODEL_PROBE blocked reason=$reason status=$status model=$Model"
    exit 2
}
if ($errorType -match 'auth') {
    Write-Host "MODEL_PROBE blocked reason=$errorType model=$Model"
    exit 2
}
$reason = if ($errorType) { $errorType } else { "unknown" }
Write-Host "MODEL_PROBE failed reason=$reason model=$Model"
exit 1
