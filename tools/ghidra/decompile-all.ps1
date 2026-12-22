<#
.SYNOPSIS
  Decompiles every function of the executable in one pass into ghidra/out/all (git-ignored: it is the game's code),
  with the call graph and references. Takes about a minute. tools/function_coverage.py reads the result.
#>
$ErrorActionPreference = 'Stop'
$repo = Resolve-Path "$PSScriptRoot/../.."
# Ghidra refuses such a project path, and its batch file then waits for a key.
if ("$repo" -match '[\\/]\.') { throw "Ghidra cannot open a project below a folder whose name starts with a dot: $repo" }
$out = Join-Path $repo 'ghidra/out/all'
New-Item -ItemType Directory -Force $out | Out-Null
$log = Join-Path $repo 'ghidra/out/all.log'
# The code is in two regions with read-only data between them.
& "$PSScriptRoot/run-headless.ps1" -Script DecompileAll.java -ScriptArgs $out, 0x1A0000, 0x5E9610, 0x621858, 0x622BB0 *> $log
if (Select-String -Path $log -Pattern 'SCRIPT ERROR|DecompileAll.java:\d+: error' -Quiet) { throw "Ghidra script failed; see $log" }
Select-String -Path $log -Pattern 'DecompileAll: (\d+ functions|finished)' | ForEach-Object { $_.Line -replace '^.*DecompileAll: ', '' -replace ' \(GhidraScript\)\s*$', '' }
