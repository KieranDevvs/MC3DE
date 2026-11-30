<#
.SYNOPSIS
  Saves a screenshot of a running process's main window (works even if it is behind other windows).

.EXAMPLE
  ./tools/capture-window.ps1 -Process MC3DE.Viewer -Out scratch/viewer.png
#>
param(
    [Parameter(Mandatory)][string]$Process,
    [Parameter(Mandatory)][string]$Out
)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
if (-not ('MC3DECapture' -as [type])) {
    Add-Type @'
using System; using System.Runtime.InteropServices;
public static class MC3DECapture {
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr h, IntPtr dc, uint f);
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  public struct RECT { public int L, T, R, B; }
}
'@
}
[MC3DECapture]::SetProcessDPIAware() | Out-Null
$p = Get-Process $Process | Where-Object MainWindowHandle -ne 0 | Select-Object -First 1
if (-not $p) { throw "No window found for process '$Process'." }
$r = New-Object MC3DECapture+RECT
[MC3DECapture]::GetWindowRect($p.MainWindowHandle, [ref]$r) | Out-Null
$bmp = New-Object System.Drawing.Bitmap ($r.R - $r.L), ($r.B - $r.T)
$g = [System.Drawing.Graphics]::FromImage($bmp)
$dc = $g.GetHdc()
[MC3DECapture]::PrintWindow($p.MainWindowHandle, $dc, 2) | Out-Null  # 2 = PW_RENDERFULLCONTENT
$g.ReleaseHdc($dc)
$full = [IO.Path]::GetFullPath($Out)
$bmp.Save($full)
Write-Output "$($bmp.Width)x$($bmp.Height) -> $full"
