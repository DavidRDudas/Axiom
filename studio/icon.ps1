# Draw the Studio mark at application, taskbar and Explorer icon resolutions.
param([Parameter(Mandatory=$true)][string]$Path)
$ErrorActionPreference='Stop'
Add-Type -AssemblyName System.Drawing
$levels=16,24,32,48,64,128,256
$stream=[IO.File]::Open($Path,[IO.FileMode]::CreateNew)
$writer=[IO.BinaryWriter]::new($stream)
try {
    $writer.Write([uint16]0)
    $writer.Write([uint16]1)
    $writer.Write([uint16]$levels.Count)
    $offset=6+16*$levels.Count
    $images=foreach($n in $levels) {
        $bmp=[Drawing.Bitmap]::new($n,$n)
        $g=[Drawing.Graphics]::FromImage($bmp)
        $png=[IO.MemoryStream]::new()
        try {
            $g.SmoothingMode='AntiAlias'
            $g.ScaleTransform(($n/48),($n/48))
            $g.Clear([Drawing.ColorTranslator]::FromHtml('#142236'))
            foreach($shape in @(
                @{color='#65E3D4';points=@(5,39,21,8,27,8,11,39)},
                @{color='#33BADC';points=@(25,18,29,10,43,39,35,39)},
                @{color='#B4FBED';points=@(16,39,23,26,28,35,22,35,20,39)}
            )){
                $brush=[Drawing.SolidBrush]::new([Drawing.ColorTranslator]::FromHtml($shape.color))
                $vertices=for($i=0;$i -lt $shape.points.Length;$i+=2){
                    [Drawing.PointF]::new($shape.points[$i],$shape.points[$i+1])
                }
                $g.FillPolygon($brush,[Drawing.PointF[]]$vertices)
                $brush.Dispose()
            }
            $bmp.Save($png,[Drawing.Imaging.ImageFormat]::Png)
            $writer.Write([byte]($n%256));$writer.Write([byte]($n%256))
            $writer.Write([uint16]0); $writer.Write([uint16]1); $writer.Write([uint16]32)
            $writer.Write([int]$png.Length); $writer.Write([int]$offset)
            $offset+=$png.Length
            ,$png.ToArray()
        }finally{$png.Dispose();$g.Dispose();$bmp.Dispose()}
    }
    foreach($bytes in $images){$writer.Write([byte[]]$bytes)}
}finally{$writer.Dispose();$stream.Dispose()}
