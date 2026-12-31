using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Windows;
using System.Windows.Media.Media3D;

namespace AxiomStudio {
// Coordinates in this layer are millimetres. Only OBJ positions use metres.
sealed class Plane3 {
    public Vector3D O,N;
    public double Span;
    public List<List<Point>> Loops=new List<List<Point>>();
    public Vector3D U {
        get{
            var u=new Vector3D(N.Z,0,-N.X);
            return u.Length<1e-12?new Vector3D(1,0,0):u/u.Length;
        }
    }
    public Vector3D V {get{return Vector3D.CrossProduct(N,U);}}
    public Point Local(Vector3D p){
        return new Point(Vector3D.DotProduct(p-O,U),Vector3D.DotProduct(p-O,V));
    }
    public Vector3D World(Point p){return O+U*p.X+V*p.Y;}
    public string Place(string solid){
        double pitch=Math.Atan2(Math.Sqrt(N.X*N.X+N.Z*N.Z),N.Y);
        double yaw=Math.Atan2(-U.Z,U.X);
        return solid+" | rotate("+Data.F(pitch*180/Math.PI)+"deg, "+Data.F(yaw*180/Math.PI)+
            "deg, 0deg) | translate("+SketchFeature.Length(O.X)+", "+SketchFeature.Length(O.Y)+", "+SketchFeature.Length(O.Z)+")";
    }
    public SketchFeature Support(){
        return new SketchFeature{Shape="Polygon",Nodes=Loops[0]};
    }
    public bool Fits(SketchFeature f,double margin){
        var contour=f.Outline(f.Add?0:-f.Lip);
        // A cut entry may be wider than its nominal outline. Verify both
        // containment directions so a small existing bore cannot disappear.
        if(!Inside(Loops[0],contour[0]))return false;
        foreach(var loop in Loops){
            if(loop!=Loops[0]&&(Inside(loop,contour[0])||Inside(contour,loop[0])))return false;
            for(int i=0;i<loop.Count;i++){
                Point a=loop[i],b=loop[(i+1)%loop.Count];
                for(int j=0;j<contour.Count;j++){
                    Point c=contour[j],d=contour[(j+1)%contour.Count];
                    if(SketchPlan.Crosses(a,b,c,d)||SketchPlan.Distance(a,c,d)+1e-8<margin||
                        SketchPlan.Distance(c,a,b)+1e-8<margin)return false;
                }
            }
        }
        return true;
    }
    static bool Inside(List<Point> loop,Point p){
        bool inside=false;
        for(int i=0;i<loop.Count;i++){
            Point a=loop[i],b=loop[(i+1)%loop.Count];
            if((a.Y>p.Y)!=(b.Y>p.Y)&&a.X+(b.X-a.X)*(p.Y-a.Y)/(b.Y-a.Y)>p.X)inside=!inside;
        }
        return inside;
    }
    public static double Area(List<Point> p){
        double a=0;
        for(int i=0;i<p.Count;i++)a+=Vector.CrossProduct((Vector)p[i],(Vector)p[(i+1)%p.Count]);
        return a/2;
    }
    public static string F(double x){return x.ToString("R",CultureInfo.InvariantCulture);}
    public static string Vec(Vector3D v){return F(v.X)+" "+F(v.Y)+" "+F(v.Z);}
    public static Vector3D Vec(string[] a,int i){return new Vector3D(Data.Parse(a[i]),Data.Parse(a[i+1]),Data.Parse(a[i+2]));}
    public string Save(){
        return Vec(O)+" "+Vec(N)+" "+F(Span)+" "+String.Join(" ",Loops.Select(loop=>
            loop.Count+" "+String.Join(" ",loop.Select(p=>F(p.X)+" "+F(p.Y)))));
    }
    public static Plane3 Load(string[] a,int i){
        if(a.Length<i+14||a.Length>12500)throw new ArgumentException("Invalid support size.");
        var p=new Plane3{O=Vec(a,i),N=Vec(a,i+3),Span=Data.Parse(a[i+6])};i+=7;
        if(Math.Abs(p.N.Length-1)>1e-8||p.O.Length>1e6||p.Span<=0||p.Span>1e6)
            throw new ArgumentException("Invalid support frame.");
        int total=0;
        while(i<a.Length){
            int n;
            if(!int.TryParse(a[i++],out n)||n<3||n>4096-total||a.Length-i<2*n)
                throw new ArgumentException("Invalid support loop.");
            total+=n;var loop=new List<Point>();
            for(int k=0;k<n;k++){
                var q=new Point(Data.Parse(a[i++]),Data.Parse(a[i++]));
                if(((Vector)q).Length>1e6)throw new ArgumentException("Invalid support boundary.");
                loop.Add(q);
            }
            p.Loops.Add(loop);
        }
        return p;
    }
}

// Extract only boundary half-edges of the connected planar patch. Twin
// triangles supply the second outward normal for a dihedral operation.
sealed class Patch3 {
    public Plane3 Plane;
    public List<Blend3> Edges=new List<Blend3>();
    public static Patch3 Read(Part owner,MeshGeometry3D patch,Vector3D normal){
        var vertices=patch.Positions;
        if(vertices.Count>750000)throw new ArgumentException("Select a patch below 250,000 triangles.");
        var sides=new HashSet<Tuple<Point3D,Point3D>>();
        for(int i=0;i<vertices.Count;i+=3)for(int k=0;k<3;k++){
            var a=vertices[i+k];var b=vertices[i+(k+1)%3];
            if(!sides.Remove(Tuple.Create(b,a)))sides.Add(Tuple.Create(a,b));
        }
        if(sides.Count>4096)throw new ArgumentException("Select a face with at most 4096 boundary segments.");
        var next=new Dictionary<Point3D,Point3D>();
        var adjacent=new Dictionary<Point3D,Vector3D>();
        foreach(var e in sides){
            if(next.ContainsKey(e.Item1))throw new ArgumentException("Ambiguous face boundary.");
            next.Add(e.Item1,e.Item2);
        }
        var p=owner.Mesh.Positions;
        var plane=new Plane3{N=normal,O=(Vector3D)vertices[0]*1000};
        for(int i=0;i<p.Count;i+=3)for(int k=0;k<3;k++){
            var b=p[i+k];var a=p[i+(k+1)%3];Point3D end;
            plane.Span=Math.Max(plane.Span,Vector3D.DotProduct(normal,plane.O-(Vector3D)b*1000));
            if(next.TryGetValue(a,out end)&&end==b){
                var n=Vector3D.CrossProduct(a-b,p[i+(k+2)%3]-b);n.Normalize();adjacent[a]=n;
            }
        }
        var bounds=Rect.Empty;
        foreach(var pt in next.Keys)bounds.Union(plane.Local((Vector3D)pt*1000));
        plane.O=plane.World(new Point(bounds.X+bounds.Width*.5,bounds.Y+bounds.Height*.5));
        var result=new Patch3{Plane=plane};
        // Traverse in vertex order, independent of hash enumeration.
        foreach(var start in vertices){
            if(!next.ContainsKey(start))continue;
            var loop=new List<Point3D>();var a=start;
            do{
                if(!next.ContainsKey(a)||!adjacent.ContainsKey(a))throw new ArgumentException("This boundary is open.");
                loop.Add(a);var b=next[a];next.Remove(a);a=b;
            }while(a!=start);
            for(int i=loop.Count-1;i>=0&&loop.Count>3;i--){
                var b=loop[i];var prev=loop[(i+loop.Count-1)%loop.Count];var c=loop[(i+1)%loop.Count];
                if((adjacent[b]-adjacent[prev]).Length<1e-7&&Vector3D.DotProduct(b-prev,c-b)>0&&
                   Vector3D.CrossProduct(b-prev,c-b).Length<1e-8*(b-prev).Length*(c-b).Length)loop.RemoveAt(i);
            }
            var uv=loop.Select(v=>plane.Local((Vector3D)v*1000)).ToList();
            plane.Loops.Add(uv);
            for(int i=0;i<loop.Count;i++){
                var b=loop[i];var c=loop[(i+1)%loop.Count];
                var edge=new Blend3{A=(Vector3D)b*1000,B=(Vector3D)c*1000,N=normal,M=adjacent[b]};
                var t=(edge.B-edge.A)/edge.Length;
                edge.StartSlope=Blend3.Slope(-t,adjacent[loop[(i+loop.Count-1)%loop.Count]]);
                edge.EndSlope=Blend3.Slope(t,adjacent[c]);
                if(edge.Turn>1e-6&&edge.Turn<Math.PI-1e-6)result.Edges.Add(edge);
            }
            var ring=Blend3.Ring(plane,uv,loop.Select(q=>adjacent[q]).ToArray());
            if(ring!=null)result.Edges.Insert(0,ring);
        }
        plane.Loops=plane.Loops.OrderByDescending(l=>Plane3.Area(l)).ToList();
        if(plane.Loops.Count==0||Plane3.Area(plane.Loops[0])<=0||plane.Span<=0)
            throw new ArgumentException("A closed planar support is required.");
        return result;
    }
}
}
