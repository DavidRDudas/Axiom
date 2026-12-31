using System;
using System.IO;
using System.Linq;
using System.Windows;
using System.Windows.Media;
using System.Windows.Media.Imaging;
using System.Windows.Controls;
using System.Threading.Tasks;
using System.Windows.Threading;
using System.Collections.Generic;
using Json=System.Collections.Generic.Dictionary<string,object>;

namespace AxiomStudio {
sealed partial class RangeProof {
    internal static bool EdgePredicateChecks(){
        P a=new P(0,0,0),b=new P(400,0,0),c=new P(0,400,0);
        P p=new P(100,100,-100),q=new P(100,100,100),hit;
        return Pierces(p,q,a,b,c,0,out hit)&&(hit-new P(100,100,0)).Zero&&
            Pierces(q,p,a,c,b,1,out hit)&&!Pierces(p,q,a,b,c,30,out hit)&&
            !Pierces(p,new P(100,100,0),a,b,c,0,out hit)&&
            !Pierces(a,b,a,b,c,0,out hit)&&
            !Pierces(new P(200,200,-5),new P(200,200,5),a,b,c,0,out hit)&&
            !Pierces(new P(300,300,-5),new P(300,300,5),a,b,c,0,out hit);
    }
}
partial class Studio {
    string output;
    void Assert(bool valid,string label){
        if(!valid)throw new Exception(label+"    "+lastError);
        Console.WriteLine("ok   "+label);
    }
    async Task Shot(string name,Window target=null){
        var capture=target??window;
        capture.UpdateLayout();await Dispatcher.Yield(DispatcherPriority.ApplicationIdle);
        var panel=(FrameworkElement)capture.Content;
        var bmp=new RenderTargetBitmap((int)panel.ActualWidth,(int)panel.ActualHeight,96,96,PixelFormats.Pbgra32);
        bmp.Render(panel);
        var enc=new PngBitmapEncoder();enc.Frames.Add(BitmapFrame.Create(bmp));
        using(var f=new FileStream(Path.Combine(output,name+".png"),FileMode.CreateNew))enc.Save(f);
    }
    int Test(Application app,string[] args){
        testing=true;
        output=Data.Local("checks");Directory.CreateDirectory(output);
        int code=0;
        window.Width=1370;window.Height=840;window.ShowInTaskbar=false;
        window.Left=-20000;window.Top=-20000;window.WindowStartupLocation=WindowStartupLocation.Manual;
        window.Loaded+=async(s,e)=>{
            try{
                if(args.Contains("--surfaces"))await SurfaceTests();
                else if(args.Contains("--rims"))await RimTests();
                else if(args.Contains("--curves"))await CurveTests();
                else if(args.Contains("--advanced"))await AdvancedTests();
                else if(args.Contains("--features"))await FeatureTests();
                else if(args.Contains("--sketch"))await SketchTests();
                else if(args.Contains("--editing"))await StudioEditing();
                else if(args.Contains("--rotor"))await RotorChecks();
                else if(args.Contains("--resonator"))await ResonatorChecks();
                else if(args.Contains("--metal")){await MetalChecks();await CheckMetalProposal();}
                else if(args.Contains("--paired"))await PairedChecks();
                else if(args.Contains("--removal"))await RemovalChecks();
                else if(args.Contains("--manufacture"))await ManufacturingChecks();
                else if(args.Contains("--axial"))await AxialChecks();
                else if(args.Contains("--retention"))await RetentionTests();
                else if(args.Contains("--pilot"))await PilotTests();
                else if(args.Contains("--edges"))await EdgeTests();
                else await Tests();
            }
            catch(Exception ex){Console.Error.WriteLine(ex);code=1;}
            finally{window.Close();}
        };
        app.Run(window);return code;
    }
    async Task PoseTest(string name,double t){
        SetTime(t);
        string path=Path.Combine(output,name+".obj");
        Assert(await Export(path),"export "+name);
        var fresh=Scene.Decode(scene.Report,path);
        double max=0;
        foreach(var p in fresh.Parts){
            var current=scene.Find(p.Name);
            for(int i=0;i<p.Mesh.Positions.Count;i++){
                var posed=current.Display.Transform.Transform(current.Mesh.Positions[i]);
                max=Math.Max(max,(p.Mesh.Positions[i]-posed).Length);
            }
        }
        Assert(max<1e-8,name+"  vertex discrepancy (m)  "+max);
    }
    async Task ClickAction(){
        var action=Actions.Children.OfType<Button>().First(x=>x.MinHeight==38);
        action.RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
        for(int i=0;busy&&i<600;i++)await Task.Delay(50);
        Assert(!busy&&lastError==null,"control action");
    }
    TextBox Field(string title){
        var row=Fields.Children.OfType<Grid>().First(g=>g.Children.OfType<TextBlock>().First().Text==title);
        return row.Children.OfType<TextBox>().First();
    }
    async Task<TravelStudy> Study(string body,string physics,double goal,double margin=0,bool resize=false,double volume=0,Fabrication limits=null){
        engine.Begin();
        return await Task.Run(()=>{
            var study=new TravelStudy(engine,engine.Evaluate(body),body,physics);
            study.Evaluate(goal,margin,resize,volume,limits);return study;
        });
    }
    async Task MountTests(){
        var before=Packed;
        var review=new TravelReview(this);
        review.Window.WindowStartupLocation=WindowStartupLocation.Manual;
        review.Window.Left=-20000;review.Window.Top=-20000;review.Window.Show();
        await review.Analyze();
        var t=review.Result;
        Assert(t!=null&&t.Approved&&t.Widened&&t.Locked==25,"combined travel and mounting goal "+review.Get<TextBlock>("Reason").Text);
        Assert(t.StartSeat.Full&&t.EndSeat.Full&&Math.Abs(t.StartSeat.Area-121)<1e-8&&
            Math.Abs(t.EndSeat.Area-121)<1e-8&&Math.Abs(t.StartSeat.Margin-3.5)<1e-8&&Math.Abs(t.EndSeat.Margin-6)<1e-8,"full beveled stop contact and edge distance");
        Assert(t.WidthBefore==124&&t.WidthAfter==129&&Math.Abs(t.ExtraVolume-9.08)<1e-8&&t.Foundation=="base"&&
            Math.Abs(t.BaseSeat.Margin-7)<1e-8&&Math.Abs(t.BaseSeat.Area-37500)<1e-8,"fixed base, resized support and volume");
        await Shot("mount",review.Window);
        var detail=review.Get<Button>("Detail");
        detail.RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
        await Shot("detail",review.Window);
        Assert(review.Get<Canvas>("Section").Children.Count==6,"projected contact and closest edge witness");
        review.Get<Button>("Original").RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
        Assert(review.Get<TextBlock>("Measurements").Text.Contains("3.5 mm"),"original mounting margin");
        await Shot("detail-before",review.Window);
        detail.RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
        review.Get<TextBox>("VolumeLimit").Text="9";
        Assert(!review.Get<Button>("Apply").IsEnabled,"budget invalidates proposal");
        await review.Analyze();
        Assert(review.Result.Evidence.Text("code")=="VOLUME_BUDGET"&&!ApplyTravel(review.Result),"material budget enforced");
        Data.Save(Path.Combine(output,"over-budget.json"),Data.Stringify(review.Result.Evidence),false);
        review.Get<CheckBox>("Widen").IsChecked=false;
        Assert(review.Result==null&&!review.Get<TextBox>("VolumeLimit").IsEnabled,"locking support invalidates result");
        await review.Analyze();
        Assert(review.Result.Evidence.Text("code")=="EDGE_MARGIN","locked support refuses 6 mm");
        await Shot("locked",review.Window);
        review.Window.Close();
        Assert(before==Packed&&undo.Count==0,"mount refusals preserve source and history");
        Data.Save(Path.Combine(output,"mount.json"),Data.Stringify(t.Evidence),false);
        Assert(ApplyTravel(t)&&undo.Count==1&&clip==t.Playback&&plan==t.Plan,"two edits applied together");
        var after=Packed;
        Data.Save(Path.Combine(output,"mounted.ax"),after,false);
        Data.Copy(clip.FileName,Path.Combine(output,"mounted-clip.json"));
        await PoseTest("mounted-hit",t.FirstHit);
        Assert(await Export(Path.Combine(output,"mounted-hit.glb")),"mounted impact GLB");
        await History(true);
        Assert(before==Packed&&undo.Count==0&&!ApplyTravel(t),"coupled undo and stale rejection");
        await History(false);
        Assert(Packed==after&&clip==null,"coupled redo keeps exact source");
        var again=await Study(source,plan,118,6.5,true,2);
        Assert(again.Approved&&again.WidthAfter==130&&again.Proposal.Contains("param railBedMountWidth = 130mm")&&
            NumberLine.Matches(again.Proposal).Count==NumberLine.Matches(source).Count,"repeated target edits reuse width and offset");
        await Example("Carriage");
        var baseFail=await Study(source,plan,120,8,true,40);
        Assert(baseFail.Evidence.Text("code")=="FOUNDATION_MARGIN","overwide support rejected at base");
        var interference=await Study(source+"\nfixture = box(5mm,2mm,1mm) | translate(0,25mm,63mm)\n",plan,120,6,true,10);
        Assert(interference.Evidence.Text("code")=="SUPPORT_INTERFERENCE"&&interference.Failure.Contains("fixture"),
            "additional fixed contact prevents resizing "+interference.Failure);
        var sameTravel=await Study(source,plan,95.5,6,true,10);
        Assert(sameTravel.Approved&&sameTravel.Delta==0&&sameTravel.Locked==26&&!sameTravel.Proposal.Contains("stopTravelOffset"),
            "edge-only change preserves stop binding");
        var low=await Study(source,plan,120,3,true,0);
        Assert(low.Approved&&!low.Widened&&low.ExtraVolume==0,"no added material when existing margin suffices");
    }
    async Task CrossfeedTests(){
        await Example("Crossfeed");
        var saved=Packed;
        Assert(scene.Parts.Count==13&&plan!=null,"crossfeed loaded");
        var review=new TravelReview(this);
        review.Window.WindowStartupLocation=WindowStartupLocation.Manual;
        review.Window.Left=-20000;review.Window.Top=-20000;review.Window.Show();
        review.Get<CheckBox>("ToleranceMode").IsChecked=true;
        review.Get<CheckBox>("ProfileScale").IsChecked=true;
        await review.Analyze();
        var result=review.Result;
        Data.Save(Path.Combine(output,"crossfeed.json"),Data.Stringify(result.Evidence),false);
        await Shot("crossfeed",review.Window);
        Assert(result.Approved&&result.CaseCount==32,"crossfeed proposed  "+result.Failure);
        var proof=result.Evidence.Obj("continuous");
        Assert(proof.Items("joint_ranges").Length==3&&proof.Number("moving_fixed_pairs")==40&&
            proof.Number("moving_moving_pairs")==20,"all stationary and cross-group pairs");
        Assert(proof.Obj("profiles").Obj("bed_top").Number("holes")==1&&
            proof.Obj("profiles").Obj("foundation").Number("holes")==1,"round hole, side notch and perforated base");
        review.Get<Button>("Tight").RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
        await Shot("crossfeed-seat",review.Window);
        review.Get<Button>("BaseFit").RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
        Assert(review.Get<TextBlock>("SectionCaption").Text.Contains("foundation"),"base profile view");
        await Shot("crossfeed-base",review.Window);
        review.Get<CheckBox>("ProfileScale").IsChecked=false;
        Assert(review.Result==null&&!review.Get<Button>("Apply").IsEnabled,"width mode invalidates review");
        review.Window.Close();
        Assert(ApplyTravel(result)&&undo.Count==1&&clip.Channels.Count==3,"apply all three channels together");
        Data.Save(Path.Combine(output,"crossfeed.ax"),Packed,false);
        Data.Copy(clip.FileName,Path.Combine(output,"crossfeed-clip.json"));
        await PoseTest("crossfeed-hit",result.FirstHit);
        Assert(await Export(Path.Combine(output,"crossfeed-hit.glb")),"crossfeed pose GLB");
        await History(true);
        Assert(Packed==saved&&clip==null&&undo.Count==0&&!ApplyTravel(result),"undo crossfeed and reject stale result");
        await History(false);
        Assert(Packed==Pack(result.Proposal,plan)&&clip==null,"redo crossfeed");
        await Example("Crossfeed");
        string collision=source.Replace("112mm,","-35mm,");
        var clash=await Study(collision,plan,120,6,true,10,new Fabrication(.05,0,0));
        Data.Save(Path.Combine(output,"crossing.json"),Data.Stringify(clash.Evidence),false);
        Data.Save(Path.Combine(output,"crossing.ax"),Pack(collision,plan),false);
        Assert(!clash.Approved&&clash.Evidence.Text("code")=="JOINT_CONFLICT"&&clash.Evidence.Obj("continuous").Obj("joint_contact")!=null&&
            !ApplyTravel(clash)&&clash.Playback==null&&Packed==saved,"cross-axis collision  "+clash.Failure);
        await Example("Carriage");
    }
    async Task PilotTests(){
        await Example("PilotDrive");
        string before=Packed;
        var review=new TravelReview(this);
        review.Window.WindowStartupLocation=WindowStartupLocation.Manual;
        review.Window.Left=-20000;review.Window.Top=-20000;review.Window.Show();
        review.Get<CheckBox>("ToleranceMode").IsChecked=true;
        review.Get<CheckBox>("ProfileScale").IsChecked=true;
        await review.Analyze();
        var conflict=review.Result;
        Data.Save(Path.Combine(output,"pilot-conflict.json"),Data.Stringify(conflict.Evidence),false);
        await Shot("pilot-conflict",review.Window);
        var hit=conflict.Evidence.Obj("continuous").Obj("joint_contact");
        Assert(conflict.Evidence.Text("code")=="ANGULAR_CONFLICT"&&hit.Text("stroke")=="return"&&
            Math.Abs(hit.Number("angle_deg")-hit.Number("other_angle_deg")-11.5)<1e-8&&
            !ApplyTravel(conflict)&&conflict.Playback==null&&Packed==before,
            "backlash closes the gap only on return  "+conflict.Failure);
        review.Get<CheckBox>("IndexArm").IsChecked=true;
        await review.Analyze();
        var solved=review.Result;
        Data.Save(Path.Combine(output,"pilot.json"),Data.Stringify(solved.Evidence),false);
        Assert(solved.Approved&&solved.Phase==15&&solved.Locked==13&&solved.CaseCount==32&&solved.Plan==plan,
            "repair accounts for reversal  "+solved.Failure);
        var arcs=solved.Evidence.Obj("continuous").Obj("angular").Items("pairs").Cast<Json>().ToArray();
        Assert(arcs.Any(r=>r.Text("stroke")=="all_play_states")&&arcs.All(r=>r.Text("status")=="verified"),
            "all later backlash states inside the stroke");
        var fits=solved.Evidence.Items("shaft_fits").Cast<Json>().ToArray();
        Assert(fits.Length==2&&fits.All(f=>Convert.ToDouble(f.Items("radial_gap_mm")[0])>.0339&&
            Convert.ToDouble(f.Items("radial_gap_mm")[1])<.0658&&f.Number("wall_lower_mm")>.744),
            "both through bores and shoulders checked");
        Assert(review.Get<CheckBox>("ReturnStroke").IsChecked==true,"opens on the failing direction");
        await Shot("pilot-return",review.Window);
        var model=(System.Windows.Media.Media3D.ModelVisual3D)review.Get<Viewport3D>("Assembly").Children[0];
        var parts=(System.Windows.Media.Media3D.Model3DGroup)model.Content;
        var rotations=parts.Children.OfType<System.Windows.Media.Media3D.GeometryModel3D>()
            .Select(g=>g.Transform).OfType<System.Windows.Media.Media3D.RotateTransform3D>()
            .Select(r=>(System.Windows.Media.Media3D.AxisAngleRotation3D)r.Rotation).ToArray();
        var back=rotations.Select(r=>r.Angle).ToArray();
        review.Get<CheckBox>("ReturnStroke").IsChecked=false;
        Assert(rotations.Length==4&&Math.Abs(back[0]-rotations[0].Angle-12)<1e-9&&
            Math.Abs(back[3]-rotations[3].Angle-.5)<1e-9,"directional travel scrub");
        await Shot("pilot-forward",review.Window);
        review.Window.Close();
        Assert(ApplyTravel(solved)&&clip.Channels.Count==4&&undo.Count==1,"apply backlash phase and clip");
        Data.Save(Path.Combine(output,"pilot.ax"),Packed,false);
        Data.Copy(clip.FileName,Path.Combine(output,"pilot-clip.json"));
        await PoseTest("pilot-home",solved.FirstHit+.01);
        Assert(await Export(Path.Combine(output,"pilot-home.glb")),"return pose GLB");
        await History(true);
        Assert(Packed==before&&clip==null&&!ApplyTravel(solved),"pilot undo and stale rejection");
        foreach(string radius in new[]{"1.22","1.29"}){
            var bad=await Study(source.Replace("1.25mm",radius+"mm"),plan,120,6,true,10);
            Assert(!bad.Approved&&bad.Evidence.Text("code")=="SHAFT_GAP"&&!ApplyTravel(bad)&&Packed==before,
                "shaft gap outside tolerance  "+bad.Failure);
            Data.Save(Path.Combine(output,"pilot-"+radius+".json"),Data.Stringify(bad.Evidence),false);
        }
        await Example("Carriage");
    }
    async Task EdgeTests(){
        Assert(RangeProof.EdgePredicateChecks(),"strict oriented crossings, reversed winding, tangency and numeric guard");
        await Example("TwinIndex");
        string original=Packed;
        var review=new TravelReview(this);
        review.Window.WindowStartupLocation=WindowStartupLocation.Manual;
        review.Window.Left=-20000;review.Window.Top=-20000;review.Window.Show();
        await review.Analyze();
        var conflict=review.Result;
        Data.Save(Path.Combine(output,"twin-conflict.json"),Data.Stringify(conflict.Evidence),false);
        await Shot("twin-conflict",review.Window);
        var witness=conflict.Evidence.Obj("continuous").Obj("joint_contact");
        Assert(conflict.Evidence.Text("code")=="ANGULAR_CONFLICT"&&!conflict.Approved&&
            witness.Items("edge_mm").Length==2&&witness.Items("face_mm").Length==3&&
            witness.Text("linked")=="True"&&witness.Text("other_hinge")=="East"&&
            Math.Abs(witness.Number("angle_deg")-witness.Number("other_angle_deg"))<1e-10&&
            Math.Abs(witness.Number("angle_deg")-1.5*witness.Number("rack_mm"))<1e-9,
            "two coupled arms cross at one shared position  "+conflict.Failure);
        Assert(!review.Get<Button>("Apply").IsEnabled&&review.Get<Grid>("WitnessMarker").IsVisible&&
            conflict.Playback==null&&Packed==original,"unapplied intersection and marker");
        review.Get<CheckBox>("IndexArm").IsChecked=true;
        review.Get<TextBox>("PhaseCap").Text="15";
        await review.Analyze();
        Assert(!review.Result.Approved&&review.Result.Evidence.Obj("phase_repair").Items("attempts").Length==2&&
            Packed==original&&undo.Count==0&&!ApplyTravel(review.Result),"phase cap blocks both directions");
        review.Get<TextBox>("PhaseCap").Text="90";
        review.Get<CheckBox>("ToleranceMode").IsChecked=true;
        review.Get<CheckBox>("ProfileScale").IsChecked=true;
        await review.Analyze();
        var solved=review.Result;
        Data.Save(Path.Combine(output,"twin-repair.json"),Data.Stringify(solved.Evidence),false);
        Assert(solved.Approved&&solved.Indexed==3&&solved.RackCount==2&&solved.CaseCount==32&&
            solved.Locked==13&&solved.Evidence.Items("indexed_parts").Single().ToString()=="tallArm"&&
            solved.Plan==plan&&solved.Phase==75,"two-shaft phase repair  "+solved.Phase+"  "+solved.Failure);
        var slider=review.Get<Slider>("Progress");
        Assert(Math.Abs(slider.Value*solved.Goal-.06005)<1e-9&&review.Get<Button>("ShaftView").IsVisible,
            "focus two shafts at the detected travel");
        await Shot("twin-repair",review.Window);
        review.Get<Button>("Original").RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
        Assert(Math.Abs(slider.Value*solved.Current-.06005)<1e-9,"absolute travel preserved at original pose");
        await Shot("twin-before",review.Window);
        review.Get<Button>("Proposed").RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
        Assert(Math.Abs(slider.Value*solved.Goal-.06005)<1e-9,"absolute travel preserved at repaired pose");
        review.Get<Button>("ShaftView").RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
        Assert(review.Get<Button>("ShaftView").Content.ToString()=="Show shafts","restore full assembly");
        review.Get<TextBox>("PhaseCap").Text="30";
        Assert(review.Result==null&&!review.Get<Button>("Apply").IsEnabled,"phase limit invalidates current proof");
        review.Window.Close();
        Assert(ApplyTravel(solved)&&clip.Channels.Count==4&&undo.Count==1,"apply four joints and phase atomically");
        Data.Save(Path.Combine(output,"twin-repair.ax"),Packed,false);
        Data.Copy(clip.FileName,Path.Combine(output,"twin-clip.json"));
        await PoseTest("twin-hit",solved.FirstHit);
        Assert(await Export(Path.Combine(output,"twin-hit.glb")),"twin pose GLB");
        await History(true);
        Assert(Packed==original&&clip==null&&!ApplyTravel(solved),"restore shaft phase and reject stale proof");
        await History(false);
        Assert(Packed==Pack(solved.Proposal,plan)&&clip==null,"redo indexed arm");
        await History(true);
        var uncertain=new TravelReview(this);
        uncertain.Window.WindowStartupLocation=WindowStartupLocation.Manual;
        uncertain.Window.Left=-20000;uncertain.Window.Top=-20000;uncertain.Window.Show();
        uncertain.Get<CheckBox>("ToleranceMode").IsChecked=true;
        uncertain.Get<CheckBox>("ProfileScale").IsChecked=true;
        uncertain.Get<CheckBox>("IndexArm").IsChecked=true;
        uncertain.Get<TextBox>("ZeroError").Text="6";
        await uncertain.Analyze();
        var robust=uncertain.Result;
        Data.Save(Path.Combine(output,"twin-range.json"),Data.Stringify(robust.Evidence),false);
        Assert(robust.Approved&&robust.Phase==90&&robust.CaseCount==32&&robust.Locked==13&&
            robust.Evidence.Obj("continuous").Number("shaft_zero_plus_minus_deg")==6,
            "independent ±6 degree errors on both shafts change the chosen design  "+robust.Phase+" "+robust.Failure);
        var failed=robust.Evidence.Obj("phase_repair").Items("attempts").Cast<Json>()
            .Where(row=>Math.Abs(row.Number("angle_deg"))==75).ToArray();
        Assert(failed.Length==2&&failed.All(row=>row.Text("nominal_status")=="verified"&&
            row.Text("code")=="ANGULAR_CONFLICT"&&Math.Abs(row.Obj("joint_contact").Number("zero_deg"))<6&&
            Math.Abs(row.Obj("joint_contact").Number("other_zero_deg"))<6)&&
            uncertain.Get<TextBlock>("Footnote").Text.Contains("75°"),"both intermediate registration failures explained");
        await Shot("twin-range",uncertain.Window);
        Data.Save(Path.Combine(output,"twin-range.ax"),Pack(robust.Proposal,plan),false);
        Data.Copy(robust.Playback.FileName,Path.Combine(output,"twin-range-clip.json"));
        uncertain.Get<TextBox>("ZeroError").Text="5";
        Assert(uncertain.Result==null&&!uncertain.Get<Button>("Apply").IsEnabled,"shaft error invalidates repair");
        uncertain.Get<TextBox>("ZeroError").Text="-1";
        await uncertain.Analyze();
        Assert(uncertain.Result.Evidence.Text("code")=="SHAFT_ZERO"&&!uncertain.Get<Button>("Apply").IsEnabled&&
            Packed==original,"invalid shaft interval rejected");
        uncertain.Window.Close();
        Assert(ApplyTravel(robust)&&clip.Channels.Count==4&&undo.Count==1,"install alternate phase and playback");
        await PoseTest("twin-range-hit",robust.FirstHit);
        Assert(await Export(Path.Combine(output,"twin-range-hit.glb")),"toleranced indexer pose GLB");
        await History(true);
        Assert(Packed==original&&clip==null,"rollback phase with independent errors");
        var spec=Data.Read(plan);
        var east=(Json)spec.Items("bodies")[3];east["rack_deg_per_mm"]=-1.5;
        var reverse=await Study(source,Data.Stringify(spec),120,6,true,10);
        var opposite=reverse.Evidence.Obj("continuous").Obj("joint_contact");
        Assert(reverse.Evidence.Text("code")=="ANGULAR_CONFLICT"&&opposite.Number("angle_deg")>89&&
            Math.Abs(opposite.Number("other_angle_deg")+opposite.Number("angle_deg"))<1e-10,
            "opposite angular directions at shared displacement");
        var parts=spec.Items("bodies").Cast<Json>().Take(3).ToArray();
        parts[2].Remove("rack_deg_per_mm");parts[2]["velocity"]=190;
        spec["bodies"]=parts;
        string fixedArm=source.Replace("translate(-64mm,17mm","rotate(0deg,90deg,0deg) | translate(-64mm,17mm");
        var settings=Data.Stringify(spec);
        engine.Begin();
        var free=await Task.Run(()=>new TravelStudy(engine,engine.Evaluate(fixedArm),fixedArm,settings)
            .Review(120,6,true,10,null,null,6));
        Data.Save(Path.Combine(output,"edge-shift.json"),Data.Stringify(free.Evidence),false);
        Assert(free.Approved&&free.Relocated==2&&free.HingeMove.X<0&&free.HingeMove.Length<=.006&&
            free.Evidence.Obj("hinge_repair").Obj("original_conflict").Obj("joint_contact").ContainsKey("edge_part"),
            "irregular arm shift repair  "+free.Failure);
        Data.Save(Path.Combine(output,"edge-shift.ax"),Pack(free.Proposal,settings),false);
        await Example("IndexConflict");
        var limited=plan.Replace("\"velocity\":190","\"velocity\":190,\"limits\":[-79.25,79.25]");
        var near=await Study(source.Replace("-46mm","-46.27881mm"),limited,120,6,true,10);
        Data.Save(Path.Combine(output,"near-clear.json"),Data.Stringify(near.Evidence),false);
        var angular=near.Evidence.Obj("continuous").Obj("angular");
        Assert(near.Approved&&angular.Number("arc_bounds_clear")>0&&angular.Number("visited_nodes")<128,
            "tight near-extremum clearance  "+near.Failure);
        await Example("Carriage");
    }
    async Task AngularTests(){
        await Example("IndexConflict");
        string original=Packed;
        var review=new TravelReview(this);
        review.Window.WindowStartupLocation=WindowStartupLocation.Manual;
        review.Window.Left=-20000;review.Window.Top=-20000;review.Window.Show();
        await review.Analyze();
        var conflict=review.Result;
        Data.Save(Path.Combine(output,"index-conflict.json"),Data.Stringify(conflict.Evidence),false);
        await Shot("index-conflict",review.Window);
        Assert(review.Get<Grid>("WitnessMarker").IsVisible,"witness marked");
        review.Get<Button>("Original").RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
        Assert(!review.Get<Grid>("WitnessMarker").IsVisible,"original assembly isolated from conflict preview");
        review.Get<Button>("Proposed").RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
        Assert(review.Get<Grid>("WitnessMarker").IsVisible,"restore collision pose");
        Assert(conflict.Evidence.Text("code")=="ANGULAR_CONFLICT"&&!conflict.Approved&&conflict.Playback==null&&
            !review.Get<Button>("Apply").IsEnabled&&Packed==original,"free rotation blocked  "+conflict.Failure);
        var witness=conflict.Evidence.Obj("continuous").Obj("joint_contact");
        Assert(witness.Text("hinge")=="Index"&&witness.Number("rack_mm")>=0&&
            Math.Abs(witness.Number("angle_deg"))<180,"angular contact pose");
        review.Get<CheckBox>("MoveHinge").IsChecked=true;
        review.Get<TextBox>("ShiftCap").Text="0.2";
        await review.Analyze();
        Assert(!review.Result.Approved&&review.Result.Evidence.Obj("hinge_repair").Text("status")=="no_verified_shift"&&
            Packed==original&&undo.Count==0,"shift budget cannot be exceeded");
        review.Get<TextBox>("ShiftCap").Text="1";
        review.Get<CheckBox>("ToleranceMode").IsChecked=true;
        review.Get<CheckBox>("ProfileScale").IsChecked=true;
        await review.Analyze();
        var solved=review.Result;
        Data.Save(Path.Combine(output,"repair.json"),Data.Stringify(solved.Evidence),false);
        await Shot("repair",review.Window);
        Assert(solved.Approved&&solved.Relocated==2&&Math.Abs(solved.HingeMove.Z+.00038)<1e-10&&
            solved.Locked==10&&solved.CaseCount==32,"hinge group redesign over all tolerances  "+solved.Failure);
        review.Window.Close();
        Assert(ApplyTravel(solved)&&clip.Channels.Count==3&&undo.Count==1,"move rotor and bar atomically");
        Data.Save(Path.Combine(output,"repair.ax"),Packed,false);
        await PoseTest("repair-hit",solved.FirstHit);
        Assert(await Export(Path.Combine(output,"repair-hit.glb")),"repair pose GLB");
        await History(true);
        Assert(Packed==original&&!ApplyTravel(solved)&&clip==null,"hinge repair history and stale rejection");
        var restricted=plan.Replace("\"velocity\":190","\"velocity\":190,\"limits\":[-55,55]");
        var limited=await Study(source,restricted,120,6,true,10);
        Data.Save(Path.Combine(output,"limited.json"),Data.Stringify(limited.Evidence),false);
        Data.Save(Path.Combine(output,"limited.ax"),Pack(source,restricted),false);
        Assert(limited.Approved&&limited.Evidence.Obj("continuous").Obj("angular").Number("clear_intervals")>1,
            "bounded hinge clears without relocation  "+limited.Failure);
        bool exhausted=false;
        try{new RangeProof(limited,new Fabrication(0,0,0),new Json(),engine.CheckCancelled,3000000,150000,0).Verify(.155);}
        catch(RangeProof.Open ex){exhausted=ex.Code=="ANGULAR_BUDGET";}
        Assert(exhausted,"angular budget exhausted without approval");
        var near=await Study(source.Replace("-46mm","-46.278821mm"),plan,120,6,true,10);
        Data.Save(Path.Combine(output,"unresolved.json"),Data.Stringify(near.Evidence),false);
        Assert(near.Evidence.Text("status")=="unverified"&&!ApplyTravel(near)&&near.Playback==null,
            "sub-padding clearance remains unresolved  "+near.Failure);

        await Example("RackDrive");
        var coupled=new TravelReview(this);
        coupled.Window.WindowStartupLocation=WindowStartupLocation.Manual;
        coupled.Window.Left=-20000;coupled.Window.Top=-20000;coupled.Window.Show();
        coupled.Get<CheckBox>("ToleranceMode").IsChecked=true;
        coupled.Get<CheckBox>("ProfileScale").IsChecked=true;
        await coupled.Analyze();
        var rack=coupled.Result;
        Data.Save(Path.Combine(output,"rack.json"),Data.Stringify(rack.Evidence),false);
        Assert(rack.Approved&&rack.RackCount==1&&rack.Relocated<0&&rack.Evidence.Number("reflected_mass_kg")>0&&
            rack.Evidence.Obj("continuous").Obj("angular").Number("clear_intervals")>1,"rack path cleared  "+rack.Failure);
        coupled.Get<Slider>("Progress").Value=.4;
        await Shot("rack",coupled.Window);
        var assembly=(System.Windows.Media.Media3D.ModelVisual3D)coupled.Get<System.Windows.Controls.Viewport3D>("Assembly").Children[0];
        var models=(System.Windows.Media.Media3D.Model3DGroup)assembly.Content;
        var rotations=models.Children.OfType<System.Windows.Media.Media3D.GeometryModel3D>().Select(g=>g.Transform)
            .OfType<System.Windows.Media.Media3D.RotateTransform3D>().ToArray();
        Assert(rotations.Length==2&&rotations.All(r=>Math.Abs(((System.Windows.Media.Media3D.AxisAngleRotation3D)r.Rotation).Angle-96.04)<1e-8),
            "scrub couples both index members to 40 percent of nominal travel");
        coupled.Window.Close();
        Assert(ApplyTravel(rack),"apply rack drive");
        var drive=clip.Channels[0];var index=clip.Channels[2];
        Assert(drive.Keys.Length==index.Keys.Length&&drive.Keys.Zip(index.Keys,(a,b)=>a[0]==b[0]&&Math.Abs(a[1]*2000-b[1])<1e-10).All(v=>v),
            "rack closure at all keys including bounces");
        Data.Save(Path.Combine(output,"rack.ax"),Packed,false);
        Data.Copy(clip.FileName,Path.Combine(output,"rack-clip.json"));
        await PoseTest("rack-hit",rack.FirstHit);
        Assert(await Export(Path.Combine(output,"rack-hit.glb")),"rack pose GLB");
        await History(true);
        var reverse=await Study(source,plan.Replace("\"rack_deg_per_mm\":2","\"rack_deg_per_mm\":-2"),120,6,true,10);
        Assert(reverse.Approved&&reverse.Playback.Channels[2].Keys.Min(k=>k[1])< -239.99,"negative rack direction and return  "+reverse.Failure);
        var reversedAxis=await Study(source,plan.Replace("[0,1,0]","[0,-1,0]"),120,6,true,10);
        Assert(reversedAxis.Approved&&reversedAxis.Playback.Channels[2].Axis.Y== -1,"negative hinge axis");
        var fast=await Study(source,plan.Replace("\"rack_deg_per_mm\":2","\"rack_deg_per_mm\":5"),120,6,true,10);
        Data.Save(Path.Combine(output,"rack-fast.json"),Data.Stringify(fast.Evidence),false);
        Assert(fast.Evidence.Text("code")=="ANGULAR_CONFLICT"&&fast.Evidence.Obj("continuous").Obj("joint_contact").Text("linked")=="True"&&
            !ApplyTravel(fast),"fast rack exposes internal collision  "+fast.Failure);
        await Example("Carriage");
    }
    async Task ContinuousTests(){
        var saved=Packed;
        await Example("HiddenPin");
        string model=source,settings=plan;
        Assert(scene.Parts.Count==5&&plan!=null,"load hidden pin assembly");
        Data.Save(Path.Combine(output,"hidden.ax"),Packed,false);
        var review=new TravelReview(this);
        review.Window.WindowStartupLocation=WindowStartupLocation.Manual;
        review.Window.Left=-20000;review.Window.Top=-20000;review.Window.Show();
        review.Get<CheckBox>("ToleranceMode").IsChecked=true;review.Get<TextBox>("StopError").Text="2";
        await review.Analyze();await Shot("hidden",review.Window);
        var trap=review.Result;
        var map=review.Get<Canvas>("Section");
        Assert(map.IsVisible&&map.Children.Count>20&&review.Get<Button>("Detail").IsEnabled,"contact region drawn");
        review.Get<Button>("Original").RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
        Assert(!map.IsVisible,"switch back to original model");
        review.Get<Button>("Detail").RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
        Assert(map.IsVisible&&map.Children.Count>20,"reopen contact region");
        Assert(!review.Get<Button>("Apply").IsEnabled&&review.Get<TextBlock>("Verdict").Text=="Failure inside range"&&
            Packed==Pack(model,settings)&&undo.Count==0,"interior failure blocks apply and preserves the entire project");
        review.Window.Close();
        await Example("Carriage");
        Data.Save(Path.Combine(output,"hidden.json"),Data.Stringify(trap.Evidence),false);
        var proof=trap.Evidence.Obj("continuous");
        Assert(trap.Evidence.Obj("manufacturing").Text("status")=="passed"&&trap.Evidence.Obj("manufacturing").Items("cases").Length==32,
            "hidden pin passes nominal and every endpoint  "+trap.Failure);
        Assert(proof.Text("status")=="refused"&&proof.Obj("counterexample").Text("code")=="STOP_INTERFERENCE"&&
            !trap.Approved&&!ApplyTravel(trap)&&trap.Proposal==null&&trap.Playback==null&&saved==Packed&&undo.Count==0,
            "continuous guard catches the interior pin  "+trap.Failure);
        var witness=proof.Obj("counterexample");
        Assert(Math.Abs(witness.Number("stop_x_mm")-.625)<1e-8&&Math.Abs(witness.Number("stop_z_mm")-.625)<1e-8,
            "replayed witness inside independent X/Z tolerances");
        string near=model.Replace("0.625mm","2.25mm");
        var safe=await Study(near,settings,120,6,true,10,new Fabrication(2,0,0));
        Assert(safe.Approved&&safe.Evidence.Obj("continuous").Text("status")=="verified","near miss clears full displacement  "+safe.Failure);
        var hole=near.Replace("box(440mm,10mm,140mm)","difference(box(440mm,10mm,140mm),translate(box(2mm,20mm,2mm),211mm,0,0))");
        var open=await Study(hole,settings,120,6,true,10,new Fabrication(2,0,0));
        Data.Save(Path.Combine(output,"perforated.json"),Data.Stringify(open.Evidence),false);
        Assert(open.Approved&&open.Evidence.Obj("continuous").Obj("profiles").Obj("foundation").Number("holes")==1&&
            Math.Abs(open.Evidence.Obj("continuous").Obj("mounting").Number("base_min_mm")-10)<1e-8&&Packed==saved,
            "perforated foundation now certified  "+open.Failure);
        await Example("HiddenBore");
        var holeCase=Packed;
        var failure=new TravelReview(this);
        failure.Window.WindowStartupLocation=WindowStartupLocation.Manual;
        failure.Window.Left=-20000;failure.Window.Top=-20000;failure.Window.Show();
        failure.Get<CheckBox>("ToleranceMode").IsChecked=true;
        failure.Get<CheckBox>("ProfileScale").IsChecked=true;
        failure.Get<TextBox>("StopError").Text="2";
        failure.Get<TextBox>("EdgeMargin").Text="0.1";
        await failure.Analyze();
        var lost=failure.Result;
        await Shot("hole",failure.Window);
        Assert(lost!=null&&!failure.Get<Button>("Apply").IsEnabled&&failure.Get<Canvas>("Section").Children.Count==3&&
            Packed==holeCase&&undo.Count==0,"unsupported portion shown without changing project");
        failure.Window.Close();
        await Example("Carriage");
        Data.Save(Path.Combine(output,"hole.ax"),holeCase,false);
        Data.Save(Path.Combine(output,"hole.json"),Data.Stringify(lost.Evidence),false);
        Assert(lost.Evidence.Obj("manufacturing").Text("status")=="passed"&&lost.Evidence.Text("code")=="INTERIOR_PARTIAL_SEAT"&&
            !lost.Approved&&!ApplyTravel(lost)&&lost.Playback==null&&Packed==saved,"internal hole between samples blocks edit  "+lost.Failure);
        var slanted=near.Substring(0,near.IndexOf("pin =",StringComparison.Ordinal))
            .Replace("box(400mm,10mm,100mm) | translate(0,-5mm,0)",
                "extrude(10mm,-200mm,-50mm,-5mm,-50mm,55mm,10mm,55mm,50mm,-200mm,50mm) | translate(0,-10mm,0)");
        var bevel=await Study(slanted,settings,120,6,true,10,new Fabrication(2,.05,0));
        Data.Save(Path.Combine(output,"slanted.json"),Data.Stringify(bevel.Evidence),false);
        Data.Save(Path.Combine(output,"slanted.ax"),Pack(slanted,settings),false);
        Assert(bevel.Approved&&Math.Abs(bevel.Evidence.Obj("continuous").Obj("mounting").Number("stop_min_mm")-
            (45-22.375-4.1)/Math.Sqrt(2))<1e-8,"diagonal edge distance across placements  "+bevel.Failure);
        var reverse=near.Replace("20mm,6mm,30mm","30mm,6mm,20mm").Replace("-110mm,12mm,0","0,12mm,110mm")
            .Replace("0.125mm,10mm,0","0,10mm,-0.125mm").Replace("22.75mm,3mm,2.25mm","2.25mm,3mm,-22.75mm");
        var z=await Study(reverse,settings.Replace("[1,0,0]","[0,0,-1]"),120,6,true,10,new Fabrication(2,0,0));
        Assert(z.Approved&&z.Evidence.Obj("continuous").Text("status")=="verified","negative Z full stroke  "+z.Failure);
    }
    async Task FabricationTests(){
        string before=Packed;
        var review=new TravelReview(this);
        review.Window.WindowStartupLocation=WindowStartupLocation.Manual;
        review.Window.Left=-20000;review.Window.Top=-20000;review.Window.Show();
        review.Get<CheckBox>("ToleranceMode").IsChecked=true;
        await review.Analyze();
        var f=review.Result;
        Assert(f!=null&&f.Approved&&f.CaseCount==32,"toleranced redesign  "+review.Get<TextBlock>("Reason").Text);
        Assert(Math.Abs(f.Goal-.12005)<1e-9&&Math.Abs(f.WidthAfter-129.3)<1e-8&&f.Locked==25,"minimum travel and transverse allowance");
        Assert(Math.Abs(f.MinimumTravel-120)<1e-7&&Math.Abs(f.MaximumTravel-120.1)<1e-7&&
            Math.Abs(f.MinimumEdge-6)<1e-8&&Math.Abs(f.MinimumBase-6.95)<1e-8&&Math.Abs(f.MaximumVolume-9.8064)<1e-8,
            "limit travel, both interfaces and maximum volume");
        var rows=f.Evidence.Obj("manufacturing").Items("cases").Cast<Json>().ToArray();
        Assert(rows.Length==32&&rows.All(r=>r.Text("status")=="passed"&&r.Number("swept_pairs")==182&&
            r.Number("first_impact_s")>0&&r.Number("max_vertex_error_m")<=1e-10),"32 fresh scenes, fixed parts and stop impacts");
        var certificate=f.Evidence.Obj("continuous");
        Assert(certificate.Text("status")=="verified"&&certificate.Number("moving_fixed_pairs")==182&&
            certificate.Number("stationary_clear_pairs")==20&&certificate.Text("first_contact_member")=="saddle",
            "continuous collision coverage and intended face contact");
        var bounds=certificate.Obj("mounting");
        Assert(Math.Abs(bounds.Number("stop_min_mm")-6)<1e-8&&Math.Abs(bounds.Number("base_min_mm")-6.95)<1e-8&&
            Math.Abs(Convert.ToDouble(bounds.Items("volume_change_cm3")[1])-9.8064)<1e-8,
            "exact continuous margins and affine volume");
        bool exhausted=false;
        try{new RangeProof(f,new Fabrication(.05,.05,.1),new Json(),engine.CheckCancelled,0).Verify(.13);}
        catch(RangeProof.Open ex){exhausted=ex.Code=="BUDGET";}
        Assert(exhausted,"insufficient proof budget is inconclusive");
        Assert(review.Get<TextBlock>("Verdict").Text=="Full range verified","range verdict in review");
        await Shot("limits",review.Window);
        review.Get<Button>("Tight").RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
        await Shot("limit-detail",review.Window);
        Assert(review.Get<TextBlock>("Measurements").Text.Contains("margin  6 mm")&&
            review.Get<Canvas>("Section").Children.Count==6,"smallest measured stop margin "+review.Get<TextBlock>("Measurements").Text);
        review.Get<TextBox>("WidthError").Text="-0.1";
        Assert(review.Result==null&&!review.Get<Button>("Apply").IsEnabled,"tolerance edit invalidates result");
        await review.Analyze();
        Assert(review.Result.Evidence.Text("code")=="TOLERANCE","negative tolerance rejected");
        review.Get<TextBox>("WidthError").Text="0.1";
        review.Get<TextBox>("VolumeLimit").Text="9.7";
        await review.Analyze();
        var fail=review.Result;
        Assert(fail.Evidence.Text("code")=="VOLUME_BUDGET"&&fail.Evidence.Obj("manufacturing").Number("failed_case")==1&&
            fail.Evidence.Number("added_volume_cm3")<9.7&&fail.After==null&&fail.Playback==null&&!ApplyTravel(fail),
            "nominal volume passes but the wide end fails");
        await Shot("limit-declined",review.Window);
        Data.Save(Path.Combine(output,"limit-refusal.json"),Data.Stringify(fail.Evidence),false);
        review.Get<TextBox>("VolumeLimit").Text="10";
        var checking=review.Analyze();
        for(int i=0;i<600&&!checking.IsCompleted&&review.Get<ProgressBar>("CaseProgress").Value<1;i++)await Task.Delay(20);
        bool inProgress=!checking.IsCompleted&&review.Get<ProgressBar>("CaseProgress").Value>=1;
        review.Window.Close();await checking;
        Assert(inProgress&&!review.Window.IsVisible&&review.Result==null&&Packed==before&&undo.Count==0,
            "cancel within tolerance loop preserves model and history");
        Data.Save(Path.Combine(output,"tolerance.json"),Data.Stringify(f.Evidence),false);
        Assert(ApplyTravel(f)&&undo.Count==1&&clip==f.Playback&&plan==f.Plan,"apply nominal drawing and clip in one step");
        var after=Packed;
        Data.Save(Path.Combine(output,"toleranced.ax"),after,false);
        Data.Copy(clip.FileName,Path.Combine(output,"toleranced-clip.json"));
        await PoseTest("toleranced-hit",f.FirstHit);
        Assert(await Export(Path.Combine(output,"toleranced-hit.glb")),"toleranced impact GLB");
        await History(true);
        Assert(before==Packed&&undo.Count==0&&!ApplyTravel(f),"tolerance undo and stale refusal");
        await History(false);
        Assert(after==Packed&&clip==null&&plan==f.Plan,"redo restores drawing and physics");
        await Example("Carriage");
        var zero=await Study(source,plan,120,6,true,10,new Fabrication(0,0,0));
        Assert(zero.Approved&&zero.CaseCount==0&&zero.WidthAfter==129&&Math.Abs(zero.Goal-.12)<1e-9,
            "zero deviations reproduce nominal design");
        var locked=await Study(source,plan,120,3.5,false,10,new Fabrication(0,0,.1));
        Assert(locked.Evidence.Text("code")=="LOCKED_MARGIN","insufficient fixed width at lower limit");
        var widthOnly=await Study(source,plan,120,3,false,1,new Fabrication(0,0,.1));
        Assert(widthOnly.Approved&&widthOnly.CaseCount==2&&!widthOnly.Widened&&Math.Abs(widthOnly.MinimumEdge-3.45)<1e-8,
            "locked nominal width checked in both directions");
        var ceiling=await Study(source,plan,129.91,6,true,10,new Fabrication(.05,0,0));
        Assert(ceiling.Evidence.Text("code")=="JOINT_LIMIT","late contact cannot reach the joint ceiling");
        var foundation=await Study(source,plan,120,6.65,true,20,new Fabrication(.05,.05,.1));
        Assert(foundation.Evidence.Text("code")=="FOUNDATION_MARGIN"&&foundation.Evidence.Obj("manufacturing").ContainsKey("failed_case"),
            "base margin fails at the combined width and placement limits  "+foundation.Failure);
    }
    async Task TravelTests(){
        var before=Packed;
        await PilotTests();
        await EdgeTests();
        await AngularTests();
        await CrossfeedTests();
        await ContinuousTests();
        await FabricationTests();
        await MountTests();
        var cancel=new TravelReview(this);
        cancel.Window.WindowStartupLocation=WindowStartupLocation.Manual;
        cancel.Window.Left=-20000;cancel.Window.Top=-20000;cancel.Window.Show();
        var pending=cancel.Analyze();
        cancel.Window.Close();await pending;
        Assert(!cancel.Window.IsVisible&&cancel.Result==null&&Packed==before&&undo.Count==0,"cancel during evaluation keeps model and history");
        var review=new TravelReview(this);
        review.Window.WindowStartupLocation=WindowStartupLocation.Manual;
        review.Window.Left=-20000;review.Window.Top=-20000;review.Window.Show();
        review.Get<CheckBox>("Widen").IsChecked=false;
        review.Get<TextBox>("EdgeMargin").Text="3";
        await review.Analyze();
        var first=review.Result;
        Assert(first!=null&&first.Approved,"travel verified  "+review.Get<TextBlock>("Reason").Text);
        Assert(Math.Abs(first.Current-.0955)<1e-8&&Math.Abs(first.Delta-.0245)<1e-8&&
            Math.Abs(first.Evidence.Number("verified_travel_m")-.12)<1e-8&&first.Support=="railBed","95.5 to 120 mm on the same support");
        Assert(first.Evidence.Number("moving_fixed_pairs")==182&&first.Evidence.Items("locked_parts").Length==26&&
            first.Evidence.Number("max_vertex_error_m")<=1e-10,"locked assembly and 182 swept pairs");
        await Shot("redesign",review.Window);
        var scrub=review.Get<Slider>("Progress");
        review.Get<Button>("Original").RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
        Assert(review.Get<TextBlock>("Position").Text=="95.5 mm","compare original");
        scrub.Value=.5;
        review.Get<Button>("Proposed").RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
        Assert(review.Get<TextBlock>("Position").Text=="60 mm","compare proposal at half stroke");
        var goal=review.Get<TextBox>("Target");
        goal.Text="140";
        Assert(!review.Get<Button>("Apply").IsEnabled&&review.Result==null,"edited goal invalidates the proposal");
        await review.Analyze();
        Assert(review.Result.Evidence.Text("code")=="JOINT_LIMIT"&&!ApplyTravel(review.Result),"reject joint overrun");
        await Shot("declined",review.Window);
        goal.Text="NaN";await review.Analyze();
        Assert(review.Result==null&&!review.Get<Button>("Apply").IsEnabled,"reject nonfinite input");
        goal.Text="120";await review.Analyze();
        Assert(review.Result.Proposal==first.Proposal&&review.Result.FirstHit==first.FirstHit,"deterministic retry");
        review.Window.Close();
        Assert(Packed==before&&undo.Count==0&&clip==null,"review leaves the model untouched");
        Data.Save(Path.Combine(output,"before.ax"),Packed,false);
        Data.Save(Path.Combine(output,"redesign.json"),Data.Stringify(first.Evidence),false);
        Data.Save(Path.Combine(output,"plan.json"),plan,false);
        Assert(ApplyTravel(first)&&clip==first.Playback&&undo.Count==1&&plan==first.Plan,"apply once and attach verified simulation");
        Data.Save(Path.Combine(output,"after.ax"),Packed,false);
        Data.Copy(clip.FileName,Path.Combine(output,"after-clip.json"));
        Assert(!ApplyTravel(first)&&undo.Count==1,"stale proposal rejected");
        var after=Packed;
        await PoseTest("redesign-hit",first.FirstHit);
        Assert(await Export(Path.Combine(output,"redesign-hit.glb")),"GLB at the redesigned stop");
        await Shot("redesigned");
        await History(true);
        Assert(Packed==before&&undo.Count==0&&clip==null,"undo restores exact original");
        await History(false);
        Assert(Packed==after&&plan==first.Plan&&clip==null,"redo restores design and settings");
        var same=await Study(source,plan,120.000001);
        Assert(!same.Approved&&same.Evidence.Text("status")=="already_met"&&same.Proposal==source,"target within tolerance verified without a new edit");
        var shorter=await Study(source,plan,110);
        Assert(shorter.Approved&&shorter.Proposal.Contains("param stopTravelOffset = 14.5mm")&&
            NumberLine.Matches(shorter.Proposal).Count==NumberLine.Matches(source).Count,"shorten with a single reusable parameter");
        var lift=await Study(first.Original.Replace("lift = 0mm","lift = 95mm"),plan,120);
        Assert(lift.Evidence.Text("code")=="NO_SEAT","reject a raised stop");
        var slow=await Study(first.Original,plan.Replace("\"steps\":360","\"steps\":6"),120);
        Assert(slow.Evidence.Text("code")=="UNREACHED"&&slow.Proposal==null,"reject an unreachable stop  "+slow.Failure);
        var blocked=await Study(first.Original+"\nblocker = box(6mm,8mm,12mm) | translate(90mm,77mm,0)\n",plan,120);
        Assert(blocked.Evidence.Text("code")=="BLOCKED"&&blocked.Failure.Contains("blocker")&&!ApplyTravel(blocked)&&
            Packed==after&&undo.Count==1,"identify a separate obstruction  "+blocked.Failure);
        Data.Save(Path.Combine(output,"blocked.json"),Data.Stringify(blocked.Evidence),false);
        var custom="foundation = box(100mm,10mm,400mm) | translate(0,-5mm,0)\r\n"+
            "runner = box(20mm,20mm,20mm) | translate(0,20mm,90mm)\r\n"+
            "tab = box(20mm,40mm,10mm) | translate(0,20mm,-10mm)  # contact\r\n";
        var alt=Data.Stringify(new {name="Test",gravity=new[]{0,-9.81,0},hz=120,steps=240,bodies=new[]{
            new {name="Slide",kind="slider",members=new[]{"runner"},pivot_part="runner",axis=new[]{0,0,-1},
            mass_kg=1,initial=0,velocity=.3,limits=new[]{0,.17},obstacles=new[]{"tab"},restitution=.55}}});
        var z=await Study(custom,alt,135);
        Assert(z.Approved&&Math.Abs(z.Current-.085)<1e-8&&z.Proposal.Contains("param tabTravelOffset = -50mm")&&
            z.Proposal.EndsWith("  # contact\r\n"),"independent negative Z slider  "+z.Failure);
        const string block="box(100mm,10mm,400mm)";
        var hole=await Study(custom.Replace(block,"difference("+block+",translate(box(4mm,20mm,4mm),0,0,-60mm))"),alt,135);
        Assert(hole.Evidence.Text("code")=="PARTIAL_SEAT"&&Math.Abs(hole.EndSeat.Area-184)<1e-7&&hole.Proposal==null,
            "enclosed hole leaves 184 of 200 mm²  "+hole.Failure);
        var slot=await Study(custom.Replace(block,"difference("+block+",translate(box(4mm,20mm,40mm),0,0,-60mm))"),alt,135);
        Assert(slot.Evidence.Text("code")=="PARTIAL_SEAT"&&Math.Abs(slot.EndSeat.Area-160)<1e-7,
            "slot splits the bearing area  "+slot.Failure);
        var step=await Study(custom.Replace(block,"difference("+block+",translate(box(100mm,10mm,20mm),50mm,7mm,-60mm))"),alt,135);
        Assert(step.Evidence.Text("code")=="PARTIAL_SEAT"&&Math.Abs(step.EndSeat.Area-100)<1e-7,
            "recessed step leaves half the footprint  "+step.Failure);
        var overhang=await Study(custom.Replace("400mm","120mm"),alt,135);
        Assert(overhang.Evidence.Text("code")=="PARTIAL_SEAT"&&Math.Abs(overhang.EndSeat.Area-100)<1e-7,
            "unsupported overhang  "+overhang.Failure);
        var nearby=custom.Replace(block,"difference("+block+",translate(box(4mm,20mm,4mm),15mm,0,-69mm))");
        var inside=await Study(nearby,alt,135,4);
        Assert(inside.Evidence.Text("code")=="EDGE_MARGIN"&&inside.EndSeat.Full&&Math.Abs(inside.EndSeat.Margin-Math.Sqrt(13))<1e-7,
            "clearance to a diagonal interior hole  "+inside.Failure);
        var just=await Study(nearby,alt,135,3.6);
        Assert(just.Approved&&just.EndSeat.BoundaryEdges>4,"full seat beside an interior hole");
        var across=await Study(custom.Replace("100mm,10mm","24mm,10mm")+
            "plinth = box(60mm,10mm,440mm) | translate(0,-15mm,0)\r\n",alt,135,4,true,17);
        Assert(across.Approved&&across.WidthAfter==28&&Math.Abs(across.ExtraVolume-16)<1e-7&&across.BaseSeat.Full,
            "negative Z motion and widening in X  "+across.Failure);
        Data.Save(Path.Combine(output,"mount-cases.json"),Data.Stringify(new[]{
            hole.Evidence,slot.Evidence,step.Evidence,overhang.Evidence,inside.Evidence,just.Evidence,across.Evidence}),false);
        var narrow=await Study(custom.Replace("400mm","90mm"),alt,135);
        Assert(narrow.Evidence.Text("code")=="NO_SEAT","reject a stop beyond the support  "+narrow.Failure);
        var conflict=await Study("param tabTravelOffset = 0mm\r\n"+custom,alt,135);
        Assert(conflict.Evidence.Text("code")=="NAME_CONFLICT","preserve a user-owned parameter");
        var tilt=await Study(custom,alt.Replace("[0,0,-1]","[0,1,0]"),135);
        Assert(tilt.Evidence.Text("code")=="AXIS","decline unsupported vertical travel");
        var displaced=await Study(first.Original.Replace("start = -65mm","start = -70mm"),plan,115);
        Assert(displaced.Approved&&Math.Abs(displaced.Current-.1005)<1e-8&&Math.Abs(displaced.Delta-.0145)<1e-8,
            "remeasure after changing the initial position");
        await Example("Carriage");
    }
    async Task RetentionTests(){
        var before=source;
        var check=new ShaftLoads(this);
        check.Window.WindowStartupLocation=WindowStartupLocation.Manual;
        check.Window.Left=-20000;check.Window.Top=-20000;check.Window.Show();
        try{
            var doc=check.Report;
            Assert(doc!=null&&doc.Text("approval")=="False","advisory loads only");
            var est=doc.Obj("estimate");
            Assert(est.Obj("current").Items("flags").Single().ToString()=="SLIP","combined demand exceeds grip");
            Assert(est.Obj("proposed").Items("flags").Length==0,"length search");
            await Shot("shaft-loads",check.Window);
            check.Boxes["length_mm"].Text=Data.F(est.Obj("proposed").Number("length_mm"));
            Assert(check.Report==null,"stale estimate cleared");
            check.Calculate();
            Assert(check.Report.Obj("estimate").Obj("current").Items("flags").Length==0,"new length rechecked");
            check.Preset(true);
            Assert(Math.Abs(check.Report.Obj("axial_only").Number("force_n")-180308.10835)<0.0001,"two-test reproduction");
            Assert(check.Comparison!=null&&check.Report.Obj("comparison").Number("fresh_kn")==167.8,"independent S355 comparison after forecast");
            await Shot("shaft-experiment",check.Window);
            check.Boxes["interference_um"].Text="60";check.Calculate();
            Assert(check.Report.Obj("axial_only").Number("force_n")>234490,"new overlap");
            Assert(check.Report.Obj("comparison").Number("fresh_kn")==233.4,"corresponding new measurement");
            check.Boxes["diameter_mm"].Text="31";check.Calculate();
            Assert(check.Report!=null&&check.Report.Obj("axial_only")==null&&check.Boxes["x1"].Text=="","invalidate references on size change");
            check.Boxes["low"].Text="NaN";check.Calculate();
            Assert(check.Report==null,"invalid coefficient cannot leave a report");
            check.Preset(false);
            check.Boxes["yield_mpa"].Text="90";check.Calculate();
            Assert(check.Report.Obj("estimate").Obj("proposed")==null,"no proposal at high stress");
            Assert(source==before,"shaft worksheet leaves the model intact");
        }finally{check.Window.Close();}
    }
    async Task AxialChecks(){
        var before=source;
        var view=new AxialTests(this);
        view.Window.WindowStartupLocation=WindowStartupLocation.Manual;
        view.Window.Left=-20000;view.Window.Top=-20000;view.Window.Show();
        try{
            Assert(view.Report!=null&&view.Report.Text("approval")=="False","axial estimate only");
            var r=view.Report;var p=r.Obj("prediction");
            Assert(p.Items("profile").Length==9&&p.Number("force_n")>p.Number("uniform_n"),"axial end pressure gradient");
            Assert(r.Obj("comparison")!=null&&r.Obj("comparison").Items("observed_n").Length==5,"five independent measurements");
            Assert(!r.Obj("request").ContainsKey("observed_n"),"no observations in solver request");
            await Shot("axial-push",view.Window);
            Data.Save(Path.Combine(output,"axial-push.json"),Data.Stringify(r),false);
            view.Measured.Text="0";
            Assert(r.Obj("comparison")==null,"editing measurements clears comparison");
            view.Compare();
            Assert(r.Obj("comparison")==null,"refuse zero test result");
            view.Measured.Text="25000 27000";view.Compare();
            Assert(r.Obj("comparison").Number("within_range")==2&&!r.Obj("comparison").ContainsKey("source"),"personal measurements scored separately");
            view.Load.SelectedIndex=1;
            Assert(view.Report==null&&view.Measured.Text=="","changing load removes stale observations");
            view.Support.SelectedIndex=1;view.Predict();
            var pull=view.Report.Obj("prediction");
            Assert(pull.Number("force_n")<pull.Number("uniform_n")&&view.Report.Obj("comparison")==null,"same-end pull");
            view.Fields["HubE"].Text="71000";view.Fields["HubY"].Text="60";view.Predict();
            Assert(view.Report.Obj("prediction").Items("flags").Contains("HUB_YIELD_RISK"),"weaker hub warning");
            view.Fields["u"].Text="25";
            Assert(view.Fields["minU"].Text=="25"&&view.Fields["maxU"].Text=="25","fixed overlap tracks nominal edit");
            view.Fields["minU"].Text="45";view.Predict();
            Assert(view.Report==null,"inconsistent overlap refuses result");
            view.Experiment();
            Assert(Math.Abs(view.Report.Obj("prediction").Number("force_n")-p.Number("force_n"))<1e-8,"restore axial experiment");
            Assert(source==before,"test fixture leaves model unchanged");
        }finally{view.Window.Close();}
    }
    async Task ManufacturingChecks(){
        var before=source;var view=new Manufacturing(this);
        view.Window.WindowStartupLocation=WindowStartupLocation.Manual;
        view.Window.Left=-20000;view.Window.Top=-20000;view.Window.Show();
        try{
            Assert(view.Report!=null&&view.Report.Text("approval")=="False","process estimate only");
            var r=view.Report;var p=r.Obj("prediction");var c=(Json)p.Items("cycles")[0];
            Assert(p.Items("cycles").Length==4&&c.Items("press_curve").Length==33,"four installation curves");
            Assert(r.Obj("request").Items("reference_peaks_n").Length==9&&p.Obj("installation_fit")!=null,"other tolerance classes");
            Assert(r.Obj("comparison").Number("observed_n")==12140&&!Data.Stringify(r.Obj("request")).Contains("observed_n"),"separate removal results");
            await Shot("manufacturing",view.Window);
            Data.Save(Path.Combine(output,"manufacturing.json"),Data.Stringify(r),false);
            view.Measured.Text="6500";Assert(r.Obj("comparison")==null,"new measurement clears comparison");
            view.Compare();Assert(!r.Obj("comparison").ContainsKey("source"),"no published credit for personal result");
            view.Fields["taper_um"].Text="900";
            Assert(view.Report==null&&view.Measured.Text==""&&view.Pairs.Text==""&&view.Fields["peak"].Text=="","geometry clears fixture observations");
            view.Predict();c=(Json)view.Report.Obj("prediction").Items("cycles")[0];
            Assert(c.Number("contact_fraction")<1&&c["conditioned_release_n"]==null,"partial contact without conditioning");
            view.Fields["count"].Text="17";view.Predict();Assert(view.Report==null,"bounded process history");
            for(int i=0;i<20;i++){
                view.Samples.SelectedIndex=i;
                if(view.Report==null||view.Report.Obj("comparison")==null)throw new Exception("Missing sample "+i);
                Data.Save(Path.Combine(output,"case-"+i+".json"),Data.Stringify(view.Report),false);
            }
            Assert(view.Report.Obj("comparison").Number("observed_n")==145970,"all 20 published examples");
            Assert(!view.Fields["peak"].IsEnabled&&view.Report.Obj("prediction").Obj("installation_fit")==null,"no installation peak for thermal fit");
            Assert(Math.Abs(view.Report.Obj("comparison").Number("age_error_pct")-100*Math.Abs(176000.0/145970-1))<1e-6,"aged endpoint independent of target");
            await Shot("manufacturing-steel",view.Window);
            view.Fields["hours"].Text="200000";view.Predict();
            Assert(((Json)view.Report.Obj("prediction").Items("cycles")[0]).Obj("age_estimate")==null,"refuse later ages");
            for(int i=20;i<32;i++){
                view.Samples.SelectedIndex=i;
                if(view.Report==null||view.Report.Obj("comparison")==null)throw new Exception("Missing external sample "+i);
                Data.Save(Path.Combine(output,"case-"+i+".json"),Data.Stringify(view.Report),false);
            }
            view.Samples.SelectedIndex=20;
            await Shot("recovery",view.Window);
            Assert(Math.Abs(view.Report.Obj("comparison").Number("loss_error_um")-1.144)<1e-6,"first plated specimen dimensional change");
            view.Measured.Clear();view.Residual.Text="2";view.Compare();
            Assert(!view.Report.Obj("comparison").ContainsKey("source")&&!view.Report.Obj("comparison").ContainsKey("observed_n"),"independent residual check");
            view.Samples.SelectedIndex=16;
            view.Fields["diameter_mm"].Text="30.001";
            Assert(view.AgeData.Text==""&&view.Report==null&&view.Residual.Text=="","geometry edit clears age reference and measurement");
            view.Samples.SelectedIndex=19;
            view.Method.SelectedIndex=0;view.Fields["peak"].Text="12345";view.Predict();
            Assert(view.Report.Obj("comparison")==null&&view.Report.Obj("request").Text("method")=="press","custom cycle switch");
            Assert(source==before,"manufacturing leaves scene unchanged");
        }finally{view.Window.Close();}
    }
    async Task RemovalChecks(){
        var before=source;var view=new RemovalTests(this);
        view.Window.WindowStartupLocation=WindowStartupLocation.Manual;
        view.Window.Left=-20000;view.Window.Top=-20000;view.Window.Show();
        try{
            Assert(view.Samples.Items.Count==32,"removal library size");
            for(int i=0;i<32;i++){
                view.Samples.SelectedIndex=i;
                var r=view.Report;
                if(r==null||r.Obj("comparison")==null)throw new Exception("Missing force case "+i);
                var comparison=r.Obj("comparison");
                if((comparison.Text("observed_n")=="")!=(i==18||i==26))throw new Exception("Unexpected observation "+i);
                if((comparison.Text("endpoint")=="split_reaction_n")!=(i>=12&&i<19))throw new Exception("Endpoint "+i);
                if(r.Text("approval")!="False"||Data.Stringify(r.Obj("request")).Contains("observed_n"))throw new Exception("Case leakage "+i);
                Data.Save(Path.Combine(output,"removal-"+i+".json"),Data.Stringify(r),false);
                if(i==25||i==30||i==31)await Shot("production-"+i,view.Window);
                if(i==0||i==15||i==20)await Shot(i==0?"removal-metal":i==15?"removal-radial":"removal",view.Window);
            }
            view.Fields["mu"].Text="0.17";Assert(view.Report==null,"remove stale release");
            view.Predict();Assert(view.Report!=null&&view.Report.Obj("comparison")==null,"private release without published label");
            view.Fields["curve"].Text="0 0\r\n0.1 1";view.Predict();Assert(view.Report==null,"refuse unsupported pressure");
            view.Samples.SelectedIndex=0;view.Fields["weight"].Text="0";view.Predict();
            var c=(Json)view.Report.Obj("prediction").Items("cycles")[0];
            Assert(c.Number("original_release_n")==c.Number("release_n"),"friction opt out");
            view.Fields["weight"].Text="1.01";view.Predict();Assert(view.Report==null,"refuse excess weight");
            Assert(source==before,"removal leaves scene unchanged");
        }finally{view.Window.Close();}
    }
    async Task RotorChecks(){
        var before=source;var view=new RotorPlanner(this);string body=null;
        view.Window.WindowStartupLocation=WindowStartupLocation.Manual;
        view.Window.Left=-20000;view.Window.Top=-20000;view.Window.Show();
        try{
            for(int i=0;i<4;i++){
                view.Samples.SelectedIndex=i;var r=view.Report;
                if(r==null||r.Text("status")!="candidate"||r.Text("approval")!="False")throw new Exception("Rotor case "+i);
                Data.Save(Path.Combine(output,"rotor-"+i+".json"),Data.Stringify(r),false);
                var p=r.Obj("prediction");
                if(i==0){
                    Assert(p.Number("feasible")==316&&p.Number("nominal_only")==32,"variation changes rotor choices");
                    await Shot("rotor",view.Window);
                }
                if(i==3)Assert(p.Obj("selected").Obj("envelope").Number("damage")<=0.1,"tighter damage gate");
                if(i==1||i==2){
                    view.IncreaseLoad();
                    var changed=view.Report.Obj("prediction");
                    Assert(changed.Items("trace").Cast<Json>().First().Obj("envelope").Items("failures").Length>0,"increased rotor load fails "+i);
                    Assert(changed.Obj("selected").Obj("envelope").Items("failures").Length==0,"rotor repair "+i);
                    Data.Save(Path.Combine(output,"rotor-load-"+i+".json"),Data.Stringify(view.Report),false);
                    if(i==2){body=view.Report.Text("source");await Shot("rotor-load",view.Window);}
                }
            }
            for(int i=4;i<=9;i++){
                view.Samples.SelectedIndex=i;
                var r=view.Report;Assert(r!=null&&r.Text("status")=="candidate","lifecycle design "+i);
                var p=r.Obj("prediction");var a=p.Obj("selected").Obj("lifecycle").Obj("adverse");
                Assert(a.Number("sequence")<=0.5&&a.Number("passage_gap_mm")>=0.15,"lifecycle constraints "+i);
                Data.Save(Path.Combine(output,"lifecycle-"+i+".json"),Data.Stringify(r),false);
                if(i==8||i==9){
                    var modes=view.InspectModes();
                    modes.Window.WindowStartupLocation=WindowStartupLocation.Manual;
                    modes.Window.Left=-20000;modes.Window.Top=-20000;modes.Window.Show();
                    try{
                        var nominal=modes.Report;
                        Assert(nominal!=null&&nominal.Text("approval")=="False"&&nominal.Obj("prediction").Items("campbell").Length==21,"nominal whirl "+i);
                        var design=p.Obj("selected").Obj("design");
                        Assert(nominal.Obj("request").Number("diameter_mm")==design.Number("diameter_mm"),"whirl dimensions "+i);
                        Data.Save(Path.Combine(output,"spindle-"+i+".json"),Data.Stringify(nominal),false);
                        if(i==9)await Shot("spindle",modes.Window);
                        if(i==9){
                            var ramp=modes.InspectRunup();
                            ramp.Window.WindowStartupLocation=WindowStartupLocation.Manual;
                            ramp.Window.Left=-20000;ramp.Window.Top=-20000;ramp.Window.Show();
                            try{
                                Assert(ramp.Report!=null&&ramp.Report.Text("approval")=="False"&&ramp.Turn.Value==56,"runup peak selected");
                                await Shot("runup",ramp.Window);
                                var peak=((Json)ramp.Report.Obj("estimate").Items("turns")[55]).Obj("disk_x_um").Number("peak");
                                ramp.Turn.Value=100;
                                ramp.Runout.Text="0";
                                Assert(ramp.Report==null,"runout invalidates previous report");
                                ramp.Analyze();
                                var row=(Json)ramp.Report.Obj("estimate").Items("turns")[55];
                                Assert(peak==row.Obj("disk_x_um").Number("peak")&&Math.Abs(peak-row.Obj("probe_x_um").Number("peak"))<1e-6,"runout isolated from shaft");
                                ramp.Bow.Text="-1";ramp.Analyze();Assert(ramp.Report==null,"reject negative shaft bow amplitude");
                                ramp.Bow.Text="18";ramp.Start.Text="5400";ramp.End.Text="900";ramp.Analyze();
                                Assert(ramp.Report!=null&&ramp.Report.Obj("estimate").Number("acceleration_rad_s2")<0&&ramp.Turn.Value==94,"coast-down history");
                            }finally{ramp.Window.Close();}
                            var pairTest=new SpindleInspector.DuplexInspector(this,modes.Window);
                            pairTest.Window.WindowStartupLocation=WindowStartupLocation.Manual;
                            pairTest.Window.Left=-20000;pairTest.Window.Top=-20000;pairTest.Window.Show();
                            try{
                                Assert(pairTest.Report!=null&&pairTest.Report.Text("approval")=="False"&&pairTest.Turn.Value==50,"two-disk peaks");
                                await Shot("duplex",pairTest.Window);
                                pairTest.Channel.SelectedIndex=3;
                                pairTest.Turn.Value=40;
                                pairTest.RightAngle.Text="-25";
                                Assert(pairTest.Report==null,"plane edit invalidates estimate");
                                pairTest.Analyze();
                                Assert(pairTest.Report!=null&&pairTest.Report.Obj("estimate").Items("turns").Length==130,"relative angle edit");
                                pairTest.RightAngle.Text="155";pairTest.Source.SelectedIndex=1;
                                Assert(pairTest.Report==null,"source change clears simulation");
                                pairTest.Analyze();
                                Assert(pairTest.Report!=null&&pairTest.Report.Obj("estimate").Obj("calibration").Number("fit_rms_um")<1e-7,"source recovery from synthetic readings");
                                await Shot("duplex-fit",pairTest.Window);
                                pairTest.Baseline.Text="1200,1,20,4,5";pairTest.Analyze();
                                Assert(pairTest.Report==null,"decline single-speed fit");
                            }finally{pairTest.Window.Close();}
                            var fieldTest=new SpindleInspector.SurveyInspector(this,modes.Window);
                            fieldTest.Window.WindowStartupLocation=WindowStartupLocation.Manual;
                            fieldTest.Window.Left=-20000;fieldTest.Window.Top=-20000;fieldTest.Window.Show();
                            try{
                                Assert(fieldTest.Report!=null&&fieldTest.Report.Text("approval")=="False","independent trial prediction");
                                var original=Data.Stringify(fieldTest.Report.Obj("estimate"));
                                fieldTest.Observed.Text="6.13,320.52,1.172,63.23";
                                Assert(fieldTest.Report.ContainsKey("comparison")&&original==Data.Stringify(fieldTest.Report.Obj("estimate")),"compare without refit");
                                await Shot("survey",fieldTest.Window);
                                fieldTest.Retain.SelectedIndex=1;
                                Assert(fieldTest.Report==null&&fieldTest.Observed.Text=="","clear on retention change");
                                fieldTest.Analyze();Assert(fieldTest.Report!=null,"cumulative trials");
                                fieldTest.Example.SelectedIndex=1;
                                Assert(fieldTest.Report!=null&&fieldTest.Report.Obj("request").Obj("calibration").Number("rpm")==1200,"rigid rotor preset");
                                fieldTest.Observed.Text="0,0,2,4";
                                Assert(((System.Collections.IEnumerable)fieldTest.Report["comparison"]).Cast<Json>().First()["phase_error_deg"]==null,"no zero amplitude phase error");
                                fieldTest.Left.Text="5,0,10";fieldTest.Analyze();
                                Assert(fieldTest.Report==null,"refuse unmatched angle");
                                fieldTest.Left.Text="5,0";fieldTest.Baseline.Text="1,0";fieldTest.Analyze();
                                Assert(fieldTest.Report==null,"refuse probe mismatch");
                            }finally{fieldTest.Window.Close();}
                            var speedTest=new SpindleInspector.SweepInspector(this,modes.Window);
                            speedTest.Window.WindowStartupLocation=WindowStartupLocation.Manual;
                            speedTest.Window.Left=-20000;speedTest.Window.Top=-20000;speedTest.Window.Show();
                            try{
                                Assert(speedTest.Report!=null&&speedTest.Report.Obj("estimate").Items("forecasts").Length==4,"four bearing forecasts");
                                await Shot("sweep",speedTest.Window);
                                Assert(((Json)((Json)speedTest.Report.Obj("estimate").Items("forecasts")[0]).Items("probes")[0]).Number("discrepancy_radius")>0,"include empirical allowance");
                                speedTest.Law.SelectedIndex=0;
                                Assert(speedTest.Report==null&&speedTest.Factor.Text=="","response law clears forecasts and prior allowance");
                                speedTest.Condition.SelectedIndex=2;speedTest.Mass.Text="40";speedTest.Radius.Text="0.5";speedTest.Analyze();
                                Assert(speedTest.Report!=null&&((Json)speedTest.Report.Obj("estimate").Items("forecasts")[0]).Text("outside_drive_range")=="True","flag extrapolated load");
                                speedTest.Angle.Text="365";speedTest.Analyze();
                                Assert(speedTest.Report==null,"reject invalid angle in sweep");
                                speedTest.Angle.Text="20";speedTest.Radius.Text="-1";speedTest.Analyze();
                                Assert(speedTest.Report==null,"refuse negative placement radius");
                            }finally{speedTest.Window.Close();}
                            var across=new SpindleInspector.BridgeInspector(this,modes.Window);
                            across.Window.WindowStartupLocation=WindowStartupLocation.Manual;
                            across.Window.Left=-20000;across.Window.Top=-20000;across.Window.Show();
                            try{
                                Assert(across.Report!=null,"split envelope report");
                                var splitPeak=(Json)across.Report.Obj("estimate").Items("forecasts")[0];
                                Assert(splitPeak.Items("peaks").Length==2&&splitPeak.Items("amplitude").Length==401&&Convert.ToBoolean(splitPeak["extrapolated_load"]),"two resolved TAMU bands");
                                await Shot("split",across.Window);
                                across.rig.SelectedIndex=7;
                                Assert(across.Report!=null,"interference report");
                                var coherent=(Json)across.Report.Obj("estimate").Items("forecasts")[0];
                                Assert(coherent.Items("regions").Length==2&&coherent.Items("modal_cross_power").Length==401&&coherent["phase_deg"]==null,"two coherent regions without phase");
                                await Shot("interference",across.Window);
                                across.rig.SelectedIndex=6;
                                across.Mass.Text="0.032";Assert(across.Report==null,"new mass clears peak prediction");
                                across.Analyze();
                                Assert(across.Report!=null&&!Convert.ToBoolean(((Json)across.Report.Obj("estimate").Items("forecasts")[0])["extrapolated_load"]),"interpolated load");
                                across.Mass.Text="0.080";across.Analyze();
                                Assert(across.Report==null,"distant load rejected");
                                across.rig.SelectedIndex=5;
                                Assert(across.Report!=null&&across.Report.Obj("estimate").Items("forecasts").Length==2,"two RK-4 dwells");
                                Assert(across.Report.Obj("estimate").Items("probe_fits").Length==4,"per-channel probe validation");
                                var paired=(Json)across.Report.Obj("estimate").Items("forecasts")[1];
                                Assert(paired.Items("probes").Length==4&&paired.Number("effective_mode_rpm")<1648,"four probes with added inertia");
                                await Shot("load",across.Window);
                                across.Speed.Text="1325";across.Angle.Text="180";
                                Assert(across.Report==null,"paired edit invalidates forecast");
                                across.Analyze();
                                Assert(across.Report!=null&&across.Report.Obj("estimate").Items("forecasts").Length==3,"paired additional rpm");
                                across.Mass.Text="0";across.Analyze();
                                Assert(across.Report==null,"paired request needs two weights");
                                across.rig.SelectedIndex=4;
                                Assert(across.Report!=null&&across.Report.Obj("estimate").Text("phase")=="lag","select winding from calibration");
                                Assert(across.Report.Obj("estimate").Items("forecasts").Length==8,"TAMU speed batch");
                                await Shot("phase",across.Window);
                                across.Speed.Text="3800";across.Analyze();
                                Assert(across.Report!=null&&across.Report.Obj("estimate").Items("forecasts").Length==9,"phase extra speed");
                                across.Speed.Text="3900";across.Analyze();
                                Assert(across.Report==null,"phase reject overlap");
                                across.rig.SelectedIndex=3;
                                Assert(across.Report!=null&&across.Report.Obj("estimate").Items("calibration").Length==3,"three separate source curves");
                                across.Speed.Text="3100";across.Analyze();
                                Assert(across.Report!=null&&across.Report.Obj("estimate").Items("forecasts").Length==3,"additional speed with unchanged calibration");
                                await Shot("curves",across.Window);
                                across.Speed.Text="2800";across.Analyze();
                                Assert(across.Report==null,"decline overlap with training speed");
                                across.rig.SelectedIndex=0;
                                Assert(across.Report!=null&&across.Report.Obj("estimate").Items("forecasts").Length==8,"one model for eight speeds");
                                await Shot("bridge",across.Window);
                                var original=Data.Stringify(across.Report.Obj("estimate"));
                                across.Angle.Text="-60";
                                Assert(across.Report==null,"angle edit clears multi-speed report");
                                across.Analyze();
                                Assert(across.Report!=null&&Data.Stringify(across.Report.Obj("estimate"))!=original,"second plane changes predictions");
                                across.Mass.Text="-5";across.Analyze();
                                Assert(across.Report==null,"refuse invalid moment");
                                across.rig.SelectedIndex=1;
                                Assert(across.Report!=null&&across.Report.Obj("estimate").Items("forecasts").Length==7,"asymmetric pair A");
                                across.rig.SelectedIndex=2;
                                Assert(across.Report!=null&&across.Mass.Text=="168","asymmetric pair B");
                                await Shot("anchor",across.Window);
                            }finally{across.Window.Close();}
                        }
                        var oil=modes.InspectOperating();
                        oil.Window.WindowStartupLocation=WindowStartupLocation.Manual;
                        oil.Window.Left=-20000;oil.Window.Top=-20000;oil.Window.Show();
                        try{
                            Assert(oil.Report!=null&&oil.Report.Text("approval")=="False"&&oil.Report.Obj("estimate").Items("cases").Length==4,"oil-film rotor sweep");
                            if(i==9)await Shot("operating",oil.Window);
                            var fluid=oil.InspectFilm();
                            fluid.Window.WindowStartupLocation=WindowStartupLocation.Manual;
                            fluid.Window.Left=-20000;fluid.Window.Top=-20000;fluid.Window.Show();
                            try{
                                Assert(fluid.Report!=null&&fluid.Report.Text("approval")=="False"&&fluid.Report.Obj("estimate").Items("samples").Length==7,"finite film sweep");
                                if(i==9)await Shot("film",fluid.Window);
                                fluid.Mode.SelectedIndex=1;
                                var hot=fluid.Report.Obj("estimate").Obj("state");
                                Assert(hot.Number("bulk_c")>40&&hot.Number("viscosity_mpa_s")<32,"film heat feedback");
                                if(i==9)await Shot("film-point",fluid.Window);
                                fluid.Pressure.Text="-20";
                                Assert(fluid.Report==null,"film input clears report");
                                fluid.Analyze();Assert(fluid.Report==null,"negative groove pressure rejected");
                                fluid.Groove.IsChecked=false;fluid.Heating.IsChecked=false;fluid.Analyze();
                                Assert(fluid.Report.Obj("estimate").Obj("state")["bulk_c"]==null,"disable groove and heat");
                                fluid.Heating.IsChecked=true;fluid.Flow.Text="-5";fluid.Analyze();
                                Assert(fluid.Report==null,"negative film flow rejected");
                            }finally{fluid.Window.Close();}
                            oil.Rows.Text="1, 25, 16, 35, 8";
                            Assert(oil.Report==null,"oil-film edit invalidation");
                            oil.Analyze();
                            Assert(oil.Report!=null&&oil.Report.Obj("estimate").Items("cases").Length==1,"edited oil conditions");
                            oil.Source.SelectedIndex=1;
                            Assert(oil.Report!=null&&oil.Report.Obj("estimate").Items("points").Length==6,"journal points");
                            if(i==9)await Shot("journal",oil.Window);
                            oil.Rows.Text="0, 50, 25, 16";oil.Analyze();
                            Assert(oil.Report==null,"journal refuses zero speed");
                            oil.Rows.Text="2500, 100, 30";oil.Analyze();
                            Assert(oil.Report==null,"journal malformed row");
                        }finally{oil.Window.Close();}
                        var response=modes.InspectResponse();
                        response.Window.WindowStartupLocation=WindowStartupLocation.Manual;
                        response.Window.Left=-20000;response.Window.Top=-20000;response.Window.Show();
                        try{
                            var trace=response.Report.Obj("trace");
                            Assert(trace.Items("samples").Length==201&&trace.Number("max_relative_residual")<1e-7,"steady sweep");
                            response.Motor.IsChecked=true;response.Analyze(false);
                            Assert(response.Report==null,"free drive rejects motor");
                            response.Drive.Text="200";response.Analyze(false);
                            var samples=response.Report.Obj("trace").Items("samples").Cast<Json>().ToArray();
                            Assert(samples[20].Items("readings").Length==4,"motor probe");
                            if(i==9)await Shot("response",response.Window);
                            var balance=response.InspectBalance();
                            balance.Window.WindowStartupLocation=WindowStartupLocation.Manual;
                            balance.Window.Left=-20000;balance.Window.Top=-20000;balance.Window.Show();
                            try{
                                var fit=balance.Report.Obj("fit");
                                Assert(fit.Items("planes").Length==2&&fit.Items("channels").Length==4,"two-plane field estimate");
                                Assert(Math.Abs(((Json)fit.Items("channels")[0]).Obj("after_change").Number("peak_to_peak_um")-3.72478623)<1e-5,"edited field response");
                                if(i==9)await Shot("balance",balance.Window);
                                var measurements=balance.InspectMeasurements();
                                measurements.Window.WindowStartupLocation=WindowStartupLocation.Manual;
                                measurements.Window.Left=-20000;measurements.Window.Top=-20000;measurements.Window.Show();
                                try{
                                    var bounds=measurements.Report.Obj("estimate");
                                    Assert(bounds.Number("unresolved_phases")==1&&bounds.Text("all_settings_repeated")=="True","weak residual suppressed");
                                    var forecasts=bounds.Items("forecasts").Cast<Json>().ToArray();
                                    Assert(forecasts[0]["phase_deg"]==null&&Math.Abs(forecasts[1].Number("phase_deg")+90)<0.001,"guarded repeat phases");
                                    if(i==9)await Shot("repeat",measurements.Window);
                                    measurements.Runs.Text="3,0,12@20";
                                    Assert(measurements.Report==null,"repeat edit clears report");
                                    measurements.Analyze();Assert(measurements.Report==null,"missing trial rejected");
                                    measurements.Source.SelectedIndex=2;
                                    Assert(measurements.Report.Obj("estimate").Text("all_settings_repeated")=="False","single reading detected");
                                    measurements.Source.SelectedIndex=1;
                                    var rate=measurements.Report.Obj("estimate");
                                    Assert(Math.Abs(rate.Number("rate_n_mm")-10612.596)<0.01&&rate.Number("deleted_lower_n_mm")<=10360,"roll stiffness scenario");
                                    if(i==9)await Shot("stiffness",measurements.Window);
                                    measurements.Observed.Text="32,20,12";
                                    Assert(measurements.Report==null,"modal edit clears report");
                                    measurements.Analyze();Assert(measurements.Report==null,"reversed modes rejected");
                                    measurements.Source.SelectedIndex=3;
                                    var panel=(Json)measurements.Report.Obj("estimate").Items("forecasts")[0];
                                    var band=panel.Items("amplitude_range");
                                    Assert(Math.Abs(Convert.ToDouble(band[1])-206.0/238)<1e-7,"two amplitudes enclose middle setting");
                                    Assert(panel["relative_phase_deg"]==null,"two-run phase withheld near zero");
                                    Assert(((Json)measurements.Report.Items("comparison")[0]).Text("overlap")=="True","reserved middle reading compared");
                                    var blind=Data.Stringify(measurements.Report.Obj("estimate"));
                                    if(i==9)await Shot("roll",measurements.Window);
                                    measurements.Later.Text="2.1";measurements.Analyze();
                                    Assert(((Json)measurements.Report.Items("comparison")[0]).Text("overlap")=="False","later miss reported");
                                    Assert(Data.Stringify(measurements.Report.Obj("estimate"))==blind,"later reading excluded from solver");
                                    measurements.Later.Text="0.4, 0.6";measurements.Analyze();
                                    Assert(measurements.Report==null,"comparison dimension check");
                                    measurements.Source.SelectedIndex=4;
                                    Assert(measurements.Report.Obj("estimate").Number("inconsistent_probes")==0,"trial angles accepted");
                                    measurements.ReadingError.Text="0";
                                    Assert(measurements.Report==null,"measurement allowance edit invalidates report");
                                    measurements.Analyze();
                                    Assert(measurements.Report.Obj("estimate").Number("inconsistent_probes")==1,"inconsistent exact readings flagged");
                                    measurements.Runs.Text="1@30, 1\n1@30, 2";
                                    measurements.Analyze();Assert(measurements.Report==null,"repeated weights need distinct anchor");
                                }finally{measurements.Window.Close();}
                                var transfer=balance.InspectTransfer();
                                transfer.Window.WindowStartupLocation=WindowStartupLocation.Manual;
                                transfer.Window.Left=-20000;transfer.Window.Top=-20000;transfer.Window.Show();
                                try{
                                    var audit=transfer.Report.Obj("estimate");
                                    Assert(audit.Obj("arbitrary_weights").Text("excluded")=="True","plane 3 rejects free weights");
                                    var clear=audit.Items("probe_omissions").Cast<Json>().Where(o=>o.Obj("arbitrary_weights").Text("excluded")=="False").ToArray();
                                    Assert(clear.Length==1&&clear[0].Number("probe")==1,"isolate second probe");
                                    if(i==9)await Shot("consistency",transfer.Window);
                                    transfer.Allowance.Text="1.136";Assert(transfer.Report==null,"allowance invalidates check");
                                    transfer.Analyze();
                                    Assert(transfer.Report.Obj("estimate").Obj("arbitrary_weights").Text("excluded")=="False","expanded limit is inconclusive");
                                    transfer.Source.SelectedIndex=1;
                                    var priorTransfer=Data.Stringify(transfer.Report.Obj("estimate"));
                                    Assert(transfer.Report.Items("comparison").Length==4,"four station comparison");
                                    if(i==9)await Shot("transfer",transfer.Window);
                                    transfer.Later.Text="1@0,2@0,3@0,4@0";transfer.Analyze();
                                    Assert(Data.Stringify(transfer.Report.Obj("estimate"))==priorTransfer,"later readings isolated");
                                    transfer.Source.SelectedIndex=2;
                                    Assert(transfer.Report.Obj("estimate").Obj("arbitrary_weights_and_datums").Text("excluded")=="True","turbine shared plane conflict");
                                    transfer.Readings.Text="1@0";transfer.Analyze();Assert(transfer.Report==null,"missing run rejected");
                                }finally{transfer.Window.Close();}
                                balance.Weights.Text="1@0, 0@0\n2@0, 0@0";
                                Assert(balance.Report==null,"phase edit invalidates result");
                                balance.Analyze();Assert(balance.Report==null,"dependent trial rows rejected");
                                balance.Source.SelectedIndex=1;
                                Assert(balance.Report.Obj("fit").Number("relative_error")<1e-7,"two simulated disks recovered");
                                balance.Support.SelectedIndex=2;
                                Assert(balance.Report==null,"support fit edit invalidates estimate");
                                balance.Analyze();
                                Assert(Math.Abs(balance.Report.Obj("fit").Obj("support").Number("rate_n_mm")-20000)<0.1,"support and disks recovered together");
                                balance.Source.SelectedIndex=2;
                                Assert(balance.Report==null,"no stale current-disk estimate");
                                balance.Runs.Text=String.Join("\n",new[]{30,70,150}.Select(j=>{
                                    var reading=(Json)samples[j].Items("readings")[0];
                                    return Data.F(samples[j].Number("rpm"))+", "+Data.F(reading.Number("peak_to_peak_um"))+"@"+Data.F(reading.Number("phase_deg"));
                                }));
                                balance.Analyze();
                                var estimate=(Json)balance.Report.Obj("fit").Items("planes")[0];
                                Assert(Math.Abs(estimate.Obj("equivalent").Number("magnitude")-response.Report.Obj("request").Items("unbalance").Cast<Json>().First().Number("g_mm"))<0.001,"current disk recovered");
                            }finally{balance.Window.Close();}
                            response.Readings.Text=String.Join("\n",new[]{20,80,130,180}.Select(j=>Data.F(samples[j].Number("rpm"))+","+
                                Data.F(((Json)samples[j].Items("readings")[0]).Number("peak_to_peak_um"))));
                            Assert(response.Report==null,"reading edit invalidates report");
                            response.Analyze(true);
                            Assert(response.Report.Obj("identification").Obj("fit").Number("rms_log")<1e-5,"fit known readings");
                            response.Loss.Text="-1";response.Analyze(false);
                            Assert(response.Report==null,"refuse active supports");
                        }finally{response.Window.Close();}
                        modes.Inertia.SelectedIndex=2;Assert(modes.Report==null,"invalidate inertia change");modes.Analyze();
                        var z=modes.Report.Obj("prediction").Obj("critical");
                        Assert(z.Items("forward_rpm").SequenceEqual(z.Items("backward_rpm")),"no translation-only split");
                        modes.Inertia.SelectedIndex=0;
                        for(int c=1;c<=2;c++){
                            modes.Contact.SelectedIndex=c;modes.Analyze();
                            Assert(modes.Report!=null&&modes.Report.Obj("prediction").Obj("critical").Text("kind")=="coupled","directional contact "+i+"/"+c);
                            Data.Save(Path.Combine(output,"spindle-"+i+"-"+c+".json"),Data.Stringify(modes.Report),false);
                            if(i==9&&c==2)await Shot("spindle-balls",modes.Window);
                        }
                        modes.Contact.SelectedIndex=4;modes.Analyze();
                        Assert(modes.Report!=null,"installed case "+i);
                        var seats=modes.Report.Obj("prediction").Items("bearings").Cast<Json>().ToArray();
                        Assert(seats.All(b=>b.Obj("housing").Number("bare_hz")>0&&b.Obj("contact").Obj("installed").Number("max_race_motion_um")>0),"installed supports "+i);
                        Data.Save(Path.Combine(output,"installed-"+i+".json"),Data.Stringify(modes.Report),false);
                        if(i==9)await Shot("installed",modes.Window);
                        modes.Fit.Text="12";modes.Heat.Text="20";Assert(modes.Report==null,"clear stale fit");modes.Analyze();
                        Assert(modes.Report.Obj("prediction").Items("bearings").Cast<Json>().All(b=>b.Obj("contact").Obj("installed").Number("preload_per_ball_n")>0),"both rings preloaded "+i);
                        modes.LeftMass.Text="-2";modes.Analyze();Assert(modes.Report==null,"reject negative housing mass");modes.LeftMass.Text="0";
                        modes.LeftK.Text="-1";Assert(modes.Report==null,"clear stale modes");modes.Analyze();
                        Assert(modes.Report==null&&view.Report==r&&before==source,"reject impossible rate, preserve design");
                    }finally{modes.Window.Close();}
                }
                if(i==4){await Shot("lifecycle",view.Window);continue;}
                if(i>=7){
                    var w=a.Items("bedding_mm");
                    Assert(w.Length==2&&Convert.ToDouble(w[0])>0&&Convert.ToDouble(w[1])>0,"both sleeves bed in "+i);
                    if(i==7){
                        await Shot("bedding",view.Window);
                        view.Fields["service.bedding.initial_multiple"].Text="1";
                        Assert(view.Report==null,"clear stale bedding forecast");view.Predict();
                        var flat=view.Report.Obj("prediction").Obj("selected").Obj("lifecycle").Obj("adverse");
                        Assert(Convert.ToDouble(flat.Items("bedding_mm")[0])==0&&flat.Number("worn_gap_mm")>a.Number("worn_gap_mm"),"disable bedding and recover clearance");
                        view.Fields["service.bedding.decay_m"].Text="0";view.Predict();
                        Assert(view.Report==null&&before==source,"reject invalid bedding distance");
                        continue;
                    }
                }
                view.IncreaseLoad();r=view.Report;
                Assert(r.Text("status")=="candidate"&&r.Obj("prediction").Items("trace").Cast<Json>().First().Obj("envelope").Items("failures").Length>0,"service load repair "+i);
                Data.Save(Path.Combine(output,"lifecycle-load-"+i+".json"),Data.Stringify(r),false);
                if(i==6)await Shot("lifecycle-load",view.Window);
                if(i==9)await Shot("bedding-load",view.Window);
            }
            view.Fields["service.wear_limit_mm"].Text="0.001";Assert(view.Report==null,"discard outdated service result");
            view.Predict();Assert(view.Report.Text("status")=="infeasible"&&view.Report.Text("source")=="","sleeve wear refusal");
            view.Fields["service.ramp_s"].Text="0";view.Predict();
            Assert(view.Report==null&&before==source,"invalid ramp preserves active scene");
            view.Samples.SelectedIndex=3;
            view.Fields["budget"].Text="1";Assert(view.Report==null,"clear stale rotor design");view.Predict();
            Assert(view.Report.Text("status")=="budget"&&view.Report.Text("source")=="","rotor trial budget");
            view.Fields["budget"].Text="1024";view.Fields["min_gap_mm"].Text="5";view.Predict();
            Assert(view.Report.Text("status")=="infeasible"&&view.Report.Text("source")=="","rotor refuses impossible clearance");
            view.Fields["damping"].Text="0";view.Predict();
            Assert(view.Report==null&&before==source,"invalid input preserves existing scene");
        }finally{view.Window.Close();}
        Assert(await LoadModel(body,"Rotor",null)&&scene.Parts.Count==6,"open repaired rotor assembly");
        await Shot("rotor-model");
    }
    async Task ResonatorChecks(){
        var before=source;var view=new ResonatorPlanner(this);string proposed=null;
        view.Window.WindowStartupLocation=WindowStartupLocation.Manual;
        view.Window.Left=-20000;view.Window.Top=-20000;view.Window.Show();
        try{
            for(int i=0;i<7;i++){
                view.Samples.SelectedIndex=i;var r=view.Report;
                if(r==null||r.Text("status")!="candidate"||r.Text("approval")!="False")throw new Exception("Resonator case "+i);
                var p=r.Obj("prediction");
                if(i==0){
                    proposed=r.Text("source");
                    Assert(p.Number("feasible")==80&&p.Items("pareto").Length==3&&r.Obj("geometry").Items("parts").Length==8,"assembly search and trade-offs");
                    await Shot("resonator",view.Window);
                }
                if(i==2)Assert(p.Obj("selected").Obj("design").Number("pairs")==3&&r.Obj("comparison")==null,"prioritize accuracy");
                if(i>=3)Assert(Math.Abs(r.Obj("comparison").Number("measured_hz")-(i+51))<=0.5,"published tuning match "+i);
                Data.Save(Path.Combine(output,"resonator-"+i+".json"),Data.Stringify(r),false);
            }
            view.Samples.SelectedIndex=0;view.IncreaseLoad();
            var loaded=view.Report.Obj("prediction");
            Assert(loaded.Number("feasible")==6&&loaded.Obj("baseline").Items("failures").Length==2&&loaded.Obj("selected").Obj("design").Number("pairs")==2,"redesign under extra load");
            Assert(view.Report.Obj("comparison")==null&&view.Report.Obj("geometry").Items("parts").Length==10,"loaded assembly separates physical evidence");
            Data.Save(Path.Combine(output,"resonator-loaded.json"),Data.Stringify(view.Report),false);
            await Shot("extra-load",view.Window);
            view.IncreaseLoad();
            Assert(view.Report.Text("status")=="infeasible"&&view.Report.Text("source")=="","repeated load increase refused");
            view.Samples.SelectedIndex=6;
            view.Fields["budget"].Text="1";Assert(view.Report==null,"clear stale assembly");
            view.Predict();Assert(view.Report.Text("status")=="budget"&&view.Report.Text("source")=="","decline partial catalog");
            view.Fields["budget"].Text="1200";view.Predict();
            Assert(view.Report.Obj("comparison")==null&&view.Report.Text("status")=="candidate","detach measurements after edits");
            view.Fields["max_mass_g"].Text="10";view.Predict();
            Assert(view.Report.Text("status")=="infeasible"&&view.Report.Text("source")=="","diagnose impossible mass");
            await Shot("no-design",view.Window);
            view.Fields["pair_counts"].Text="0";view.Predict();
            Assert(view.Report==null&&source==before,"invalid assembly preserves scene");
        }finally{view.Window.Close();}
        Assert(await LoadModel(proposed,"Tuned flexure",null)&&scene.Parts.Count==8,"open tuned assembly");
        await Shot("flexure");
    }
    async Task MetalChecks(){
        var before=source;var view=new MetalPlanner(this);
        view.Window.WindowStartupLocation=WindowStartupLocation.Manual;
        view.Window.Left=-20000;view.Window.Top=-20000;view.Window.Show();
        try{
            Assert(view.Samples.Items.Count==9,"metal samples");
            if(view.Report==null)throw new Exception("missing fitplan report");
            var p=view.Report.Obj("prediction");
            Assert(p.Number("feasible")==20&&p.Obj("selected").Number("length_mm")==18&&view.Report.Text("source").Contains("0.025mm"),"metal design");
            await Shot("fitplan",view.Window);
            Data.Save(Path.Combine(output,"metal-0.json"),Data.Stringify(view.Report),false);
            view.Fields["pressure"].Text="1";
            Assert(view.Report==null,"clear stale design");
            view.Predict();
            Assert(view.Report.Text("status")=="infeasible"&&view.Report.Text("source")=="","no infeasible source");
            view.Fields["lengths_mm0"].Text="2.5";view.Predict();
            Assert(view.Report==null,"integer search interval");
            for(int i=1;i<=8;i++){
                view.Samples.SelectedIndex=i;var r=view.Report;
                if(r==null||r.Obj("comparison").Items("observed_kn").Length!=4||r.Text("approval")!="False"||
                    r.Obj("request").ContainsKey("observed_kn"))throw new Exception("Metal case "+i);
                Data.Save(Path.Combine(output,"metal-"+i+".json"),Data.Stringify(r),false);
                if(i==1||i==3)await Shot("preload-"+i,view.Window);
            }
            view.Fields["weeks"].Text="1 3";view.Predict();
            Assert(view.Report.Obj("comparison")==null&&view.Report.Obj("prediction").Items("estimates").Length==2,"detach publications on private edit");
            view.Fields["target"].Text="A-1-2002";view.Predict();
            Assert(view.Report==null&&before==source,"reject lot reuse and preserve model");
            view.Fields["target"].Text="Z";view.Fields["history"].Text="Source 150 145 140 135";view.Predict();
            Assert(view.Report.Obj("prediction").Number("lots")==1&&view.Report.Obj("comparison")==null,"custom reference history");
        }finally{view.Window.Close();}
    }
    async Task CheckMetalProposal(){
        var report=Data.Read(Data.Load(Path.Combine(output,"metal-0.json")));
        Assert(await LoadModel(report.Text("source"),"Press fit",null)&&scene.Parts.Count==2,"open proposed blanks");
        await Shot("proposed");
    }
    async Task PairedChecks(){
        var before=source;var view=new PairedCalibration(this);
        view.Window.WindowStartupLocation=WindowStartupLocation.Manual;
        view.Window.Left=-20000;view.Window.Top=-20000;view.Window.Show();
        try{
            Assert(view.Samples.Items.Count==22,"paired group count");
            for(int i=0;i<22;i++){
                view.Samples.SelectedIndex=i;var r=view.Report;
                if(r==null||r.Obj("comparison")==null||r.Text("approval")!="False")throw new Exception("Paired group "+i);
                var id=r.Obj("request").Obj("target").Text("id");
                if(r.Obj("request").Items("references").Cast<Json>().Any(x=>x.Text("id")==id))throw new Exception("Self reference");
                Data.Save(Path.Combine(output,"paired-"+id+".json"),Data.Stringify(r),false);
                if(i==0||i==21)await Shot("paired-"+id,view.Window);
            }
            view.Match.IsChecked=true;
            Assert(view.Report==null,"no synthetic match");
            int supported=0;
            for(int i=0;i<22;i++){
                view.Samples.SelectedIndex=i;
                if(view.Report==null)continue;
                supported++;
                var id=view.Report.Obj("comparison").Text("id");
                Data.Save(Path.Combine(output,"matched-"+id+".json"),Data.Stringify(view.Report),false);
            }
            Assert(supported==18,"same construction coverage");
            view.Match.IsChecked=false;view.Fields["radial"].Text="100";
            Assert(view.Report==null&&!view.Match.IsEnabled,"edits clear public calibration");
            view.Predict();Assert(view.Report!=null&&view.Report.Obj("comparison")==null,"private estimate");
            view.Fields["id"].Text="1A";view.Predict();Assert(view.Report==null,"self reference refusal");
            view.Sensor.SelectedIndex=3;
            Assert(view.Fields["pairs"].Text==""&&view.Fields["radial"].Text=="","sensor change clears readings");
            view.Fields["id"].Text="calibration";
            view.Fields["radial"].Text="110";view.Fields["radial_error"].Text="1";view.Fields["release_error_n"].Text="2";
            view.Fields["pairs"].Text="A 90 180\r\nB 100 210\r\nC 120 228";
            view.Fields["outer_mm"].Text="40";view.Fields["bore_mm"].Text="20";
            view.Fields["length_mm"].Text="30";view.Fields["modulus_mpa"].Text="200000";
            view.Predict();
            Assert(Math.Abs(view.Report.Obj("prediction").Number("mean_pressure_mpa")-33)<1e-8,"open sleeve inversion");
            await Shot("paired-sleeve",view.Window);
            Assert(before==source,"calibration preserves scene");
        }finally{view.Window.Close();}
    }
    async Task StudioEditing(){
        await StartGuide();
        Assert(ProjectStep()==0&&scene.Parts.Count==2&&ClosedPart(scene.Find("foot"),"2")&&
            ClosedPart(scene.Find("collar"),"0")&&!Dirty,"guided bearing mount ready");
        window.UpdateLayout();await Shot("first-project");
        var initial=Packed;var initialScene=scene;
        var bolt=Field("Bolt Spacing");
        var label=N<Canvas>("DimensionsOverlay").Children.OfType<Button>().Single();
        label.RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
        Assert(bolt.SelectedText=="72","viewport callout selects the dimension");
        Nudge(bolt,"mm",1,System.Windows.Input.ModifierKeys.Shift);
        Assert(bolt.Text=="82"&&draft&&!guideAction.IsEnabled,"coarse nudge and guide guard");
        Nudge(bolt,"mm",-20,System.Windows.Input.ModifierKeys.Control);
        Assert(bolt.Text=="80"&&Increment("m",0)==.001,"fine nudge and display units");
        await PreviewNow();
        Assert(displayRoot.Content!=world&&Packed==initial&&scene==initialScene&&undo.Count==0&&!Dirty,
            "preview changes only visual model");
        await Shot("live-edit");
        bolt.Text="not a dimension";await PreviewNow();
        Assert(displayRoot.Content==world&&draft&&Packed==initial&&!Save(false),"invalid draft stays outside file");
        bolt.Text="80";Field("Thickness").Text="-1";await PreviewNow();
        Assert(displayRoot.Content==world&&draft&&Packed==initial&&N<TextBlock>("PreviewLabel").Text.Contains("Invalid"),
            "engine refusal restores accepted geometry");
        Field("Thickness").Text="12";
        bolt.Text="64";var old=PreviewNow();bolt.Text="80";await old;
        Assert(displayRoot.Content==world&&Packed==initial,"stale evaluation cannot install");
        var pending=PreviewNow();RevertDraft();await pending;
        Assert(!draft&&Packed==initial&&displayRoot.Content==world&&undo.Count==0,"cancel restores original scene");
        Field("Bolt Spacing").Text="80";var replacing=PreviewNow();await ClickAction();await replacing;
        Assert(displayRoot.Content==world&&!draft,"apply wins over an outstanding preview");
        Assert(ProjectStep()==1&&Dirty&&undo.Count==1,"accepted pitch advances guide");
        await History(true);Assert(ProjectStep()==0&&Packed==initial,"guide follows undo");
        guideAction.RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
        while(busy)await Task.Delay(10);
        Assert(ProjectStep()==1&&source.Contains("boltSpacing = 80mm"),"guide shortcut uses a real edit");
        Field("Bore Radius").Text="18";await ClickAction();
        Assert(ProjectStep()==4&&scene.Find("collar")!=null,"oversized bore would destroy the lip");
        await AdvanceGuide();
        Assert(Field("Bore Radius").SelectedText=="18"&&scene.Find("mount")==null,"restore focus before cutting");
        await History(true);
        await AdvanceGuide();
        Assert(ProjectStep()==2&&ClosedPart(scene.Find("mount"),"3")&&ClosedPart(scene.Find("bushing"),"1"),"one cut for both meshes");
        string bored=Packed;
        await Shot("bored");
        await History(true);Assert(ProjectStep()==1&&scene.Find("foot")!=null,"undo restores uncut collar");
        await History(false);Assert(ProjectStep()==2&&Packed==bored,"redo restores bored mount");
        await AdvanceGuide();Assert(ProjectStep()==3&&mode=="Inspect","complete pair query advances guide");
        var query=((Json)contacts.Obj("contacts").Items("pairs")[0]).Obj("query");
        query["surfaces_meet"]=false;
        Assert(ProjectStep()==4,"query coverage alone cannot prove contact");
        query["surfaces_meet"]=true;
        await Shot("checked");
        ChangeMode("Model");
        Field("Boss Radius").Text="10";await ClickAction();
        Assert(await Check()&&ProjectStep()==4&&ClosedPart(scene.Find("mount"),"3")&&ClosedPart(scene.Find("bushing"),"1"),
            "two closed parts with a floating bushing cannot complete the lesson");
        var gap=((Json)contacts.Obj("contacts").Items("pairs")[0]).Obj("query").Number("solid_distance_m");
        Assert(Math.Abs(gap-.014)<1e-9,"the engine confirms the 14 mm gap");
        await AdvanceGuide();
        Assert(Field("Boss Radius").SelectedText=="10","repair selects the support radius");
        await History(true);
        Field("Bore Radius").Text="18";await ClickAction();
        Assert(ProjectStep()==4&&scene.Find("bushing").Upper.Y<.030,"clipped collar after an edit fails the guide");
        await History(true);
        Field("Plate Width").Text="82";await ClickAction();
        Assert(ProjectStep()==4,"mounting holes must not run out of the edges");
        await History(true);
        Assert(Packed==bored&&ProjectStep()==2,"undo after each repair returns to the valid unchecked mount");
        Field("Bore Radius").Text="11";await ClickAction();
        Assert(ProjectStep()==2&&contacts==null,"dimension edits invalidate completion");
        await History(true);
        Assert(await Export(Path.Combine(output,"mount.glb"))&&await Export(Path.Combine(output,"mount.obj")),"guided export pair");
        var point=focus+right*.011+up*.012;
        var cursor=Project(point,Stage.ActualWidth,Stage.ActualHeight);
        ZoomAt(cursor,2);
        Assert((Project(point,Stage.ActualWidth,Stage.ActualHeight)-cursor).Length<1e-7,"cursor anchored zoom");
        ToggleStage();Assert(!darkStage,"light background");ToggleStage();
        window.Width=1040;window.Height=640;await Shot("guide-small");
        window.Width=1370;window.Height=840;
        string path=Path.Combine(output,"mount.ax");
        Data.Save(path,Packed,false);
        Assert(await LoadModel(Data.Load(path),"mount",path)&&!guided&&!Dirty&&Packed==bored,"reopen without forcing guide");
        Select("bushing");
        var palette=Fields.Children.OfType<StackPanel>().First(p=>p.Children.OfType<Button>().Any(b=>b.Tag!=null));
        palette.Children.OfType<Button>().First().RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
        await PreviewNow();
        Assert(previewProgram!=null&&previewProgram!=source&&Packed==bored,"finish preview retains saved source");
        RevertDraft();
        await LoadModel("","Untitled",null);await AddShape("Box");
        EditSelected(false);while(busy)await Task.Delay(10);
        Assert(scene.Parts.Count==2,"duplicate active object");
        EditSelected(true);while(busy)await Task.Delay(10);
        Assert(scene.Parts.Count==1,"delete active object");
        await History(true);Assert(scene.Parts.Count==2,"delete is undoable");
    }
    async Task Tests(){
        await SurfaceTests();
        await RimTests();
        await CurveTests();
        await AdvancedTests();
        await FeatureTests();
        await SketchTests();
        await StudioEditing();
        await RotorChecks();
        await ResonatorChecks();
        await MetalChecks();
        await CheckMetalProposal();
        await PairedChecks();
        await RemovalChecks();
        await ManufacturingChecks();
        await AxialChecks();
        await RetentionTests();
        await Example("Carriage");
        Assert(scene.Parts.Count==27,"initial scene");
        await TravelTests();
        await Shot("initial");
        ChangeMode("Simulate");
        await ClickAction();
        Assert(clip!=null,"default physics");
        SetTime(.22);
        await Shot("physics");
        ChangeMode("Render");
        Assert(await Render(320,240,4,32,26,0,27),"render");
        await Shot("render");
        ClosePicture();
        await PoseTest("slider",.217);
        var stop=clip.Report.Items("report").Cast<Json>().First();
        Assert(stop.Items("impacts").Length==5&&((Json)stop.Items("impacts")[0]).Text("obstacle")=="stop","five impacts including stop");
        var prior=Packed;
        Assert(!await Simulate(plan.Replace("\"mass_kg\":0.4","\"mass_kg\":-1"))&&Packed==prior&&clip!=null,"invalid mass keeps prior simulation");
        Assert(await Change(source.Replace("lift = 0mm","lift = 95mm"),plan,"Lift stop")&&clip==null,"editing invalidates results");
        Assert(await Simulate(plan),"raised stop");
        Assert(!((Json)clip.Report.Items("report")[0]).Items("impacts").Cast<Json>().Any(r=>r.Text("obstacle")=="stop"),"raised fixture clears");
        await Example("Meridian");
        Assert(await Simulate(plan),"clock dynamics");
        await PoseTest("hinge",.375);
        await Example("Table");
        Assert(await Change(source.Replace("1.4m","2m"),null,"desk")&&await Check()&&contacts.Items("parts").Length==5,"edited assembly and contact solve");
        Assert(contacts.Obj("contacts").Text("complete")=="True"&&contacts.Obj("contacts").Items("pairs").Length==10,"pair coverage");
        Assert(await LoadModel("","Blank",null),"new model");
        await AddShape("Box");
        Assert(scene.Parts.Count==1&&selected=="solid1","create cube");
        window.UpdateLayout();Pick(new Point(Stage.ActualWidth*.5,Stage.ActualHeight*.5));
        Assert(selected=="solid1","part picking");
        await Shot("box");
        Assert(N<Canvas>("Handles").Children.Count==9,"three drag axes");
        await Translate("solid1_x",12.5);
        Assert(Math.Abs(scene.Find("solid1").Center.X-.0125)<1e-10,"translation updates source");
        await History(true);
        string text=source;var prevScene=scene;
        Assert(!await Change(source.Replace("width = 60mm","width = -10mm"),null,"bad width")&&text==source&&prevScene==scene,"invalid edit rollback");
        Field("Width").Text="85";
        Assert(draft&&!Save(false),"unapplied fields cannot be saved");
        await ClickAction();
        Assert(Math.Abs(scene.Box.SizeX-.085)<1e-8,"resize");
        await History(true);Assert(source==text,"undo");await History(false);Assert(source!=text,"redo");
        await CopySolid(SolidBlock(source,selected));
        Assert(scene.Parts.Count==2&&selected=="solid2","duplicate");
        await History(true);
        await AddShape("Cylinder");
        Assert(scene.Parts.Count==2&&Active!=null,"add cylinder");
        var edit=NumberLine.Replace(source,m=>{
            string k=m.Groups[1].Value;
            return k=="solid2_x"?"param solid2_x = 0mm":k=="solid2_height"?"param solid2_height = 90mm":m.Value;
        });
        Assert(await Change(edit+"\nresult1 = difference(solid1,solid2)\n",null,"cut","result1")&&scene.Parts.Count==1&&Active.Stats.Text("genus")=="1","closed through cut");
        await Shot("cut");
        Field("Solid2 radius").Text="12";
        await ClickAction();
        Assert(source.Contains("param solid2_radius = 12mm")&&Active.Stats.Text("genus")=="1","edit bore through combined result");
        string project=Path.Combine(output,"cut.ax");
        Data.Save(project,Packed,false);
        Assert(await LoadModel(Data.Load(project),"cut",project)&&!Dirty,"reopen design");
        Assert(await Change(source.Replace("12mm","13mm"),null,"bore")&&Dirty,"edit file");
        Assert(Save(false)&&Data.Load(project)==Packed&&!Dirty,"durable save");
        Assert(await Change(source.Replace("13mm","12mm"),null,"bore")&&Save(false),"restore bore");
        Assert(await Check(),"inspect cut");
        Assert(await Export(Path.Combine(output,"cut.glb")),"GLB");
        string obj=Path.Combine(output,"cut.obj");
        Assert(await Export(obj),"OBJ");
        var bytes=File.ReadAllBytes(obj);
        Assert(!await Export(obj)&&bytes.SequenceEqual(File.ReadAllBytes(obj)),"refuse overwrite");
        foreach(var kind in new[]{"Bevel","Cone","Torus","Sphere"}){
            await LoadModel("","Blank",null);await AddShape(kind);Assert(scene.Parts.Count==1,"add "+kind);
        }
        ChangeMode("Simulate");
        await ClickAction();
        Assert(clip!=null,"user shape slider");
        var packed=Packed;
        Assert(await LoadModel(packed,"Saved",null)&&plan!=null&&Packed==packed,"saved plan round trip");
        foreach(string ex in examples) {
            await Example(ex);Assert(scene.Parts.Count>0&&title==ex,"template "+ex);
        }
        await Example("Carriage");
        window.Width=1050;window.Height=680;
        await Shot("small");
        ChangeMode("Inspect");
        Select("saddle");
        await Shot("inspect");
        Assert(await Check()&&contacts.Obj("contacts").Text("complete")=="True","carriage contacts complete");
        await Shot("inspected");
        ChangeMode("Model");
        Field("Lift").Text="95";
        await ClickAction();
        ChangeMode("Simulate");
        await ClickAction();
        Assert(!((Json)clip.Report.Items("report")[0]).Items("impacts").Cast<Json>().Any(r=>r.Text("obstacle")=="stop"),"raised carriage via controls");
        Assert(await LoadModel("","blank",null),"empty document");
        await AddShape("Box");
        await CopySolid(SolidBlock(source,selected));
        Assert(scene.Parts.Count==2,"added twin");
        var toDelete=SolidBlock(source,selected);
        Assert(await Change(source.Remove(toDelete.Index,toDelete.Length),null,"remove")&&scene.Parts.Count==1,"remove solid");
        var before=scene.Parts.Single().Color;
        Assert(await Change(Recolor(source,scene.Parts.Single().Slot,C("#F06D29")),null,"color")&&scene.Parts.Single().Color!=before,"swatch recoloring");
        Assert(await Change(source.Replace("solid1_rotateZ = 0deg","solid1_rotateZ = 45deg"),null,"rotate")&&scene.Box.SizeX>.06,"rotation");
    }
}
}
