using System;
using System.Collections.Generic;
using System.Linq;
using System.Windows;
using System.Windows.Media.Media3D;

namespace AxiomStudio {
// A and B are the ends of an oriented boundary segment. N and M are its
// adjacent outward normals. For a complete circular rim A is the center
// and B the first vertex. M is then the outward meridian normal.
sealed class Blend3 {
    public Vector3D A,B,N,M;
    public int Count;
    bool insideRing;
    public double StartSlope,EndSlope;
    // The neighboring end plane may lean away from the edge. Cover the
    // whole setback even where the edge ends at an obtuse corner.
    public static double Slope(Vector3D direction,Vector3D end){
        double d=Vector3D.DotProduct(direction,end);
        return d<1e-5?0:Math.Sqrt(Math.Max(0,1-d*d))/d;
    }
    public double Length {get{return (B-A).Length;}}
    public double Turn {get{return Math.Acos(Math.Max(-1,Math.Min(1,Vector3D.DotProduct(N,M))));}}
    public bool Inside {get{return Count>0?insideRing:Vector3D.DotProduct(Vector3D.CrossProduct(N,M),B-A)<0;}}
    public string Label {get{return Count>0?(Inside?"Root   Ø ":"Rim   Ø ")+Data.F(Math.Round(Length*2,3)):
        (Inside?"In ":"Out ")+Data.F(Math.Round(Length,2))+" mm · "+Data.F(Math.Round(Turn*180/Math.PI,1))+"°";}}
    public double Distance(Vector3D hit){
        var d=hit-A;
        if(Count!=0)return Math.Max(0,Math.Abs(d.Length-Length)-Length*(1-Math.Cos(Math.PI/Count)));
        return (d-(B-A)*Math.Max(0,Math.Min(1,Vector3D.DotProduct(d,B-A)/(Length*Length)))).Length;
    }
    public static Blend3 Ring(Plane3 plane,List<Point> p,Vector3D[] walls){
        if(p.Count<8||p.Count>1024)return null;
        var center=new Point(p.Average(q=>q.X),p.Average(q=>q.Y));
        double r=(p[0]-center).Length;
        int sign=Plane3.Area(p)>0?1:-1;
        var a=plane.World(center);
        double axial=Vector3D.DotProduct(walls[0],plane.N);
        double transverse=Math.Sqrt(Math.Max(0,1-axial*axial));
        if(transverse<1e-6)return null;
        int wallSign=Vector3D.DotProduct(walls[0],plane.World(p[0])-a)>0?1:-1;
        for(int i=0;i<p.Count;i++){
            var b=p[i];var c=p[(i+1)%p.Count];
            if(Math.Abs((b-center).Length-r)>1e-6||Math.Abs((b-c).Length-2*r*Math.Sin(Math.PI/p.Count))>1e-6)return null;
            var radial=plane.World(b+(c-b)/2)-a;radial.Normalize();
            if((walls[i]-wallSign*transverse*radial-axial*plane.N).Length>1e-6)return null;
        }
        var v=plane.World(p[0])-a;
        // Undo the apothem factor of a regular faceted frustum.
        var meridian=wallSign*transverse*Math.Cos(Math.PI/p.Count)*v/r+axial*plane.N;
        meridian.Normalize();
        return new Blend3{A=a,B=a+v,N=plane.N,M=meridian,Count=p.Count,insideRing=sign!=wallSign};
    }
    public string Save(){return Plane3.Vec(A)+" "+Plane3.Vec(B)+" "+Plane3.Vec(N)+" "+Plane3.Vec(M)+" "+(insideRing?-Count:Count)+" "+Plane3.F(StartSlope)+" "+Plane3.F(EndSlope);}
    public static Blend3 Load(string[] a){
        int count;
        if(a.Length!=18||!int.TryParse(a[15],out count)||count!=0&&(count< -1024||count>1024||count> -8&&count<8))
            throw new ArgumentException("Invalid edge record.");
        return new Blend3{A=Plane3.Vec(a,3),B=Plane3.Vec(a,6),N=Plane3.Vec(a,9),M=Plane3.Vec(a,12),Count=Math.Abs(count),insideRing=count<0,StartSlope=Data.Parse(a[16]),EndSlope=Data.Parse(a[17])};
    }
    public double Run(EdgeFinish style,double size){
        return style==EdgeFinish.Fillet?size*Math.Tan(Turn/2):size;
    }
    public void Check(EdgeFinish style,double size){
        var dir=(B-A)/Length;
        if(!(StartSlope>=0&&EndSlope>=0&&StartSlope<=100000&&EndSlope<=100000&&Length>.00001&&Length<1e6&&A.Length<1e6&&Math.Abs(N.Length-1)<1e-7&&Math.Abs(M.Length-1)<1e-7&&
           Turn>1e-6&&Turn<Math.PI-1e-6&&Math.Abs(Vector3D.DotProduct(dir,N))<1e-6&&
           (Count!=0?Math.Abs(Vector3D.DotProduct(Vector3D.CrossProduct(dir,N),M))<1e-6:Math.Abs(Vector3D.DotProduct(dir,M))<1e-6)))
            throw new ArgumentException("The adjacent faces do not define a usable edge.");
        if(style==EdgeFinish.Sharp||!(size>=.001&&size<=10000)||Run(style,size)>10000)
            throw new ArgumentException("Choose a fillet or chamfer size from 0.001 to 10000 mm.");
        if(Count!=0&&Run(style,size)>=Length-.001)throw new ArgumentException("The finish consumes the circular rim.");
    }
    static string XY(List<Point> p){
        if(Plane3.Area(p)<0)p.Reverse();
        return String.Join(", ",p.Select(v=>SketchFeature.Length(v.X)+", "+SketchFeature.Length(v.Y)));
    }
    public static int Intervals(Func<double,double> radius){
        // On either half smoothstep has |r''| <= 6 |delta|, bounding
        // interpolation error by 6 |delta| / (8 n²) on n intervals.
        double delta=Math.Max(Math.Abs(radius(.5)-radius(0)),Math.Abs(radius(1)-radius(.5)));
        int n=8;
        while(n<128&&.75*delta/(n*n)>.005)n*=2;
        if(.75*delta/(n*n)>.005)throw new ArgumentException("The radius swing exceeds the 257 section limit. Reduce the change in radius.");
        return 2*n;
    }
    public string Tool(EdgeFinish style,double size,Func<double,double> radius=null){
        Check(style,size);
        int steps=style==EdgeFinish.Chamfer?1:(int)Math.Ceiling((radius==null?24:48)*Turn/Math.PI);
        if(radius!=null&&steps%2!=0)steps++;
        var plane=new Plane3{O=A,N=Count>0?N:(B-A)/Length};
        double half=Turn*.5,trim=Run(style,size);
        double s=Math.Sin(half),c=Math.Cos(half);
        var bisector=(N+M)*(Inside?-1:1);bisector.Normalize();
        var lateral=(N-M)*(Inside?-1:1);lateral.Normalize();
        // Both endpoints lie at the tangent setback on their respective
        // planes. Extend the back of the tool beyond both supporting faces.
        double extra=Math.Max(.002,Math.Min(.1,trim*.1));
        var arc=new List<Vector>{new Vector(extra,trim*c+extra)};
        for(int i=0;i<=steps;i++){
            double t=half-Turn*i/steps;
            if(i==0||i==steps)arc.Add(new Vector(-trim*s,i==0?trim*c:-trim*c));
            else arc.Add(new Vector(size*(Math.Cos(t)-1/c),size*Math.Sin(t)));
        }
        arc.Add(new Vector(extra,-trim*c-extra));
        // Carry the first and last chord past the support planes. Stopping
        // a cutter exactly on a rotated plane can leave sub-ULP triangles.
        var left=arc[1];var right=arc[steps+1];
        arc[1]+=(left-arc[2])*.02;
        arc[steps+1]+=(right-(steps==1?left:arc[steps]))*.02;
        var outline=new List<Point>();
        if(Count>0){
            var radial=(B-A)/Length;
            foreach(var v in arc){
                var d=bisector*v.X+lateral*v.Y;
                outline.Add(new Point(Length+Vector3D.DotProduct(d,radial),Vector3D.DotProduct(d,N)));
            }
            var uv=plane.Local(B);
            return plane.Place("revolve("+Count+", "+XY(outline)+") | rotate(0deg, "+
                Data.F(Math.Atan2(uv.Y,uv.X)*180/Math.PI)+"deg, 0deg)");
        }
        foreach(var v in arc)outline.Add(plane.Local(A+bisector*v.X+lateral*v.Y));
        double over=Inside?0:Math.Min(.01,.01*Length);
        double start=Inside?0:over+trim*StartSlope;
        double end=Inside?0:over+Run(style,radius==null?size:radius(1))*EndSlope;
        if(radius!=null){
            var rows=new List<string>();
            // The entire transverse section scales homothetically. Extend
            // the end intervals along their slopes to preserve both radii
            // at the actual endpoints, including on slanted stock ends.
            int intervals=Intervals(radius);
            for(int i=0;i<=intervals;i++){
                double t=(double)i/intervals,y=t*Length,r=radius(t);
                if(i==0){y-=start;r+=start*intervals*(r-radius(1.0/intervals))/Length;}
                if(i==intervals){y+=end;r+=end*intervals*(r-radius(1-1.0/intervals))/Length;}
                if(!(r>0))throw new ArgumentException("The radius change is too steep at an angled end.");
                var ring=outline.Select(p=>new Point(p.X*r/size,p.Y*r/size)).ToList();
                rows.Add(SketchFeature.Length(y)+", "+XY(ring));
            }
            return plane.Place("loft("+outline.Count+", "+String.Join(",\n    ",rows)+")");
        }
        plane.O-=plane.N*start;
        return plane.Place("extrude("+SketchFeature.Length(Length+start+end)+", "+XY(outline)+")");
    }
}
}
