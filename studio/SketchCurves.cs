using System;
using System.Collections.Generic;
using System.Linq;
using System.Windows;

namespace AxiomStudio {
enum SegmentKind { Line, Arc, Spline }

// One outgoing span per numbered knot. Bézier handles are offsets from
// their respective knots so a point edit carries the handles with it.
sealed class CurveSpan {
    public readonly SegmentKind Kind;
    public readonly double Rise;
    public readonly Vector Out,In;
    public CurveSpan(double rise){Kind=SegmentKind.Arc;Rise=rise;}
    public CurveSpan(Vector start,Vector end){Kind=SegmentKind.Spline;Out=start;In=end;}
    public static Vector Left(Vector d){
        if(d.Length<.001)throw new ArgumentException("Separate the curve endpoints.");
        return new Vector(-d.Y,d.X)/d.Length;
    }
    public Point Handle(Point a,Point b,int k){
        if(Kind==SegmentKind.Arc)return a+(b-a)*.5+Left(b-a)*Rise;
        return k==0?a+Out:b+In;
    }
    public string Save(){
        return Kind==SegmentKind.Arc?"Arc "+Plane3.F(Rise):
            "Spline "+Plane3.F(Out.X)+" "+Plane3.F(Out.Y)+" "+Plane3.F(In.X)+" "+Plane3.F(In.Y);
    }
    public static CurveSpan Read(string[] a){
        if(a.Length==6&&a[4]=="Arc")return new CurveSpan(Data.Parse(a[5]));
        if(a.Length==9&&a[4]=="Spline")return new CurveSpan(new Vector(Data.Parse(a[5]),Data.Parse(a[6])),
            new Vector(Data.Parse(a[7]),Data.Parse(a[8])));
        throw new ArgumentException("Invalid sketch segment.");
    }
    const double Flatness=.025;
    static void Emit(List<Point> dst,Point p){
        if(dst.Count>=512)throw new ArgumentException("The curve needs more than 512 samples. Reduce its scale or number of spans.");
        if(!(Math.Abs(p.X)<=10000&&Math.Abs(p.Y)<=10000))throw new ArgumentException("Keep curve samples within 10000 mm.");
        dst.Add(p);
    }
    public void Append(Point a,Point b,List<Point> dst){
        var d=b-a;
        if(d.Length<.01)throw new ArgumentException("Separate curve endpoints by at least 0.01 mm.");
        if(Kind==SegmentKind.Spline){
            if(!(Out.Length>=.001&&In.Length>=.001&&Out.Length<=10000&&In.Length<=10000))
                throw new ArgumentException("Spline handles must be between 0.001 and 10000 mm long.");
            Cubic(a,a+Out,b+In,b,0,dst);
            return;
        }
        if(!(Math.Abs(Rise)>=.001&&Math.Abs(Rise)<=10000))
            throw new ArgumentException("Use a nonzero arc rise between 0.001 and 10000 mm, or choose Line.");
        var center=a+d*.5+Left(d)*(Rise*.5-d.LengthSquared/(8*Rise));
        double sweep=-4*Math.Atan(2*Rise/d.Length);
        var arm=a-center;var perp=new Vector(-arm.Y,arm.X);
        double step=Math.Min(Math.PI/24,2*Math.Acos(Math.Max(-1,1-Flatness/arm.Length)));
        int halves=(int)Math.Ceiling(Math.Abs(sweep)/(2*step));
        if(halves<1||halves>256)throw new ArgumentException("This arc exceeds the 512 point budget.");
        for(int i=0;i<2*halves;i++){
            double t=sweep*i/(2*halves);
            Emit(dst,i==0?a:i==halves?Handle(a,b,0):center+Math.Cos(t)*arm+Math.Sin(t)*perp);
        }
    }
    // The convex hull lies inside the chord capsule when both interior
    // controls do. Emit the left endpoint only, including at a closed seam.
    static void Cubic(Point a,Point b,Point c,Point d,int depth,List<Point> dst){
        var chord=d-a;
        if(depth>0&&SketchPlan.Distance(b,a,d)<=Flatness&&SketchPlan.Distance(c,a,d)<=Flatness&&
            Vector.Multiply(b-a,chord)>=0&&Vector.Multiply(d-c,chord)>=0&&Vector.Multiply(c-b,chord)>=0){
            Emit(dst,a);return;
        }
        if(depth>=16)throw new ArgumentException("Unresolved spline cusp. Move its handles apart.");
        var ab=a+(b-a)/2;var bc=b+(c-b)/2;var cd=c+(d-c)/2;
        var x=ab+(bc-ab)/2;var y=bc+(cd-bc)/2;var m=x+(y-x)/2;
        Cubic(a,ab,x,m,depth+1,dst);Cubic(m,y,cd,d,depth+1,dst);
    }
}
sealed partial class SketchFeature {
    public SortedDictionary<int,CurveSpan> Curves=new SortedDictionary<int,CurveSpan>();
    public bool Curved {get{return Curves.Count!=0;}}
    public CurveSpan Segment(int i){
        CurveSpan span;return Curves.TryGetValue(i,out span)?span:null;
    }
    public List<Point> CurvePoints(){
        if(!Polygon||Nodes.Count<2||Curves.Keys.Any(k=>k<0||k>=Nodes.Count))
            throw new ArgumentException("Each curve needs two valid knots.");
        if(Dressed)throw new ArgumentException("Remove profile corner treatments before drawing curves. You can finish the solid edges later.");
        var result=new List<Point>();
        for(int i=0;i<Nodes.Count;i++){
            var span=Segment(i);
            if(span==null)result.Add(Nodes[i]);
            else span.Append(Nodes[i],Nodes[(i+1)%Nodes.Count],result);
        }
        if(result.Count<3||result.Count>512)throw new ArgumentException("Use a closed contour with 3 to 512 sampled points.");
        return result;
    }
    public void Smooth(int i){
        int prev=(i+Nodes.Count-1)%Nodes.Count;
        var a=Segment(prev);var b=Segment(i);
        if(a==null||b==null||a.Kind!=SegmentKind.Spline||b.Kind!=SegmentKind.Spline)
            throw new ArgumentException("Choose a knot joining two cubic spans.");
        Curves[i]=new CurveSpan(-a.In,b.In);
    }
    public string ValidateContour(){
        var pts=Curved?CurvePoints():Nodes;
        int count=pts.Count;
        for(int i=0;i<count;i++){
            var a=pts[i];var b=pts[(i+1)%count];var c=pts[(i+2)%count];
            if((a-b).Length<(Curved?.00001:.01)||Math.Abs(Vector.CrossProduct(b-a,c-b))<1e-8&&
                (!Curved||Vector.Multiply(b-a,c-b)<=0))
                return "Remove repeated or collinear corners.";
            for(int j=i+2;j<count;j++){
                if(i==0&&j==count-1)continue;
                if(SketchPlan.Crosses(a,b,pts[j],pts[(j+1)%count]))return "The outline crosses itself. Move a corner or curve handle.";
            }
        }
        if(Curved&&Math.Abs(Plane3.Area(pts))<1e-7)return "The contour does not enclose an area.";
        return null;
    }
}
}
