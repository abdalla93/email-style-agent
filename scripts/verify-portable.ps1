#Requires -Version 5.1
<#
.SYNOPSIS
  Build the portable zip through app/scripts/build-portable.ps1 and verify the
  resulting archive contract (layout, legal files, BUILD-INFO hashes/sizes,
  exclusions, embedded interpreter smoke tests, and unsafe-destination refusal).
.DESCRIPTION
  Run by the release workflow after scripts/check.ps1 passes (and available
  locally via check.ps1 -WithPortable or directly). It calls the real packaging
  script - there is no parallel packaging implementation.
.EXAMPLE
  powershell -NoProfile -ExecutionPolicy Bypass -File scripts\verify-portable.ps1
  powershell -NoProfile -ExecutionPolicy Bypass -File scripts\verify-portable.ps1 -WorkDir D:\tmp\release -KeepWorkDir
#>
[CmdletBinding()]
param(
    [string]$WorkDir = "",
    [switch]$KeepWorkDir
)

$ErrorActionPreference = "Stop"
$scriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$repoRoot = (Resolve-Path (Join-Path $scriptDir "..")).Path
. (Join-Path $repoRoot "scripts\worktree-env.ps1")
if ([string]::IsNullOrWhiteSpace($env:CARGO_TARGET_DIR)) {
    $env:CARGO_TARGET_DIR = Get-WorktreeCargoTargetDir $repoRoot
}
$appDir = Join-Path $repoRoot "app"
$buildScript = Join-Path $appDir "scripts\build-portable.ps1"
$portableName = "email-style-agent-portable"
$zipName = "email-style-agent-portable-win-x64.zip"
$expectedPythonVersion = "3.13.17"
$expectedCommit = (& git -C $repoRoot rev-parse HEAD 2>$null | Select-Object -First 1)
if (-not $expectedCommit) { $expectedCommit = "" }

function Assert-Condition([bool]$Condition, [string]$Message) {
    if (-not $Condition) {
        throw "ASSERTION FAILED: $Message"
    }
}

function Get-FileSha256([string]$Path) {
    return (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash.ToLowerInvariant()
}

function Read-Text([string]$Path) {
    return [System.IO.File]::ReadAllText($Path, [System.Text.Encoding]::UTF8)
}

function Get-BuildInfoField([string]$Text, [string]$Label) {
    $pattern = "(?im)^" + [regex]::Escape($Label) + ":\s*(.+?)\s*$"
    $m = [regex]::Match($Text, $pattern)
    if (-not $m.Success) {
        throw "BUILD-INFO.txt is missing field: $Label"
    }
    return $m.Groups[1].Value.Trim()
}

function Assert-Contains([string]$Text, [string]$Needle, [string]$Label) {
    if ($Text.IndexOf($Needle, [System.StringComparison]::OrdinalIgnoreCase) -lt 0) {
        throw "$Label is missing required text: $Needle"
    }
}

function Assert-LegalFiles([string]$Root, [string]$Label) {
    $licensePath = Join-Path $Root "LICENSE"
    $noticesPath = Join-Path $Root "THIRD_PARTY_NOTICES.md"
    $lgplPath = Join-Path $Root "LICENSES\LGPL-3.0-or-later.txt"
    $gplPath = Join-Path $Root "LICENSES\GPL-3.0-or-later.txt"

    foreach ($path in @($licensePath, $noticesPath, $lgplPath, $gplPath)) {
        Assert-Condition (Test-Path -LiteralPath $path -PathType Leaf) "$Label is missing file: $path"
    }

    $license = Read-Text $licensePath
    if (-not $license.Contains("Copyright (c) 2026 Abdallah Hesham")) {
        throw "$Label LICENSE must contain the exact line: Copyright (c) 2026 Abdallah Hesham"
    }
    Assert-Contains $license "MIT License" "$Label LICENSE"

    $notices = Read-Text $noticesPath
    foreach ($needle in @(
        "CPython", "PSF-2.0",
        "libpff-python", "LGPL-3.0-or-later", "https://github.com/libyal/libpff",
        "mail-parser-reply", "beautifulsoup4", "python-dateutil", "Apache-2.0",
        "numpy", "BSD-3-Clause", "fastembed", "onnxruntime", "MIT"
    )) {
        Assert-Contains $notices $needle "$Label THIRD_PARTY_NOTICES.md"
    }

    $lgpl = Read-Text $lgplPath
    Assert-Contains $lgpl "GNU LESSER GENERAL PUBLIC LICENSE" "$Label LGPL text"
    Assert-Contains $lgpl "Version 3, 29 June 2007" "$Label LGPL text"

    $gpl = Read-Text $gplPath
    Assert-Contains $gpl "GNU GENERAL PUBLIC LICENSE" "$Label GPL text"
    Assert-Contains $gpl "Version 3, 29 June 2007" "$Label GPL text"
}

function Invoke-BuildPortable([string[]]$Arguments) {
    $previousErrorAction = $ErrorActionPreference
    $ErrorActionPreference = "Continue"
    try {
        $output = & powershell.exe -NoProfile -ExecutionPolicy Bypass -File $buildScript @Arguments 2>&1
        $code = $LASTEXITCODE
    } finally {
        $ErrorActionPreference = $previousErrorAction
    }
    return [pscustomobject]@{
        ExitCode = $code
        Text = (($output | ForEach-Object { "$_" }) -join "`n")
    }
}

function Assert-UnsafeDestinationRefused([string]$Destination, [string]$Label) {
    $buildInfoPath = Join-Path $Destination "BUILD-INFO.txt"
    $beforeExists = Test-Path -LiteralPath $buildInfoPath
    $unsafe = Invoke-BuildPortable @(
        "-Destination", $Destination,
        "-SkipFrontend",
        "-SkipBuild"
    )
    Assert-Condition ($unsafe.ExitCode -ne 0) "build-portable.ps1 did not refuse the $Label as destination"
    Assert-Condition ($unsafe.Text -match "Refusing to use unsafe destination") "build-portable.ps1 refusal did not report the unsafe destination error for the $Label"
    if (-not $beforeExists) {
        Assert-Condition (-not (Test-Path -LiteralPath $buildInfoPath)) "Unsafe-destination refusal wrote BUILD-INFO.txt into the $Label"
    }
}

$exitCode = 0
$workRoot = $WorkDir
try {
    Write-Host "==> Portable package verification"

    # Repository-side legal files must exist before packaging.
    Assert-LegalFiles $repoRoot "Repository"
    $guideSourcePath = Join-Path $appDir "portable\README.md"
    Assert-Condition (Test-Path -LiteralPath $guideSourcePath -PathType Leaf) "Missing portable guide: $guideSourcePath"
    $guideSource = Read-Text $guideSourcePath
    Assert-Contains $guideSource "manual re-download" "Portable guide"
    Assert-Contains $guideSource "no auto-updater" "Portable guide"
    Assert-Contains $guideSource "unsigned" "Portable guide"
    Assert-Contains $guideSource "SmartScreen" "Portable guide"
    Assert-Contains $guideSource "LICENSE" "Portable guide"
    Assert-Contains $guideSource "THIRD_PARTY_NOTICES.md" "Portable guide"
    Assert-Contains $guideSource "LGPL-3.0-or-later.txt" "Portable guide"

    if ([string]::IsNullOrWhiteSpace($workRoot)) {
        if (Test-Path "H:\") {
            $workRoot = "H:\work\email-target\portable-verify-$PID"
        } else {
            $workRoot = Join-Path ([System.IO.Path]::GetTempPath()) "email-style-agent-portable-verify-$PID"
        }
    }
    $workRoot = [System.IO.Path]::GetFullPath($workRoot)
    $workRootTrim = $workRoot.TrimEnd('\')
    $rootTrim = [System.IO.Path]::GetPathRoot($workRoot).TrimEnd('\')
    if ($workRootTrim -eq $rootTrim -or $workRootTrim -eq $repoRoot -or $workRoot -eq $appDir) {
        throw "Refusing unsafe verification working directory: $workRoot"
    }
    if (Test-Path -LiteralPath $workRoot) {
        Remove-Item -LiteralPath $workRoot -Recurse -Force
    }
    New-Item -ItemType Directory -Force -Path $workRoot | Out-Null

    $destDir = Join-Path $workRoot $portableName
    $zipPath = Join-Path $workRoot $zipName

    Write-Host "    Building zip through app\scripts\build-portable.ps1 ..."
    $build = Invoke-BuildPortable @(
        "-Destination", $destDir,
        "-Zip",
        "-ZipPath", $zipPath
    )
    if ($build.ExitCode -ne 0) {
        Write-Host $build.Text
        throw "build-portable.ps1 failed with exit code $($build.ExitCode)"
    }
    Assert-Condition (Test-Path -LiteralPath $destDir -PathType Container) "Portable folder was not created: $destDir"
    Assert-Condition (Test-Path -LiteralPath $zipPath -PathType Leaf) "Portable zip was not created: $zipPath"

    $shaMatches = [regex]::Matches($build.Text, "(?im)^\s*Zip SHA-256:\s*([0-9a-f]{64})\s*$")
    Assert-Condition ($shaMatches.Count -ge 1) "build-portable.ps1 did not report a Zip SHA-256 line"
    $reportedZipSha = $shaMatches[$shaMatches.Count - 1].Groups[1].Value.ToLowerInvariant()
    $actualZipSha = Get-FileSha256 $zipPath
    Assert-Condition ($reportedZipSha -eq $actualZipSha) "Reported zip SHA-256 $reportedZipSha does not match archive $actualZipSha"
    Write-Host "    zip SHA-256: $actualZipSha"

    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $archive = [System.IO.Compression.ZipFile]::OpenRead($zipPath)
    try {
        $entries = @($archive.Entries)
        Assert-Condition ($entries.Count -gt 0) "Zip archive has no entries"
        $seenNames = New-Object 'System.Collections.Generic.HashSet[string]' ([System.StringComparer]::OrdinalIgnoreCase)
        $topLevel = New-Object 'System.Collections.Generic.HashSet[string]' ([System.StringComparer]::OrdinalIgnoreCase)
        foreach ($entry in $entries) {
            $name = $entry.FullName.Replace('\', '/')
            Assert-Condition ($name.StartsWith("$portableName/")) "Zip entry is outside the single top-level folder '$portableName': $name"
            $relative = $name.Substring($portableName.Length + 1)
            Assert-Condition ($relative.Length -gt 0) "Zip entry has an empty relative path: $name"
            Assert-Condition (-not $relative.Split('/').Contains("..")) "Zip entry contains parent traversal: $name"
            Assert-Condition ($seenNames.Add($name)) "Zip archive contains duplicate entry: $name"
            $topLevel.Add($relative.Split('/')[0]) | Out-Null
        }
        Assert-Condition ($topLevel.Count -gt 0) "Zip archive top-level folder is empty"
    } finally {
        $archive.Dispose()
    }

    $extractDir = Join-Path $workRoot "extract"
    [System.IO.Compression.ZipFile]::ExtractToDirectory($zipPath, $extractDir)
    $extractedTop = @(Get-ChildItem -LiteralPath $extractDir -Force)
    Assert-Condition ($extractedTop.Count -eq 1 -and $extractedTop[0].PSIsContainer -and $extractedTop[0].Name -eq $portableName) "Extracted archive must contain exactly one top-level folder named '$portableName'"
    $root = Join-Path $extractDir $portableName

    $expectedTopLevel = @(
        "LICENSE",
        "LICENSES",
        "THIRD_PARTY_NOTICES.md",
        "README.md",
        "BUILD-INFO.txt",
        "email-style-agent.exe",
        "Start Email Style Agent.cmd",
        "pipeline"
    ) | Sort-Object
    $actualTopLevel = @(Get-ChildItem -LiteralPath $root -Force | ForEach-Object { $_.Name }) | Sort-Object
    $topDiff = Compare-Object -ReferenceObject $expectedTopLevel -DifferenceObject $actualTopLevel
    if ($topDiff) {
        throw "Unexpected top-level portable entries: $($topDiff | Out-String)"
    }

    $required = @(
        "email-style-agent.exe",
        "Start Email Style Agent.cmd",
        "README.md",
        "BUILD-INFO.txt",
        "LICENSE",
        "THIRD_PARTY_NOTICES.md",
        "LICENSES\LGPL-3.0-or-later.txt",
        "LICENSES\GPL-3.0-or-later.txt",
        "pipeline\run_tests.py",
        "pipeline\embedding_models.json",
        "pipeline\scripts\smoke.py",
        "pipeline\scripts\pst_adapter.py",
        "pipeline\scripts\imap_adapter.py",
        "pipeline\scripts\graph_adapter.py",
        "pipeline\scripts\eml_adapter.py",
        "pipeline\scripts\gmail_takeout_adapter.py",
        "pipeline\scripts\thunderbird_adapter.py",
        "pipeline\scripts\mbox_file_adapter.py",
        "pipeline\scripts\mbox_common.py",
        "pipeline\scripts\safe_print.py",
        "pipeline\scripts\parse.py",
        "pipeline\scripts\injection_scan.py",
        "pipeline\scripts\redact.py",
        "pipeline\scripts\redact_audit.py",
        "pipeline\scripts\run_pilot.py",
        "pipeline\scripts\run_full.py",
        "pipeline\scripts\embedding_models.py",
        "pipeline\scripts\build_index.py",
        "pipeline\scripts\retrieve.py",
        "pipeline\scripts\hybrid_common.py",
        "pipeline\scripts\stats.py",
        "pipeline\scripts\email_types.py",
        "pipeline\scripts\email_types_common.py",
        "pipeline\scripts\recipients.py",
        "pipeline\scripts\people.py",
        "pipeline\scripts\recipient_common.py",
        "pipeline\scripts\redact_incoming.py",
        "pipeline\scripts\answer_bank.py",
        "pipeline\scripts\answer_bank_common.py",
        "pipeline\scripts\history.py",
        "pipeline\scripts\suggest.py",
        "pipeline\scripts\voice_check.py",
        "pipeline\scripts\fact_check.py",
        "pipeline\scripts\redact_field.py",
        "pipeline\scripts\suggestion_answers.py",
        "pipeline\scripts\reply_coverage.py",
        "pipeline\scripts\learning.py",
        "pipeline\scripts\suggestion_feedback.py",
        "pipeline\scripts\lessons.py",
        "pipeline\scripts\embedding_smoke.py",
        "pipeline\tests\test_smoke.py",
        "pipeline\tests\test_pst_adapter.py",
        "pipeline\tests\test_imap_adapter.py",
        "pipeline\tests\test_graph_adapter.py",
        "pipeline\tests\test_eml_adapter.py",
        "pipeline\tests\test_gmail_takeout_adapter.py",
        "pipeline\tests\test_thunderbird_adapter.py",
        "pipeline\tests\test_mbox_file_adapter.py",
        "pipeline\tests\test_mbox_common.py",
        "pipeline\tests\fixtures\synthetic_sent.pst",
        "pipeline\tests\fixtures\gmail_takeout\Sent.mbox",
        "pipeline\tests\fixtures\gmail_takeout\AllMail.mbox",
        "pipeline\tests\fixtures\gmail_takeout\SentNoLabels.mbox",
        "pipeline\tests\fixtures\mbox_file\Sent.mbox",
        "pipeline\tests\fixtures\mbox_file\Sent-2.mbox",
        "pipeline\tests\fixtures\mbox_file\Inbox.mbox",
        "pipeline\tests\fixtures\eml_source\Metadata\metadata.json",
        "pipeline\tests\fixtures\eml_source\NoMatch\01-foreign.eml",
        "pipeline\tests\fixtures\eml_source\Sent\01-plain.eml",
        "pipeline\tests\fixtures\eml_source\Sent\02-html-attachment.eml",
        "pipeline\tests\fixtures\eml_source\Sent\03-not-user.eml",
        "pipeline\tests\fixtures\eml_source\Sent\05-bodyless.eml",
        "pipeline\tests\fixtures\eml_source\Sent\06-malformed.eml",
        "pipeline\tests\fixtures\eml_source\Sent\notes.txt",
        "pipeline\tests\fixtures\eml_source\Sent\2025\04-arabic.eml",
        "pipeline\vendor\python\python.exe",
        "pipeline\vendor\python\python313._pth",
        "pipeline\vendor\python\python313.zip",
        "pipeline\vendor\python\LICENSE.txt",
        "pipeline\vendor\python\.pipeline-python.json",
        "pipeline\vendor\python\Lib\site-packages\.vendor-manifest.json"
    )
    foreach ($rel in $required) {
        $full = Join-Path $root $rel
        Assert-Condition (Test-Path -LiteralPath $full -PathType Leaf) "Portable archive is missing required file: $rel"
    }
    Assert-Condition ((Get-Item -LiteralPath (Join-Path $root "email-style-agent.exe")).Length -gt 1MB) "Extracted executable is unexpectedly small"
    $launcher = Read-Text (Join-Path $root "Start Email Style Agent.cmd")
    Assert-Contains $launcher "email-style-agent.exe" "Portable launcher"

    Assert-LegalFiles $root "Extracted portable folder"
    Assert-Condition ((Get-FileSha256 (Join-Path $root "LICENSE")) -eq (Get-FileSha256 (Join-Path $repoRoot "LICENSE"))) "Portable LICENSE does not match repository LICENSE"
    Assert-Condition ((Get-FileSha256 (Join-Path $root "THIRD_PARTY_NOTICES.md")) -eq (Get-FileSha256 (Join-Path $repoRoot "THIRD_PARTY_NOTICES.md"))) "Portable THIRD_PARTY_NOTICES.md does not match repository copy"
    Assert-Condition ((Get-FileSha256 (Join-Path $root "LICENSES\LGPL-3.0-or-later.txt")) -eq (Get-FileSha256 (Join-Path $repoRoot "LICENSES\LGPL-3.0-or-later.txt"))) "Portable LGPL text does not match repository copy"
    Assert-Condition ((Get-FileSha256 (Join-Path $root "LICENSES\GPL-3.0-or-later.txt")) -eq (Get-FileSha256 (Join-Path $repoRoot "LICENSES\GPL-3.0-or-later.txt"))) "Portable GPL text does not match repository copy"
    Assert-Condition ((Get-FileSha256 (Join-Path $root "README.md")) -eq (Get-FileSha256 $guideSourcePath)) "Portable README.md does not match app/portable/README.md"

    # Complete copy of the pipeline scripts/tests tree (excluding bytecode caches).
    foreach ($subtree in @("pipeline\scripts", "pipeline\tests")) {
        $sourceTree = Join-Path $repoRoot $subtree
        $destTree = Join-Path $root $subtree
        $sourceFiles = @(Get-ChildItem -LiteralPath $sourceTree -Recurse -File -Force | Where-Object {
            $_.FullName -notmatch "\\__pycache__\\" -and $_.Extension -notin ".pyc", ".pyo"
        })
        $destFiles = @(Get-ChildItem -LiteralPath $destTree -Recurse -File -Force | Where-Object {
            $_.FullName -notmatch "\\__pycache__\\" -and $_.Extension -notin ".pyc", ".pyo"
        })
        Assert-Condition ($sourceFiles.Count -gt 0) "Source tree is empty: $subtree"
        Assert-Condition ($destFiles.Count -eq $sourceFiles.Count) "Portable pipeline tree file count differs from source: $subtree"
        foreach ($file in $sourceFiles) {
            $rel = $file.FullName.Substring($sourceTree.Length).TrimStart('\')
            $destFile = Join-Path $destTree $rel
            Assert-Condition (Test-Path -LiteralPath $destFile -PathType Leaf) "Portable pipeline tree is missing: $subtree\$rel"
            Assert-Condition ((Get-FileSha256 $file.FullName) -eq (Get-FileSha256 $destFile)) "Portable pipeline file differs from source: $subtree\$rel"
        }
    }
    foreach ($sourceFile in @("pipeline\run_tests.py", "pipeline\embedding_models.json")) {
        Assert-Condition ((Get-FileSha256 (Join-Path $repoRoot $sourceFile)) -eq (Get-FileSha256 (Join-Path $root $sourceFile))) "Portable file differs from source: $sourceFile"
    }
    $vendorSourceTree = Join-Path $repoRoot "pipeline\vendor\python"
    $vendorDestTree = Join-Path $root "pipeline\vendor\python"
    $vendorSourceFiles = @(Get-ChildItem -LiteralPath $vendorSourceTree -Recurse -File -Force | Where-Object {
        $_.FullName -notmatch "\\__pycache__\\" -and $_.Extension -notin ".pyc", ".pyo"
    })
    $vendorDestFiles = @(Get-ChildItem -LiteralPath $vendorDestTree -Recurse -File -Force | Where-Object {
        $_.FullName -notmatch "\\__pycache__\\" -and $_.Extension -notin ".pyc", ".pyo"
    })
    Assert-Condition ($vendorSourceFiles.Count -gt 0) "Source embedded Python tree is empty"
    Assert-Condition ($vendorDestFiles.Count -eq $vendorSourceFiles.Count) "Portable embedded Python file count differs from source"
    $vendorDestByPath = @{}
    foreach ($file in $vendorDestFiles) {
        $rel = $file.FullName.Substring($vendorDestTree.Length).TrimStart('\')
        $vendorDestByPath[$rel.ToLowerInvariant()] = $file.Length
    }
    foreach ($file in $vendorSourceFiles) {
        $rel = $file.FullName.Substring($vendorSourceTree.Length).TrimStart('\')
        $key = $rel.ToLowerInvariant()
        Assert-Condition ($vendorDestByPath.ContainsKey($key)) "Portable embedded Python tree is missing: pipeline\vendor\python\$rel"
        Assert-Condition ($vendorDestByPath[$key] -eq $file.Length) "Portable embedded Python file size differs from source: pipeline\vendor\python\$rel"
    }

    $modelManifest = Get-Content -LiteralPath (Join-Path $root "pipeline\embedding_models.json") -Raw | ConvertFrom-Json
    Assert-Condition ($null -ne $modelManifest.primary -and $null -ne $modelManifest.fallback) "Embedding model manifest is missing primary/fallback entries"
    $vendorManifest = Get-Content -LiteralPath (Join-Path $root "pipeline\vendor\python\Lib\site-packages\.vendor-manifest.json") -Raw | ConvertFrom-Json
    Assert-Condition ($vendorManifest.pythonVersion -eq $expectedPythonVersion) "Vendor manifest Python version is not $expectedPythonVersion"
    foreach ($module in @("pypff", "mailparser_reply", "bs4", "dateutil", "numpy", "fastembed", "onnxruntime")) {
        Assert-Condition (@($vendorManifest.verifiedImports) -contains $module) "Vendor manifest is missing verified import: $module"
    }

    # Absence checks: no caches, Workspace/mail runtime data, settings, keys, or model weights.
    $allItems = @(Get-ChildItem -LiteralPath $root -Recurse -Force)
    foreach ($item in $allItems) {
        $rel = $item.FullName.Substring($root.Length).TrimStart('\')
        if ($item.PSIsContainer) {
            $name = $item.Name
            if ($name -ieq "__pycache__") { throw "Portable folder contains bytecode cache: $rel" }
            if ($name -ieq "model-cache" -or $name -like "models--*") { throw "Portable folder contains model cache: $rel" }
            if ($name -in @("Workspace", "workspace", "dev-workspace", "profile", "drafts", "feedback", "prompts")) {
                throw "Portable folder contains Workspace/runtime data directory: $rel"
            }
            continue
        }
        $name = $item.Name
        $ext = $item.Extension.ToLowerInvariant()
        if ($ext -eq ".pyc" -or $ext -eq ".pyo") { throw "Portable folder contains bytecode cache: $rel" }
        if ($name -ieq "settings.json") { throw "Portable folder contains app settings: $rel" }
        if ($name -match "^(?i)\.env($|\.)") { throw "Portable folder contains an environment file: $rel" }
        if ($name -match "^(?i)(credentials?|secrets?)\.(json|txt|ini|ya?ml)$") { throw "Portable folder contains credentials/secrets: $rel" }
        if ($ext -in ".key", ".safetensors", ".pt", ".pth", ".bin") { throw "Portable folder contains a key or model weight file: $rel" }
        if ($name -match "^(?i)(model_quantized|model)\.onnx$") { throw "Portable folder contains embedding model weights: $rel" }
        if ($ext -eq ".onnx" -and $item.Length -gt 10MB) { throw "Portable folder contains a large ONNX model weight file: $rel" }
        if ($item.Length -gt 60MB) { throw "Portable folder contains an unexpectedly large file (>60 MiB): $rel" }
        if ($ext -eq ".pst") {
            Assert-Condition ($rel -ieq "pipeline\tests\fixtures\synthetic_sent.pst") "Portable folder contains unexpected mail data: $rel"
        }
        if ($ext -eq ".eml") {
            Assert-Condition ($rel -like "pipeline\tests\fixtures\*") "Portable folder contains unexpected mail data: $rel"
        }
    }

    # BUILD-INFO.txt fields, hashes, sizes, and embedded Python version.
    $buildInfoPath = Join-Path $root "BUILD-INFO.txt"
    $buildInfoText = Read-Text $buildInfoPath
    $firstLine = ($buildInfoText -split "\r?\n" | Select-Object -First 1).Trim()
    Assert-Condition ($firstLine -eq "Email Style Agent portable v1") "Unexpected BUILD-INFO.txt header: $firstLine"

    $builtText = Get-BuildInfoField $buildInfoText "Built (UTC)"
    Assert-Condition ($builtText -match '^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}Z$') "Invalid Built (UTC) field: $builtText"
    $builtUtc = [DateTime]::ParseExact($builtText, "yyyy-MM-dd'T'HH:mm:ss'Z'", [System.Globalization.CultureInfo]::InvariantCulture, [System.Globalization.DateTimeStyles]::AssumeUniversal -bor [System.Globalization.DateTimeStyles]::AdjustToUniversal)
    Assert-Condition ($builtUtc -le [DateTime]::UtcNow.AddMinutes(5)) "Built (UTC) is in the future: $builtText"
    Assert-Condition ($builtUtc -ge [DateTime]::UtcNow.AddHours(-24)) "Built (UTC) is unexpectedly old: $builtText"

    $commitField = Get-BuildInfoField $buildInfoText "Build commit"
    Assert-Condition ($commitField -match '^[0-9a-f]{40}$') "Invalid Build commit field: $commitField"
    Assert-Condition ($commitField -eq $expectedCommit) "Build commit $commitField does not match repository HEAD $expectedCommit"

    $exeField = Get-BuildInfoField $buildInfoText "Executable"
    Assert-Condition ($exeField -eq "email-style-agent.exe") "Unexpected Executable field: $exeField"
    $exeHashes = (Get-FileSha256 (Join-Path $root "email-style-agent.exe"))
    $exeFieldHash = (Get-BuildInfoField $buildInfoText "Executable SHA-256").ToLowerInvariant()
    Assert-Condition ($exeFieldHash -match '^[0-9a-f]{64}$') "Invalid Executable SHA-256 field: $exeFieldHash"
    Assert-Condition ($exeFieldHash -eq $exeHashes) "BUILD-INFO.txt executable SHA-256 $exeFieldHash does not match extracted executable $exeHashes"

    $totalBytesActual = [int64]((Get-ChildItem -LiteralPath $root -Recurse -File -Force | Measure-Object -Property Length -Sum).Sum)
    $totalBytesField = Get-BuildInfoField $buildInfoText "Total size bytes"
    Assert-Condition ($totalBytesField -match '^\d+$') "Invalid Total size bytes field: $totalBytesField"
    Assert-Condition ([int64]$totalBytesField -eq $totalBytesActual) "BUILD-INFO.txt total bytes $totalBytesField does not match extracted folder size $totalBytesActual"

    $totalMiBField = Get-BuildInfoField $buildInfoText "Total size"
    $miBMatch = [regex]::Match($totalMiBField, '^([0-9]+(?:\.[0-9]+)?) MiB$')
    Assert-Condition ($miBMatch.Success) "Invalid Total size field: $totalMiBField"
    $reportedMiB = [double]::Parse($miBMatch.Groups[1].Value, [System.Globalization.CultureInfo]::InvariantCulture)
    $expectedMiB = [math]::Round($totalBytesActual / 1MB, 1)
    Assert-Condition ([math]::Abs($reportedMiB - $expectedMiB) -lt 0.0001) "BUILD-INFO.txt Total size $reportedMiB MiB does not match extracted folder size $expectedMiB MiB"

    $pythonField = Get-BuildInfoField $buildInfoText "Embedded Python"
    Assert-Condition ($pythonField -match "^$([regex]::Escape($expectedPythonVersion)) \(pipeline/vendor/python/python\.exe\)$") "Unexpected Embedded Python field: $pythonField"

    $weightsField = Get-BuildInfoField $buildInfoText "Model weights"
    Assert-Contains $weightsField "not included" "BUILD-INFO.txt Model weights"
    Assert-Contains $weightsField "Index" "BUILD-INFO.txt Model weights"

    # Run the extracted embedded interpreter against its own pipeline test suite.
    $pythonExe = Join-Path $root "pipeline\vendor\python\python.exe"
    $runTests = Join-Path $root "pipeline\run_tests.py"
    $oldPythonPath = $env:PYTHONPATH
    $oldPythonHome = $env:PYTHONHOME
    Remove-Item Env:PYTHONPATH -ErrorAction SilentlyContinue
    Remove-Item Env:PYTHONHOME -ErrorAction SilentlyContinue
    try {
        Write-Host "    Running extracted embedded interpreter pipeline tests ..."
        $previousErrorAction = $ErrorActionPreference
        $ErrorActionPreference = "Continue"
        try {
            $versionOutput = & $pythonExe -c "import sys; print('.'.join(str(v) for v in sys.version_info[:3]))" 2>&1
            $versionCode = $LASTEXITCODE
        } finally {
            $ErrorActionPreference = $previousErrorAction
        }
        Assert-Condition ($versionCode -eq 0) "Extracted embedded Python version probe failed (exit $versionCode)"
        $versionText = (($versionOutput | ForEach-Object { "$_" }) -join "").Trim()
        Assert-Condition ($versionText -eq $expectedPythonVersion) "Extracted embedded Python is $versionText, expected $expectedPythonVersion"

        $previousErrorAction = $ErrorActionPreference
        $ErrorActionPreference = "Continue"
        Push-Location $extractDir
        try {
            $testOutput = & $pythonExe $runTests 2>&1
            $testCode = $LASTEXITCODE
        } finally {
            Pop-Location
            $ErrorActionPreference = $previousErrorAction
        }
        $testText = (($testOutput | ForEach-Object { "$_" }) -join "`n")
        if ($testCode -ne 0) {
            Write-Host $testText
            throw "Extracted embedded interpreter pipeline tests failed (exit $testCode)"
        }
        $resultMatch = [regex]::Match($testText, "(?m)^PIPELINE_RESULT\s+(\{.*\})\s*$")
        Assert-Condition ($resultMatch.Success) "Extracted pipeline test output has no PIPELINE_RESULT line"
        $result = $resultMatch.Groups[1].Value | ConvertFrom-Json
        Assert-Condition ([int]$result.failed -eq 0) "Extracted pipeline tests reported $($result.failed) failure(s)"
        Assert-Condition ([int]$result.passed -gt 0) "Extracted pipeline tests ran no passing tests"
        Assert-Condition ([int]$result.total -ge [int]$result.passed) "Extracted pipeline test totals are inconsistent"
        Write-Host "    pipeline tests: $($result.passed) passed, $($result.failed) failed, $($result.skipped) skipped"
    } finally {
        if ($null -ne $oldPythonPath) { $env:PYTHONPATH = $oldPythonPath } else { Remove-Item Env:PYTHONPATH -ErrorAction SilentlyContinue }
        if ($null -ne $oldPythonHome) { $env:PYTHONHOME = $oldPythonHome } else { Remove-Item Env:PYTHONHOME -ErrorAction SilentlyContinue }
    }

    # Unsafe destinations must still be refused before any mutation.
    Write-Host "    Checking unsafe-destination refusal ..."
    Assert-UnsafeDestinationRefused $repoRoot "repository root"
    Assert-UnsafeDestinationRefused $appDir "app source directory"
    Assert-UnsafeDestinationRefused ([System.IO.Path]::GetPathRoot($repoRoot)) "drive root"

    Write-Host "    Layout, legal files, exclusions, BUILD-INFO, hashes, and embedded tests verified."
} catch {
    $exitCode = 1
    Write-Host "PORTABLE_VERIFY_FAILED: $($_.Exception.Message)"
} finally {
    if (-not $KeepWorkDir -and -not [string]::IsNullOrWhiteSpace($workRoot) -and (Test-Path -LiteralPath $workRoot)) {
        try {
            Remove-Item -LiteralPath $workRoot -Recurse -Force -ErrorAction Stop
        } catch {
            Write-Host "WARNING: could not remove verification work directory: $workRoot ($($_.Exception.Message))"
        }
    }
}

if ($exitCode -eq 0) {
    Write-Host "PORTABLE_VERIFY_OK"
}
exit $exitCode
