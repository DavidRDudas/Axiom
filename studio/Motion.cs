using System;
using System.IO;
using System.Linq;
using System.Collections.Generic;
using System.Windows;
using System.Windows.Media.Media3D;
using System.Windows.Controls;
using System.Windows.Threading;
using System.Diagnostics;
using System.Threading.Tasks;
using Microsoft.Win32;
using Json=System.Collections.Generic.Dictionary<string,object>;

namespace AxiomStudio {
sealed class Motion {
    public string FileName;
    public Json Report;
    public double Duration;
    public readonly List<Track> Channels=new List<Track>();
    public class Track {
        public Part[] Members;
        public Point3D Pivot;
        public Vector3D Axis;
        public bool Slider;
        public double[][] Keys;
        public Transform3D Pose(double time){
            int lo=0,hi=Keys.Length-1;
            while(hi-lo>1){int mid=(hi+lo)/2;if(Keys[mid][0]<=time)lo=mid;else hi=mid;}
            var a=Keys[lo];var b=Keys[hi];
            double t=b[0]==a[0]?0:Math.Max(0,Math.Min(1,(time-a[0])/(b[0]-a[0])));
            double x=a[1]+(b[1]-a[1])*t;
            if(Slider)return new TranslateTransform3D(Axis*x);
            return new RotateTransform3D(new AxisAngleRotation3D(Axis,x),Pivot);
        }
    }
    // Only world joints baked by the simulator are played here. Native clips use Axiom's own viewer.
    public static Motion Decode(Scene scene,string path,Json report){
        var m=new Motion{FileName=path,Report=report,Duration=report.Number("duration_s")};
        var clip=Data.Read(Data.Load(path));
        foreach(Json t in clip.Items("tracks")){
            if(t.Text("parent")!="")throw new InvalidDataException("Use the native motion viewer for parented clips.");
            var v=t.Point("axis")-new Point3D();v.Normalize();
            var row=new Track{Axis=v,Slider=t.Text("kind")=="slider",Pivot=scene.Find(t.Text("pivot_part")).Center,
                Members=t.Items("members").Select(x=>scene.Find(x.ToString())).ToArray(),
                Keys=t.Items("keys").Select(k=>((System.Collections.IEnumerable)k).Cast<object>().Select(x=>Convert.ToDouble(x)).ToArray()).ToArray()};
            if(row.Keys.Length<2||row.Members.Any(x=>x==null))throw new InvalidDataException("Incomplete motion keys.");
            m.Channels.Add(row);
        }
        return m;
    }
}
partial class Studio {
    Motion clip;
    DispatcherTimer clock;
    readonly Stopwatch elapsed=new Stopwatch();
    double startTime,position;
    Button play;
    void SetupMotion(){
        clock=new DispatcherTimer{Interval=TimeSpan.FromMilliseconds(16)};
        clock.Tick+=(s,e)=>{
            if(clip==null){Stop();return;}
            double now=startTime+elapsed.Elapsed.TotalSeconds;
            SetTime(now%clip.Duration);
        };
        var transport=Stack("Transport");
        play=Btn("",TogglePlay,"play");play.ToolTip="Play / pause   Space";Accent(play);transport.Children.Add(play);
        var rewind=Btn("",()=>{Stop();SetTime(0);},"rewind");rewind.ToolTip="Start of simulation";transport.Children.Add(rewind);
        var finish=Btn("",()=>{InvalidateMotion();Mount(true);Panel();Message("Rest pose   ·   Run simulation to play again.");},"box");
        finish.ToolTip="Return to the rest model and close playback";transport.Children.Add(finish);
        var seek=N<Slider>("Seek");
        seek.ValueChanged+=(s,e)=>{if(clip!=null&&Math.Abs(position-seek.Value)>1e-9){Stop();SetTime(seek.Value);}};
        seek.PreviewMouseDown+=(s,e)=>Stop();
    }
    void Stop(){
        if(clock==null)return;
        clock.Stop();elapsed.Reset();play.Content=Glyph("play",System.Windows.Media.Brushes.White);
    }
    void TogglePlay(){
        if(clip==null||busy||N<Border>("Picture").Visibility==Visibility.Visible)return;
        if(clock.IsEnabled){Stop();return;}
        startTime=position;elapsed.Restart();clock.Start();
        play.Content=Glyph("pause",System.Windows.Media.Brushes.White);
    }
    void SetTime(double seconds){
        if(clip==null)return;
        position=Math.Min(Math.Max(seconds,0),clip.Duration);
        N<Slider>("Seek").Value=position;
        N<TextBlock>("Clock").Text=String.Format("{0:0.00} / {1:0.00} s",position,clip.Duration);
        foreach(var t in clip.Channels){
            var mat=t.Pose(position);
            foreach(var p in t.Members)p.Display.Transform=mat;
        }
    }
    void InvalidateMotion(){
        Stop();position=0;clip=null;
        foreach(var p in scene.Parts)if(p.Display!=null)p.Display.Transform=Transform3D.Identity;
        N<Border>("Timeline").Visibility=Visibility.Collapsed;
    }
    Json DefaultPlan(){
        var name=Active==null?scene.Parts[0].Name:selected;
        return Data.Read(Data.Stringify(new{name="Studio",hz=120,steps=360,gravity=new[]{0,-9.81,0},
            bodies=new[]{new{name="Body",kind="slider",members=new[]{name},pivot_part=name,axis=new[]{1,0,0},
                mass_kg=1,initial=0,velocity=.15,limits=new[]{0,.1},restitution=.8}}}));
    }
    void Dynamics(){
        string native=Sample(Path.GetFileNameWithoutExtension(title),title=="Rocker"?".live.json":".json");
        if(examples.Contains(title)&&File.Exists(native)&&!native.EndsWith("Meridian.json",StringComparison.OrdinalIgnoreCase))
            ActionButton("Play linkage in GPU viewer",()=>Gpu(native),"expand",false);
        var settings=plan==null?DefaultPlan():Data.Read(plan);
        var bodies=settings.Items("bodies").Cast<Json>().ToArray();
        if(bodies.Length==1){
            var body=bodies[0];
            string[] names=scene.Parts.Select(p=>p.Name).ToArray();
            var members=body.Items("members").Cast<string>().ToArray();
            bool group=members.Length>1;
            var choices=group?new[]{body.Text("name")+" ("+members.Length+" parts)"}.Concat(names).ToArray():names;
            var member=Options(Fields,"Moving",choices,group?0:Math.Max(0,Array.IndexOf(names,members.FirstOrDefault())));
            var kind=Options(Fields,"Joint",new[]{"Slider","Hinge"},body.Text("kind")=="hinge"?1:0);
            var axis=body.Items("axis").Select(x=>Convert.ToDouble(x)).ToArray();
            var axes=new[]{"X","Y","Z","−X","−Y","−Z"};
            int ai=Array.FindIndex(axis,x=>Math.Abs(x)==1);
            bool arbitrary=ai<0||axis.Count(x=>x!=0)!=1;
            var direction=Options(Fields,"Axis",arbitrary?axes.Concat(new[]{"Custom"}).ToArray():axes,arbitrary?6:ai+(axis[ai]<0?3:0));
            var pivot=Options(Fields,"Pivot part",names,Math.Max(0,Array.IndexOf(names,body.Text("pivot_part"))));
            var mass=InputField(Fields,"Mass",body.Text("mass_kg"),"kg");
            var speed=InputField(Fields,"Velocity",body.Text("velocity","0"));
            var initial=InputField(Fields,"Start",body.Text("initial","0"));
            var limits=body.Items("limits");
            var lower=InputField(Fields,"Lower stop",limits.Length==2?Convert.ToString(limits[0]):"");
            var upper=InputField(Fields,"Upper stop",limits.Length==2?Convert.ToString(limits[1]):"");
            var bounce=InputField(Fields,"Restitution",body.Text("restitution","0"));
            var obstacles=body.Items("obstacles").Select(x=>x.ToString()).ToArray();
            var stops=new[]{"None"}.Concat(names).ToArray();
            if(obstacles.Length>1)stops=stops.Concat(new[]{"Plan obstacles"}).ToArray();
            var obstacle=Options(Fields,"Obstacle",stops,obstacles.Length>1?stops.Length-1:
                Math.Max(0,Array.IndexOf(stops,obstacles.FirstOrDefault())));
            var spring=InputField(Fields,"Spring",body.Text("spring","0"));
            var damping=InputField(Fields,"Damping",body.Text("damping","0"));
            var seconds=InputField(Fields,"Duration",Data.F(settings.Number("steps")/settings.Number("hz")),"s");
            Action controls=()=>{
                bool slider=kind.SelectedIndex==0;
                obstacle.IsEnabled=slider;pivot.IsEnabled=!slider;
                speed.ToolTip=slider?"Metres per second":"Degrees per second";
                initial.ToolTip=lower.ToolTip=upper.ToolTip=slider?"Metres":"Degrees";
            };
            kind.SelectionChanged+=(s,e)=>{
                bool slider=kind.SelectedIndex==0;
                initial.Text="0";speed.Text=slider?"0.15":"100";lower.Text=slider?"0":"-90";upper.Text=slider?"0.1":"90";
                spring.Text=damping.Text="0";obstacle.SelectedIndex=0;controls();
            };controls();
            Note("Slider in m and m/s. Hinge in degrees and °/s. Leave both stops blank for free travel. Only named slider obstacles and joint limits stop motion.");
            ActionButton("Run simulation",async()=>{
                try{
                    bool slider=kind.SelectedIndex==0;
                    var edit=Data.Read(Data.Stringify(settings));var item=(Json)edit.Items("bodies")[0];
                    string moving=member.SelectedItem.ToString();
                    bool keepGroup=group&&member.SelectedIndex==0;
                    if(!keepGroup)item["members"]=new[]{moving};
                    item["pivot_part"]=slider?(keepGroup?body.Text("pivot_part"):moving):pivot.SelectedItem.ToString();
                    item["kind"]=slider?"slider":"hinge";
                    if(item.Text("kind")!=body.Text("kind")){item.Remove("equilibrium");item.Remove("drive");}
                    int index=direction.SelectedIndex;
                    if(index<6){int[] a={0,0,0};a[index%3]=index<3?1:-1;item["axis"]=a;}
                    item["velocity"]=Data.Parse(speed.Text);item["initial"]=Data.Parse(initial.Text);
                    item["mass_kg"]=Data.Parse(mass.Text);item["restitution"]=Data.Parse(bounce.Text);
                    item["spring"]=Data.Parse(spring.Text);item["damping"]=Data.Parse(damping.Text);
                    if(lower.Text.Trim()==""&&upper.Text.Trim()=="")item.Remove("limits");
                    else item["limits"]=new[]{Data.Parse(lower.Text),Data.Parse(upper.Text)};
                    if(!slider||obstacle.SelectedIndex==0)item.Remove("obstacles");
                    else if(obstacle.SelectedIndex<=names.Length)item["obstacles"]=new[]{obstacle.SelectedItem.ToString()};
                    edit["steps"]=Convert.ToInt32(Math.Round(Data.Parse(seconds.Text)*settings.Number("hz")));
                    await Simulate(Data.Stringify(edit));
                }catch(Exception ex){Error(ex.Message);}
            },"play");
        }else{
            var followers=bodies.Where(b=>b.ContainsKey("rack_deg_per_mm")).ToArray();
            Note("Custom plan with "+bodies.Length+" joints. Edit the JSON plan to change members.");
            foreach(var f in followers)Note(f.Text("name")+" follows "+bodies[0].Text("name")+" at "+f.Text("rack_deg_per_mm")+"° per mm."+
                (TravelStudy.Play(f)>0?" Backlash "+f.Text("rack_backlash_deg")+"°. Kinematic follower.":""));
            ActionButton("Run simulation",async()=>await Simulate(plan),"play");
        }
        if(clip!=null){
            var summary=new List<string>();
            foreach(Json r in clip.Report.Items("report")){
                var impacts=r.Items("impacts").Cast<Json>().ToArray();
                string detail=r.Text("name")+"   ·   "+impacts.Length+" impacts";
                if(impacts.Length>0)detail+="   ·   first at "+impacts[0].Number("time_s").ToString("0.000")+" s";
                var fit=r.Obj("shaft_fit");
                if(fit!=null)detail+="   ·   radial gap "+String.Join("–",fit.Items("radial_gap_mm").Select(v=>Convert.ToDouble(v).ToString("0.0000")))+" mm";
                summary.Add(detail);
            }
            var info=T(String.Join("\n",summary),12,"#07746C",true);info.Margin=new Thickness(0,8,0,1);Head.Children.Add(info);
        }
        Button options=null;
        options=ActionButton("Motion options   ▾",()=>Menu(options,new[]{"Load physics plan…","Play a clip in GPU viewer…","Reset to selected part","Save physics plan…","Save baked clip…","Save simulation report…"},k=>{
            if(k==0||k==1){
                var d=new OpenFileDialog{Filter="JSON (*.json)|*.json"};
                if(d.ShowDialog(window)!=true)return;
                if(k==1)Gpu(d.FileName);else ImportPlan(d.FileName);
            }else if(k==2){
                Push(undo,Packed);redo.Clear();plan=null;InvalidateMotion();Mount(true);Panel();RefreshTitle();
            }else if(k==3)SaveText(Data.Stringify(settings),"simulation.physics.json");
            else if(clip==null)Message("Run a simulation first.",true);
            else SaveText(k==4?Data.Load(clip.FileName):Data.Stringify(clip.Report),k==4?"motion.json":"simulation-report.json");
        }),null,false);
    }
    async void ImportPlan(string path){
        try {await Simulate(Data.Stringify(Data.Read(Data.Load(path,65536))));}catch(Exception ex){Error(ex.Message);}
    }
    // Frame translated endpoint boxes exactly and bound hinge orbits by their radius.
    void FrameMotion(){
        var bounds=scene.Box;
        foreach(var track in clip.Channels){
            foreach(var part in track.Members){
                if(track.Slider){
                    foreach(double x in new[]{track.Keys.Min(k=>k[1]),track.Keys.Max(k=>k[1])}){
                        bounds.Union(part.Lower+track.Axis*x);bounds.Union(part.Upper+track.Axis*x);
                    }
                }else{
                    var fromPivot=part.Center-track.Pivot;
                    double r=Vector3D.CrossProduct(track.Axis,fromPivot).Length+(part.Upper-part.Center).Length;
                    var center=track.Pivot+track.Axis*Vector3D.DotProduct(track.Axis,fromPivot);
                    bounds.Union(center-new Vector3D(r,r,r));bounds.Union(center+new Vector3D(r,r,r));
                }
            }
        }
        if(bounds!=scene.Box) {
            focus=bounds.Location+new Vector3D(bounds.SizeX,bounds.SizeY,bounds.SizeZ)*.5;
            radius=(focus-bounds.Location).Length;Fit();
        }
        DrawHandles();
    }
    async Task<bool> Simulate(string spec){
        if(Data.Utf8.GetByteCount(Pack(source,spec))>1048576){Error("Project exceeds 1 MiB.");return false;}
        bool ok=await Job("Simulating dynamics…",()=>{
            string path=engine.Fresh(".json");
            Json report=engine.Run("simulate",engine.Input(source,".ax"),"--plan",engine.Input(spec,".json"),"--out",path);
            return Motion.Decode(scene,path,report);
        },m=>AttachMotion(m,spec));
        if(ok&&!testing)TogglePlay();
        return ok;
    }
    void AttachMotion(Motion m,string spec){
        InvalidateMotion();clip=m;ClosePicture();
        if(plan!=spec){Push(undo,Packed);redo.Clear();plan=spec;}
        N<Border>("Timeline").Visibility=Visibility.Visible;
        N<Slider>("Seek").Maximum=m.Duration;SetTime(0);FrameMotion();RefreshTitle();Panel();
        Message("Simulation complete   ·   Space plays or pauses   /   Drag the time slider to inspect a pose");
    }
}
}
