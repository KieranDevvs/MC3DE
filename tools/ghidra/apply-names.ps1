<#
.SYNOPSIS
  Applies docs/engine/symbols.csv to the local Ghidra project (names + plate comments), saving the analysis.
#>
$ErrorActionPreference = 'Stop'
$repo = Resolve-Path "$PSScriptRoot/../.."
$log = Join-Path $repo 'ghidra/out/apply-names.log'
New-Item -ItemType Directory -Force (Split-Path $log) | Out-Null
& "$PSScriptRoot/run-headless.ps1" -Write -Script ApplyNames.java -ScriptArgs (Join-Path $repo 'docs/engine/symbols.csv') *> $log
if (Select-String -Path $log -Pattern 'SCRIPT ERROR' -Quiet) { throw "Ghidra script failed; see $log" }
Select-String -Path $log -Pattern 'ApplyNames:' | ForEach-Object { $_.Line -replace '^.*ApplyNames: ', '' }
