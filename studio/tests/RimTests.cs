using System;
using System.IO;
using System.Linq;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;
using System.Windows.Media.Media3D;

namespace AxiomStudio {
partial class Studio {
    async Task RimDialog(int count,bool closed){
        bool accepted=false;
        var task=window.Dispatcher.BeginInvoke(new Action(()=>{
            var dialog=window.OwnedWindows.OfType<Window>().Single(w=>w.Title=="Edge finish");
            dialog.Left=dialog.Top=-20000;dialog.ShowInTaskbar=false;
            try{
                var root=(StackPanel)dialog.Content;
                var settings=root.Children.OfType<StackPanel>().Single();
                var boxes=settings.Children.OfType<Grid>().SelectMany(p=>p.Children.OfType<TextBox>()).ToDictionary(AutomationProperties.GetName);
                var choices=settings.Children.OfType<DockPanel>().SelectMany(p=>p.Children.OfType<ComboBox>()).ToDictionary(AutomationProperties.GetName);
                var apply=root.Children.OfType<DockPanel>().SelectMany(p=>p.Children.OfType<Button>())
                    .Single(b=>AutomationProperties.GetName(b)=="Apply finish");
                choices["Apply to"].SelectedIndex=count-1;
                choices["Radius mode"].SelectedIndex=1;
                root.Children.OfType<Grid>().SelectMany(p=>p.Children.OfType<TextBox>()).Single().Text=closed?"3":"2";
                boxes["Midpoint radius"].Text="6";
                if(!closed)boxes["End radius"].Text="3";
                Assert(boxes["End radius"].IsEnabled!=closed&&boxes["End radius"].Text=="3","rim end linked only on closed loops");
                boxes["Junction radius"].Text="2";
                Assert(!apply.IsEnabled,"dialog detects pinched branch");
                boxes["Junction radius"].Text="10";boxes["Foot radius"].Text="-1";
                Assert(!apply.IsEnabled,"dialog refuses negative branch end");
                boxes["Foot radius"].Text="4";
                Assert(apply.IsEnabled,"three arm controls enabled");
                Assert(N<Canvas>("EdgeOverlay").Children.OfType<System.Windows.Shapes.Line>().Count()==(closed?count:count-1),"preview shows each upright");
                accepted=true;
                apply.RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
            }finally{if(dialog.IsVisible)dialog.Close();}
        }));
        Actions.Children.OfType<Button>().Single(b=>AutomationProperties.GetName(b)=="Fillet or chamfer edge")
            .RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
        await task;
        for(int i=0;i<2000&&busy;i++)await Task.Delay(10);
        Assert(accepted&&!busy&&sketch.Items.Last().Coupled&&sketch.Items.Last().FootRadius==4,"dialog applied connected variable radii");
    }
    static SketchFeature RimHole(double x,double y){
        return new SketchFeature{Shape="Circle",X=x,Y=y,W=9,H=9};
    }
    void StartRim(double z){
        PickAt(new Vector3D(1,20,z-3),new Vector3D(0,1,0));
        chosenEdge=surface.Patch.Edges.Single(e=>e.Count==0&&Math.Abs(e.A.Z-z)<1e-5&&Math.Abs(e.B.Z-z)<1e-5);
        DrawEdge();
    }
    async Task RimTests(){
        await LoadModel("","Branch plate",null);
        var m=RailStock();m.Stock.Depth=20;
        m.Items.Add(RimHole(-30,0));m.Items.Add(RimHole(30,0));
        Assert(await ApplySketch(m),"stock with two bores");
        string blank=source;
        StartRim(29);
        await RimDialog(2,false);
        Assert(ClosedPart(Active,"2")&&source.Contains("blend_rim(")&&source==sketch.Program(),"two-edge junction retains both holes and regenerates");
        await SaveFixture("branch");
        string branch=source;
        Assert(Data.Load(Sample("branch-plate",".ax"))==branch,"branch plate matches newly evaluated history");
        Assert(SketchPlan.Read(branch.Replace("# foot 3 4","# foot 3 -1"))==null,"refuse malformed foot");
        int prior=undo.Count;
        var fail=sketch.Copy();fail.Items[1].X=49;fail.Items[2].X=-30;
        Assert(!await ApplySketch(fail)&&source==branch&&undo.Count==prior,"nearby bore stops trim without mutation");
        var bigger=sketch.Copy();bigger.Stock.Depth=26;bigger.Stock.W=118;
        Assert(await ApplySketch(bigger)&&Math.Abs(sketch.Items[3].Chain.Cap.Span-26)<1e-5&&
            Math.Abs(sketch.Items[3].Blend.Length-118)<1e-5,"rim follows stock width and height");
        await History(true);Assert(source==branch,"undo returns original branch");
        await History(true);Assert(source==blank,"undo removes all three arms");
        await History(false);Assert(source==branch,"redo restores entire branch");
        var miters=sketch.Copy();var f=miters.Items[3];f.Chain=new EdgeRun(f.Chain.Cap,2,0);f.FootRadius=0;
        Assert(await ApplySketch(miters)&&ClosedPart(Active,"2"),"variable miter retains original sharp upright");
        await SaveFixture("miter");

        await LoadModel("","Elbow plate",null);
        m=SketchPlan.Blank();m.Margin=2;m.Stock.Shape="Polygon";m.Stock.Depth=20;
        m.Stock.Nodes.AddRange(new[]{new Point(-55,-35),new Point(55,-35),new Point(55,-5),new Point(5,-5),new Point(5,35),new Point(-55,35)});
        m.Items.Add(RimHole(-39,-20));m.Items.Add(RimHole(39,-20));m.Items.Add(RimHole(-10,20));
        Assert(await ApplySketch(m)&&ClosedPart(Active,"3"),"L profile and three bores");
        StartRim(35);
        await RimDialog(6,true);
        string elbow=source;
        Assert(Data.Load(Sample("elbow-plate",".ax"))==elbow,"elbow plate matches newly evaluated history");
        Assert(ClosedPart(Active,"3")&&sketch.Items[4].Chain.Reflex&&elbow==sketch.Program(),"all six branches including the inside turn");
        await SaveFixture("elbow");
        azimuth=31;elevation=36;Fit();Message("Elbow plate   ·   Select the rim in feature history");
        await Shot("elbow");
        fail=sketch.Copy();fail.Items[4].EndRadius=4;prior=undo.Count;
        Assert(!await ApplySketch(fail)&&source==elbow&&undo.Count==prior,"reject discontinuous radius at the seam");
        fail=sketch.Copy();fail.Items[4].FootRadius=18;
        Assert(!await ApplySketch(fail)&&source==elbow&&undo.Count==prior,"overlapping branch feet preserve the model");
        var edit=sketch.Copy();edit.Items[4].FootRadius=6;
        Assert(await ApplySketch(edit)&&sketch.Items[4].FootRadius==6&&ClosedPart(Active,"3"),"edit branch foot after reopening history");
        await History(true);Assert(source==elbow,"undo restores curved inner wall");
        await History(true);
        PickAt(new Vector3D(17,20,10),new Vector3D(0,1,0));
        var edge=surface.Patch.Edges.Single(e=>e.Count==0&&Math.Abs(e.A.Z-5)<1e-5&&Math.Abs(e.B.Z-5)<1e-5);
        var inner=EdgeFeature(edge,EdgeFinish.Fillet,3);
        inner.Chain=new EdgeRun(EdgeRun.Ordered(surface.Patch,edge),2,7);
        inner.MiddleRadius=6;inner.EndRadius=4;inner.FootRadius=3;
        m=sketch.Copy();m.Items.Add(inner);
        Assert(await ApplySketch(m)&&ClosedPart(Active,"3"),"isolated inside branch");
        await SaveFixture("reflex");
        var same=sketch.Copy();same.Items.Last().MiddleRadius=0;same.Items.Last().EndRadius=0;same.Items.Last().FootRadius=0;
        Assert(await ApplySketch(same)&&ClosedPart(Active,"3"),"constant fillet on an inside turn");
        var tilted="blank = box(70mm,24mm,46mm) | rotate(19deg, 28deg, -13deg)\n";
        Assert(await LoadModel(tilted,"Rotated branches",null),"rotated source");
        var part=scene.Parts.Single();var vertices=part.Mesh.Positions;
        var n=Vector3D.CrossProduct(vertices[1]-vertices[0],vertices[2]-vertices[0]);n.Normalize();
        PickAt(Vector3D.DotProduct((Vector3D)vertices[0]*1000,n)*n,n);
        var start=surface.Patch.Edges.First();var rotated=SketchPlan.FromSource(source,part);
        var r=EdgeFeature(start,EdgeFinish.Fillet,2);r.MiddleRadius=4;r.EndRadius=2;r.FootRadius=3;
        r.Chain=new EdgeRun(EdgeRun.Ordered(surface.Patch,start),4,7);rotated.Items.Add(r);
        Assert(await ApplySketch(rotated)&&ClosedPart(Active,"0"),"variable branches around a rotated cap");
        Assert(await Export(Path.Combine(output,"tilted-branch.stl")),"rotated branch STL precision");
    }
}
}
