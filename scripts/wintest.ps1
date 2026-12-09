# VYBE Windows integration test helper (no app changes needed).
#   wintest.ps1 list                      -> VYBE top-level windows + styles
#   wintest.ps1 shot <title> <out.png>    -> capture a window (PrintWindow)
#   wintest.ps1 keys ctrl+alt+o           -> send a synthetic global hotkey
#   wintest.ps1 foreground                -> title of the foreground window
#   wintest.ps1 click <title> <x> <y>     -> left click at window-relative pixel
param([string]$cmd = "list", [string]$a1, [string]$a2, [string]$a3)

Add-Type -AssemblyName System.Drawing
Add-Type @"
using System;
using System.Text;
using System.Runtime.InteropServices;
using System.Collections.Generic;
public static class W {
  public delegate bool EnumProc(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] public static extern bool EnumWindows(EnumProc cb, IntPtr l);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] public static extern int GetWindowLong(IntPtr h, int i);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr h, IntPtr hdc, uint f);
  [DllImport("user32.dll")] public static extern void keybd_event(byte vk, byte scan, uint flags, UIntPtr extra);
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern uint MapVirtualKey(uint code, uint type);
  [DllImport("user32.dll")] public static extern void mouse_event(uint f, int x, int y, uint d, UIntPtr e);
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L, T, R, B; }
  public static List<IntPtr> All() { var l = new List<IntPtr>(); EnumWindows((h, p) => { l.Add(h); return true; }, IntPtr.Zero); return l; }
  public static string Title(IntPtr h) { var s = new StringBuilder(512); GetWindowText(h, s, 512); return s.ToString(); }
}
"@

$pids = @(Get-Process -Name VYBE, vybe -ErrorAction SilentlyContinue | ForEach-Object Id)
function VybeWindows {
  foreach ($h in [W]::All()) {
    $p = 0; [void][W]::GetWindowThreadProcessId($h, [ref]$p)
    if ($pids -contains $p) {
      $t = [W]::Title($h)
      if ($t) {
        $r = New-Object W+RECT; [void][W]::GetWindowRect($h, [ref]$r)
        $ex = [W]::GetWindowLong($h, -20)
        [pscustomobject]@{
          Hwnd = $h; Title = $t; Visible = [W]::IsWindowVisible($h)
          Topmost = [bool]($ex -band 0x8); NoActivate = [bool]($ex -band 0x08000000)
          ToolWindow = [bool]($ex -band 0x80); Transparent = [bool]($ex -band 0x20); Layered = [bool]($ex -band 0x80000)
          X = $r.L; Y = $r.T; W = $r.R - $r.L; H = $r.B - $r.T
        }
      }
    }
  }
}
function Find($title) { VybeWindows | Where-Object { $_.Title -eq $title } | Select-Object -First 1 }

switch ($cmd) {
  "list" { VybeWindows | Format-Table -AutoSize | Out-String -Width 220 }
  "foreground" { [W]::Title([W]::GetForegroundWindow()) }
  "shot" {
    $w = Find $a1; if (-not $w) { throw "window '$a1' not found" }
    $bmp = New-Object System.Drawing.Bitmap $w.W, $w.H
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $hdc = $g.GetHdc(); [void][W]::PrintWindow($w.Hwnd, $hdc, 2); $g.ReleaseHdc($hdc); $g.Dispose()
    $bmp.Save($a2, [System.Drawing.Imaging.ImageFormat]::Png); $bmp.Dispose(); "saved $a2"
  }
  "screen" {
    $w = Find $a1; if (-not $w) { throw "window '$a1' not found" }
    $bmp = New-Object System.Drawing.Bitmap $w.W, $w.H
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.CopyFromScreen($w.X, $w.Y, 0, 0, $bmp.Size); $g.Dispose()
    $bmp.Save($a2, [System.Drawing.Imaging.ImageFormat]::Png); $bmp.Dispose(); "saved $a2"
  }
  "keys" {
    $map = @{ ctrl = 0x11; alt = 0x12; shift = 0x10; space = 0x20; left = 0x25; right = 0x27; up = 0x26; down = 0x28; o = 0x4F }
    $ks = $a1.ToLower().Split("+") | ForEach-Object { if ($map.ContainsKey($_)) { [byte]$map[$_] } else { [byte][char]$_.ToUpper() } }
    foreach ($k in $ks) { [W]::keybd_event($k, [byte][W]::MapVirtualKey($k, 0), 0, [UIntPtr]::Zero) }
    Start-Sleep -Milliseconds 60
    [array]::Reverse($ks); foreach ($k in $ks) { [W]::keybd_event($k, [byte][W]::MapVirtualKey($k, 0), 2, [UIntPtr]::Zero) }
    "sent $a1"
  }
  "drag" {
    # drag <title> <dx> <dy>  (grabs the window 30px right of its artwork)
    $w = Find $a1; if (-not $w) { throw "window '$a1' not found" }
    $x = $w.X + [int]($w.W * 0.45); $y = $w.Y + [int]($w.H / 2)
    [void][W]::SetCursorPos($x, $y); Start-Sleep -Milliseconds 80
    [W]::mouse_event(2, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 120
    for ($i = 1; $i -le 20; $i++) { [void][W]::SetCursorPos($x + [int]($a2) * $i / 20, $y + [int]($a3) * $i / 20); Start-Sleep -Milliseconds 15 }
    Start-Sleep -Milliseconds 80; [W]::mouse_event(4, 0, 0, 0, [UIntPtr]::Zero); "dragged"
  }
  "wheel" {
    # wheel <title> <notches>  (positive = scroll down)
    $w = Find $a1; if (-not $w) { throw "window '$a1' not found" }
    [void][W]::SetCursorPos($w.X + [int]($w.W / 2), $w.Y + [int]($w.H / 2)); Start-Sleep -Milliseconds 50
    for ($i = 0; $i -lt [int]$a2; $i++) { [W]::mouse_event(0x0800, 0, 0, [uint32](0x100000000 - 120), [UIntPtr]::Zero); Start-Sleep -Milliseconds 40 }
    "scrolled"
  }
  "click" {
    $w = Find $a1; if (-not $w) { throw "window '$a1' not found" }
    [void][W]::SetCursorPos($w.X + [int]$a2, $w.Y + [int]$a3)
    Start-Sleep -Milliseconds 50
    [W]::mouse_event(2, 0, 0, 0, [UIntPtr]::Zero); [W]::mouse_event(4, 0, 0, 0, [UIntPtr]::Zero)
    "clicked"
  }
}

