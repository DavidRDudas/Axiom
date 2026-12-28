using System;
using System.IO;
using System.Linq;
using System.Reflection;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Markup;
using System.Windows.Media.Media3D;
using Microsoft.Win32;

namespace AxiomStudio {
partial class Studio {
    void Redesign(){
        if(busy||!LeaveFields())return;
        Stop();
        if(plan==null||scene.Parts.Count==0){
            Error("Open Linear carriage in the example library, or run a slider with a physical stop in Simulate first.");
            return;
        }
        var review=new TravelReview(this);
        if(review.Window.ShowDialog()==true)ApplyTravel(review.Result);
    }
    bool ApplyTravel(TravelStudy study){
        if(busy||draft||study==null||!study.Approved||study.Before!=scene||study.Original!=source||study.Plan!=plan)
            return false;
        Install(study.After,study.Proposal,plan,"Travel updated",study.Stop,true,null);
        ChangeMode("Simulate");
        AttachMotion(study.Playback,study.Plan);
        if(!testing)TogglePlay();
        return true;
    }
    sealed partial class TravelReview {
        readonly Studio app;
        public readonly Window Window;
        readonly Grid root;
        readonly Viewport3D view;
        readonly Slider progress;
        readonly TextBox target,margin,volume;
        readonly CheckBox widen,limits;
        bool tight,baseFit;
        readonly TranslateTransform3D slide=new TranslateTransform3D();
        bool working,cancelling,proposed;
        public TravelStudy Result {get;private set;}
        public T Get<T>(string id) where T:class{return (T)root.FindName(id);}
        Button Button(string id){return Get<Button>(id);}
        TextBlock Label(string id){return Get<TextBlock>(id);}
        StackPanel Rows(string id){return Get<StackPanel>(id);}
        static string Mm(double x){return (1000*x).ToString("0.####")+" mm";}
        public TravelReview(Studio app){
            this.app=app;
            using(var resource=Assembly.GetExecutingAssembly().GetManifestResourceStream("Travel.xaml"))
                root=(Grid)XamlReader.Load(resource);
            Window=app.Dialog("Redesign   /   "+app.title,Math.Min(1040,app.window.ActualWidth-50),
                Math.Min(742,app.window.ActualHeight-35),root);
            Window.MinWidth=820;Window.MinHeight=530;
            view=Get<Viewport3D>("Assembly");progress=Get<Slider>("Progress");target=Get<TextBox>("Target");
            margin=Get<TextBox>("EdgeMargin");volume=Get<TextBox>("VolumeLimit");widen=Get<CheckBox>("Widen");
            limits=Get<CheckBox>("ToleranceMode");
            var movers=Data.Read(app.plan).Items("bodies").Cast<System.Collections.Generic.Dictionary<string,object>>();
            if(movers.Any(j=>j.Text("kind")=="hinge"&&!j.ContainsKey("rack_deg_per_mm")&&j.Items("axis").Length==3&&j.Point("axis").Y!=0))
                Get<DockPanel>("RepairPanel").Visibility=Visibility.Visible;
            if(movers.Any(j=>j.ContainsKey("rack_deg_per_mm")))Get<DockPanel>("ZeroPanel").Visibility=Visibility.Visible;
            if(movers.Count(j=>j.ContainsKey("rack_deg_per_mm")&&j.Items("axis").Length==3&&j.Point("axis").Y!=0)>1)
                Get<DockPanel>("PhasePanel").Visibility=Visibility.Visible;
            var phase=Get<TextBox>("PhaseCap");
            Get<CheckBox>("IndexArm").Checked+=(s,e)=>{phase.IsEnabled=true;Reset();};
            Get<CheckBox>("IndexArm").Unchecked+=(s,e)=>{phase.IsEnabled=false;Reset();};
            phase.TextChanged+=(s,e)=>Reset();
            var shift=Get<TextBox>("ShiftCap");
            Get<CheckBox>("MoveHinge").Checked+=(s,e)=>{shift.IsEnabled=true;Reset();};
            Get<CheckBox>("MoveHinge").Unchecked+=(s,e)=>{shift.IsEnabled=false;Reset();};
            shift.TextChanged+=(s,e)=>Reset();
            var profile=Get<CheckBox>("ProfileScale");
            profile.Checked+=(s,e)=>Reset();profile.Unchecked+=(s,e)=>Reset();
            limits.Checked+=(s,e)=>Reset();limits.Unchecked+=(s,e)=>Reset();
            foreach(string name in new[]{"StopError","BedError","WidthError","ZeroError"})Get<TextBox>(name).TextChanged+=(s,e)=>Reset();
            margin.TextChanged+=(s,e)=>Reset();volume.TextChanged+=(s,e)=>Reset();
            widen.Checked+=(s,e)=>Reset();widen.Unchecked+=(s,e)=>Reset();
            Get<Canvas>("Section").SizeChanged+=(s,e)=>DrawSection();
            Button("Detail").Click+=(s,e)=>{baseFit=tight=false;detail=!detail;DrawSection();};
            Button("BaseFit").Click+=(s,e)=>{detail=true;Show(Result.Approved);baseFit=true;DrawSection();};
            Button("Tight").Click+=(s,e)=>{detail=true;Show(true);tight=true;DrawSection();};
            Button("Propose").Click+=async(s,e)=>await Analyze();
            Button("Original").Click+=(s,e)=>{if(zone!=null||failureView)detail=false;ComparePose(false);};
            Button("Proposed").Click+=(s,e)=>ComparePose(true);
            Button("ShaftView").Click+=(s,e)=>{shafts=!shafts;Show(proposed);};
            Button("Apply").Click+=(s,e)=>{if(Result!=null&&Result.Approved)Window.DialogResult=true;};
            Button("Report").Click+=(s,e)=>SaveReport();
            Button("Dismiss").IsCancel=true;
            Button("Dismiss").Click+=(s,e)=>Window.Close();
            Window.Closing+=(s,e)=>{
                if(!working)return;
                e.Cancel=true;cancelling=true;app.engine.Cancel();
                Label("Verdict").Text="Cancelling…";
            };
            target.TextChanged+=(s,e)=>Reset();
            progress.ValueChanged+=(s,e)=>Position();
            Get<CheckBox>("ReturnStroke").Checked+=(s,e)=>Position();
            Get<CheckBox>("ReturnStroke").Unchecked+=(s,e)=>Position();
            view.SizeChanged+=(s,e)=>FrameView();
            Window.ContentRendered+=(s,e)=>{target.Focus();target.SelectAll();};
            Reset();
        }
        void SaveReport(){
            if(Result==null)return;
            var d=new SaveFileDialog{Filter="JSON (*.json)|*.json",FileName="travel-report.json",OverwritePrompt=false};
            if(d.ShowDialog(Window)!=true)return;
            try{Data.Save(d.FileName,Data.Stringify(Result.Evidence),false);}
            catch(Exception e){MessageBox.Show(Window,e.Message,"Travel report");}
        }
        void Status(string title,string reason,string color="#263D55"){
            Label("Verdict").Text=title;Label("Verdict").Foreground=B(color);Label("Reason").Text=reason;
        }
        void Reset(){
            Get<CheckBox>("ReturnStroke").IsChecked=false;
            Result=null;detail=tight=baseFit=failureView=shafts=false;zone=null;
            Button("ShaftView").Visibility=Visibility.Collapsed;
            Button("BaseFit").Visibility=Visibility.Collapsed;
            Button("Proposed").Content="Proposed";
            Label("MeasureTitle").Text="TRAVEL TO STOP";
            bool test=limits.IsChecked==true;
            Get<Border>("TolerancePanel").Visibility=test?Visibility.Visible:Visibility.Collapsed;
            Label("TravelLabel").Text=test?"Min travel (mm)":"Travel (mm)";
            Get<ProgressBar>("CaseProgress").Visibility=Visibility.Collapsed;
            Label("Measurements").Visibility=Label("Ranges").Visibility=Button("Tight").Visibility=Visibility.Collapsed;
            volume.IsEnabled=widen.IsChecked==true||test;
            Button("Detail").IsEnabled=false;
            Button("Apply").IsEnabled=Button("Report").IsEnabled=Button("Proposed").IsEnabled=progress.IsEnabled=false;
            Rows("Checks").Children.Clear();Rows("Bars").Children.Clear();
            Label("Footnote").Text="Find a redesign to compare travel and inspect the motion.";
            Status(widen.IsChecked==true?"Stop and support":"Only the stop can move",
                "Studio checks full contact and measures the distance to the nearest edge, including holes."+
                (widen.IsChecked==true?" It can widen a box support within the volume limit.":" The support stays fixed."));
            if(test)Status("Check manufacturing limits",
                "Travel is now a minimum. Studio checks the entire range of placement and width errors, including values between the limits.");
            Show(false);progress.Value=0;
        }
        void Check(string text){
            var row=new DockPanel{Margin=new Thickness(0,5,0,0)};
            var glyph=Glyph("check",B("#008477"),15);glyph.Margin=new Thickness(0,0,7,0);
            row.Children.Add(glyph);row.Children.Add(T(text,13,"#24445A"));
            Rows("Checks").Children.Add(row);
        }
        void Bar(string name,double distance,string color){
            var row=new DockPanel{Margin=new Thickness(0,6,0,0)};
            var left=T(name,12);left.Width=73;row.Children.Add(left);
            var right=T(Mm(distance),12,color,true);right.Width=98;right.TextAlignment=TextAlignment.Right;
            DockPanel.SetDock(right,Dock.Right);row.Children.Add(right);
            var track=new Grid{Background=B("#E9EEF4"),Height=9};
            track.ColumnDefinitions.Add(new ColumnDefinition{Width=new GridLength(distance,GridUnitType.Star)});
            track.ColumnDefinitions.Add(new ColumnDefinition{Width=new GridLength(Result.Limit-distance,GridUnitType.Star)});
            track.Children.Add(new Border{Background=B(color),CornerRadius=new CornerRadius(3)});
            row.Children.Add(track);Rows("Bars").Children.Add(row);
        }
        string phaseLabel="";
        void ReportPhase(double degrees){
            Window.Dispatcher.Invoke(new Action(()=>{
                if(cancelling)return;
                phaseLabel=Num(degrees)+"°   /   ";
                Status("Trying "+Num(degrees)+"°","Checking the attachments at this angle before testing all manufacturing limits.");
                Get<ProgressBar>("CaseProgress").Visibility=Visibility.Collapsed;
            }));
        }
        void ReportProgress(int index,int count){
            Window.Dispatcher.Invoke(new Action(()=>{
                if(cancelling)return;
                if(index==0)Status(phaseLabel+"Verifying the full range…","Checking the full tolerance range and joint motion through first contact.");
                else Status(phaseLabel+"Checking case "+index+" of "+count,"Rebuilding the parts, checking both mounting faces and simulating the full stroke.");
                var bar=Get<ProgressBar>("CaseProgress");
                bar.Visibility=Visibility.Visible;bar.Maximum=count+1;bar.Value=index==0?count:index-1;
            }));
        }
        public async Task Analyze(){
            if(working)return;
            Reset();
            phaseLabel="";working=true;cancelling=false;app.engine.Begin();
            Get<DockPanel>("PhasePanel").IsEnabled=Get<DockPanel>("RepairPanel").IsEnabled=false;
            limits.IsEnabled=Get<Border>("TolerancePanel").IsEnabled=false;
            Button("Propose").IsEnabled=target.IsEnabled=margin.IsEnabled=widen.IsEnabled=volume.IsEnabled=false;
            try{
                var goal=Data.Parse(target.Text);
                var minimum=Data.Parse(margin.Text);bool resize=widen.IsChecked==true;
                var settings=limits.IsChecked==true?new Fabrication(Data.Parse(Get<TextBox>("StopError").Text),
                    Data.Parse(Get<TextBox>("BedError").Text),Data.Parse(Get<TextBox>("WidthError").Text),Get<CheckBox>("ProfileScale").IsChecked==true,
                    Data.Parse(Get<TextBox>("ZeroError").Text)):null;
                double budget=resize||settings!=null?Data.Parse(volume.Text):0;
                Status("Checking travel…","Measuring first contact, checking the support and sweeping moving parts against fixed geometry.");
                var study=new TravelStudy(app.engine,app.scene,app.source,app.plan);
                double cap=Get<CheckBox>("MoveHinge").IsChecked==true?Data.Parse(Get<TextBox>("ShiftCap").Text):0;
                double phase=Get<CheckBox>("IndexArm").IsChecked==true?Data.Parse(Get<TextBox>("PhaseCap").Text):0;
                study=await Task.Run(()=>study.Review(goal,minimum,resize,budget,settings,ReportProgress,cap,phase,ReportPhase));
                if(cancelling)return;
                Result=study;Button("Report").IsEnabled=true;
                if(study.Failure!=null){
                    var proof=study.Evidence.Obj("continuous");
                    string verdict=study.Evidence.Text("status")=="refused"?"Goal declined":"Check incomplete";
                    if(proof.Text("status")=="unresolved")verdict="Range unresolved";
                    if(proof.Obj("counterexample")!=null)verdict="Failure inside range";
                    if(proof.Obj("joint_contact")!=null)verdict="Joint ranges conflict";
                    Status(verdict,study.Failure,"#AD422F");
                    Label("Footnote").Text="No changes applied. The report includes the reason and completed checks.";
                    if(proof.Obj("counterexample")!=null&&proof.Items("stop_collision_xz_mm").Length==4)
                        ShowZone(proof);
                    else if(proof.Obj("counterexample")!=null&&study.FailedSeat!=null&&
                        proof.Obj("counterexample").Text("code")=="PARTIAL_SEAT")ShowMissingFoot();
                    else if(proof.Obj("joint_contact")!=null){
                        var pair=proof.Obj("joint_contact");
                        Label("MeasureTitle").Text="CONFLICTING JOINT POSITIONS";
                        Label("Measurements").Visibility=Label("Ranges").Visibility=Visibility.Visible;
                        Label("Measurements").Foreground=B("#AA412B");
                        Label("Measurements").Text=pair.Items("parts")[0]+"   "+ShiftText(pair.Items("first_translation_mm"));
                        Label("Ranges").Text=pair.Items("parts")[1]+"   "+ShiftText(pair.Items("second_translation_mm"));
                        if(study.ConflictScene!=null)ShowConflict(pair);
                    }
                    return;
                }
                var direction=TravelStudy.Direction(study.Delta<0?-study.Axis:study.Axis);
                string change=study.Delta==0?"":"Shift “"+study.Stop+"” by "+Mm(Math.Abs(study.Delta))+" along "+direction+". ";
                if(study.Widened)change+="Widen “"+study.Support+"” from "+Num(study.WidthBefore)+" to "+Num(study.WidthAfter)+" mm.";
                if(study.Indexed>=0)change+=" Rotate attachments on "+study.IndexedJoint+" by "+Num(study.Phase)+"° around +Y.";
                if(study.Relocated>=0)change+=" Move "+study.MovedJoint+" by "+Mm(study.HingeMove.Length)+
                    " along "+TravelStudy.Direction(study.HingeMove)+".";
                Status(study.Approved?"Verified in simulation":"Goal already met",
                    study.Approved?change:"The existing design meets both targets.","#00766D");
                if(study.HasLimits){
                    var proof=study.Evidence.Obj("continuous");
                    var mount=proof.Obj("mounting");
                    var span=proof.Items("travel_mm");
                    Label("Verdict").Text="Full range verified";
                    if(proof.Number("shaft_zero_plus_minus_deg")>0)
                        Check("Each shaft offset   ±"+Num(proof.Number("shaft_zero_plus_minus_deg"))+"°");
                    if(study.HasPlay)Check("Both directions and all play states");
                    foreach(var raw in study.Evidence.Items("shaft_fits")){
                        var fit=(System.Collections.Generic.Dictionary<string,object>)raw;
                        Check(fit.Text("joint")+" radial gap   "+String.Join("–",fit.Items("radial_gap_mm").Select(v=>Convert.ToDouble(v).ToString("0.0000")))+" mm");
                    }
                    Check("Stop margin ≥ "+Num(mount.Number("stop_min_mm"))+" mm");
                    Check("Base margin ≥ "+Num(mount.Number("base_min_mm"))+" mm");
                    Check("Max. added volume   "+Num(Convert.ToDouble(mount.Items("volume_change_cm3")[1]))+" cm³");
                    Label("Ranges").Text="Continuous travel range   "+Num(Convert.ToDouble(span[0]))+" – "+Num(Convert.ToDouble(span[1]))+" mm    /    "+
                        proof["moving_fixed_pairs"]+" moving–fixed pairs"+
                        (study.Bodies.Length>1?"    /    "+proof["moving_moving_pairs"]+" between moving groups":"");
                    if(study.Bodies.Length>1)Check(study.RackCount>0?study.RackCount+(study.RackCount==1?" rack-driven hinge":" rack-driven hinges"):study.Bodies.Length+" independent joints");
                    Button("Tight").Visibility=Label("Ranges").Visibility=Visibility.Visible;
                }else if(study.Widened){
                    Check("Added volume  "+Num(study.ExtraVolume)+" cm³");
                    Check("Base margin  "+Num(study.BaseSeat.Margin)+" mm");
                }
                Check(study.Locked+" parts unchanged");
                if(!study.HasLimits)Check(study.Evidence["moving_fixed_pairs"]+" moving–fixed pairs checked");
                Check("Nominal impact at "+study.FirstHit.ToString("0.0000")+" s");
                Button("Detail").IsEnabled=true;
                Bar("Original",study.Current,"#506883");
                if(study.Approved)Bar("Proposed",study.Goal,"#087F75");
                Label("Footnote").Text="Joint limit "+Mm(study.Limit)+"   ·   Drag to inspect travel. Playback uses the simulated timing.";
                Button("Apply").IsEnabled=Button("Proposed").IsEnabled=study.Approved;
                if(study.BaseSeat!=null)Button("BaseFit").Visibility=Visibility.Visible;
                shafts=study.Indexed>=0&&study.Approved;
                if(shafts&&OriginalCrossing.Text("stroke")=="return")Get<CheckBox>("ReturnStroke").IsChecked=true;
                progress.IsEnabled=true;Show(study.Approved);
                progress.Value=shafts?Math.Min(1,OriginalCrossing.Number("rack_mm")/(1000*study.Goal)):1;
            }catch(OperationCanceledException){Status("Cancelled","Your model is unchanged.");}
            catch(Exception ex){Reset();Status("Check incomplete",ex.Message,"#AD422F");}
            finally{
                Get<DockPanel>("PhasePanel").IsEnabled=Get<DockPanel>("RepairPanel").IsEnabled=true;
                working=false;Button("Propose").IsEnabled=target.IsEnabled=margin.IsEnabled=widen.IsEnabled=true;
                limits.IsEnabled=Get<Border>("TolerancePanel").IsEnabled=true;
                Get<ProgressBar>("CaseProgress").Visibility=Visibility.Collapsed;
                volume.IsEnabled=widen.IsChecked==true||limits.IsChecked==true;
                if(cancelling)Window.Close();
            }
        }
        Vector3D Axis {get{return progress.IsEnabled?Result.Axis:new Vector3D(1,0,0);}}
        void Show(bool candidate){
            proposed=candidate;baseFit=tight=false;
            var geometry=candidate?(Result.After??Result.ConflictScene):app.scene;
            driven.Clear();
            var model=new Model3DGroup();Light(model);
            bool conflict=candidate&&Result.ConflictScene!=null;
            Get<Grid>("WitnessMarker").Visibility=conflict?Visibility.Visible:Visibility.Collapsed;
            var visible=conflict?Witness.Items("parts").Select(name=>geometry.Find(name.ToString())):geometry.Parts.AsEnumerable();
            if(shafts)visible=visible.Where(OnShaft);
            foreach(var p in visible){
                var mesh=new GeometryModel3D(p.Mesh,app.scene.Find(p.Name).Paint);
                if(progress.IsEnabled&&Result.Members.Contains(p.Name))mesh.Transform=slide;
                if(progress.IsEnabled)BindRack(geometry,p,mesh);
                if(candidate&&Result.ConflictScene!=null)ConflictPose(p,mesh);
                model.Children.Add(mesh);
            }
            view.Children.Clear();view.Children.Add(new ModelVisual3D{Content=model});
            Frame(Button(candidate?"Original":"Proposed"));
            StyleButton(Button(candidate?"Proposed":"Original"),"#223B54","White");
            Position();FrameView();DrawSection();
        }
        void Position(){
            double distance=progress.IsEnabled?(proposed?Result.Goal:Result.Current)*progress.Value:0;
            var v=Axis*distance;slide.OffsetX=v.X;slide.OffsetZ=v.Z;
            foreach(var action in driven)action(distance*1000);
            Label("Position").Text=Mm(distance);
        }
        void FrameView(){
            if(view.ActualWidth<1||view.ActualHeight<1)return;
            if(shafts){FrameShafts();return;}
            if(proposed&&Result!=null&&Result.ConflictScene!=null){FocusConflict();return;}
            // Fit both states in the same projected frame, including the far end of the stroke.
            var bounds=app.scene.Box;
            if(progress.IsEnabled){
                bounds.Union(Result.After.Box);
                foreach(string member in Result.Members){
                    var p=app.scene.Find(member);
                    var offset=Axis*Math.Max(Result.Current,Result.Goal);
                    bounds.Union(p.Lower+offset);bounds.Union(p.Upper+offset);
                }
            }
            var up=new Vector3D(0,1,0);
            var normal=Vector3D.CrossProduct(Axis,up)+up*.44+Axis*.23;normal.Normalize();
            var right=Vector3D.CrossProduct(up,normal);right.Normalize();
            var vertical=Vector3D.CrossProduct(normal,right);
            var size=new Vector3D(bounds.SizeX,bounds.SizeY,bounds.SizeZ);
            var center=bounds.Location+size*.5;
            Func<Vector3D,double> span=v=>Math.Abs(v.X*size.X)+Math.Abs(v.Y*size.Y)+Math.Abs(v.Z*size.Z);
            double width=1.09*Math.Max(span(right),span(vertical)*view.ActualWidth/view.ActualHeight);
            view.Camera=new OrthographicCamera(center+normal*size.Length*3,-normal,up,width){NearPlaneDistance=0,FarPlaneDistance=size.Length*6};
        }
    }
}
}
