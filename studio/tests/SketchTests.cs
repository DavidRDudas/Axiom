using System;
using System.IO;
using System.Linq;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Media.Media3D;

namespace AxiomStudio {
partial class Studio {
    sealed partial class SketchEditor {
        public async Task Exercise(Studio host){
            Dialog.WindowStartupLocation=WindowStartupLocation.Manual;
            Dialog.Left=-20000;Dialog.Top=-20000;Dialog.ShowInTaskbar=false;Dialog.Show();
            try{
                await host.Shot("sketch-open",Dialog);
                shape.SelectedItem="Polygon";
                foreach(var p in new[]{new Point(-38,-20),new Point(38,-20),new Point(38,20),new Point(-38,20)})
                    Begin(Screen(p));
                host.Assert(accept.IsEnabled&&Current.Nodes.Count==4,"draw a closed four-edge sketch");
                Begin(Screen(Current.Nodes[2]));Stroke(Screen(new Point(22,16)));
                host.Assert(Current.Nodes[2]==new Point(22,16),"move a polygon vertex");
                shape.SelectedItem="Circle";
                Begin(Screen(new Point(1.1,1.9)));Stroke(Screen(new Point(11,2)));
                host.Assert(Current.W==20&&Current.X==1&&Current.Y==2,"grid snapped center and radius");
                shape.SelectedItem="Rectangle";
                Begin(Screen(new Point(-43,-26)));Stroke(Screen(new Point(43,26)));
                inputs["Min. margin"].Text="5";
                inputs["Height"].Text="NaN";
                host.Assert(!accept.IsEnabled,"non-finite dimension blocks commit");
                inputs["Height"].Text="8";
                host.Assert(accept.IsEnabled&&Current.W==86&&Current.H==52,"rectangle dimensions from drag");
                Model.Items.Add(new SketchFeature{Shape="Circle",W=10,H=10,X=-40});
                Model.Items.Add(new SketchFeature{Shape="Circle",W=10,H=10,X=40});
                Refresh();
                host.Assert(!accept.IsEnabled&&fix.IsVisible&&repair.W==100,"repair proposal leaves exact edge margin");
                await host.Shot("repair-preview",Dialog);
                fix.RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
                host.Assert(accept.IsEnabled&&Model.Stock.W==100&&Model.Items[2].X==40,"apply repair preserves both hole centers");
            }finally{Dialog.Close();}
        }
    }
    async Task SketchTests(){
        Assert(await LoadModel("","Blank",null),"empty sketch document");
        var editor=new SketchEditor(window,DraftSketch(0),0,0);
        await editor.Exercise(this);
        var design=editor.Model;
        var baseOnly=design.Copy();baseOnly.Items.RemoveRange(1,2);
        Assert(await ApplySketch(baseOnly)&&sketch!=null&&pickFaces&&Dirty&&undo.Count==1,"extrude profile into editable solid");
        window.UpdateLayout();
        var target=new Point3D(.012,.008,-.004);
        Pick(Project(target,Stage.ActualWidth,Stage.ActualHeight));
        Assert(EndFace()&&surface.Normal.Y>.99&&Math.Abs(surface.Area-.0052)<1e-10,"ray pick spans both top triangles");
        var cut=DraftSketch(1);
        Assert(cut.Items[1].X==12&&cut.Items[1].Y==4,"face hit sets local cut center");
        await Shot("selected-face");
        var old=Active;
        Pick(Project(new Point3D(0,.004,.026),Stage.ActualWidth,Stage.ActualHeight));
        Assert(surface!=null&&EndFace()&&Math.Abs(surface.Normal.Z-1)<1e-8,"side face accepts a sketch");
        var side=DraftSketch(1,true);
        Assert(side.Items[1].Add&&side.Items[1].Face==SketchFace.Front&&side.Items[1].Y==4,
            "front pick maps to an outward pad in the X Y plane");
        Select(null);
        Assert(surface==null&&old.Display.Geometry==old.Mesh,"clearing face restores original geometry");
        Assert(await ApplySketch(design)&&ClosedPart(scene.Find("part"),"2"),"two through cuts after repair");
        var drilled=Packed;
        var recessed=design.Copy();
        recessed.Items.Add(new SketchFeature{Shape="Rectangle",W=38,H=24,Depth=3});
        Assert(await ApplySketch(recessed)&&ClosedPart(scene.Find("part"),"2"),"blind pocket preserves both through cuts");
        Assert(surface==null&&sketch.Items.Count==4,"history shows base and cuts after rebuild");
        await Shot("features");
        string final=Packed;
        var invalid=recessed.Copy();invalid.Items[1].X=39;
        int count=undo.Count;
        Assert(!await ApplySketch(invalid)&&Packed==final&&undo.Count==count,"overlapping cut refused atomically");
        invalid=recessed.Copy();invalid.Stock.Depth=2;
        Assert(!await ApplySketch(invalid)&&Packed==final&&undo.Count==count,"earlier edit cannot pierce a pocket");
        var changed=recessed.Copy();changed.Stock.Depth=12;
        Assert(await ApplySketch(changed)&&Math.Abs(scene.Box.SizeY-.012)<1e-9&&sketch.Items[3].Depth==3,"changing extrusion rebuilds top pocket");
        await History(true);Assert(Packed==final&&sketch.Stock.Depth==8,"undo restores feature history");
        await History(true);Assert(Packed==drilled&&sketch.Items.Count==3,"undo pocket");
        await History(false);Assert(Packed==final&&sketch.Items.Count==4,"redo pocket");
        var path=Path.Combine(output,"sketch.ax");
        Data.Save(path,Packed,false);
        Assert(await LoadModel(Data.Load(path),"sketch",path)&&sketch.Items.Count==4&&!Dirty,"reopen source with editable feature history");
        Assert(SketchPlan.Read(final+"# user note\n")==null&&SketchPlan.Read(final.Replace("8mm","9mm"))==null,
            "hand-edited source is protected against history overwrite");
        Assert(await Export(Path.Combine(output,"sketch.stl"))&&await Export(Path.Combine(output,"sketch.glb"))&&
            await Export(Path.Combine(output,"sketch.obj")),"export bracket to STL GLB OBJ");
        var stl=File.ReadAllBytes(Path.Combine(output,"sketch.stl"));
        Assert(stl.Length==84+50*scene.Triangles&&BitConverter.ToUInt32(stl,80)==scene.Triangles,"binary STL facet count");
        var other=recessed.Copy();other.Items[3].Bottom=true;
        Assert(await ApplySketch(other)&&sketch.Items[3].Bottom,"bottom pocket");
        var poly=SketchPlan.Blank();poly.Stock.Shape="Polygon";
        poly.Stock.Nodes.AddRange(new[]{new Point(0,0),new Point(0,40),new Point(15,40),
            new Point(15,18),new Point(50,18),new Point(50,0)});
        poly.Items.Add(new SketchFeature{Shape="Circle",X=8,Y=30,W=6,H=6});
        Assert(await ApplySketch(poly)&&ClosedPart(scene.Find("part"),"1"),"clockwise concave outline with hole");
        SketchFeature fix;
        poly.Items[1].X=20;
        Assert(poly.Check(out fix)!=null&&fix==null,"refuse cut in concave notch");
        poly.Items.Clear();poly=SketchPlan.Blank();poly.Stock.Shape="Circle";poly.Stock.W=20;
        poly.Items.Add(new SketchFeature{Shape="Circle",X=6,W=6,H=6});
        Assert(poly.Check(out fix)!=null&&fix.W>24,"round repair accounts for faceting");
        poly.Items[0]=fix;
        Assert(await ApplySketch(poly)&&sketch.Stock.Round,"round repaired extrusion");
    }
}
}
