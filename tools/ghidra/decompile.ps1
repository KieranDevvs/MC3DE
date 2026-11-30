<#
.SYNOPSIS
  Decompiles functions by address into ghidra/out/<name>.c (git-ignored: it is the game's code).

.EXAMPLE
  ./tools/ghidra/decompile.ps1 -Name ppf -Addresses 0x42cfe0 -Depth 1
#>
param(
    [Parameter(Mandatory)][string]$Name,
    [Parameter(Mandatory)][string[]]$Addresses,
    [int]$Depth = 0
)
$ErrorActionPreference = 'Stop'
$repo = Resolve-Path "$PSScriptRoot/../.."
$outDir = Join-Path $repo 'ghidra/out'
New-Item -ItemType Directory -Force $outDir | Out-Null
$log = Join-Path $outDir "$Name.log"

& "$PSScriptRoot/run-headless.ps1" -Script DecompileAt.java -ScriptArgs (@('depth', "$Depth") + $Addresses) *> $log
if (Select-String -Path $log -Pattern 'SCRIPT ERROR' -Quiet) { throw "Ghidra script failed; see $log" }
# Multi-line println output only prefixes the first line; keep everything after the first marker.
$raw = Get-Content $log -Raw
$start = $raw.IndexOf('==== FUNCTION')
$body = if ($start -ge 0) { $raw.Substring($start) } else { '' }
$body = $body -replace '(?m)^INFO  DecompileAt.java> ', '' -replace '(?m) \(GhidraScript\)\s*$', '' -replace '(?ms)^INFO  (ANALYZING|REPORT|Packed|Applied|DVP).*$', ''
Set-Content -Path (Join-Path $outDir "$Name.c") -Value $body
Write-Output "$((Select-String -Path (Join-Path $outDir "$Name.c") -Pattern '^==== FUNCTION').Count) functions -> ghidra/out/$Name.c"
