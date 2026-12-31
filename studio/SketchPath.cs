using System;
using System.Collections.Generic;
using System.Linq;
using System.Windows;
using System.Windows.Media.Media3D;

namespace AxiomStudio {
// Preview follows the same oriented dihedral and turning limits as the native
// mesh operation. The engine checks both surface fans before changing geometry.
sealed class CreasePath {
    public readonly List<Vector3D> Nodes;
    public bool Closed {get{return Nodes[0]==Nodes[Nodes.Count-1];}}
    CreasePath(List<Vector3D> nodes){Nodes=nodes;}
    public Vector3D Middle(){
        double total=0;
        for(int i=1;i<Nodes.Count;i++)total+=(Nodes[i]-Nodes[i-1]).Length;
        double left=total*.5;
        for(int i=1;i<Nodes.Count;i++){
            var v=Nodes[i]-Nodes[i-1];
            if(left<=v.Length)return Nodes[i-1]+v*(left/v.Length);
            left-=v.Length;
        }
        return Nodes.Last();
    }
    public string Save(){return String.Join(" ",Nodes.Select(Plane3.Vec));}
    public static CreasePath Load(string[] a){
        if(a.Length<12||a.Length>6150||a.Length%3!=0)throw new ArgumentException("Invalid curve record.");
        var list=new List<Vector3D>();
        for(int i=3;i<a.Length;i+=3){
            var p=Plane3.Vec(a,i);
            if(p.Length>1e6||i>3&&(p-list.Last()).Length<1e-7)throw new ArgumentException("Invalid curve segment.");
            list.Add(p);
        }
        return new CreasePath(list);
    }
    static Vector3D Unit(Vector3D p){p.Normalize();return p;}
    public static CreasePath Trace(Part part,Blend3 edge){
        if(edge.Turn<25*Math.PI/180)return null;
        var pts=part.Mesh.Positions;
        var a=edge.A;var b=edge.B;
        if(edge.Count>0){
            double t=2*Math.PI/edge.Count;var r=b-a;
            a=b;b=edge.A+Math.Cos(t)*r+Math.Sin(t)*Vector3D.CrossProduct(edge.N,r);
        }
        var p0=pts.FirstOrDefault(p=>((Vector3D)p*1000-a).Length<1e-5);
        var p1=pts.FirstOrDefault(p=>((Vector3D)p*1000-b).Length<1e-5);
        if(((Vector3D)p0*1000-a).Length>=1e-5||((Vector3D)p1*1000-b).Length>=1e-5)return null;
        var normals=new Dictionary<Tuple<Point3D,Point3D>,Vector3D>();
        for(int i=0;i<pts.Count;i+=3){
            var n=Unit(Vector3D.CrossProduct(pts[i+1]-pts[i],pts[i+2]-pts[i]));
            for(int j=0;j<3;j++)normals[Tuple.Create(pts[i+j],pts[i+(j+1)%3])]=n;
        }
        var next=new Dictionary<Point3D,List<Point3D>>();
        foreach(var pair in normals){
            var u=pair.Key.Item1;var v=pair.Key.Item2;
            Vector3D other;
            if(!normals.TryGetValue(Tuple.Create(v,u),out other)||Vector3D.DotProduct(pair.Value,other)>=.9063077870366499)continue;
            bool inner=Vector3D.DotProduct(Vector3D.CrossProduct(pair.Value,other),v-u)<0;
            if(inner!=edge.Inside)continue;
            if(!next.ContainsKey(u))next[u]=new List<Point3D>();
            next[u].Add(v);
        }
        if(!next.ContainsKey(p0)||!next[p0].Contains(p1))return null;
        var path=new List<Point3D>{p0,p1};var visited=new HashSet<Point3D>(path);
        for(int pass=0;pass<2;pass++){
            if(pass==1)path.Reverse();
            while(true){
                var end=path.Last();var dir=Unit(end-path[path.Count-2]);
                var choices=next[end].Where(p=>Vector3D.DotProduct(dir,Unit(p-end))>=.7880107536067219).ToList();
                if(choices.Count==0)break;
                if(choices.Count!=1)return null;
                var c=choices[0];
                if(pass==0&&c==p0){
                    path.Add(c);return new CreasePath(path.Select(q=>(Vector3D)q*1000).ToList());
                }
                if(path.Count>=2048||!visited.Add(c))return null;
                path.Add(c);
            }
        }
        path.Reverse();
        return path.Count<3?null:new CreasePath(path.Select(q=>(Vector3D)q*1000).ToList());
    }
}
sealed partial class SketchFeature {
    public CreasePath Path3;
    public string PathProgram(string input){
        var a=Path3.Nodes[0];var b=Path3.Nodes[1];
        var values=new[]{CornerSize,Variable?MiddleRadius:CornerSize,Variable?EndRadius:CornerSize,
            a.X,a.Y,a.Z,b.X,b.Y,b.Z};
        return "blend_path("+input+", "+String.Join(", ",values.Select(v=>Plane3.F(v)+"mm"))+")";
    }
    public void CheckCurve(){
        if(Chain!=null||FootRadius!=0||Corner!=EdgeFinish.Fillet)
            throw new ArgumentException("Follow curve needs one continuous fillet.");
        if(Path3.Closed&&Variable&&CornerSize!=EndRadius)
            throw new ArgumentException("The start and end radii of a closed curve must agree.");
        if(CornerSize<.01||Variable&&(!(MiddleRadius>=.01&&MiddleRadius<=10000)||!(EndRadius>=.01&&EndRadius<=10000)))
            throw new ArgumentException("Enter curve radii from 0.01 to 10000 mm.");
    }
}
}
