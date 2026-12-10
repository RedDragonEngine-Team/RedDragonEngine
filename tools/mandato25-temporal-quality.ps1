[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$CaptureDirectory,
    [Parameter(Mandatory)][string]$DoubleSizeDirectory,
    [Parameter(Mandatory)][string]$Output
)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
# Compare the same camera pose against four native pixel samples. Ignore the HUD,
# whose font metrics and physical height stay fixed when the window changes size.
Add-Type -ReferencedAssemblies System.Drawing -TypeDefinition @'
using System;
using System.Drawing;
public static class RasterComparison {
    public static double[] Measure(string sourcePath, string referencePath, int left, int top, int right, int bottom) {
        using (Bitmap source = new Bitmap(sourcePath))
        using (Bitmap reference = new Bitmap(referencePath)) {
            if (reference.Width != source.Width*2 || reference.Height != source.Height*2)
                throw new ArgumentException("Expected 2x native reference dimensions");
            double absolute = 0, squared = 0;
            for (int y=top; y<bottom; ++y) {
                for (int x=left; x<right; ++x) {
                    Color rgb = source.GetPixel(x,y);
                    Color a = reference.GetPixel(x*2,y*2), b = reference.GetPixel(x*2+1,y*2);
                    Color c = reference.GetPixel(x*2,y*2+1), d = reference.GetPixel(x*2+1,y*2+1);
                    double dr=rgb.R-(a.R+b.R+c.R+d.R)/4.0, dg=rgb.G-(a.G+b.G+c.G+d.G)/4.0, db=rgb.B-(a.B+b.B+c.B+d.B)/4.0;
                    absolute += Math.Abs(dr)+Math.Abs(dg)+Math.Abs(db);
                    squared += dr*dr+dg*dg+db*db;
                }
            }
            double count=(right-left)*(bottom-top)*3.0;
            return new double[]{absolute/count, Math.Sqrt(squared/count)};
        }
    }
}
'@
$fixture = Get-Content -Raw -LiteralPath (Join-Path $CaptureDirectory 'temporal.json') | ConvertFrom-Json
$width, $height = $fixture.size
$samples = foreach ($frame in '07','15','16','23') {
    foreach ($mode in 'native','fxaa','taa') {
        $image = Join-Path $CaptureDirectory "$mode-$frame.png"
        $reference = Join-Path $DoubleSizeDirectory "native-$frame.png"
        $scene = [RasterComparison]::Measure($image,$reference,0,32,$width,$height)
        $facades = [RasterComparison]::Measure($image,$reference,0,32,$width, [int]($height/2))
        [ordered]@{
            frame = [int]$frame
            mode = $mode
            scene_mae = $scene[0]
            scene_rmse = $scene[1]
            upper_scene_mae = $facades[0]
            upper_scene_rmse = $facades[1]
        }
    }
}
[ordered]@{
    comparison = 'Encoded RGB 0-255 versus 2x native box-filtered reference, excluding HUD. Upper scene includes balconies, railings, windows and palms.'
    width = $width
    height = $height
    samples = @($samples)
} | ConvertTo-Json -Depth 4 | Set-Content -Encoding UTF8 -LiteralPath $Output
