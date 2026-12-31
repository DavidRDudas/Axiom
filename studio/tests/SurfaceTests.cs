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
    async Task CurveDialog(double start,double middle,double end,bool closed){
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
                var scope=choices["Apply to"];
                scope.SelectedIndex=scope.Items.Count-1;
                Assert(scope.SelectedItem.ToString()=="Follow curve","trace option present");
                choices["Radius mode"].SelectedIndex=1;
                root.Children.OfType<Grid>().SelectMany(p=>p.Children.OfType<TextBox>()).Single().Text=Data.F(start);
                boxes["Midpoint radius"].Text="-1";
                Assert(!apply.IsEnabled,"curve dialog rejects negative radius");
                boxes["Midpoint radius"].Text=Data.F(middle);
                if(!closed)boxes["End radius"].Text=Data.F(end);
                Assert(boxes["End radius"].IsEnabled!=closed&&boxes["End radius"].Text==Data.F(end),"closed seam linked, open end free");
                var overlay=N<Canvas>("EdgeOverlay");
                Assert(overlay.Children.OfType<TextBlock>().Count()==(closed?2:3)&&
                    overlay.Children.OfType<System.Windows.Shapes.Polyline>().Single().Points.Count>=3,"crease preview and radius stations");
                Assert(apply.IsEnabled,"curve ready");
                apply.RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
            }finally{if(dialog.IsVisible)dialog.Close();}
        }));
        Actions.Children.OfType<Button>().Single(b=>AutomationProperties.GetName(b)=="Fillet or chamfer edge")
            .RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
        await task;
        for(int i=0;i<2000&&busy;i++)await Task.Delay(10);
        Assert(!busy&&sketch!=null&&sketch.Items.Last().Path3!=null&&sketch.Items.Last().MiddleRadius==middle,"curve applied via dialog");
    }
    async Task BandTests(){
        string example=Data.Load(Sample("contour-wheel",".ax"));
        string raw=example.Split('\n').Single(line=>line.StartsWith("blank = revolve("))+"\n";
        Assert(await LoadModel(raw,"Contour wheel",null),"curved wheel blank");
        var points=scene.Parts[0].Mesh.Positions;
        int i=Enumerable.Range(0,points.Count/3).Select(j=>j*3).First(j=>
            Enumerable.Range(j,3).Count(k=>Math.Abs(points[k].Y-.018)<1e-8&&points[k].X>.0379&&points[k].Z<=0)==2&&
            Enumerable.Range(j,3).Any(k=>points[k].Y>.01800001));
        var normal=Vector3D.CrossProduct(points[i+1]-points[i],points[i+2]-points[i]);
        normal.Normalize();
        PickAt(((Vector3D)points[i]+(Vector3D)points[i+1]+(Vector3D)points[i+2])*(1000.0/3),normal);
        chosenEdge=surface.Patch.Edges.Single(e=>Math.Abs(e.A.Y-18)<1e-6&&Math.Abs(e.B.Y-18)<1e-6);
        await CurveDialog(2,6,2,true);
        Assert(ClosedPart(Active,"0")&&sketch.Items[1].Path3.Nodes.Count==97,"both curved supports rebuilt");
        string saved=source;
        await SaveFixture("wheel");
        var original=SketchPlan.Read(example);
        Assert(original!=null&&original.Items[1].Path3.Nodes.Zip(sketch.Items[1].Path3.Nodes,(a,b)=>(a-b).Length).Max()<1e-6,"wheel library follows the same path");
        azimuth=42;elevation=22;Fit();Message("Contour wheel   ·   2 to 6 mm across two curved flanks");
        await Shot("wheel");
        var edit=sketch.Copy();edit.Items[1].MiddleRadius=10;
        int count=undo.Count;
        Assert(!await ApplySketch(edit)&&source==saved&&undo.Count==count,"out-of-range contact preserves history");
        edit=sketch.Copy();edit.Items[1].MiddleRadius=4;
        Assert(await ApplySketch(edit)&&ClosedPart(Active,"0"),"move the contact across several rows");
        await History(true);Assert(source==saved,"undo curved support edit");
    }
    async Task SpiralTests(){
        string example=Data.Load(Sample("spiral-fin",".ax"));
        string raw=example.Split('\n').Single(line=>line.StartsWith("blank = loft("))+"\n";
        Assert(await LoadModel(raw,"Spiral fin",null),"twisted loft with irregular spacing");
        var points=scene.Parts[0].Mesh.Positions;
        int i=Enumerable.Range(0,points.Count/3).Select(j=>j*3).First(j=>
            Enumerable.Range(j,3).Count(k=>points[k].Y<.00301&&points[k].X>.01798)==2);
        var normal=Vector3D.CrossProduct(points[i+1]-points[i],points[i+2]-points[i]);
        normal.Normalize();
        PickAt(((Vector3D)points[i]+(Vector3D)points[i+1]+(Vector3D)points[i+2])*(1000.0/3),normal);
        chosenEdge=surface.Patch.Edges.Single(e=>e.A.X>17.98&&e.B.X>17.98);
        bool forward=chosenEdge.B.Y>chosenEdge.A.Y;
        await CurveDialog(forward?2:3,6,forward?3:2,false);
        Assert(ClosedPart(Active,"0")&&sketch.Items[1].Path3.Nodes.Count==33,"fillet over twisted patches");
        string saved=source;
        Assert(example==source,"spiral example regenerates from the picked crease");
        await SaveFixture("spiral");
        azimuth=116;elevation=42;Fit();Message("Spiral fin   ·   65° twist with a variable edge radius");
        await Shot("spiral");
        var edit=sketch.Copy();edit.Items[1].MiddleRadius=4;
        Assert(await ApplySketch(edit)&&ClosedPart(Active,"0"),"reduce spiral midpoint");
        int count=undo.Count;
        string previous=source;
        edit=sketch.Copy();edit.Items[1].MiddleRadius=10;
        Assert(!await ApplySketch(edit)&&source==previous&&undo.Count==count,"spiral runout rolls back");
        await History(true);Assert(source==saved,"undo restores spiral");
        await History(false);Assert(source==previous,"redo restores spiral edit");
    }
    async Task SurfaceTests(){
        await SpiralTests();
        await BandTests();
        string raw="blank = sweep(4, -13mm,-16mm,13mm,-16mm,13mm,16mm,-13mm,16mm,-80mm,20mm,0mm,-66mm,20mm,0mm,-52mm,20mm,0mm,-38mm,22mm,-1mm,-24mm,26mm,-4mm,-10mm,31mm,-8mm,4mm,35mm,-11mm,18mm,37mm,-12mm,32mm,37mm,-10mm,46mm,35mm,-6mm,60mm,33mm,0mm,74mm,33mm,6mm,88mm,34mm,11mm)\n";
        Assert(await LoadModel(raw,"Swept rail",null),"spatial rail source");
        PickAt(new Vector3D(-74,33,10),new Vector3D(0,1,0));
        chosenEdge=surface.Patch.Edges.First(e=>Math.Abs(e.A.Z-16)<1e-6&&Math.Abs(e.B.Z-16)<1e-6);
        Assert(CreasePath.Trace(surface.Owner,chosenEdge).Nodes.Count==13,"nonplanar path passes twelve segments");
        bool forward=chosenEdge.B.X>chosenEdge.A.X;
        await CurveDialog(forward?2:3,7,forward?3:2,false);
        Assert(ClosedPart(Active,"0")&&sketch.Program()==source&&source.Contains("blend_path("),"v6 source regenerates the spatial blend");
        string rail=source;await SaveFixture("rail");
        Assert(Data.Load(Sample("swept-rail",".ax"))==source,"swept-rail matches newly evaluated history");
        int prior=undo.Count;
        var failed=sketch.Copy();failed.Items[1].MiddleRadius=48;
        Assert(!await ApplySketch(failed)&&source==rail&&undo.Count==prior,"folding strip rolls back");
        var changed=sketch.Copy();changed.Items[1].MiddleRadius=4;
        Assert(await ApplySketch(changed)&&sketch.Items[1].MiddleRadius==4,"edit curve station after rebuilding");
        await History(true);Assert(source==rail,"undo restores entire rail");
        await History(false);Assert(sketch.Items[1].MiddleRadius==4,"redo reapplies station");
        await History(true);
        azimuth=25;elevation=32;Fit();Message("Swept rail   ·   Select the curve to edit its radius");
        await Shot("rail");
        DrawCrease(sketch.Items[1].Path3);
        await Shot("rail-path");
        Assert(SketchPlan.Read(rail.Replace("# path 1 ","# path 8 "))==null,"invalid curve index refused");

        Assert(await LoadModel("blank = cylinder(30mm,36mm,64)\n","Curved rim",null),"round flange loaded");
        PickAt(new Vector3D(2,18,2),new Vector3D(0,1,0));
        chosenEdge=surface.Patch.Edges.First(e=>e.Count==64);
        await CurveDialog(2,5,2,true);
        Assert(sketch.Items[1].Path3.Closed&&sketch.Items[1].Path3.Nodes.Count==65,"circular crease traced once");
        await SaveFixture("flange");
        Assert(Data.Load(Sample("curved-flange",".ax"))==source,"curved-flange matches newly evaluated history");
        failed=sketch.Copy();failed.Items[1].EndRadius=4;
        Assert(!await ApplySketch(failed)&&sketch.Items[1].EndRadius==2,"seam mismatch refused without replacement");

        var body="body = box(94mm,30mm,64mm) | translate(0mm,15mm,0mm)\n"+
            "blank = difference(union(body,box(114mm,9mm,84mm)|translate(0mm,4mm,0mm)),box(30mm,9mm,27mm)|translate(45mm,16mm,29mm),box(20mm,6mm,80mm)|translate(0mm,16mm,0mm))\n";
        Assert(await LoadModel(body,"Window housing",null),"interrupted walls loaded");
        PickAt(new Vector3D(1,30,28),new Vector3D(0,1,0));
        chosenEdge=surface.Patch.Edges.Single(e=>Math.Abs(e.A.Z-32)<1e-5&&Math.Abs(e.B.Z-32)<1e-5);
        var cap=EdgeRun.Ordered(surface.Patch,chosenEdge);
        var drops=StopPreview(cap,surface.Owner);
        Assert(Math.Abs(drops[1]-9.5)<1e-6&&Math.Abs(drops[2]-21.5)<1e-6,"opening and shelf stops preview independently");
        await RimDialog(4,true);
        Assert(ClosedPart(Active,"1")&&sketch.Program()==source,"tunnel survives four branches");
        await SaveFixture("housing");
        Assert(Data.Load(Sample("window-housing",".ax"))==source,"window-housing matches newly evaluated history");
        azimuth=32;elevation=27;Fit();Message("Window housing   ·   One branch stops at the opening");
        await Shot("housing");
        string housing=source;prior=undo.Count;
        failed=sketch.Copy();failed.Items.Last().FootRadius=18;
        Assert(!await ApplySketch(failed)&&undo.Count==prior&&source==housing,"foot cannot overrun opening");
        changed=sketch.Copy();changed.Items.Last().FootRadius=6;
        Assert(await ApplySketch(changed)&&ClosedPart(Active,"1"),"edit branch foot without filling tunnel");
        await History(true);Assert(source==housing,"undo restores exact interrupted shape");
    }
}
}
