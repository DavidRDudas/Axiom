using System;
using System.Collections.Generic;
using System.Linq;
using System.Windows;

namespace AxiomStudio {
enum EdgeFinish { Sharp, Fillet, Chamfer }

sealed partial class SketchFeature {
    public EdgeFinish Corner,Rim;
    public double CornerSize,RimSize;
    public int CornerAt; // zero applies to all corners, otherwise one-based
    public double Setback {get{return Corner==EdgeFinish.Sharp?0:CornerSize;}}
    public double Lip {get{return Rim==EdgeFinish.Sharp?0:RimSize;}}
    public bool Dressed {get{return Corner!=EdgeFinish.Sharp||Rim!=EdgeFinish.Sharp;}}
    const int Quarter=12;
    static double SignedArea(Point[] pts){
        double area=0;
        for(int i=0;i<pts.Length;i++)
            area+=Vector.CrossProduct((Vector)pts[i],(Vector)pts[(i+1)%pts.Length]);
        return area*.5;
    }
    // The same contour is used in the drawing, the margin tests and the program.
    // Corner numbers refer to the original order, even on a clockwise polygon.
    public List<Point> Outline(double inset=0){
        if(Round){
            var circle=new List<Point>();
            for(int i=0;i<96;i++){
                double theta=2*Math.PI*i/96;
                circle.Add(Center+(W/2-inset)*new Vector(Math.Cos(theta),Math.Sin(theta)));
            }
            return circle;
        }
        if(Curved){
            var path=CurvePoints();
            if(Plane3.Area(path)<0)path.Reverse();
            return path;
        }
        Point[] pts=Corners().ToArray();
        int n=pts.Length;
        if(inset!=0){
            for(int i=0;i<n;i++)pts[i]+=new Vector(i==0||i==3?inset:-inset,i<2?inset:-inset);
        }
        var contour=new List<Point>();
        double size=Setback-inset*(Corner==EdgeFinish.Chamfer?2-Math.Sqrt(2):1);
        var trim=new double[n];
        for(int i=0;i<n;i++){
            var b=pts[i];
            if(Corner==EdgeFinish.Sharp||CornerAt!=0&&CornerAt!=i+1){contour.Add(b);continue;}
            if(n<3||size<.001)throw new ArgumentException("Reduce the rim or increase the corner size.");
            var incoming=b-pts[(i+n-1)%n];var outgoing=pts[(i+1)%n]-b;
            incoming.Normalize();outgoing.Normalize();
            double angle=Math.Atan2(Vector.CrossProduct(incoming,outgoing),Vector.Multiply(incoming,outgoing));
            if(Double.IsNaN(angle)||Math.Abs(angle)<1e-7||Math.PI-Math.Abs(angle)<1e-7)
                throw new ArgumentException("Choose a corner between two distinct, nonparallel edges.");
            double run=Corner==EdgeFinish.Fillet?size*Math.Tan(Math.Abs(angle)/2):size;
            trim[i]=run;
            var a=b-incoming*run;var c=b+outgoing*run;
            contour.Add(a);
            if(Corner==EdgeFinish.Fillet){
                var origin=a+Math.Sign(angle)*size*new Vector(-incoming.Y,incoming.X);
                var start=a-origin;
                int segments=(int)Math.Ceiling(Quarter*Math.Abs(angle)*2/Math.PI);
                for(int j=1;j<segments;j++){
                    double t=angle*j/segments;
                    contour.Add(origin+Math.Cos(t)*start+Math.Sin(t)*new Vector(-start.Y,start.X));
                }
            }
            contour.Add(c);
        }
        for(int i=0;i<n;i++){
            int j=(i+1)%n;
            if(trim[i]+trim[j]+.001>(pts[j]-pts[i]).Length)
                throw new ArgumentException("The corner treatment consumes edge "+(i+1)+". Reduce its size.");
        }
        if(contour.Count>512)throw new ArgumentException("Use fewer filleted corners. The profile limit is 512 points.");
        if(SignedArea(pts)<0)contour.Reverse();
        return contour;
    }

    static string Coordinates(IEnumerable<Point> pts){
        return String.Join(", ",pts.Select(p=>Length(p.X)+", "+Length(p.Y)));
    }
    // A rim is a set of corresponding sections. Only the outward end changes,
    // leaving the full mounting footprint at the joint with the parent.
    string RimSolid(double height,double low,bool cutter){
        // A cut extends 1 mm past the entry plane. Widen the tool towards
        // that plane, then continue its mouth through the overrun.
        double land=cutter?height-1:height;
        var sections=new List<Point>(); // inset, local height
        sections.Add(new Point(0,0));
        sections.Add(new Point(0,land-Lip));
        int steps=Rim==EdgeFinish.Fillet?Quarter:1;
        for(int i=1;i<=steps;i++){
            double angle=Math.PI*i/(2*steps);
            sections.Add(new Point((cutter?-Lip:Lip)*(1-Math.Cos(angle)),land-Lip+Lip*Math.Sin(angle)));
        }
        if(cutter)sections.Add(new Point(-Lip,height));
        if(Bottom){
            sections=sections.Select(p=>new Point(p.X,height-p.Y)).Reverse().ToList();
        }
        if(Round){
            var profile=new List<Point>{new Point(0,low)};
            profile.AddRange(sections.Select(p=>new Point(W/2-p.X,low+p.Y)));
            profile.Add(new Point(0,low+height));
            return "revolve(96, "+Coordinates(profile)+") | translate("+Length(X)+", 0, "+Length(-Y)+")";
        }
        return "loft("+Outline().Count+", "+String.Join(",\n    ",sections.Select(p=>
            Length(low+p.Y)+", "+Coordinates(Outline(p.X))))+")";
    }
}
}
