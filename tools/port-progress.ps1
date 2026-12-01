<#
.SYNOPSIS
  Summarises docs/port-checklist.md: done / total items per section and overall.

.EXAMPLE
  ./tools/port-progress.ps1
  ./tools/port-progress.ps1 -Remaining   # also list the open items
#>
param([switch]$Remaining)
$ErrorActionPreference = 'Stop'
$file = Join-Path $PSScriptRoot '../docs/port-checklist.md'
$rows = [System.Collections.Generic.List[object]]::new()
$section = $null
$open = [System.Collections.Generic.List[string]]::new()
foreach ($line in Get-Content $file) {
    if ($line -match '^## (.+)$') {
        $section = [pscustomobject]@{ Section = $Matches[1]; Done = 0; Total = 0 }
        $rows.Add($section)
    }
    elseif ($section -and $line -match '^\s*- \[( |x)\] (\S+)') {
        $section.Total++
        if ($Matches[1] -eq 'x') { $section.Done++ } else { $open.Add("$($line.Trim().Substring(6))") }
    }
}
$rows | Where-Object Total -gt 0 | ForEach-Object {
    [pscustomobject]@{ Section = $_.Section; Done = $_.Done; Total = $_.Total; Percent = [int][math]::Round(100 * $_.Done / $_.Total) }
} | Format-Table -AutoSize
$done = ($rows | Measure-Object Done -Sum).Sum
$total = ($rows | Measure-Object Total -Sum).Sum
"Overall: $done / $total items ({0}%)" -f [int][math]::Round(100 * $done / [math]::Max(1, $total))
if ($Remaining) { ''; 'Open items:'; $open | ForEach-Object { "  $_" } }
