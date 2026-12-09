# Renders the VYBE source icon (1024x1024 PNG) with GDI+.
# Usage: powershell -ExecutionPolicy Bypass -File scripts/make-icon.ps1
# Then:  npx tauri icon app-icon.png
Add-Type -AssemblyName System.Drawing
$size = 1024
$out = Join-Path (Split-Path $PSScriptRoot -Parent) "app-icon.png"
$bmp = New-Object System.Drawing.Bitmap $size, $size
$g = [System.Drawing.Graphics]::FromImage($bmp)
$g.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::AntiAlias
$g.Clear([System.Drawing.Color]::Transparent)

function RoundRect([float]$x, [float]$y, [float]$w, [float]$h, [float]$r) {
  $p = New-Object System.Drawing.Drawing2D.GraphicsPath
  $p.AddArc($x, $y, 2 * $r, 2 * $r, 180, 90)
  $p.AddArc($x + $w - 2 * $r, $y, 2 * $r, 2 * $r, 270, 90)
  $p.AddArc($x + $w - 2 * $r, $y + $h - 2 * $r, 2 * $r, 2 * $r, 0, 90)
  $p.AddArc($x, $y + $h - 2 * $r, 2 * $r, 2 * $r, 90, 90)
  $p.CloseFigure()
  return $p
}

# Background tile: graphite with a violet glow.
$tile = RoundRect 48 48 928 928 210
$bg = New-Object System.Drawing.Drawing2D.LinearGradientBrush (New-Object System.Drawing.Point 0, 0), (New-Object System.Drawing.Point 1024, 1024), ([System.Drawing.Color]::FromArgb(255, 26, 22, 38)), ([System.Drawing.Color]::FromArgb(255, 10, 10, 14))
$g.FillPath($bg, $tile)
$glowPath = New-Object System.Drawing.Drawing2D.GraphicsPath
$glowPath.AddEllipse(120, 40, 800, 700)
$glow = New-Object System.Drawing.Drawing2D.PathGradientBrush $glowPath
$glow.CenterColor = [System.Drawing.Color]::FromArgb(120, 139, 92, 246)
$glow.SurroundColors = @([System.Drawing.Color]::FromArgb(0, 139, 92, 246))
$g.SetClip($tile)
$g.FillPath($glow, $glowPath)
$g.ResetClip()
$edge = New-Object System.Drawing.Pen ([System.Drawing.Color]::FromArgb(40, 255, 255, 255)), 6
$g.DrawPath($edge, $tile)

# The "V" mark: two rounded strokes with a violet gradient.
$vb = New-Object System.Drawing.Drawing2D.LinearGradientBrush (New-Object System.Drawing.Point 250, 260), (New-Object System.Drawing.Point 780, 780), ([System.Drawing.Color]::FromArgb(255, 196, 172, 255)), ([System.Drawing.Color]::FromArgb(255, 124, 72, 240))
$pen = New-Object System.Drawing.Pen $vb, 150
$pen.StartCap = [System.Drawing.Drawing2D.LineCap]::Round
$pen.EndCap = [System.Drawing.Drawing2D.LineCap]::Round
$pen.LineJoin = [System.Drawing.Drawing2D.LineJoin]::Round
$pts = @(
  (New-Object System.Drawing.PointF 300, 320),
  (New-Object System.Drawing.PointF 512, 740),
  (New-Object System.Drawing.PointF 724, 320)
)
$g.DrawLines($pen, $pts)

# Sound-wave accent dot.
$dot = New-Object System.Drawing.SolidBrush ([System.Drawing.Color]::FromArgb(255, 255, 255, 255))
$g.FillEllipse($dot, 474, 236, 76, 76)

$g.Dispose()
$bmp.Save($out, [System.Drawing.Imaging.ImageFormat]::Png)
$bmp.Dispose()
Write-Output "wrote $out"
