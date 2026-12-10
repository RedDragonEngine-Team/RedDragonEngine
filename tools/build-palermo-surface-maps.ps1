param([string]$Pack = (Join-Path $PSScriptRoot '../content/MaterialPacks/PalermoAnime'), [string[]]$Only)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
# Build linear tangent-space normals (+V follows upward texture coordinates)
# and glTF metallic/roughness maps. Keep the painted sign and glazing smooth.
Add-Type -ReferencedAssemblies System.Drawing -TypeDefinition @'
using System;
using System.Drawing;
using System.Drawing.Imaging;
using System.IO;
using System.Runtime.InteropServices;
public static class PalermoSurfaceMaps {
    static byte Byte(double value) { return (byte)Math.Max(0, Math.Min(255, Math.Round(value))); }
    static void Save(string path, int w, int h, byte[] bgr) {
        using (var bmp = new Bitmap(w,h,PixelFormat.Format24bppRgb)) {
            var data = bmp.LockBits(new Rectangle(0,0,w,h),ImageLockMode.WriteOnly,bmp.PixelFormat);
            for(int y=0;y<h;y++) Marshal.Copy(bgr,y*w*3,IntPtr.Add(data.Scan0,y*data.Stride),w*3);
            bmp.UnlockBits(data);
            bmp.Save(path,ImageFormat.Png);
        }
    }
    public static void Build(string dir, string id, double relief, double roughness, double variation, double metal) {
        using (var src=new Bitmap(Path.Combine(dir,id+"_basecolor.png"))) {
            int w=src.Width, h=src.Height;
            var height=new float[w*h];
            var data=src.LockBits(new Rectangle(0,0,w,h),ImageLockMode.ReadOnly,PixelFormat.Format24bppRgb);
            var row=new byte[w*3];
            for(int y=0;y<h;y++) {
                Marshal.Copy(IntPtr.Add(data.Scan0,y*data.Stride),row,0,row.Length);
                for(int x=0;x<w;x++) height[y*w+x]=(float)((.0722*row[3*x]+.7152*row[3*x+1]+.2126*row[3*x+2])/255);
            }
            src.UnlockBits(data);
            var normals=new byte[w*h*3]; var mr=new byte[normals.Length];
            for(int y=0;y<h;y++) for(int x=0;x<w;x++) {
                int i=y*w+x, j=i*3, l=(x+w-1)%w,r=(x+1)%w,t=((y+h-1)%h)*w,b=((y+1)%h)*w;
                double dx=(height[t+r]+2*height[y*w+r]+height[b+r]-height[t+l]-2*height[y*w+l]-height[b+l])*relief/4;
                double dy=(height[b+l]+2*height[b+x]+height[b+r]-height[t+l]-2*height[t+x]-height[t+r])*relief/4;
                double inv=1/Math.Sqrt(1+dx*dx+dy*dy);
                normals[j]=Byte(127.5*(1+inv)); normals[j+1]=Byte(127.5*(1+dy*inv)); normals[j+2]=Byte(127.5*(1-dx*inv));
                mr[j]=Byte(255*metal); mr[j+1]=Byte(255*(roughness+variation*(.5-height[i]))); mr[j+2]=255;
            }
            Save(Path.Combine(dir,id+"_normal.png"),w,h,normals);
            Save(Path.Combine(dir,id+"_mr.png"),w,h,mr);
        }
    }
}
'@
$dir=(Resolve-Path -LiteralPath $Pack).Path
# Dielectric paint covers the iron and enamel. Exposed material roughness is
# varied subtly to preserve hand-painted shapes under changing street lights.
$profiles=@(
    @('asphalt',1.65,.91,.12,0), @('paving',1.85,.78,.20,0),
    @('plaster',.85,.89,.12,0), @('limestone',1.55,.84,.18,0),
    @('window',.16,.33,.32,0), @('balcony',.58,.53,.19,.09),
    @('shop_sign',.05,.39,.07,0), @('bench_wood',1.12,.66,.23,0)
)
foreach ($p in $profiles) {
    if ($Only -and $p[0] -notin $Only) { continue }
    [PalermoSurfaceMaps]::Build($dir,$p[0],$p[1],$p[2],$p[3],$p[4])
}
$extraProfiles = @{
    sign=@(.045,.42,.09,0); shutter=@(1.05,.60,.24,.14); storefront=@(.14,.37,.21,0)
    timber=@(.95,.65,.16,0); metal=@(.75,.55,.30,.70); stone=@(1.15,.74,.19,0)
    ceramic=@(.65,.39,.17,0); clay=@(.85,.89,.12,0); road=@(1.35,.86,.18,0); sidewalk=@(1.45,.78,.2,0)
    facade=@(1.02,.85,.16,0); window=@(.15,.36,.25,0)
    door=@(.55,.57,.16,0); portal=@(.80,.68,.16,0); gate=@(.60,.54,.23,.18)
    piazza=@(1.40,.85,.13,0); awning=@(.03,.93,.01,0)
}
foreach ($file in (Get-ChildItem -LiteralPath $dir -Filter '*_basecolor.png')) {
    $id=$file.BaseName -replace '_basecolor$',''
    if ($Only -and $id -notin $Only) { continue }
    $prefix=$id.Split('_')[0]
    if ($extraProfiles.ContainsKey($prefix) -and $id -ne 'window' -and -not $id.EndsWith('_atlas')) {
        $p=$extraProfiles[$prefix]
        if ($id -eq 'sidewalk_drain') { $p=@(1.1,.65,.20,.64) }
        [PalermoSurfaceMaps]::Build($dir,$id,$p[0],$p[1],$p[2],$p[3])
    }
}
