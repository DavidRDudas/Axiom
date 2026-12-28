using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Windows;
using System.Windows.Media.Media3D;
using Json=System.Collections.Generic.Dictionary<string,object>;

namespace AxiomStudio {
// Project opposing horizontal cap triangles into local XZ coordinates in mm.
// AABB overlap alone cannot reveal holes, chamfers or missing patches.
sealed class Bearing {
    public double Area,Footprint,Margin;
    public bool Full;
    public double SideGap;
    public List<Point[]> FootFaces,SeatFaces;
    public Point FootPoint,EdgePoint;
    public int FootTriangles,SeatTriangles,BoundaryEdges;
    public Json Report(){
        return new Json{{"edge_span_local_xz_mm",Full&&Margin>0?new[]{FootPoint.X,FootPoint.Y,EdgePoint.X,EdgePoint.Y}:null},
            {"footprint_mm2",Footprint},{"bearing_mm2",Area},{"full",Full},
            {"edge_margin_mm",Margin},{"foot_triangles",FootTriangles},{"seat_triangles",SeatTriangles},
            {"seat_boundary_edges",BoundaryEdges}};
    }
    struct Edge : IEquatable<Edge> {
        public readonly Point A,B;
        public Edge(Point a,Point b){A=a;B=b;}
        public bool Equals(Edge e){return A==e.A&&B==e.B;}
        public override bool Equals(object o){return o is Edge&&Equals((Edge)o);}
        public override int GetHashCode(){return unchecked(A.GetHashCode()*397^B.GetHashCode());}
    }
    sealed class Cap {
        public readonly List<Point[]> Faces=new List<Point[]>();
        public readonly List<Edge> Boundary=new List<Edge>();
        public double Area;
        public Cap(Part part,bool top,Point3D origin){
            var mesh=part.Mesh.Positions;
            double y=top?part.Upper.Y:part.Lower.Y;
            var edges=new HashSet<Edge>();
            for(int i=0;i<mesh.Count;i+=3){
                if(Math.Abs(mesh[i].Y-y)>1e-12||Math.Abs(mesh[i+1].Y-y)>1e-12||Math.Abs(mesh[i+2].Y-y)>1e-12)continue;
                var tri=new Point[3];
                for(int j=0;j<3;j++){
                    var v=mesh[i+j]-origin;tri[j]=new Point(v.X*1000,v.Z*1000);
                }
                double cross=Side(tri[0],tri[1],tri[2]);
                // X cross Z is -Y. Normalize the projected triangles to CCW.
                if((top?-cross:cross)<=0)throw new InvalidDataException("Ambiguous mounting face orientation on "+part.Name+".");
                if(top)Array.Reverse(tri);
                Faces.Add(tri);Area+=Math.Abs(cross)/2;
                if(Faces.Count>8192)throw new InvalidDataException("Mounting face exceeds the 8,192 triangle limit.");
                for(int j=0;j<3;j++){
                    if(!edges.Add(new Edge(tri[j],tri[(j+1)%3])))
                        throw new InvalidDataException("Duplicate mounting face edge on "+part.Name+".");
                }
            }
            foreach(var edge in edges)if(!edges.Contains(new Edge(edge.B,edge.A)))Boundary.Add(edge);
            if(Faces.Count==0||Boundary.Count==0||Area<=1e-7)
                throw new InvalidDataException("No measurable flat mounting face on "+part.Name+".");
        }
    }
    static double Side(Point a,Point b,Point p){return Vector.CrossProduct(b-a,p-a);}
    // Intersect two convex triangles with the three half-planes of the clipper.
    static double Overlap(Point[] subject,Point[] clip,Point[] src,Point[] dst){
        Array.Copy(subject,src,3);
        int count=3;
        for(int k=0;k<3;k++){
            Point a=clip[k],b=clip[(k+1)%3],p=src[count-1];
            double dp=Side(a,b,p);
            int next=0;
            for(int j=0;j<count;j++){
                Point q=src[j];double dq=Side(a,b,q);
                if((dp<0&&dq>0)||(dp>0&&dq<0))dst[next++]=p+(q-p)*(dp/(dp-dq));
                if(dq>=0)dst[next++]=q;
                p=q;dp=dq;
            }
            if(next<3)return 0;
            count=next;var swap=src;src=dst;dst=swap;
        }
        double sum=0;
        for(int j=2;j<count;j++)sum+=Side(src[0],src[j-1],src[j]);
        return Math.Abs(sum)*.5;
    }
    static Point Projection(Point p,Point a,Point b){
        var v=b-a;
        return a+v*Math.Max(0,Math.Min(1,Vector.Multiply(p-a,v)/v.LengthSquared));
    }
    void Consider(Point foot,Point edge){
        double d=(foot-edge).Length;
        if(d>=Margin)return;
        Margin=d;FootPoint=foot;EdgePoint=edge;
    }
    static bool Inside(Point p,Point[] t){
        return Side(t[0],t[1],p)>=0&&Side(t[1],t[2],p)>=0&&Side(t[2],t[0],p)>=0;
    }
    void CheckDistance(Edge edge,Point[] t){
        Point a=edge.A,b=edge.B;
        if(Inside(a,t)||Inside(b,t)){Margin=0;return;}
        for(int i=0;i<3;i++){
            Point c=t[i],e=t[(i+1)%3];
            if(Side(a,b,c)*Side(a,b,e)<0&&Side(c,e,a)*Side(c,e,b)<0){Margin=0;return;}
            Consider(c,Projection(c,a,b));
            Consider(Projection(a,c,e),a);Consider(Projection(b,c,e),b);
        }
    }
    public static Bearing Measure(Part foot,Part support,bool transverseZ){
        if(Math.Abs(foot.Lower.Y-support.Upper.Y)>1e-10)
            throw new InvalidDataException("The mounting faces of "+foot.Name+" and "+support.Name+" are at different heights.");
        var a=new Cap(foot,false,foot.Center);var b=new Cap(support,true,foot.Center);
        if((long)a.Faces.Count*(b.Faces.Count+b.Boundary.Count)>1000000)
            throw new InvalidDataException("Mounting check exceeds one million triangle and edge pairs.");
        var src=new Point[8];var dst=new Point[8];
        var result=new Bearing{Margin=double.PositiveInfinity,FootFaces=a.Faces,SeatFaces=b.Faces,
            FootTriangles=a.Faces.Count,SeatTriangles=b.Faces.Count,BoundaryEdges=b.Boundary.Count};
        double area=0;
        foreach(var t in a.Faces){
            foreach(var s in b.Faces)area+=Overlap(t,s,src,dst);
            foreach(var e in b.Boundary)result.CheckDistance(e,t);
        }
        double epsilon=1e-8+1e-11*a.Area;
        if(area>a.Area+epsilon||double.IsNaN(area)||double.IsNaN(result.Margin)||double.IsInfinity(result.Margin))
            throw new InvalidDataException("Overlapping or invalid mounting triangles.");
        bool full=a.Area-area<=epsilon;
        Func<Point,double> coord=p=>transverseZ?p.Y:p.X;
        var lower=a.Faces.SelectMany(t=>t).Select(coord).ToArray();
        var upper=b.Faces.SelectMany(t=>t).Select(coord).ToArray();
        result.Footprint=a.Area;result.Area=area;result.Full=full;
        if(!full)result.Margin=0;
        result.SideGap=Math.Min(lower.Min()-upper.Min(),upper.Max()-lower.Max());
        return result;
    }
}
}
