using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;
using System.Windows.Media.Media3D;

namespace AxiomStudio {
partial class Studio {
    static SketchFeature WindowContour(){
        var f=new SketchFeature{Shape="Polygon",Edges="HVHV",Pins="L---"};
        f.Nodes.AddRange(new[]{new Point(-16,-7),new Point(16,-7),new Point(16,7),new Point(-16,7)});
        f.Curves[0]=new CurveSpan(new Vector(9,-7),new Vector(-9,-7));
        f.Curves[1]=new CurveSpan(-7);
        f.Curves[2]=new CurveSpan(new Vector(-9,7),new Vector(9,7));
        f.Curves[3]=new CurveSpan(-7);
        f.Relate(new List<SketchRelation>{R(RelationKind.Distance,0,1,32),R(RelationKind.Distance,1,2,14)});
        return f;
    }
    static SketchPlan RailStock(){
        var m=SketchPlan.Blank();
        m.Stock.W=112;m.Stock.H=58;m.Stock.Depth=14;m.Margin=2;
        return m;
    }
    void CheckDiagnosis(){
        var f=WindowContour();
        Assert(f.Degrees==0&&f.Dependent.Length==0,"independent dimensions");
        var proposal=f.Relations.Concat(new[]{R(RelationKind.Distance,1,0,35)}).ToList();
        ConstraintIssue issue=null;
        try{f.Relate(proposal);}catch(ConstraintIssue ex){issue=ex;}
        Assert(issue!=null&&issue.Code=="inconsistent_dimensions"&&issue.RelationIds.SequenceEqual(new[]{1,3})&&
            f.Relations.Count==2,"opposite ordering identifies contradictory distances R1 and R3");
        proposal[2]=R(RelationKind.Distance,1,0,32);f.Relate(proposal);
        Assert(f.Dependent.SequenceEqual(new[]{3})&&f.Degrees==0,"redundant dimensions keep local rank");
        f=WindowContour();var prior=f.Nodes.ToArray();
        issue=null;
        try{f.Relate(f.Relations.Concat(new[]{R(RelationKind.Distance,0,2,37)}).ToList());}catch(ConstraintIssue ex){issue=ex;}
        Assert(issue!=null&&issue.Code=="relaxation_found"&&issue.Relaxations.Contains(3)&&
            issue.Trials==3&&prior.SequenceEqual(f.Nodes),"incompatible diagonal suggests a verified relaxation without committing");
        issue=null;
        try{f.Relate(new List<SketchRelation>{R(RelationKind.OffsetV,0,1,5)});}catch(ConstraintIssue ex){issue=ex;}
        Assert(issue!=null&&issue.Code=="linked_offset","offset versus horizontal alignment");
        issue=null;
        try{f.Relate(new List<SketchRelation>{R(RelationKind.OffsetU,0,-1,25)});}catch(ConstraintIssue ex){issue=ex;}
        Assert(issue!=null&&issue.Code=="fixed_dimension","fixed origin offset diagnosis");
    }
    sealed partial class SketchEditor {
        public async Task VerifySpans(Studio host){
            Dialog.Left=Dialog.Top=-20000;Dialog.WindowStartupLocation=WindowStartupLocation.Manual;
            Dialog.ShowInTaskbar=false;Dialog.Show();
            try{
                await DispatcherIdle();
                var f=Current;
                FindOption("Segment").SelectedItem="Line";
                host.Assert(f.Segment(0)==null&&accept.IsEnabled,"switch a span to a line");
                FindOption("Segment").SelectedItem="Cubic spline";
                inputs["Start ΔU"].Text="9";inputs["Start ΔV"].Text="-7";
                inputs["End ΔU"].Text="-9";inputs["End ΔV"].Text="-7";
                host.Assert(f.Segment(0).Kind==SegmentKind.Spline&&accept.IsEnabled,"set cubic span by four offsets");
                var h=HandlesFor(f).First();
                host.Assert(Begin(Screen(h))&&movingHandle==0,"select spline handle");
                Stroke(Screen(h+new Vector(1,-1)));
                host.Assert(f.Curves[0].Out==new Vector(10,-8)&&f.Nodes[0]==new Point(-16,-7)&&accept.IsEnabled,"drag control moves only handle");
                Stroke(Screen(h));
                node=1;RebuildFields();
                FindOption("Segment").SelectedItem="Line";FindOption("Segment").SelectedItem="Arc";
                inputs["Arc rise"].Text="-7";
                var rise=HandlesFor(f).Single();Begin(Screen(rise));Stroke(Screen(rise+new Vector(2,0)));
                host.Assert(f.Curves[1].Rise==-9&&accept.IsEnabled,"edit signed arc sagitta on canvas");
                Stroke(Screen(rise));
                node=0;RebuildFields();FrameSheet(true);
                await DispatcherIdle();await host.Shot("curve-editor",Dialog);
                var value=fields.Children.OfType<Grid>().SelectMany(p=>p.Children.OfType<TextBox>())
                    .Single(c=>AutomationProperties.GetName(c)=="Relation value");
                value.Text="41";
                fields.Children.OfType<Button>().Single(b=>AutomationProperties.GetName(b)=="Add relation")
                    .RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
                host.Assert(status.Text.Contains("R1")&&status.Text.Contains("R3")&&f.Relations.Count==2,"editor names conflicting rule and keeps original");
                await host.Shot("diagnosis",Dialog);
            }finally{Dialog.Close();}
        }
    }
    async Task SaveFixture(string name){
        Data.Save(Path.Combine(output,name+".ax"),source,false);
        foreach(var ext in new[]{"glb","obj","stl"})Assert(await Export(Path.Combine(output,name+"."+ext)),name+" "+ext);
    }
    Blend3 PickFrontRim(){
        PickAt(new Vector3D(1,14,26),new Vector3D(0,1,0));
        return surface.Patch.Edges.Single(q=>q.Count==0&&Math.Abs(q.A.Z-29)<1e-5&&Math.Abs(q.B.Z-29)<1e-5);
    }
    async Task RunDialog(bool variable){
        bool rejected=false,applied=false;
        var task=window.Dispatcher.BeginInvoke(new Action(()=>{
            var dialog=window.OwnedWindows.OfType<Window>().Single(w=>w.Title=="Edge finish");
            dialog.Left=dialog.Top=-20000;dialog.ShowInTaskbar=false;
            try{
                var root=(StackPanel)dialog.Content;
                var settings=root.Children.OfType<StackPanel>().Single();
                var selections=settings.Children.OfType<DockPanel>().SelectMany(p=>p.Children.OfType<ComboBox>()).ToArray();
                var sizes=settings.Children.OfType<Grid>().SelectMany(p=>p.Children.OfType<TextBox>()).ToArray();
                var apply=root.Children.OfType<DockPanel>().SelectMany(p=>p.Children.OfType<Button>())
                    .Single(b=>AutomationProperties.GetName(b)=="Apply finish");
                root.Children.OfType<Grid>().SelectMany(p=>p.Children.OfType<TextBox>()).Single().Text=variable?"2":"6";
                if(variable){
                    selections[1].SelectedIndex=1;sizes[0].Text="-1";rejected=!apply.IsEnabled;
                    sizes[0].Text="6";sizes[1].Text="3";
                }else{
                    selections[0].SelectedIndex=3;sizes[2].Text="4";rejected=!apply.IsEnabled;sizes[2].Text="11";
                }
                applied=apply.IsEnabled;
                if(applied)apply.RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
            }finally{if(dialog.IsVisible)dialog.Close();}
        }));
        Actions.Children.OfType<Button>().Single(b=>AutomationProperties.GetName(b)=="Fillet or chamfer edge")
            .RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
        await task;
        for(int i=0;i<1500&&busy;i++)await Task.Delay(10);
        var f=sketch.Items.Last();
        Assert(rejected&&applied&&!busy&&(variable?f.MiddleRadius==6&&f.EndRadius==3:
            f.Chain!=null&&f.Chain.Count==4&&f.Chain.Junction==11),"finish dialog rejects bad size, applies "+(variable?"variable radii":"connected rim"));
    }
    async Task CurveTests(){
        CheckDiagnosis();
        var m=RailStock();var windowCut=WindowContour();m.Items.Add(windowCut);
        var pts=windowCut.Outline();
        Assert(pts.Contains(new Point(23,0))&&pts.Contains(new Point(-23,0))&&pts.Contains(new Point(0,12.25))&&
            pts.Contains(new Point(0,-12.25)),"arc and cubic midpoints including closing arc");
        var crossed=m.Copy();crossed.Items[1].Curves[0]=new CurveSpan(new Vector(9,40),new Vector(-9,40));
        SketchFeature repair;
        Assert(crossed.Check(out repair)!=null,"sampled self-crossing rejected");
        var major=new List<Point>();new CurveSpan(15).Append(new Point(-10,0),new Point(10,0),major);
        Assert(major.Max(v=>v.X)>10&&major.Contains(new Point(0,15)),"major arc spans more than a semicircle");
        var smooth=windowCut.Copy();smooth.Curves[1]=new CurveSpan(new Vector(3,3),new Vector(1,-1));smooth.Smooth(1);
        Assert(smooth.Curves[1].Out == -smooth.Curves[0].In,"match first derivative across adjacent splines");
        await LoadModel("","Flow plate",null);
        await new SketchEditor(window,m.Copy(),1,2).VerifySpans(this);
        foreach(var x in new[]{-39,39})m.Items.Add(new SketchFeature{Shape="Circle",X=x,W=8.6,H=8.6,Rim=EdgeFinish.Chamfer,RimSize=1.5});
        Assert(await ApplySketch(m)&&ClosedPart(Active,"3"),"curved window and two chamfered bores");
        Assert(sketch.Items[1].Curves.Count==4&&sketch.Program()==source,"v4 exact regeneration");
        var baseline=source;var e=PickFrontRim();var run=EdgeRun.Ordered(surface.Patch,e);
        var finish=EdgeFeature(e,EdgeFinish.Fillet,6);
        finish.Chain=new EdgeRun(run,4,11);m=sketch.Copy();m.Items.Add(finish);
        Assert(await ApplySketch(m)&&ClosedPart(Active,"3")&&sketch.Items[4].Chain.Count==4,"connected rim with smooth upright corners");
        await SaveFixture("flow");string complete=source;
        azimuth=26;elevation=39;Fit();Message("Flow plate   ·   Select a feature to edit");
        await Shot("flow");
        Assert(Data.Load(Sample("flow-plate",".ax"))==complete,"bundled flow plate matches fresh export");
        var broken=sketch.Copy();broken.Items[4].CornerSize=12;int changes=undo.Count;
        Assert(!await ApplySketch(broken)&&Packed==complete&&undo.Count==changes,"invalid junction radius rolls back");
        await History(true);Assert(source==baseline,"chain undo restores curved cuts");
        await History(false);Assert(source==complete,"chain redo regenerates all four corners");
        Assert(SketchPlan.Read(complete.Replace("# span 1 0","# span 1 9"))==null&&
            SketchPlan.Read(complete.Replace("# chain 4 4","# chain 4 8"))==null,"invalid curve and chain indices rejected");
        var taller=sketch.Copy();taller.Stock.Depth=18;
        Assert(await ApplySketch(taller)&&Math.Abs(sketch.Items[4].Chain.Cap.O.Y-18)<1e-5,"rim follows edited height");
        var longer=sketch.Copy();longer.Stock.W=130;
        Assert(await ApplySketch(longer)&&Math.Abs(sketch.Items[4].Blend.Length-130)<1e-6,"chain follows both resized endpoints");
        await LoadModel("","Blend tests",null);
        Assert(await ApplySketch(RailStock()),"simple chain stock");e=PickFrontRim();
        run=EdgeRun.Ordered(surface.Patch,e);
        var pair=sketch.Copy();finish=EdgeFeature(e,EdgeFinish.Fillet,5);
        finish.Chain=new EdgeRun(run,2,0);pair.Items.Add(finish);
        Assert(await ApplySketch(pair)&&ClosedPart(Active,"0"),"two fillets meet at a miter");
        await SaveFixture("paired");
        await History(true);
        var chamfer=pair.Copy();chamfer.Items[1].Corner=EdgeFinish.Chamfer;
        Assert(await ApplySketch(chamfer)&&ClosedPart(Active,"0"),"two connected chamfers");
        await History(true);
        var varying=sketch.Copy();var variable=EdgeFeature(e,EdgeFinish.Fillet,2);
        variable.MiddleRadius=6;variable.EndRadius=3;varying.Items.Add(variable);
        Assert(await ApplySketch(varying)&&ClosedPart(Active,"0"),"varying edge loft");
        Assert(sketch.Items[1].RadiusAt(.25)==4&&sketch.Items[1].RadiusAt(.75)==4.5,"radius law quarter stations");
        await SaveFixture("varying");
        Assert(Data.Load(Sample("variable-fillet",".ax"))==source,"bundled variable fillet reproduced");
        var exceed=sketch.Copy();exceed.Items[1].MiddleRadius=1000;
        Assert(!await ApplySketch(exceed)&&sketch.Items[1].MiddleRadius==6,"variable section budget rejects without changing stock");
        await History(true);PickFrontRim();await RunDialog(true);
        await History(true);PickFrontRim();await RunDialog(false);
        var tilted="blank = box(70mm,24mm,46mm) | rotate(19deg, 28deg, -13deg)\n";
        Assert(await LoadModel(tilted,"Rotated chain",null),"load rotated blank");
        var part=scene.Parts.Single();var vertices=part.Mesh.Positions;
        var n=Vector3D.CrossProduct(vertices[1]-vertices[0],vertices[2]-vertices[0]);n.Normalize();
        PickAt(Vector3D.DotProduct((Vector3D)vertices[0]*1000,n)*n,n);
        var start=surface.Patch.Edges.First();
        var rotated=SketchPlan.FromSource(source,part);var r=EdgeFeature(start,EdgeFinish.Fillet,3);
        r.Chain=new EdgeRun(EdgeRun.Ordered(surface.Patch,start),4,7);rotated.Items.Add(r);
        Assert(await ApplySketch(rotated)&&ClosedPart(Active,"0"),"round all four corners on a compound rotation");
        Assert(await Export(Path.Combine(output,"rotated-rim.stl")),"rotated chain print precision");
    }
}
}
