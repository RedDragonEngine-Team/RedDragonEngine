param([string]$Source=(Join-Path $PSScriptRoot '../assets/characters/remy'),
      [string]$Pack=(Join-Path $PSScriptRoot '../content/MaterialPacks/PalermoAnime'))
$ErrorActionPreference='Stop'
Add-Type -AssemblyName System.Drawing
# Work in Remy's authored UVs. Skin, lashes and eyeballs have different mesh
# islands in the same original diffuse, so keep its normalized coordinates.
Add-Type -ReferencedAssemblies System.Drawing -TypeDefinition @'
using System;
using System.Drawing;
using System.Drawing.Imaging;
using System.Drawing.Drawing2D;
using System.Runtime.InteropServices;
using System.IO;
public static class PalermoCharacter {
    static int Limit(int x,int last) {return Math.Max(0,Math.Min(last,x));}
    static byte B(double x){return (byte)Limit((int)Math.Round(x),255);}
    static byte[] Read(string path,int n) {
        using(var src=new Bitmap(path)) using(var bmp=new Bitmap(n,n,PixelFormat.Format32bppArgb)){
            using(var g=Graphics.FromImage(bmp)) {
                g.CompositingMode=CompositingMode.SourceCopy;
                g.InterpolationMode=InterpolationMode.HighQualityBicubic;
                g.DrawImage(src,new Rectangle(0,0,n,n),new Rectangle(0,0,src.Width,src.Height),GraphicsUnit.Pixel);
            }
            var data=bmp.LockBits(new Rectangle(0,0,n,n),ImageLockMode.ReadOnly,bmp.PixelFormat);
            var result=new byte[n*n*4];Marshal.Copy(data.Scan0,result,0,result.Length);
            bmp.UnlockBits(data);return result;
        }
    }
    static void Write(string path,int n,byte[] pixels,string print) {
        using(var bmp=new Bitmap(n,n,PixelFormat.Format32bppArgb)){
            var data=bmp.LockBits(new Rectangle(0,0,n,n),ImageLockMode.WriteOnly,bmp.PixelFormat);
            Marshal.Copy(pixels,0,data.Scan0,pixels.Length);bmp.UnlockBits(data);
            if(print!=null) using(var ink=new Bitmap(print)) using(var g=Graphics.FromImage(bmp)) {
                // Front of the shirt is centred at U=.25; the back island at U=.75.
                g.InterpolationMode=InterpolationMode.HighQualityBicubic;
                g.DrawImage(ink,new Rectangle(n*16/100,n*28/100,n*18/100,n*18/100));
                g.DrawImage(ink,new Rectangle(n*62/100,n*24/100,n*26/100,n*26/100));
            }
            bmp.Save(path,ImageFormat.Png);
        }
    }
    public static void Build(string dir,string pack,string id,string part,int n,double relief,double rough,string mask) {
        string prefix=Path.Combine(dir,"Remy_"+part);
        byte[] source=Read(prefix+"_Diffuse.png",n), normal=Read(prefix+"_Normal.png",n);
        byte[] gloss=Read(prefix+"_Gloss.png",n), alpha=mask==null?null:Read(Path.Combine(dir,mask),n);
        var color=new byte[source.Length];var mr=new byte[source.Length];
        for(int y=0;y<n;y++) for(int x=0;x<n;x++){
            int i=(y*n+x)*4;
            double r=0,g=0,b=0,w=0;
            // Edge-aware smoothing keeps the UV seams, eyelashes and mouth aligned.
            int radius=n>=2048?4:2;
            for(int dy=-radius;dy<=radius;dy+=radius) for(int dx=-radius;dx<=radius;dx+=radius){
                int j=(Limit(y+dy,n-1)*n+Limit(x+dx,n-1))*4;
                int diff=Math.Abs(source[i]-source[j])+Math.Abs(source[i+1]-source[j+1])+Math.Abs(source[i+2]-source[j+2]);
                double weight=(dx==0 && dy==0)?2:1.0/(1+diff*diff/320.0);
                r+=source[j+2]*weight;g+=source[j+1]*weight;b+=source[j]*weight;w+=weight;
            }
            r/=w;g/=w;b/=w;
            double l=.299*r+.587*g+.114*b;
            double band=l*.48+Math.Round(l/19)*19*.52;
            switch(id){
                case "pelle": case "iridi":
                    r=band+(r-l)*.86+6;g=band+(g-l)*.89+3;b=band+(b-l)*.92+5;break;
                case "ciglia": r=44;g=28;b=38;break;
                case "capelli": r=12+band*.48;g=13+band*.32;b=24+band*.35;break;
                case "maglia": r=19+band*.47;g=20+band*.45;b=29+band*.55;break;
                case "pantaloni": r=13+band*.46;g=18+band*.54;b=29+band*.65;break;
                case "scarpe": r=17+band*.84;g=13+band*.80;b=20+band*.76;break;
            }
            color[i]=B(b);color[i+1]=B(g);color[i+2]=B(r);color[i+3]=alpha==null?(byte)255:alpha[i+2];
            double nx=(normal[i+2]/127.5-1)*relief,ny=(normal[i+1]/127.5-1)*relief;
            double nz=Math.Sqrt(Math.Max(.001,1-nx*nx-ny*ny));
            normal[i]=B(127.5*(1+nz));normal[i+1]=B(127.5*(1+ny));normal[i+2]=B(127.5*(1+nx));normal[i+3]=255;
            mr[i]=0;mr[i+1]=B(255*(rough+.10*(.5-gloss[i+2]/255.0)));mr[i+2]=255;mr[i+3]=255;
        }
        string path=Path.Combine(pack,"eroe_"+id+"_");
        Write(path+"basecolor.png",n,color,id=="maglia"?Path.Combine(pack,"art","aquila.png"):null);
        Write(path+"normal.png",n,normal,null);Write(path+"mr.png",n,mr,null);
    }
}
'@
$sourceDir=(Resolve-Path $Source).Path
$packDir=(Resolve-Path $Pack).Path
foreach($part in @(
    @('pelle','Body',2048,.24,.77),@('iridi','Body',1024,.10,.27),
    @('ciglia','Body',1024,.03,.84,'Remy_Body_Opacity1.png'),@('capelli','Hair',1024,.28,.66,'Remy_Hair_Opacity.png'),
    @('maglia','Top',1024,.39,.86),@('pantaloni','Bottom',1024,.47,.81),@('scarpe','Shoes',1024,.50,.66))) {
    [PalermoCharacter]::Build($sourceDir,$packDir,$part[0],$part[1],$part[2],$part[3],$part[4],$(if ($part.Length -gt 5) { $part[5] } else { [System.Management.Automation.Language.NullString]::Value }))
}
