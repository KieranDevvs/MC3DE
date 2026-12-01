<#
.SYNOPSIS
  Runs Ghidra headless against the game executable with the PS2 (Emotion Engine) language.

.EXAMPLE
  # First run: import and auto-analyse (slow, once)
  ./tools/ghidra/run-headless.ps1 -Import
  # Later runs: run a script against the existing analysis
  ./tools/ghidra/run-headless.ps1 -Script DecompileRefs.java -ScriptArgs 0x619F88,64
#>
param(
    [switch]$Import,
    [switch]$Write,          # save script changes (e.g. names) instead of opening read-only
    [string]$Script,
    [string[]]$ScriptArgs = @(),
    [string]$GhidraDir = $env:GHIDRA_INSTALL_DIR
)
$ErrorActionPreference = 'Stop'
$repo    = Resolve-Path "$PSScriptRoot/../.."
$project = Join-Path $repo 'ghidra'
$elf     = Join-Path $repo 'game/SLES_537.17'
$scripts = Join-Path $PSScriptRoot 'scripts'
if (-not $GhidraDir) { $GhidraDir = [Environment]::GetEnvironmentVariable('GHIDRA_INSTALL_DIR', 'User') }
if (-not $GhidraDir) { throw 'Set GHIDRA_INSTALL_DIR to your Ghidra install.' }
New-Item -ItemType Directory -Force $project | Out-Null

$cmd = @("$GhidraDir/support/analyzeHeadless.bat", $project, 'MC3')
if ($Import) {
    $cmd += @('-import', $elf, '-processor', 'r5900:LE:32:default', '-overwrite')
} else {
    $cmd += @('-process', 'SLES_537.17', '-noanalysis')
    if (-not $Write) { $cmd += '-readOnly' }
}
if ($Script) { $cmd += @('-scriptPath', $scripts, '-postScript', $Script) + $ScriptArgs }

& $cmd[0] $cmd[1..($cmd.Length - 1)]
