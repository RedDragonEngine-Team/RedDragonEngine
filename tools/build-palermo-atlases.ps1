param([string]$Pack=(Join-Path $PSScriptRoot '../content/MaterialPacks/PalermoAnime'))
$ErrorActionPreference='Stop'
Add-Type -AssemblyName System.Drawing
$dir=(Resolve-Path -LiteralPath $Pack).Path
# Urban mesh UVs select the inner 95% of each tile. Extrude the four edges
# into the gutters so filtered samples near a boundary retain local colour.
function Build-Atlas($name, $columns, $width, $height, $ids) {
    $rows=[int][Math]::Ceiling($ids.Count/$columns)
    foreach($role in 'basecolor','normal','mr') {
        $atlas=[Drawing.Bitmap]::new($width*$columns,$height*$rows)
        $g=[Drawing.Graphics]::FromImage($atlas)
        $g.InterpolationMode=[Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
        $g.PixelOffsetMode=[Drawing.Drawing2D.PixelOffsetMode]::Half
        $attrs=New-Object Drawing.Imaging.ImageAttributes
        $attrs.SetWrapMode([Drawing.Drawing2D.WrapMode]::TileFlipXY)
        for($i=0;$i -lt $ids.Count;$i++) {
            $src=[Drawing.Bitmap]::FromFile((Join-Path $dir ($ids[$i]+'_'+$role+'.png')))
            $x=$width*($i%$columns)
            $y=$height*[int][Math]::Floor($i/$columns)
            $padX=[int][Math]::Round($width*.025)
            $padY=[int][Math]::Round($height*.025)
            $xs=@($x,($x+$padX),($x+$width-$padX),($x+$width))
            $ys=@($y,($y+$padY),($y+$height-$padY),($y+$height))
            $sourceX=@(0,0,($src.Width-1))
            $sourceY=@(0,0,($src.Height-1))
            $sw=@(1,$src.Width,1)
            $sh=@(1,$src.Height,1)
            for($v=0;$v -lt 3;$v++) { for($u=0;$u -lt 3;$u++) {
                $dest=[Drawing.Rectangle]::new($xs[$u],$ys[$v],($xs[$u+1]-$xs[$u]),($ys[$v+1]-$ys[$v]))
                $g.DrawImage($src,$dest,$sourceX[$u],$sourceY[$v],$sw[$u],$sh[$v],[Drawing.GraphicsUnit]::Pixel,$attrs)
            }}
            $src.Dispose()
        }
        $atlas.Save((Join-Path $dir ($name+'_'+$role+'.png')),[Drawing.Imaging.ImageFormat]::Png)
        $attrs.Dispose();$g.Dispose();$atlas.Dispose()
    }
}
$signs='ristorante bar abbigliamento servizi supermercato banca farmacia tabaccheria parrucchiere panificio libreria ferramenta autofficina musica palestra'.Split(' ') | ForEach-Object { 'sign_'+$_ }
$signs+=@('shop_sign','sign_posta','sign_caf','sign_uffici','sign_ortofrutta')
Build-Atlas sign_atlas 4 512 192 $signs
Build-Atlas shutter_atlas 2 512 512 ('shutter_sage shutter_steel shutter_ochre shutter_graffiti'.Split(' '))
Build-Atlas storefront_atlas 2 512 512 ('storefront_food storefront_fashion storefront_workshop storefront_retail'.Split(' '))
Build-Atlas entrance_atlas 4 512 512 ('door_walnut door_green door_glass door_apartment portal_palazzo portal_carriage gate_iron gate_garage'.Split(' '))
