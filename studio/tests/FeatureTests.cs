using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;
using System.Windows.Media.Media3D;
using System.Threading.Tasks;

namespace AxiomStudio {
partial class Studio {
    static SketchPlan SteppedBlock(){
        var p=SketchPlan.Blank();p.Margin=2;
        var s=p.Stock;s.W=100;s.H=60;s.Depth=24;
        s.Corner=EdgeFinish.Fillet;s.CornerSize=6;
        p.Items.Add(new SketchFeature{Shape="Circle",W=28,H=28,Depth=10,X=-20,Add=true,
            Alignment=CenterRule.CenterV,Rim=EdgeFinish.Chamfer,RimSize=2});
        p.Items.Add(new SketchFeature{Shape="Circle",W=18,H=18,Depth=5,Parent=1,Add=true,
            Alignment=CenterRule.Both,Rim=EdgeFinish.Fillet,RimSize=1});
        p.Items.Add(new SketchFeature{Shape="Circle",W=8,H=8,Parent=2,Alignment=CenterRule.Both});
        p.Items.Add(new SketchFeature{Shape="Rectangle",W=26,H=14,Depth=8,X=24,Face=SketchFace.Front,
            Add=true,Alignment=CenterRule.CenterV,Corner=EdgeFinish.Chamfer,CornerSize=2});
        p.Items.Add(new SketchFeature{Shape="Rectangle",W=14,H=6,Parent=4,Face=SketchFace.Front,
            Alignment=CenterRule.Both,Corner=EdgeFinish.Fillet,CornerSize=2});
        p.Items.Add(new SketchFeature{Shape="Circle",W=6,H=6,Depth=9,Face=SketchFace.Right,
            Alignment=CenterRule.Both});
        return p;
    }
    sealed partial class SketchEditor {
        ComboBox FindOption(string label){
            return fields.Children.OfType<DockPanel>().SelectMany(p=>p.Children.OfType<ComboBox>())
                .Single(c=>AutomationProperties.GetName(c)==label);
        }
        public async Task VerifyOptions(Studio host,bool side){
            Dialog.Left=Dialog.Top=-20000;Dialog.WindowStartupLocation=WindowStartupLocation.Manual;
            Dialog.ShowInTaskbar=false;Dialog.Show();
            try{
                await DispatcherIdle();
                if(side){
                    host.Assert(inputs["Center V"].IsEnabled==false&&inputs["Center V"].Text=="12","constrained pad follows its mounting face");
                    FindOption("Corners").SelectedIndex=1;
                    inputs["Corner size"].Text="3";
                    host.Assert(accept.IsEnabled&&Current.Corner==EdgeFinish.Fillet&&Current.Outline().Count==52,"switch pad to four tangent corners");
                    FindOption("Apply to").SelectedIndex=1;
                    host.Assert(accept.IsEnabled&&Current.Outline().Count==16,"individual corner treatment");
                    FindOption("Apply to").SelectedIndex=0;
                    FindOption("Outer rim").SelectedIndex=2;
                    host.Assert(accept.IsEnabled&&Current.Rim==EdgeFinish.Chamfer,"combine rounded sides with a chamfered end");
                    var heading=((DockPanel)Dialog.Content).Children.OfType<Border>().First();
                    ((DockPanel)heading.Child).Children.OfType<Button>().First(b=>AutomationProperties.GetName(b)=="Edges")
                        .RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
                    await DispatcherIdle();
                    host.Assert(scroller.VerticalOffset>0&&scroller.VerticalOffset==scroller.ScrollableHeight,
                        "edges shortcut reveals finish controls");
                    await host.Shot("pad-editor",Dialog);
                }else{
                    FindOption("Sides").SelectedIndex=1;
                    inputs["Width"].Text="45";
                    host.Assert(Current.W==Current.H&&!inputs["Length"].IsEnabled,"equal sides constraint drives length");
                    shape.SelectedItem="Polygon";
                    foreach(var p in new[]{new Point(-32,-17),new Point(31,-14),new Point(31,19),new Point(-32,15)})Begin(Screen(p));
                    node=0;RebuildFields();
                    FindOption("Next edge").SelectedIndex=1;
                    FindOption("Point").SelectedIndex=1;
                    node=1;RebuildFields();
                    FindOption("Next edge").SelectedIndex=2;
                    Begin(Screen(Current.Nodes[1]));Stroke(Screen(new Point(33,-6)));
                    host.Assert(Current.Nodes[0]==new Point(-32,-17)&&Current.Nodes[1]==new Point(33,-17)&&
                        Current.Nodes[2].X==33,"horizontal and vertical solve preserves pinned corner during drag");
                    FindOption("Corners").SelectedIndex=2;
                    inputs["Corner size"].Text="3";
                    host.Assert(accept.IsEnabled&&Current.Edges=="HV--"&&Current.Pins=="L---","polygon rules and chamfers in editor");
                    await host.Shot("polygon-constraints",Dialog);
                }
            }finally{Dialog.Close();}
        }
        static async Task DispatcherIdle(){
            await System.Windows.Threading.Dispatcher.Yield(System.Windows.Threading.DispatcherPriority.ApplicationIdle);
        }
    }
    async Task VerifyFrames(){
        var body=SketchPlan.Blank();body.Stock.Depth=22;body.Stock.X=7;body.Stock.Y=-3;body.Margin=1;
        Assert(await ApplySketch(body),"offset base for plane tests");
        int k=0;
        foreach(SketchFace face in Enum.GetValues(typeof(SketchFace))){
            azimuth=new[]{0,0,0,180,90,-90}[k];
            elevation=k==0?89.9:k==1?-89.9:0;
            Fit();window.UpdateLayout();
            var pt=new[]{new Point3D(.013,.022,.005),new Point3D(.013,0,.005),
                new Point3D(.013,.009,.031),new Point3D(.013,.009,-.025),
                new Point3D(.055,.009,.005),new Point3D(-.041,.009,.005)}[k++];
            Pick(Project(pt,Stage.ActualWidth,Stage.ActualHeight));
            var m=DraftSketch(1,true);var pad=m.Items[1];
            var uv=SketchFeature.Local(face,pt);
            Assert(pad.Face==face&&Math.Abs(pad.X-uv.X*1000)<1e-6&&Math.Abs(pad.Y-uv.Y*1000)<1e-6,"pick projected "+face+" coordinates");
            pad.W=pad.H=8;pad.Depth=5;
            pad.Rim=EdgeFinish.Chamfer;pad.RimSize=1;
            Assert(await ApplySketch(m),"pad facing "+face);
            double extent=pad.AlongX?(pad.Sense>0?Active.Upper.X:-Active.Lower.X):pad.SideWall?
                (pad.Sense>0?Active.Upper.Z:-Active.Lower.Z):(pad.Bottom?-Active.Lower.Y:Active.Upper.Y);
            Assert(Math.Abs(extent*1000-sketch.Start(pad)-5)<1e-6,"extrusion along outward "+face+" normal");
            window.UpdateLayout();
            var end=pt+new Vector3D(pad.AlongX?.005*pad.Sense:0,pad.SideWall?0:.005*pad.Sense,
                pad.SideWall&&!pad.AlongX?.005*pad.Sense:0);
            Pick(Project(end,Stage.ActualWidth,Stage.ActualHeight));
            var drill=DraftSketch(2);
            Assert(drill.Items[2].Parent==1&&drill.Items[2].Face==face,"pick "+face+" pad end for next sketch");
            drill.Items[2].W=drill.Items[2].H=3;drill.Items[2].Alignment=CenterRule.Both;
            Assert(await ApplySketch(drill)&&ClosedPart(Active,"1"),"through cut reaches opposite "+face+" wall");
            await History(true);await History(true);
            Assert(sketch.Items.Count==1&&source==body.Program(),"undo "+face+" feature pair");
        }
        Home();
    }
    async Task FeatureTests(){
        Assert(await LoadModel("","Mounting block",null),"blank feature project");
        var assembly=SteppedBlock();
        SketchFeature repair;
        var reason=assembly.Check(out repair);
        Assert(reason==null,"structured feature checks "+reason);
        Data.Save(Path.Combine(output,"multi.ax"),assembly.Program(),false);
        Assert(await ApplySketch(assembly)&&sketch!=null,"union, through stack, front opening and blind right port");
        Assert(sketch.Items.Count==7&&ClosedPart(Active,"2"),"single genus-two part with seven operations");
        Assert(Math.Abs(Active.Upper.Y-.039)<1e-9&&Math.Abs(Active.Upper.Z-.038)<1e-9,"stack and front pad dimensions");
        Assert(await Export(Path.Combine(output,"multi.glb"))&&await Export(Path.Combine(output,"multi.obj"))
            &&await Export(Path.Combine(output,"multi.stl")),"compound outputs at GLB OBJ and STL precision");
        Message("Mounting block   ·   Select a face or edit a feature in the history");
        await Shot("multi");
        Assert(Data.Load(Sample("mounting-block",".ax"))==source,"bundled mounting block matches fresh generation");
        var padEditor=new SketchEditor(window,sketch.Copy(),4,7);
        await padEditor.VerifyOptions(this,true);
        string baseline=Packed;
        var next=assembly.Copy();next.Stock.Depth=28;next.Items[1].X=-16;
        Assert(await ApplySketch(next)&&sketch.Items[3].X==-16&&sketch.Items[5].Y==14,"parent edits propagate down two attachment chains");
        Assert(Math.Abs(Active.Upper.Y-.043)<1e-9&&Math.Abs(Active.Lower.Y)<1e-9,"reposition stack after base edit");
        await History(true);Assert(baseline==Packed&&sketch!=null,"undo restores exact extended source");
        var path=Path.Combine(output,"multi.ax");
        Assert(await LoadModel(Data.Load(path),"Mounting block",path)&&Packed==baseline&&sketch.Items[2].Parent==1,"round trip numbered supports");
        Assert(SketchPlan.Read(baseline.Replace("Top 1 Pad","Top 2 Pad"))==null,"reject self-parent");
        Assert(SketchPlan.Read(baseline.Replace("Fillet 6","Fillet 9"))==null,"detached finish cannot overwrite source");
        var broken=sketch.Copy();int snapshot=undo.Count;
        broken.Stock.CornerSize=32;
        Assert(!await ApplySketch(broken)&&Packed==baseline&&undo.Count==snapshot,"oversize fillet rejected atomically");
        broken=sketch.Copy();broken.Items[5].Y=0;broken.Items[5].Alignment=CenterRule.Free;
        Assert(!await ApplySketch(broken)&&Packed==baseline,"off-pad slot rejected");
        broken=sketch.Copy();broken.Items[6].Depth=30;
        Assert(!await ApplySketch(broken)&&Packed==baseline,"perpendicular interference rejected");
        broken=sketch.Copy();
        Assert(broken.Remove(1)!=null&&broken.Items.Count==7,"support deletion blocked with descendants");
        Assert(broken.Remove(3)==null&&broken.Items[4].Parent==3,"renumber references after independent removal");
        var entry=sketch.Copy();
        entry.Items[6].Rim=EdgeFinish.Chamfer;entry.Items[6].RimSize=1;
        Assert(await ApplySketch(entry)&&sketch.Items[6].Lip==1,"blind side port entry chamfer");
        Assert(await Export(Path.Combine(output,"entry.stl")),"entry chamfer STL");
        var mouth=SketchPlan.Blank();mouth.Stock.Depth=15;
        mouth.Items.Add(new SketchFeature{Shape="Circle",X=40,W=10,H=10,Bottom=true,
            Rim=EdgeFinish.Fillet,RimSize=2});
        Assert(mouth.Check(out repair)!=null&&repair.W==100,"entry fillet clearance includes the widened mouth");
        mouth.Items[0]=repair;
        Assert(await ApplySketch(mouth)&&ClosedPart(Active,"1"),"underside fillet on through hole");
        var rim=scene.Find("part").Mesh.Positions;
        Assert(rim.Any(p=>Math.Abs(p.Y)<1e-8&&Math.Abs(p.X-.047)<1e-8)&&
            rim.Any(p=>Math.Abs(p.Y-.015)<1e-8&&Math.Abs(p.X-.045)<1e-8),"only the entry expands");
        Assert(await ApplySketch(padEditor.Model)&&ClosedPart(Active,"2"),"rebuild combined corner and outer rim");
        var polygon=new SketchEditor(window,SketchPlan.Blank(),0,0);
        await polygon.VerifyOptions(this,false);
        Assert(await ApplySketch(polygon.Model)&&sketch.Stock.Edges=="HV--"&&sketch.Stock.Pins=="L---","geometric constraints reopen with polygon");
        var locked=sketch.Stock.Copy();
        locked.Constrain(3,locked.Nodes[3],'-',true);
        var prior=locked.Nodes.ToArray();bool conflict=false;
        try{locked.Constrain(3,locked.Nodes[3],'H',true);}catch(ArgumentException){conflict=true;}
        Assert(conflict&&prior.SequenceEqual(locked.Nodes),"conflicting pins rejected without moving points");
        await VerifyFrames();
        Assert(await LoadModel(Data.Load(Sample("plate-sketch",".ax")),"v1",null)&&sketch!=null&&sketch.Program()==source,"legacy plate still round trips");
    }
}
}
