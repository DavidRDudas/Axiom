using System;
using System.Collections.Generic;
using System.Linq;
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
        public Patch3 Patch;
        public string Problem;
        public static SurfacePick Create(Part owner,int vertex,Point3D point,bool display=true){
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
            face.Freeze();remaining.Freeze();
            try{result.Patch=Patch3.Read(owner,face,n);}catch(ArgumentException ex){result.Problem=ex.Message;}
            if(!display)return result;
            owner.Display.Geometry=remaining;
            result.Overlay=new GeometryModel3D(face,new DiffuseMaterial(B("#FFB348")));
            return result;
        }
    }
    SurfacePick surface;
    bool pickFaces;
    Button faceToggle;
    // A WPF hit can fall through a shared cap vertex. Intersect the original
    // double-precision rest triangles including their boundary, without moving
    // the requested pixel. Ray depth is measured along camera.forward.
    void PickRestFace(Point pixel){
        var ray=forward+right*((pixel.X-Stage.ActualWidth/2)/scale)
            +up*((Stage.ActualHeight/2-pixel.Y)/scale);
        var origin=camera.Position;
        double nearest=camera.FarPlaneDistance;
        Part hit=null;int vertex=0;
        foreach(var part in scene.Parts){
            if(hidden.Contains(part.Name))continue;
            var v=part.Mesh.Positions;
            for(int i=0;i<v.Count;i+=3){
                var a=v[i];var e1=v[i+1]-a;var e2=v[i+2]-a;
                var h=Vector3D.CrossProduct(ray,e2);
                double det=Vector3D.DotProduct(e1,h);
                if(det<=0)continue;
                var from=origin-a;
                double u=Vector3D.DotProduct(from,h),eps=det*1e-10;
                if(u < -eps||u>det+eps)continue;
                var q=Vector3D.CrossProduct(from,e1);
                double w=Vector3D.DotProduct(ray,q);
                if(w < -eps||u+w>det+eps)continue;
                double t=Vector3D.DotProduct(e2,q)/det;
                if(t>=camera.NearPlaneDistance&&t<nearest){
                    nearest=t;hit=part;vertex=i;
                }
            }
        }
        if(hit==null)Select(null);
        else SelectSurface(hit,vertex,origin+ray*nearest);
    }
    void FaceMode(bool enabled){
        pickFaces=enabled;
        if(faceToggle!=null)StyleButton(faceToggle,enabled?"#B7F5E3":"#F8FFFFFF","#154A4A","#CFD9E5");
    }
    void ClearSurface(){
        if(surface==null)return;
        world.Children.Remove(surface.Overlay);
        surface.Owner.Display.Geometry=surface.Owner.Mesh;
        surface=null;chosenEdge=null;DrawEdge();
    }
    void SelectSurface(Part part,int vertex,Point3D at){
        Select(part.Name);
        surface=SurfacePick.Create(part,vertex,at);
        world.Children.Add(surface.Overlay);
        if(surface.Patch!=null)chosenEdge=surface.Patch.Edges.OrderBy(e=>e.Distance((Vector3D)at*1000)).FirstOrDefault();
        Panel();
        Message("Face selected   ·   "+Data.F(Math.Round(surface.Area*1e6,3))+" mm²   /   Esc clears selection");
    }
    bool EndFace(){
        SketchFace side;int parent;
        return SketchPlane(out side,out parent);
    }
    bool SketchPlane(out SketchFace side,out int parent){
        side=SketchFace.Top;parent=0;
        if(sketch==null||surface==null||sketch.Seed!=null||sketch.Items.Any(f=>f.Picked))return false;
        var n=surface.Normal;
        if(Math.Abs(n.Y)>.9999999)side=n.Y>0?SketchFace.Top:SketchFace.Bottom;
        else if(sketch.Stock.Round||sketch.Stock.Polygon)return false;
        else if(Math.Abs(n.Z)>.9999999)side=n.Z>0?SketchFace.Front:SketchFace.Back;
        else if(Math.Abs(n.X)>.9999999)side=n.X>0?SketchFace.Right:SketchFace.Left;
        else return false;
        var probe=new SketchFeature{Face=side};
        var p=surface.Point;
        double station=1000*probe.Sense*(probe.AlongX?p.X:probe.SideWall?p.Z:p.Y);
        Point uv=SketchFeature.Local(side,p);
        for(int i=sketch.Items.Count-1;i>=0;i--){
            var f=sketch.Items[i];
            if(i!=0&&(!f.Add||f.Face!=side))continue;
            probe.Parent=i;
            if(Math.Abs(sketch.Start(probe)-station)>1e-6)continue;
            if(i!=0&&!SketchPlan.Contains(f,new Point(uv.X*1000,uv.Y*1000)))continue;
            parent=i;return true;
        }
        return false;
    }
    void SurfacePanel(){
        if(surface==null)return;
        Section("Selected face");
        var n=surface.Normal;
        Value("Area",Data.F(Math.Round(surface.Area*1e6,3))+" mm²");
        Value("Normal",String.Format("{0:0.###}, {1:0.###}, {2:0.###}",n.X,n.Y,n.Z));
        Value("Triangles",(surface.Overlay.Geometry as MeshGeometry3D).Positions.Count/3+"");
        if(surface.Problem!=null)Note(surface.Problem);
        if(CanPick())EdgeOptions();
        if(sketch!=null){
            SketchFace side;int parent;
            if(SketchPlane(out side,out parent))Value("Sketch plane",side+"  ·  "+(parent==0?"Base":"Pad "+(parent+1)));
            else if(surface.Patch!=null)Value("Sketch plane","Selected face");
        }
    }
}
}
