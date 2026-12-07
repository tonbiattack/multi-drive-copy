# Generates the MSIX tile assets (PNG) for the DriveFlow package.
# The images are intentionally simple: a teal/blue gradient with the app mark.
param(
    [string]$OutDir = (Join-Path $PSScriptRoot 'assets')
)

Add-Type -AssemblyName System.Drawing
New-Item -ItemType Directory -Force -Path $OutDir | Out-Null

function New-Gradient {
    param([System.Drawing.Graphics]$Graphics, [int]$Width, [int]$Height)
    $rect = New-Object System.Drawing.Rectangle 0, 0, $Width, $Height
    $from = [System.Drawing.Color]::FromArgb(255, 18, 126, 214)
    $to = [System.Drawing.Color]::FromArgb(255, 0, 168, 168)
    $brush = New-Object System.Drawing.Drawing2D.LinearGradientBrush $rect, $from, $to, 45.0
    $Graphics.FillRectangle($brush, $rect)
    $brush.Dispose()
}

function New-RoundedPath {
    param([int]$Width, [int]$Height, [int]$Radius)
    $path = New-Object System.Drawing.Drawing2D.GraphicsPath
    $d = $Radius * 2
    $path.AddArc(0, 0, $d, $d, 180, 90)
    $path.AddArc($Width - $d, 0, $d, $d, 270, 90)
    $path.AddArc($Width - $d, $Height - $d, $d, $d, 0, 90)
    $path.AddArc(0, $Height - $d, $d, $d, 90, 90)
    $path.CloseFigure()
    return $path
}

function New-Tile {
    param(
        [int]$Width,
        [int]$Height,
        [string]$Name,
        [string]$Text,
        [single]$FontSize
    )
    $bitmap = New-Object System.Drawing.Bitmap $Width, $Height
    $graphics = [System.Drawing.Graphics]::FromImage($bitmap)
    $graphics.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::AntiAlias
    $graphics.TextRenderingHint = [System.Drawing.Text.TextRenderingHint]::AntiAliasGridFit
    New-Gradient -Graphics $graphics -Width $Width -Height $Height

    # A soft white card behind the mark keeps small tiles legible.
    $pad = [int]([Math]::Min($Width, $Height) * 0.12)
    $cardWidth = $Width - ($pad * 2)
    $cardHeight = $Height - ($pad * 2)
    $path = New-RoundedPath -Width $cardWidth -Height $cardHeight -Radius ([int]([Math]::Min($cardWidth, $cardHeight) * 0.22))
    $state = $graphics.Save()
    $graphics.TranslateTransform($pad, $pad)
    $white = New-Object System.Drawing.SolidBrush ([System.Drawing.Color]::FromArgb(36, 255, 255, 255))
    $graphics.FillPath($white, $path)
    $graphics.Restore($state)

    $font = New-Object System.Drawing.Font 'Segoe UI', $FontSize, ([System.Drawing.FontStyle]::Bold), ([System.Drawing.GraphicsUnit]::Pixel)
    $format = New-Object System.Drawing.StringFormat
    $format.Alignment = [System.Drawing.StringAlignment]::Center
    $format.LineAlignment = [System.Drawing.StringAlignment]::Center
    $textBrush = New-Object System.Drawing.SolidBrush ([System.Drawing.Color]::White)
    $bounds = New-Object System.Drawing.RectangleF 0, 0, $Width, $Height
    $graphics.DrawString($Text, $font, $textBrush, $bounds, $format)

    $target = Join-Path $OutDir $Name
    $bitmap.Save($target, [System.Drawing.Imaging.ImageFormat]::Png)
    $graphics.Dispose()
    $bitmap.Dispose()
    Write-Host "wrote $target"
}

New-Tile -Width 50  -Height 50  -Name 'StoreLogo.png'         -Text 'DF'         -FontSize 22
New-Tile -Width 44  -Height 44  -Name 'Square44x44Logo.png'   -Text 'DF'         -FontSize 18
New-Tile -Width 150 -Height 150 -Name 'Square150x150Logo.png' -Text 'DF'         -FontSize 58
New-Tile -Width 310 -Height 310 -Name 'Square310x310Logo.png' -Text 'DF'         -FontSize 112
New-Tile -Width 310 -Height 150 -Name 'Wide310x150Logo.png'   -Text 'DriveFlow'  -FontSize 34
New-Tile -Width 620 -Height 300 -Name 'SplashScreen.png'      -Text 'DriveFlow'  -FontSize 62
