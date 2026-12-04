# Draws the icon and writes the two files the window is built from:
#   treeline.res  the icon sizes Windows shows for the program file
#   treeline.png  the icon of the running window
# Run after changing the drawing, from any folder:
#   powershell -ExecutionPolicy Bypass -File gui\assets\make-icon.ps1

$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing

function New-RoundedPath([float]$x, [float]$y, [float]$w, [float]$h, [float]$r) {
    $path = New-Object System.Drawing.Drawing2D.GraphicsPath
    $d = 2 * $r
    $path.AddArc($x, $y, $d, $d, 180, 90)
    $path.AddArc($x + $w - $d, $y, $d, $d, 270, 90)
    $path.AddArc($x + $w - $d, $y + $h - $d, $d, $d, 0, 90)
    $path.AddArc($x, $y + $h - $d, $d, $d, 90, 90)
    $path.CloseFigure()
    $path
}

function Add-Box($graphics, [string]$color, [float]$x, [float]$y, [float]$w, [float]$h, [float]$r) {
    $brush = New-Object System.Drawing.SolidBrush ([System.Drawing.ColorTranslator]::FromHtml($color))
    if ($r -gt 0) {
        $path = New-RoundedPath $x $y $w $h $r
        $graphics.FillPath($brush, $path)
        $path.Dispose()
    } else {
        $graphics.FillRectangle($brush, $x, $y, $w, $h)
    }
    $brush.Dispose()
}

function Round-Half([double]$value) { [int][Math]::Floor($value + 0.5) }

# One pine made of three size bars, laid out on a 256 unit square. Below full size
# the bars are moved onto whole pixels so they stay sharp.
function New-IconPng([int]$size) {
    $bitmap = New-Object System.Drawing.Bitmap($size, $size, [System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
    $graphics = [System.Drawing.Graphics]::FromImage($bitmap)
    $graphics.SmoothingMode = 'AntiAlias'
    $graphics.PixelOffsetMode = 'HighQuality'
    $scale = $size / 256.0

    Add-Box $graphics '#14392B' (8 * $scale) (8 * $scale) (240 * $scale) (240 * $scale) (56 * $scale)

    $height = Round-Half (36 * $scale)
    $gap = [Math]::Max(1, (Round-Half (16 * $scale)))
    $top = [int][Math]::Floor(($size - 3 * $height - 2 * $gap) / 2)
    foreach ($wide in 68, 116, 164) {
        $width = Round-Half ($wide * $scale)
        if (($size - $width) % 2) { $width++ }
        $radius = 0
        if ($height -ge 4) { $radius = $height / 2 }
        Add-Box $graphics '#8FD694' (($size - $width) / 2) $top $width $height $radius
        $top += $height + $gap
    }

    $graphics.Dispose()
    $stream = New-Object System.IO.MemoryStream
    $bitmap.Save($stream, [System.Drawing.Imaging.ImageFormat]::Png)
    $bitmap.Dispose()
    , $stream.ToArray()
}

# One entry of a compiled resource file, with a numeric type and name.
function Write-Resource($writer, [int]$type, [int]$id, [byte[]]$data) {
    $writer.Write([uint32]$data.Length)
    $writer.Write([uint32]32)                          # header size
    $writer.Write([uint16]0xFFFF); $writer.Write([uint16]$type)
    $writer.Write([uint16]0xFFFF); $writer.Write([uint16]$id)
    $writer.Write([uint32]0)                           # data version
    $writer.Write([uint16]0x1030)                      # memory flags
    $writer.Write([uint16]0x0409)                      # language: US English
    $writer.Write([uint32]0)                           # version
    $writer.Write([uint32]0)                           # characteristics
    $writer.Write($data)
    while ($writer.BaseStream.Length % 4) { $writer.Write([byte]0) }
}

$sizes = 16, 20, 24, 32, 40, 48, 64, 256
$images = @{}
foreach ($size in $sizes) { $images[$size] = New-IconPng $size }

$resources = New-Object System.IO.MemoryStream
$writer = New-Object System.IO.BinaryWriter($resources)
# Every resource file starts with an empty entry.
$writer.Write([uint32]0); $writer.Write([uint32]32)
$writer.Write([uint16]0xFFFF); $writer.Write([uint16]0)
$writer.Write([uint16]0xFFFF); $writer.Write([uint16]0)
$writer.Write((New-Object byte[] 16))

$group = New-Object System.IO.MemoryStream
$directory = New-Object System.IO.BinaryWriter($group)
$directory.Write([uint16]0); $directory.Write([uint16]1); $directory.Write([uint16]$sizes.Count)

$id = 0
foreach ($size in $sizes) {
    $id++
    $data = [byte[]]$images[$size]
    Write-Resource $writer 3 $id $data                 # 3: icon image
    $directory.Write([byte]($size % 256))              # width, 0 meaning 256
    $directory.Write([byte]($size % 256))              # height
    $directory.Write([byte]0); $directory.Write([byte]0)
    $directory.Write([uint16]1)                        # planes
    $directory.Write([uint16]32)                       # bits per pixel
    $directory.Write([uint32]$data.Length)
    $directory.Write([uint16]$id)
}
Write-Resource $writer 14 1 $group.ToArray()           # 14: icon group

[System.IO.File]::WriteAllBytes((Join-Path $PSScriptRoot 'treeline.res'), $resources.ToArray())
[System.IO.File]::WriteAllBytes((Join-Path $PSScriptRoot 'treeline.png'), [byte[]]$images[256])
"Wrote treeline.res and treeline.png to $PSScriptRoot"
