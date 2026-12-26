# Draws the logo, an F of three slanted rows, and writes the icon of the program
# and the pictures for the notification area. The files are in the repository;
# this is only needed to change them.
$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.Drawing

$crates = (Resolve-Path "$PSScriptRoot\..\rust\crates").Path
$plate = 0x1C
$edge = 0x3A
$white = 0xF2
$black = 0x14

# For each size, in pixels: where the first row begins, how high a row is, and the
# space between two. Whole numbers, so that small pictures stay sharp.
$program = [ordered]@{
    "16" = 3, 3, 1; "20" = 4, 3, 1; "24" = 5, 4, 1; "32" = 7, 5, 1
    "40" = 9, 6, 2; "48" = 11, 7, 2; "64" = 14, 10, 3; "256" = 58, 40, 10
}
$tray = [ordered]@{ "16" = 1, 4, 1; "20" = 1, 5, 1; "24" = 2, 6, 1; "32" = 2, 8, 2 }

function New-Brush([int]$Grey) {
    New-Object Drawing.SolidBrush ([Drawing.Color]::FromArgb($Grey, $Grey, $Grey))
}

function Add-Letter($Graphics, [int]$Grey, [int]$Size, [int[]]$Rows) {
    $top, $height, $space = $Rows
    $all = 3 * $height + 2 * $space
    $slant = 0.24
    $lengths = (0.86 * $all), (0.6 * $all), (0.29 * $all)
    $left = ($Size - $lengths[0] - $slant * $all) / 2

    for ($row = 0; $row -lt 3; $row++) {
        $y = $top + $row * ($height + $space)
        $upper = $left + $slant * ($top + $all - $y)
        $lower = $upper - $slant * $height
        $corners = @(
            (New-Object Drawing.PointF $upper, $y),
            (New-Object Drawing.PointF ($upper + $lengths[$row]), $y),
            (New-Object Drawing.PointF ($lower + $lengths[$row]), ($y + $height)),
            (New-Object Drawing.PointF $lower, ($y + $height))
        )
        $Graphics.FillPolygon((New-Brush $Grey), [Drawing.PointF[]]$corners)
    }
}

function Add-Plate($Graphics, [int]$Grey, [float]$Inset, [int]$Size, [float]$Round) {
    $path = New-Object Drawing.Drawing2D.GraphicsPath
    $far = $Size - $Inset - $Round
    $path.AddArc($Inset, $Inset, $Round, $Round, 180, 90)
    $path.AddArc($far, $Inset, $Round, $Round, 270, 90)
    $path.AddArc($far, $far, $Round, $Round, 0, 90)
    $path.AddArc($Inset, $far, $Round, $Round, 90, 90)
    $path.CloseFigure()
    $Graphics.FillPath((New-Brush $Grey), $path)
}

# A picture as the bytes of a PNG file.
function Get-Picture([int]$Size, [int[]]$Rows, [int]$Grey, [switch]$OnPlate) {
    $bitmap = New-Object Drawing.Bitmap $Size, $Size, ([Drawing.Imaging.PixelFormat]::Format32bppArgb)
    $graphics = [Drawing.Graphics]::FromImage($bitmap)
    $graphics.SmoothingMode = "AntiAlias"
    $graphics.PixelOffsetMode = "HighQuality"

    if ($OnPlate) {
        $line = [Math]::Max(1, [Math]::Round($Size / 43))
        $round = 0.4375 * $Size
        Add-Plate $graphics $edge 0 $Size $round
        Add-Plate $graphics $plate $line $Size ($round - 2 * $line)
    }

    Add-Letter $graphics $Grey $Size $Rows
    $graphics.Dispose()
    $stream = New-Object IO.MemoryStream
    $bitmap.Save($stream, [Drawing.Imaging.ImageFormat]::Png)
    $bitmap.Dispose()
    , $stream.ToArray()
}

# An icon file is a header, a directory with an entry for each picture, and the
# pictures themselves.
$pictures = foreach ($size in $program.Keys) {
    [pscustomobject]@{ Size = [int]$size; Bytes = Get-Picture $size $program[$size] $white -OnPlate }
}
$file = New-Object IO.MemoryStream
$writer = New-Object IO.BinaryWriter $file
foreach ($number in 0, 1, $pictures.Count) { $writer.Write([uint16]$number) }
$at = 6 + 16 * $pictures.Count

foreach ($picture in $pictures) {
    # A zero stands for 256.
    $side = [byte]($picture.Size % 256)
    foreach ($number in $side, $side, 0, 0) { $writer.Write([byte]$number) }
    foreach ($number in 1, 32) { $writer.Write([uint16]$number) }
    foreach ($number in $picture.Bytes.Length, $at) { $writer.Write([uint32]$number) }
    $at += $picture.Bytes.Length
}

foreach ($picture in $pictures) { $writer.Write([byte[]]$picture.Bytes) }
[IO.File]::WriteAllBytes("$crates\findr\findr.ico", $file.ToArray())

foreach ($size in $tray.Keys) {
    [IO.File]::WriteAllBytes("$crates\findr-launcher\tray\tray-on-light-$size.png", (Get-Picture $size $tray[$size] $black))
    [IO.File]::WriteAllBytes("$crates\findr-launcher\tray\tray-on-dark-$size.png", (Get-Picture $size $tray[$size] $white))
}

Write-Host "findr.ico: $($file.Length) bytes, sizes $($program.Keys -join ', ')"
