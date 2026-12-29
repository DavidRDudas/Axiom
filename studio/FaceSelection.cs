using System;
using System.Collections.Generic;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Media.Media3D;

namespace AxiomStudio {
partial class Studio {
    // Studio's OBJ reader expands vertices per triangle. Connect only reversed
    // edges with the same endpoints, never faces that merely meet at one point.
    sealed class SurfacePick {
        public Part Owner;
        public Point3D Point;
        public Vector3D Normal;
        public double Area;
        public GeometryModel3D Overlay;
        public static SurfacePick Create(Part owner,int vertex,Point3D point){
            var p=owner.Mesh.Positions;
            int seed=vertex/3*3;
            var n=Vector3D.CrossProduct(p[seed+1]-p[seed],p[seed+2]-p[seed]);
            n.Normalize();
            var edges=new Dictionary<Tuple<Point3D,Point3D>,int>();
            double tol=Math.Max(1e-12,(owner.Upper-owner.Lower).Length*1e-9);
            for(int i=0;i<p.Count;i+=3){
                var other=Vector3D.CrossProduct(p[i+1]-p[i],p[i+2]-p[i]);other.Normalize();
                if((other-n).Length>1e-7)continue;
                int k=0;
                for(;k<3;k++)if(Math.Abs(Vector3D.DotProduct(n,p[i+k]-p[seed]))>tol)break;
                if(k!=3)continue;
                for(k=0;k<3;k++)edges[Tuple.Create(p[i+k],p[i+(k+1)%3])]=i;
            }
            var result=new SurfacePick{Owner=owner,Normal=n,Point=point};
            var face=new MeshGeometry3D();var remaining=new MeshGeometry3D();
            var seen=new HashSet<int>{seed};
            var stack=new Stack<int>();stack.Push(seed);
            while(stack.Count>0){
                int i=stack.Pop();
                result.Area+=Vector3D.CrossProduct(p[i+1]-p[i],p[i+2]-p[i]).Length*.5;
                for(int k=0;k<3;k++){
                    int adjacent;
                    if(edges.TryGetValue(Tuple.Create(p[i+(k+1)%3],p[i+k]),out adjacent)&&seen.Add(adjacent))
                        stack.Push(adjacent);
                }
            }
            // Partition the display triangles. No offset, z-fighting or model edits.
            for(int i=0;i<p.Count;i+=3){
                var group=seen.Contains(i)?face:remaining;
                for(int k=0;k<3;k++){
                    group.TriangleIndices.Add(group.Positions.Count);group.Positions.Add(p[i+k]);
                }
            }
            face.Freeze();remaining.Freeze();owner.Display.Geometry=remaining;
            result.Overlay=new GeometryModel3D(face,new DiffuseMaterial(B("#FFB348")));
            return result;
        }
    }
    SurfacePick surface;
    bool pickFaces;
    Button faceToggle;
    void FaceMode(bool enabled){
        pickFaces=enabled;
        if(faceToggle!=null)StyleButton(faceToggle,enabled?"#B7F5E3":"#F8FFFFFF","#154A4A","#CFD9E5");
    }
    void ClearSurface(){
        if(surface==null)return;
        world.Children.Remove(surface.Overlay);
        surface.Owner.Display.Geometry=surface.Owner.Mesh;
        surface=null;
    }
    void SelectSurface(Part part,int vertex,Point3D at){
        Select(part.Name);
        surface=SurfacePick.Create(part,vertex,at);
        world.Children.Add(surface.Overlay);
        Panel();
        Message("Face selected   ·   "+Data.F(Math.Round(surface.Area*1e6,3))+" mm²   /   Esc clears selection");
    }
    bool EndFace(){
        if(sketch==null||surface==null||Math.Abs(surface.Normal.Y)<.9999999)return false;
        double y=surface.Point.Y*1000;
        return Math.Abs(y-(surface.Normal.Y>0?sketch.Stock.Depth:0))<1e-6;
    }
    void SurfacePanel(){
        if(surface==null)return;
        Section("Selected face");
        var n=surface.Normal;
        Value("Area",Data.F(Math.Round(surface.Area*1e6,3))+" mm²");
        Value("Normal",String.Format("{0:0.###}, {1:0.###}, {2:0.###}",n.X,n.Y,n.Z));
        Value("Triangles",(surface.Overlay.Geometry as MeshGeometry3D).Positions.Count/3+"");
        if(sketch!=null&&!EndFace())Note("Choose the top or underside of the extrusion to start a cut.");
    }
}
}
