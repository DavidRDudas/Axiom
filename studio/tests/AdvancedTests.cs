using System;
using System.IO;
using System.Linq;
using System.Collections.Generic;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Media.Media3D;
using System.Windows.Controls;
using System.Windows.Automation;

namespace AxiomStudio {
partial class Studio {
    void PickAt(Vector3D p,Vector3D n){
        azimuth=Math.Atan2(n.X,n.Z)*180/Math.PI;
        elevation=Math.Asin(n.Y)*180/Math.PI;
        FaceMode(true);Fit();window.UpdateLayout();
        Pick(Project((Point3D)(p*.001),Stage.ActualWidth,Stage.ActualHeight));
        Assert(CanPick()&&(surface.Normal-n).Length<1e-6,"picked face "+n);
    }
    static SketchRelation R(RelationKind kind,int a,int b,double value=0){return new SketchRelation(kind,a,b,value);}
    sealed partial class SketchEditor {
        public async Task VerifyDimensions(Studio host){
            Dialog.Left=Dialog.Top=-20000;Dialog.WindowStartupLocation=WindowStartupLocation.Manual;
            Dialog.ShowInTaskbar=false;Dialog.Show();
            try{
                await DispatcherIdle();
                var target=fields.Children.OfType<DockPanel>().SelectMany(p=>p.Children.OfType<StackPanel>())
                    .SelectMany(p=>p.Children.OfType<DockPanel>()).First();
                target.Children.OfType<TextBox>().Single().Text="82";
                target.Children.OfType<Button>().Single().RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
                host.Assert(accept.IsEnabled&&Math.Abs((Current.Nodes[0]-Current.Nodes[1]).Length-82)<1e-5,"dimension edited through relation controls");
                FindOption("Relation").SelectedItem="Parallel";
                FindOption("Reference").SelectedIndex=2;
                fields.Children.OfType<Button>().Single(b=>AutomationProperties.GetName(b)=="Add relation")
                    .RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
                host.Assert(accept.IsEnabled&&Current.Relations.Count==6&&Current.Degrees==0,"dependent constraint keeps rank");
                scroller.UpdateLayout();scroller.ScrollToVerticalOffset(relations.TranslatePoint(new Point(),(UIElement)scroller.Content).Y);
                await DispatcherIdle();await host.Shot("solver",Dialog);
            }finally{Dialog.Close();}
        }
    }
    void NumericRelations(){
        var f=new SketchFeature{Shape="Polygon",Nodes=new List<Point>{new Point(0,0),new Point(24,1),new Point(20,19),new Point(2,21)}};
        f.Relate(new List<SketchRelation>{R(RelationKind.Coincident,0,-1),R(RelationKind.OffsetU,0,1,24),R(RelationKind.OffsetV,0,1,0),
            R(RelationKind.Perpendicular,0,1),R(RelationKind.Mirror,2,3),R(RelationKind.OffsetV,1,2,20)});
        Assert(f.Degrees==0&&(f.Nodes[2]-new Point(24,20)).Length<1e-5&&(f.Nodes[3]-new Point(24,-20)).Length<1e-5,
            "simultaneous offsets, perpendicularity, mirror and origin");
        var pts=new[]{new Point(-12,0),new Point(12,0),new Point(-2,1),new Point(2,8)};
        var line=new SketchSolver(pts,"","LL--",new[]{R(RelationKind.Midpoint,2,0),R(RelationKind.Tangent,3,0,6)});
        var result=line.Solve();
        Assert(line.Freedom==1&&((Vector)result[2]).Length<1e-5&&Math.Abs(result[3].Y-6)<1e-5,"point at midpoint and line tangent to construction circle");
        var diag=new SketchSolver(pts,"","LL--",new[]{new SketchRelation(RelationKind.OnLine,3,0,0,-1,2)});
        var fit=diag.Solve();
        Assert(Math.Abs(Vector.CrossProduct(fit[3]-fit[0],fit[2]-fit[0]))<1e-5,"arbitrary point pair defines a construction line");
    }
    async Task AdvancedTests(){
        NumericRelations();
        var poly=SketchPlan.Blank();var s=poly.Stock;
        s.Shape="Polygon";s.Depth=20;
        s.Nodes.AddRange(new[]{new Point(-40,-20),new Point(36,-20),new Point(33,21),new Point(-41,18)});
        s.Constrain(0,s.Nodes[0],'H',true);
        var constraints=new List<SketchRelation>{
            R(RelationKind.Distance,0,1,80),R(RelationKind.Parallel,0,2),R(RelationKind.Angle,0,1,70),
            R(RelationKind.EqualLength,0,2),R(RelationKind.Distance,1,2,40)};
        s.Relate(constraints);
        Assert(s.Degrees==0&&(s.Nodes[0]-new Point(-40,-20)).Length<1e-9&&
            Math.Abs(s.Nodes[2].X-40-40*Math.Cos(70*Math.PI/180))<1e-6,"fully defined skew parallelogram");
        var old=s.Nodes.ToArray();bool failed=false;
        try{s.Relate(constraints.Concat(new[]{R(RelationKind.Distance,0,1,46)}).ToList());}catch(ArgumentException){failed=true;}
        Assert(failed&&s.Nodes.SequenceEqual(old)&&s.Relations.Count==5,"inconsistent dimension is atomic");
        s.Constrain(1,new Point(61,-20),'-',false);
        Assert(Math.Abs(s.Nodes[1].X-40)<1e-6,"constrained drag preserves length");
        Assert(await LoadModel("","Angled bracket",null)&&await ApplySketch(poly)&&sketch!=null,"v3 constrained polygon applied");
        Assert(sketch.Stock.Relations.Count==5&&SketchPlan.Read(source.Replace("Distance 0 1 80","Distance 0 1 60"))==null,
            "solver relations round trip and reject tampering");
        await new SketchEditor(window,sketch.Copy(),0,1).VerifyDimensions(this);
        var a=s.Nodes[1];var b=s.Nodes[2];Vector u=b-a;u.Normalize();
        var normal=new Vector3D(u.Y,0,u.X);
        var mid=new Vector3D((a.X+b.X)/2,10,-(a.Y+b.Y)/2);
        PickAt(mid,normal);
        var corner=surface.Patch.Edges.First(q=>Math.Abs(q.Turn-Math.PI/2)>.01);
        var shaped=sketch.Copy();shaped.Items.Add(EdgeFeature(corner,EdgeFinish.Fillet,2));
        Assert(await ApplySketch(shaped)&&ClosedPart(Active,"0"),"non-right dihedral fillet");
        await History(true);PickAt(mid,normal);
        var next=DraftSketch(1,true);var boss=next.Items[1];
        boss.Alignment=CenterRule.Both;boss.W=boss.H=12;boss.Depth=7;
        Assert(boss.Plane!=null&&boss.Plane.Loops.Count==1&&Math.Abs(boss.Plane.Support().Bounds().W-40)<1e-5,"oblique support bounds");
        Assert(await ApplySketch(next)&&sketch.Items[1].Plane!=null,"pad on nonrectangular side");
        Assert(Math.Abs(Active.Mesh.Positions.Max(q=>Vector3D.DotProduct((Vector3D)q*1000-mid,normal))-7)<1e-5,"measured outward pad height");
        PickAt(mid+normal*7,normal);
        var hole=DraftSketch(2);hole.Margin=1;hole.Items[2].W=hole.Items[2].H=5;
        hole.Items[2].Depth=11;hole.Items[2].Alignment=CenterRule.Both;
        Assert(await ApplySketch(hole)&&ClosedPart(Active,"0"),"blind hole normal to oblique pad");
        var editAngle=sketch.Copy();
        var revised=editAngle.Stock.Relations.ToList();revised[2]=R(RelationKind.Angle,0,1,60);
        editAngle.Stock.Relate(revised);
        Assert(await ApplySketch(editAngle)&&Math.Abs(sketch.Items[1].Plane.N.X-Math.Sqrt(.75))<1e-5&&
            (sketch.Items[1].Plane.N-sketch.Items[2].Plane.N).Length<1e-5,"changing the angle reorients pad and pocket");
        await History(true);
        var snapshot=Packed;int count=undo.Count;
        var stale=sketch.Copy();stale.Stock.Depth=5;
        Assert(!await ApplySketch(stale)&&Packed==snapshot&&undo.Count==count,"stale attachment rolled back");
        PickAt(new Vector3D(0,20,0),new Vector3D(0,1,0));
        var e=surface.Patch.Edges.OrderBy(x=>x.Distance(new Vector3D(0,20,20))).First();
        Assert(Math.Abs(e.Length-80)<1e-6&&!e.Inside,"picked straight boundary");
        chosenEdge=e;DrawEdge();
        azimuth=38;elevation=35;Fit();await Shot("boundary");
        var blend=sketch.Copy();blend.Items.Add(EdgeFeature(e,EdgeFinish.Fillet,3));
        Assert(await ApplySketch(blend)&&sketch.Items[3].Blend!=null,"fillet on selected polygon edge");
        Assert(Active.Mesh.Positions.Any(q=>Math.Abs(q.Y-.020)<1e-7&&Math.Abs(q.Z-.017)<1e-7),"3 mm tangent setback");
        string after=Packed;
        var tilted=sketch.Copy();
        tilted.Stock.Relate(revised);
        Assert(await ApplySketch(tilted)&&ClosedPart(Active,"0"),"update wall angle with downstream edge finish");
        await History(true);
        var oversize=sketch.Copy();oversize.Items[3].CornerSize=25;
        Assert(!await ApplySketch(oversize)&&Packed==after,"setback past either face rolls back");
        var taller=sketch.Copy();taller.Stock.Depth=26;
        Assert(await ApplySketch(taller)&&Math.Abs(sketch.Items[1].Plane.O.Y-13)<1e-6&&
            Math.Abs(sketch.Items[2].Plane.O.Y-13)<1e-6&&Math.Abs(sketch.Items[3].Blend.A.Y-26)<1e-6,
            "base height carries inclined pad, bore and finished edge");
        await History(true);Assert(Packed==after,"restore earlier feature anchors");
        await History(true);Assert(Packed==snapshot,"undo edge treatment");
        await History(false);Assert(Packed==after,"redo edge treatment");
        azimuth=42;elevation=29;Fit();Message("Angled bracket   ·   Edit a feature or select a face");
        await Shot("angled");
        Data.Save(Path.Combine(output,"angled.ax"),source,false);
        Assert(source==Data.Load(Sample("angled-bracket",".ax")),"bundled inclined example reproduces exactly");
        Assert(SketchPlan.Read(source.Replace("# plane 1 ","# plane -1 "))==null&&
            SketchPlan.Read(source.Replace("# blend 3 ","# blend 1 "))==null,"invalid face and duplicate blend records rejected");
        foreach(string ext in new[]{"stl","glb","obj"})Assert(await Export(Path.Combine(output,"angled."+ext)),"angled "+ext);
        await TestFreeFace();
        await TestInterior();
        var bossBase=SketchPlan.Blank();
        bossBase.Items.Add(new SketchFeature{Shape="Circle",W=30,H=30,Depth=12,Add=true});
        Assert(await ApplySketch(bossBase),"raised circular boss");
        PickAt(new Vector3D(23,8,0),new Vector3D(0,1,0));
        var shoulder=surface.Patch.Edges.Single(x=>x.Count==96&&x.Inside);
        var foot=sketch.Copy();foot.Items.Add(EdgeFeature(shoulder,EdgeFinish.Fillet,2));
        Assert(await ApplySketch(foot)&&ClosedPart(Active,"0"),"root fillet around a raised boss");
        Assert(await Export(Path.Combine(output,"boss.stl")),"root fillet STL");
        Assert(await LoadModel("taper = revolve(64,0mm,0mm,25mm,0mm,15mm,25mm,0mm,25mm)\n","Taper",null),"lathed taper");
        PickAt(new Vector3D(0,25,0),new Vector3D(0,1,0));
        var rim=surface.Patch.Edges.First();
        Assert(rim.Count==64&&Math.Abs(rim.Turn-Math.Atan2(25,10))<1e-6,"meridian angle recovers taper");
        var taper=SketchPlan.FromSource(source,surface.Owner);taper.Items.Add(EdgeFeature(rim,EdgeFinish.Chamfer,2));
        Assert(await ApplySketch(taper)&&ClosedPart(Active,"0"),"circular chamfer against a taper");
        Assert(await Export(Path.Combine(output,"taper.stl")),"taper STL");
    }
    async Task TestFreeFace(){
        const string seed="block = box(80mm,30mm,48mm) | rotate(19deg, 28deg, -13deg) | translate(9mm, 7mm, 3mm)\n";
        Assert(await LoadModel(seed,"Tilted stock",null),"load rotated ordinary solid");
        var stock=scene.Parts.Single();var p=stock.Mesh.Positions;
        var n=Vector3D.CrossProduct(p[1]-p[0],p[2]-p[0]);n.Normalize();
        var center=new Vector3D(9,7,3);var distance=Vector3D.DotProduct((Vector3D)p[0]*1000-center,n);
        var hit=center+distance*n;
        PickAt(hit,n);
        Assert(Math.Abs(n.X*n.Y*n.Z)>.001,"three nonzero normal components");
        var cut=DraftSketch(1);
        cut.Items[1].W=cut.Items[1].H=7;cut.Items[1].Alignment=CenterRule.Both;
        Assert(await ApplySketch(cut)&&sketch.Seed==seed&&ClosedPart(Active,"1"),"through hole on compound rotation");
        Assert(Active.Mesh.Positions.Count(q=>Math.Abs(Vector3D.CrossProduct((Vector3D)q*1000-hit,n).Length-3.5)<1e-5)>=192,
            "measured 7 mm coaxial cut");
        string body=source;
        await History(true);Assert(source==seed&&sketch==null,"undo returns original source");
        await History(false);Assert(source==body&&sketch.Seed==seed,"redo restores attached program");
        PickAt(hit+cut.Items[1].Plane.U*9,n);
        Assert(surface.Patch.Plane.Loops.Count==2,"picked tilted plane retains hole boundary");
        var blocked=DraftSketch(2,true);blocked.Items[2].Alignment=CenterRule.Both;
        blocked.Items[2].W=blocked.Items[2].H=12;
        Assert(!await ApplySketch(blocked)&&source==body,"reject profile covering an existing opening");
        var bevel=sketch.Copy();
        var line=surface.Patch.Edges.First(x=>x.Count==0&&x.Length>20);
        bevel.Items.Add(EdgeFeature(line,EdgeFinish.Chamfer,2));
        Assert(await ApplySketch(bevel)&&ClosedPart(Active,"1"),"chamfer rotates with the selected edge");
        await History(true);
        PickAt(hit+cut.Items[1].Plane.U*9,n);
        var ring=surface.Patch.Edges.Single(x=>x.Count==96);
        var rounded=sketch.Copy();rounded.Items.Add(EdgeFeature(ring,EdgeFinish.Fillet,.7));
        Assert(await ApplySketch(rounded)&&ClosedPart(Active,"1"),"selected circular bore fillet");
        Assert(await Export(Path.Combine(output,"ring.stl")),"rounded bore exports at print precision");
        await History(true);
        var lip=sketch.Copy();lip.Items.Add(EdgeFeature(ring,EdgeFinish.Chamfer,1));
        Assert(await ApplySketch(lip)&&ClosedPart(Active,"1"),"circular edge created by Boolean cut");
        Assert(Active.Mesh.Positions.Any(q=>Math.Abs(Vector3D.DotProduct((Vector3D)q*1000-hit,n))<1e-6&&
            Math.Abs(((Vector3D)q*1000-hit).Length-4.5)<1e-5),"measured 9 mm counterbore mouth");
        Data.Save(Path.Combine(output,"tilt.ax"),source,false);
        Assert(await Export(Path.Combine(output,"tilt.obj")),"rotated OBJ");
        Assert(await Export(Path.Combine(output,"tilt.stl")),"rotated STL");
        Assert(await Export(Path.Combine(output,"tilt.glb")),"rotated GLB");
    }
    async Task VerifyEdgeDialog(){
        bool applied=false,declined=false;
        var operation=window.Dispatcher.BeginInvoke(new Action(()=>{
            var dialog=window.OwnedWindows.OfType<Window>().First(w=>w.Title=="Edge finish");
            dialog.ShowInTaskbar=false;dialog.Left=dialog.Top=-20000;
            try{
                var root=(StackPanel)dialog.Content;
                var style=root.Children.OfType<DockPanel>().SelectMany(p=>p.Children.OfType<ComboBox>()).Single();
                var amount=root.Children.OfType<Grid>().SelectMany(p=>p.Children.OfType<TextBox>()).Single();
                var apply=root.Children.OfType<DockPanel>().SelectMany(p=>p.Children.OfType<Button>())
                    .Single(b=>AutomationProperties.GetName(b)=="Apply finish");
                style.SelectedItem="Chamfer";amount.Text="-2";declined=!apply.IsEnabled;
                amount.Text="1.5";applied=apply.IsEnabled;
                if(applied)apply.RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
            }finally{if(dialog.IsVisible)dialog.Close();}
        }));
        Actions.Children.OfType<Button>().Single(b=>AutomationProperties.GetName(b)=="Fillet or chamfer edge")
            .RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
        await operation;
        for(int i=0;i<1500&&busy;i++)await Task.Delay(10);
        Assert(declined&&applied&&!busy&&sketch.Items.Last().Blend!=null&&sketch.Items.Last().Corner==EdgeFinish.Chamfer&&
            sketch.Items.Last().CornerSize==1.5,"edge dialog rejects negative input then applies chosen 1.5 mm chamfer");
        await History(true);
    }
    async Task TestInterior(){
        await LoadModel("","Inside edge",null);
        var design=SketchPlan.Blank();design.Stock.Depth=16;
        design.Items.Add(new SketchFeature{Shape="Rectangle",W=28,H=21,Depth=10});
        Assert(await ApplySketch(design),"pocket fixture");
        PickAt(new Vector3D(0,6,0),new Vector3D(0,1,0));
        await VerifyEdgeDialog();
        PickAt(new Vector3D(0,6,0),new Vector3D(0,1,0));
        var e=surface.Patch.Edges.First(q=>q.Inside);
        var fill=sketch.Copy();fill.Items.Add(EdgeFeature(e,EdgeFinish.Fillet,2));
        double volume=Active.Stats.Number("signed_volume");
        Assert(await ApplySketch(fill)&&ClosedPart(Active,"0")&&Active.Stats.Number("signed_volume")>volume,
            "concave pocket edge adds material");
    }
}
}
