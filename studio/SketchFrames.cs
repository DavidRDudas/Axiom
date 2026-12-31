using System;
using System.Linq;
using System.Windows;
using System.Windows.Media.Media3D;

namespace AxiomStudio {
enum SketchFace { Top, Bottom, Front, Back, Right, Left }

sealed partial class SketchFeature {
    public SketchFace Face;
    public bool Bottom {get{return Face==SketchFace.Bottom;}set{Face=value?SketchFace.Bottom:SketchFace.Top;}}
    public bool Add;
    public int Parent;
    public bool SideWall {get{return Face>=SketchFace.Front;}}
    public bool AlongX {get{return Face==SketchFace.Left||Face==SketchFace.Right;}}
    public int Axis {get{return !SideWall?1:AlongX?0:2;}}
    public int Sense {get{return Bottom||Face==SketchFace.Back||Face==SketchFace.Left?-1:1;}}
    public SketchFeature Bounds(){
        if(!Polygon)return this;
        var rect=Rect.Empty;
        foreach(var p in Curved?CurvePoints():Nodes)rect.Union(p);
        if(rect.IsEmpty)return new SketchFeature{Shape="Rectangle"};
        return new SketchFeature{Shape="Rectangle",X=rect.X+rect.Width/2,Y=rect.Y+rect.Height/2,W=rect.Width,H=rect.Height};
    }
    public SketchFeature Footprint(){
        var b=Bounds();
        if(Add||Lip==0)return b;
        var mouth=b.Copy();mouth.W+=2*Lip;mouth.H+=2*Lip;
        return mouth;
    }
    public static Point Local(SketchFace face,Point3D world){
        switch(face){
            case SketchFace.Right:return new Point(-world.Z,world.Y);
            case SketchFace.Left:return new Point(world.Z,world.Y);
            case SketchFace.Front:return new Point(world.X,world.Y);
            case SketchFace.Back:return new Point(-world.X,world.Y);
            default:return new Point(world.X,-world.Z);
        }
    }
    public string Orient(string text){
        if(!SideWall)return text;
        int yaw=AlongX?90*Sense:Face==SketchFace.Front?0:180;
        return text+" | rotate(90deg, "+yaw+"deg, 0deg)";
    }
}

sealed partial class SketchPlan {
    // The signed outward coordinate for each base plane is derived on every
    // rebuild. Pads reference an earlier feature, never a volatile triangle ID.
    public double Start(SketchFeature f){
        double d=f.Bottom?0:!f.SideWall?Stock.Depth:f.AlongX?
            Stock.W*.5+f.Sense*Stock.X:Stock.H*.5-f.Sense*Stock.Y;
        int count=0;
        for(int i=f.Parent;i>0;i=Items[i].Parent){
            if(i>=Items.Count||++count>MaxCuts)throw new ArgumentException("Missing or cyclic support.");
            d+=Items[i].Depth;
        }
        return d;
    }
    public double Span(SketchFeature f){
        if(f.Plane!=null)return f.Plane.Span;
        return Start(f)+(f.Bottom?Stock.Depth:!f.SideWall?0:f.AlongX?
            Stock.W*.5-f.Sense*Stock.X:Stock.H*.5+f.Sense*Stock.Y);
    }
    public SketchFeature Support(SketchFeature f){
        if(f.Plane!=null)return f.Plane.Support();
        if(f.Parent>0)return Items[f.Parent];
        if(!f.SideWall)return Stock;
        var s=Stock;
        return new SketchFeature{
            Shape="Rectangle",X=(f.AlongX?s.Y:s.X)*f.Sense,Y=(s.Depth-s.Lip)/2,
            W=(f.AlongX?s.H:s.W)-2*s.Setback,H=s.Depth-s.Lip
        };
    }
    public string Tool(SketchFeature f){
        double start=Start(f),span=Span(f);
        // Embed a pad just inside the support. Keep the overlap smaller than
        // the support thickness even on a thin plate.
        double lo=f.Add?start-Math.Min(.1,Math.Min(Margin,span)*.25):
            start-(f.Depth==0?span+1:f.Depth);
        double hi=start+(f.Add?f.Depth:1);
        return f.Orient(f.Solid(hi-lo,f.Bottom?-hi:lo,!f.Add));
    }
    bool Ancestor(int parent,int child){
        for(int i=Items[child].Parent;i>0;i=Items[i].Parent)if(i==parent)return true;
        return false;
    }
    // Perpendicular features use conservative swept boxes. Parallel profiles
    // on the same mounting face retain the tighter disk/box distance check.
    Rect3D Envelope(SketchFeature f){
        double a=Start(f),b=a+(f.Add?f.Depth:f.Depth==0?-Span(f):-f.Depth);
        double mid=(a+b)*.5*f.Sense, length=Math.Abs(a-b);
        var r=f.Footprint();
        double u=r.X*f.Sense,w=r.W,h=2*r.HalfV;
        if(!f.SideWall)return new Rect3D(r.X-w/2,mid-length/2,-r.Y-h/2,w,length,h);
        if(f.AlongX)return new Rect3D(mid-length/2,r.Y-h/2,-u-w/2,length,h,w);
        return new Rect3D(u-w/2,r.Y-h/2,mid-length/2,w,h,length);
    }
    static double Separation(double x,double w,double y,double h){
        return Math.Max(0,Math.Max(x-y-h,y-x-w));
    }
    bool Interferes(int i,int j){
        if(Ancestor(j,i))return false;
        var f=Items[i];var g=Items[j];
        if(f.Face==g.Face&&f.Parent==g.Parent)return Gap(f.Footprint(),g.Footprint())+1e-9<Margin;
        var a=Envelope(f);var b=Envelope(g);
        var delta=new Vector3D(Separation(a.X,a.SizeX,b.X,b.SizeX),
            Separation(a.Y,a.SizeY,b.Y,b.SizeY),Separation(a.Z,a.SizeZ,b.Z,b.SizeZ));
        return delta.Length+1e-9<Margin;
    }
    public string Remove(int index){
        if(index<=0||index>=Items.Count)return "Choose a feature after the base.";
        if(Items.Any(f=>f.Parent==index))return "Remove or reattach its dependent features first.";
        Items.RemoveAt(index);
        foreach(var f in Items)if(f.Parent>index)f.Parent--;
        return null;
    }
}
}
