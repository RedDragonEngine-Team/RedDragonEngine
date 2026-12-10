[CmdletBinding()]
param([string]$OutputDirectory)
$ErrorActionPreference = 'Stop'
if (!$OutputDirectory) { $OutputDirectory = Join-Path $PSScriptRoot '../content/MaterialPacks/PalermoAnime' }
Add-Type -AssemblyName System.Drawing
Add-Type -ReferencedAssemblies System.Drawing -TypeDefinition @"
using System;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.Drawing.Imaging;
using System.IO;
public static class PalermoTrafficSigns {
    static readonly Color Red=Color.FromArgb(188,24,38), Blue=Color.FromArgb(12,75,151), White=Color.FromArgb(247,245,230), Ink=Color.FromArgb(28,32,39);
    static PointF[] Points(params float[] xy) { var p=new PointF[xy.Length/2]; for(int i=0;i<p.Length;i++) p[i]=new PointF(xy[2*i],xy[2*i+1]); return p; }
    static void Polygon(Graphics g, Color c, params float[] xy) { using(var b=new SolidBrush(c)) g.FillPolygon(b,Points(xy)); }
    static void Circle(Graphics g, Color c, float x,float y,float w) { using(var b=new SolidBrush(c)) g.FillEllipse(b,x,y,w,w); }
    static void Box(Graphics g, Color c, float x,float y,float w,float h) { using(var b=new SolidBrush(c)) g.FillRectangle(b,x,y,w,h); }
    static void Label(Graphics g,string txt,float x,float y,float w,float h,Color c) {
        using(var path=new GraphicsPath()) using(var font=new FontFamily("Arial")) using(var m=new Matrix()) using(var b=new SolidBrush(c)){
            path.AddString(txt,font,(int)FontStyle.Bold,130,PointF.Empty,StringFormat.GenericTypographic);
            var bb=path.GetBounds(); m.Translate(x,y); m.Scale(w/bb.Width,h/bb.Height); m.Translate(-bb.X,-bb.Y); path.Transform(m); g.FillPath(b,path);
        }
    }
    static void Octagon(Graphics g,Color c,float margin) { float s=256-2*margin, cut=.2928932f*s, e=256-margin;
        Polygon(g,c,margin+cut,margin,e-cut,margin,e,margin+cut,e,e-cut,e-cut,e,margin+cut,e,margin,e-cut,margin,margin+cut);
    }
    static void Arrow(Graphics g,float angle) { var state=g.Save(); g.TranslateTransform(128,128); g.RotateTransform(angle);
        Polygon(g,White,-18,75,18,75,18,-6,57,-6,0,-80,-57,-6,-18,-6); g.Restore(state); }
    static void Pedestrian(Graphics g) {
        Circle(g,Ink,126,75,22); Polygon(g,Ink,128,100,144,103,145,127,162,140,155,148,133,134,131,119,122,139,145,163,135,173,110,147,97,166,81,172,78,163,95,149,106,126,97,138,84,144,79,136,95,126,111,105);
        for(int i=0;i<4;i++){ float x=72+i*29; Polygon(g,Ink,x,176,x+20,176,x+9,188,x-12,188); }
    }
    static void Paint(Graphics g,int cell) {
        if(cell==0){ Octagon(g,Red,3); Octagon(g,White,14); Octagon(g,Red,21); Label(g,"STOP",34,96,188,65,White); return; }
        if(cell==1){ Polygon(g,Red,3,7,253,7,128,249); Polygon(g,White,43,33,213,33,128,196); return; }
        if(cell==11){ Polygon(g,Red,128,4,253,249,3,249); Polygon(g,White,128,43,219,229,37,229);
            var state=g.Save(); g.TranslateTransform(21,51); g.ScaleTransform(.82f,.86f); Pedestrian(g); g.Restore(state); return; }
        if(cell==5 || cell==6 || cell==9){ Box(g,Blue,3,3,250,250); Box(g,White,12,12,232,232); Box(g,Blue,17,17,222,222);
            if(cell==5){ Arrow(g,0); } else if(cell==6){ Polygon(g,White,128,33,224,208,32,208); Pedestrian(g); } else Label(g,"P",74,47,114,161,White); return; }
        if(cell==10){ Box(g,Blue,3,3,250,250); Polygon(g,White,17,70,165,70,165,32,242,128,165,224,165,186,17,186);
            Label(g,"SENSO UNICO",30,97,125,61,Blue); return; }
        bool ring=cell==7 || cell==8 || cell==14 || cell==15; Circle(g,cell==4||ring?Red:Blue,3,3,250);
        if(cell==4){ Box(g,White,36,103,184,50); return; }
        if(cell==7||cell==8){ Circle(g,White,24,24,208); Label(g,cell==7?"30":"50",52,74,152,108,Ink); return; }
        if(cell==14||cell==15){ Circle(g,Blue,23,23,210); var state=g.Save(); g.TranslateTransform(128,128); g.RotateTransform(-45);
            Box(g,Red,-10,-112,20,224); if(cell==15)Box(g,Red,-112,-10,224,20); g.Restore(state); return; }
        Arrow(g,cell==2?-90:cell==3?90:cell==12?-135:135);
    }
    public static void Build(string dir){
        using(var color=new Bitmap(1024,1024,PixelFormat.Format24bppRgb)) using(var g=Graphics.FromImage(color)){
            g.Clear(Color.FromArgb(110,121,125)); g.SmoothingMode=SmoothingMode.AntiAlias;
            for(int i=0;i<16;i++){ var state=g.Save(); g.TranslateTransform(i%4*256,i/4*256); Paint(g,i); g.Restore(state); }
            color.Save(Path.Combine(dir,"traffic_signs_basecolor.png"),ImageFormat.Png);
        }
        foreach(string role in new[]{"normal","mr"})using(var map=new Bitmap(1024,1024,PixelFormat.Format24bppRgb))using(var g=Graphics.FromImage(map)){
            g.Clear(role=="normal"?Color.FromArgb(128,128,255):Color.FromArgb(255,123,8));
            map.Save(Path.Combine(dir,"traffic_signs_"+role+".png"),ImageFormat.Png);
        }
    }
}
"@
[PalermoTrafficSigns]::Build((Resolve-Path -LiteralPath $OutputDirectory).Path)
