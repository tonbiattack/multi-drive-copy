# Generates the DriveFlow icon and the MSIX tile assets (PNG + ICO).
# The mark is a white folder flowing into three arrows, on a blue gradient.
param(
    [string]$OutDir = (Join-Path $PSScriptRoot 'assets'),
    [string]$RepoRoot = (Split-Path $PSScriptRoot -Parent)
)

Add-Type -AssemblyName System.Drawing
New-Item -ItemType Directory -Force -Path $OutDir | Out-Null

$TopColor = [System.Drawing.Color]::FromArgb(255, 76, 141, 255)
$BottomColor = [System.Drawing.Color]::FromArgb(255, 27, 58, 143)
$Ink = [System.Drawing.Color]::FromArgb(248, 255, 255, 255)

function New-RoundedPath {
    param([float]$X, [float]$Y, [float]$W, [float]$H, [float]$R)
    $path = [System.Drawing.Drawing2D.GraphicsPath]::new()
    $d = [Math]::Min($R * 2, [Math]::Min($W, $H))
    $path.AddArc($X, $Y, $d, $d, 180, 90)
    $path.AddArc($X + $W - $d, $Y, $d, $d, 270, 90)
    $path.AddArc($X + $W - $d, $Y + $H - $d, $d, $d, 0, 90)
    $path.AddArc($X, $Y + $H - $d, $d, $d, 90, 90)
    $path.CloseFigure()
    return $path
}

function Fill-Round {
    param($G, $Brush, [float]$X, [float]$Y, [float]$W, [float]$H, [float]$R)
    $path = New-RoundedPath $X $Y $W $H $R
    $G.FillPath($Brush, $path)
    $path.Dispose()
}

function Draw-Glyph {
    param($G, [float]$ScaleX, [float]$OffsetX, [float]$OffsetY)
    # Design space is 1024x1024; ScaleX maps it into the target canvas.
    $s = $ScaleX
    $ink = [System.Drawing.SolidBrush]::new($Ink)
    # Folder tab then body (same colour, so they read as one shape).
    Fill-Round $G $ink (150 * $s + $OffsetX) (286 * $s + $OffsetY) (230 * $s) (120 * $s) (30 * $s)
    Fill-Round $G $ink (150 * $s + $OffsetX) (350 * $s + $OffsetY) (500 * $s) (330 * $s) (46 * $s)
    # Three arrows flowing out of the folder.
    for ($i = 0; $i -lt 3; $i++) {
        $yc = (420 + $i * 120) * $s + $OffsetY
        Fill-Round $G $ink (694 * $s + $OffsetX) ($yc - 23 * $s) (120 * $s) (46 * $s) (23 * $s)
        $head = [System.Drawing.Drawing2D.GraphicsPath]::new()
        $head.AddPolygon([System.Drawing.PointF[]]@(
            [System.Drawing.PointF]::new(800 * $s + $OffsetX, $yc - 62 * $s),
            [System.Drawing.PointF]::new(800 * $s + $OffsetX, $yc + 62 * $s),
            [System.Drawing.PointF]::new(906 * $s + $OffsetX, $yc)
        ))
        $G.FillPath($ink, $head)
        $head.Dispose()
    }
    $ink.Dispose()
}

function New-IconCanvas {
    param([int]$Size)
    $bmp = [System.Drawing.Bitmap]::new($Size, $Size, [System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::AntiAlias
    $g.PixelOffsetMode = [System.Drawing.Drawing2D.PixelOffsetMode]::HighQuality
    $g.Clear([System.Drawing.Color]::Transparent)
    $rect = [System.Drawing.Rectangle]::new(0, 0, $Size, $Size)
    $gradient = [System.Drawing.Drawing2D.LinearGradientBrush]::new(
        $rect, $TopColor, $BottomColor, [System.Drawing.Drawing2D.LinearGradientMode]::ForwardDiagonal)
    $bg = New-RoundedPath 0 0 $Size $Size ([float]($Size * 0.22))
    $g.FillPath($gradient, $bg)
    $bg.Dispose()
    $gradient.Dispose()
    Draw-Glyph $g ([float]($Size / 1024.0)) 0 0
    return @{ Bitmap = $bmp; Graphics = $g }
}

function Save-Resized {
    param($Master, [int]$Size, [string]$Path)
    $target = [System.Drawing.Bitmap]::new($Size, $Size, [System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
    $g = [System.Drawing.Graphics]::FromImage($target)
    $g.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
    $g.PixelOffsetMode = [System.Drawing.Drawing2D.PixelOffsetMode]::HighQuality
    $g.CompositingQuality = [System.Drawing.Drawing2D.CompositingQuality]::HighQuality
    $g.DrawImage($Master, 0, 0, $Size, $Size)
    $g.Dispose()
    $target.Save($Path, [System.Drawing.Imaging.ImageFormat]::Png)
    $target.Dispose()
}

function New-WideCanvas {
    param([int]$Width, [int]$Height, [switch]$Splash)
    $bmp = [System.Drawing.Bitmap]::new($Width, $Height, [System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::AntiAlias
    $g.TextRenderingHint = [System.Drawing.Text.TextRenderingHint]::ClearTypeGridFit
    $rect = [System.Drawing.Rectangle]::new(0, 0, $Width, $Height)
    $gradient = [System.Drawing.Drawing2D.LinearGradientBrush]::new($rect, $TopColor, $BottomColor, 25.0)
    $g.FillRectangle($gradient, $rect)
    $gradient.Dispose()
    $logo = New-IconCanvas 1024
    $logoSize = if ($Splash) { 168 } else { 104 }
    $logoY = [int](($Height - $logoSize) / 2)
    $logoX = if ($Splash) { 72 } else { 20 }
    $g.DrawImage($logo.Bitmap, $logoX, $logoY, $logoSize, $logoSize)
    $logo.Graphics.Dispose()
    $logo.Bitmap.Dispose()

    $white = [System.Drawing.Brushes]::White
    $titleSize = if ($Splash) { 46 } else { 27 }
    $titleFont = [System.Drawing.Font]::new('Segoe UI', $titleSize, [System.Drawing.FontStyle]::Bold, [System.Drawing.GraphicsUnit]::Pixel)
    $textX = $logoX + $logoSize + $(if ($Splash) { 34 } else { 22 })
    $titleY = if ($Splash) { 92 } else { 44 }
    $g.DrawString('DriveFlow', $titleFont, $white, [float]$textX, [float]$titleY)
    $titleFont.Dispose()
    if ($Splash) {
        $subFont = [System.Drawing.Font]::new('Yu Gothic UI', 20, [System.Drawing.FontStyle]::Regular, [System.Drawing.GraphicsUnit]::Pixel)
        $subBrush = [System.Drawing.SolidBrush]::new([System.Drawing.Color]::FromArgb(214, 255, 255, 255))
        $g.DrawString('複数ドライブへ一括コピー', $subFont, $subBrush, [float]$textX, [float]($titleY + 62))
        $subBrush.Dispose()
        $subFont.Dispose()
    }
    $g.Dispose()
    return $bmp
}

function Write-Ico {
    param([string[]]$PngPaths, [string]$Path)
    $blobs = @()
    foreach ($p in $PngPaths) { $blobs += , ([System.IO.File]::ReadAllBytes($p)) }
    $sizes = @(16, 24, 32, 48, 64, 128, 256)
    $stream = [System.IO.File]::Create($Path)
    $writer = [System.IO.BinaryWriter]::new($stream)
    $writer.Write([UInt16]0)   # reserved
    $writer.Write([UInt16]1)   # icon
    $writer.Write([UInt16]$blobs.Count)
    $offset = 6 + 16 * $blobs.Count
    for ($i = 0; $i -lt $blobs.Count; $i++) {
        $size = $sizes[$i]
        $writer.Write([byte]$(if ($size -ge 256) { 0 } else { $size }))
        $writer.Write([byte]$(if ($size -ge 256) { 0 } else { $size }))
        $writer.Write([byte]0)   # palette
        $writer.Write([byte]0)   # reserved
        $writer.Write([UInt16]1) # planes
        $writer.Write([UInt16]32)
        $writer.Write([UInt32]$blobs[$i].Length)
        $writer.Write([UInt32]$offset)
        $offset += $blobs[$i].Length
    }
    foreach ($blob in $blobs) { $writer.Write($blob) }
    $writer.Dispose()
    $stream.Dispose()
}

# --- master square icon -------------------------------------------------
$master = New-IconCanvas 1024
$iconDir = Join-Path $RepoRoot 'assets'
New-Item -ItemType Directory -Force -Path $iconDir | Out-Null
$master.Bitmap.Save((Join-Path $iconDir 'icon-1024.png'), [System.Drawing.Imaging.ImageFormat]::Png)

$icoSizes = @(16, 24, 32, 48, 64, 128, 256)
$icoTemps = @()
foreach ($size in $icoSizes) {
    $tmp = Join-Path $env:TEMP "driveflow-ico-$size.png"
    Save-Resized $master.Bitmap $size $tmp
    $icoTemps += $tmp
}
Write-Ico $icoTemps (Join-Path $iconDir 'icon.ico')
foreach ($tmp in $icoTemps) { Remove-Item $tmp -Force }
Save-Resized $master.Bitmap 64 (Join-Path $iconDir 'icon-64.png')
Save-Resized $master.Bitmap 256 (Join-Path $iconDir 'icon-256.png')

# --- MSIX tiles ---------------------------------------------------------
Save-Resized $master.Bitmap 44 (Join-Path $OutDir 'Square44x44Logo.png')
Save-Resized $master.Bitmap 150 (Join-Path $OutDir 'Square150x150Logo.png')
Save-Resized $master.Bitmap 310 (Join-Path $OutDir 'Square310x310Logo.png')
Save-Resized $master.Bitmap 50 (Join-Path $OutDir 'StoreLogo.png')
$wide = New-WideCanvas 310 150
$wide.Save((Join-Path $OutDir 'Wide310x150Logo.png'), [System.Drawing.Imaging.ImageFormat]::Png)
$wide.Dispose()
$splash = New-WideCanvas 620 300 -Splash
$splash.Save((Join-Path $OutDir 'SplashScreen.png'), [System.Drawing.Imaging.ImageFormat]::Png)
$splash.Dispose()

$master.Graphics.Dispose()
$master.Bitmap.Dispose()
Write-Host "assets written to $OutDir and $iconDir"
