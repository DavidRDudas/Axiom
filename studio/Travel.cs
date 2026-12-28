using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text.RegularExpressions;
using System.Windows.Media.Media3D;
using Json=System.Collections.Generic.Dictionary<string,object>;

namespace AxiomStudio {
// The physical stop translates. Optional support widening is perpendicular to travel.
// For collinear motion, moving the stop by d translates its entire set of contact
// coordinates by d. The engine must independently recover the requested first entry.
sealed partial class TravelStudy {
    const double Tolerance=1e-8; // metres
    const double ShapeTolerance=1e-10;
    public readonly string Original,Plan;
    public readonly Json Evidence=new Json();
    public readonly Scene Before;
    public Scene After,ConflictScene;
    public Motion Playback;
    public string Proposal,Stop,Support,Failure;
    public Vector3D Axis;
    public string[] Members;
    public Json[] Bodies;
    public static double Play(Json body){return body.ContainsKey("rack_backlash_deg")?body.Number("rack_backlash_deg"):0;}
    public bool HasPlay {get{return Bodies!=null&&Bodies.Any(j=>Play(j)>0);}}
    readonly Dictionary<string,int> groups=new Dictionary<string,int>();
    public int Group(string name){int id;return groups.TryGetValue(name,out id)?id:-1;}
    public double Current,Goal,Limit,Delta,FirstHit;
    public bool Approved {get{return Evidence.Text("status")=="verified";}}
    readonly Engine engine;
    readonly List<string> temporary=new List<string>();
    string[] other;
    string field;

    sealed class Refusal : Exception {
        public readonly string Code;
        public Refusal(string code,string explanation):base(explanation){Code=code;}
    }
    static void Require(bool ok,string code,string detail){
        if(!ok)throw new Refusal(code,detail);
    }
    static bool Near(double a,double b){return Math.Abs(a-b)<=Tolerance;}
    static string Mm(double m){return (m*1000).ToString("0.######")+" mm";}
    public static string Direction(Vector3D u){
        return (u.X+u.Z>0?"+":"−")+(u.X!=0?"X":"Z");
    }
    public TravelStudy(Engine engine,Scene scene,string source,string settings){
        this.engine=engine;Original=source;Plan=settings;Before=scene;
        Evidence["method"]="translate the stop and optionally widen its support, then measure, solve and re-sweep";
        Evidence["tolerance_m"]=Tolerance;
        Evidence["vertex_tolerance_m"]=ShapeTolerance;
    }
    string Input(string text,string ext){
        var path=engine.Input(text,ext);temporary.Add(path);return path;
    }
    void Setup(){
        Require(Plan!=null,"NO_PLAN","Choose Linear carriage in the example library, or run a slider with one physical obstacle first.");
        var spec=Data.Read(Plan);var bodies=spec.Items("bodies");
        Require(bodies.Length>=1&&bodies.Length<=8,"JOINT_COUNT","Use a main slider and up to seven additional world joints.");
        Bodies=bodies.Cast<Json>().ToArray();
        var b=(Json)bodies[0];
        Require(b.Text("kind")=="slider"&&b.Items("obstacles").Length==1,"STOP_REQUIRED",
            "This goal needs one slider and one named obstacle in the applied simulation plan.");
        var limits=b.Items("limits");
        Require(limits.Length==2&&Convert.ToDouble(limits[0])==0&&b.Number("initial")==0,
            "START","The supported travel range starts at zero with a lower limit of zero.");
        Limit=Convert.ToDouble(limits[1]);
        Axis=b.Point("axis")-new Point3D();
        Require(Axis.Y==0&&(Axis.X==0)!=(Axis.Z==0),"AXIS","Choose a horizontal slider along X or Z.");
        Axis.Normalize();
        Stop=b.Items("obstacles")[0].ToString();
        Members=b.Items("members").Cast<string>().ToArray();
        Require(Before.Find(Stop)!=null&&Members.Length>0&&!Members.Contains(Stop)&&
            Members.All(name=>Before.Find(name)!=null)&&Members.Distinct().Count()==Members.Length,
            "PARTS","The applied plan must name existing moving parts and a separate physical stop.");
        for(int i=0;i<Bodies.Length;i++){
            Json joint=Bodies[i];
            var pieces=joint.Items("members").Cast<string>().ToArray();
            Require(pieces.Length>0,"PARTS","An empty moving group cannot be verified.");
            foreach(var name in pieces){
                Require(name!=Stop&&Before.Find(name)!=null&&Group(name)<0,"PARTS","Every moving part must belong to just one joint and the stop must remain fixed.");
                groups.Add(name,i);
            }
            if(i==0)continue;
            var range=joint.Items("limits");
            bool hinge=joint.Text("kind")=="hinge";
            Require((hinge||joint.Text("kind")=="slider")&&joint.Items("obstacles").Length==0&&
                joint.Items("axis").Length==3&&joint.Items("axis").Count(v=>Convert.ToDouble(v)!=0)==1&&
                joint.Number("initial")==0&&(hinge||(range.Length==2&&Convert.ToDouble(range[0])<=0&&Convert.ToDouble(range[1])>=0)),
                "AUXILIARY","Extra joints must start at zero along X, Y or Z. Use hinges or bounded sliders with no named obstacles.");
        }
        foreach(var joint in Bodies.Skip(1).Where(j=>j.Text("kind")=="hinge"))
            Require(Group(joint.Text("pivot_part"))==Group(joint.Items("members")[0].ToString()),
                "PIVOT","Each hinge needs a pivot part inside its own moving group.");
        Evidence["joint_count"]=Bodies.Length;
        Evidence["rack_followers"]=RackCount;
        other=Before.Parts.Select(p=>p.Name).Where(n=>Group(n)<0&&n!=Stop).ToArray();
        Require(other.Length>0&&other.Length<=31,"SCOPE","This check supports 2 to 32 stationary parts, including the stop.");
        field=Stop+"TravelOffset";
        Evidence["stop"]=Stop;Evidence["moving"]=Members;Evidence["stationary"]=other.Concat(new[]{Stop}).ToArray();
        Evidence["axis"]=new[]{Axis.X,Axis.Y,Axis.Z};Evidence["joint_limit_m"]=Limit;
    }
    // Accept a standalone binding only. Any dependency that moves as a side effect
    // is detected by comparing the freshly evaluated world-space triangles below.
    string Shift(){
        string pattern=@"(?m)^(?<lhs>[ \t]*"+Regex.Escape(Stop)+@"[ \t]*=[ \t]*)(?<rhs>[^#\r\n]+)(?<tail>#[^\r\n]*)?(?=\r?$)";
        var matches=Regex.Matches(Original,pattern);
        Require(matches.Count==1,"BINDING","The stop must have one directly editable, single-line binding.");
        var m=matches[0];string rhs=m.Groups["rhs"].Value.TrimEnd();
        var rest=Original.Substring(m.Index+m.Length).TrimStart();
        Require(!rest.StartsWith("|")&&rhs.EndsWith(")"),"BINDING","Use a complete single-line stop binding.");
        string suffix=Axis.X!=0?" | translate("+field+",0mm,0mm)":" | translate(0mm,0mm,"+field+")";
        double distance=Delta*1000*(Axis.X+Axis.Z);
        string marker="# Studio travel • "+Stop;
        var owned=Regex.Match(Original,@"(?m)^param "+Regex.Escape(field)+@" = (-?\d+(?:\.\d+)?)mm  "+Regex.Escape(marker)+@"\r?$");
        if(owned.Success&&rhs.EndsWith(suffix,StringComparison.Ordinal)){
            var v=owned.Groups[1];
            return Original.Remove(v.Index,v.Length).Insert(v.Index,Data.F(Data.Parse(v.Value)+distance));
        }
        Require(!Regex.IsMatch(Original,@"\b"+Regex.Escape(field)+@"\b"),"NAME_CONFLICT",
            "The parameter "+field+" already exists outside this tool. Rename it in Source.");
        string nl=Original.Contains("\r\n")?"\r\n":"\n";
        string parameter="param "+field+" = "+Data.F(distance)+"mm  "+marker+nl;
        return Original.Insert(m.Groups["rhs"].Index+rhs.Length,suffix).Insert(m.Index,parameter);
    }
    void Compare(){
        Require(Before.Parts.Count==After.Parts.Count,"PART_SET","The change altered the set of parts.");
        double largest=0;
        foreach(var p in Before.Parts){
            var q=After.Find(p.Name);
            Require(q!=null&&q.Mesh.Positions.Count==p.Mesh.Positions.Count&&q.Slot==p.Slot,
                "GEOMETRY","The proposed translation changes the geometry of "+p.Name+".");
            Vector3D expected=p.Name==Stop?Axis*Delta+stopError:new Vector3D();
            if(Relocated>=0&&Group(p.Name)==Relocated)expected=HingeMove;
            var a=p.Mesh.Positions;var b=q.Mesh.Positions;
            var turn=IndexMember(p.Name)?new RotateTransform3D(
                new AxisAngleRotation3D(new Vector3D(0,1,0),Phase),ShaftCenter):null;
            for(int i=0;i<a.Count;i++){
                var displacement=p.Name==Support?Growth(p,a[i])+bedError:expected;
                if(turn!=null)displacement=turn.Transform(a[i])-a[i];
                double residual=(b[i]-a[i]-displacement).Length;
                Require(residual<=ShapeTolerance,"LOCKED_GEOMETRY","The proposed change also alters "+p.Name+" outside the allowed geometry.");
                largest=Math.Max(largest,residual);
            }
        }
        Evidence["max_vertex_error_m"]=largest;
    }
    string CheckSeat(Scene geometry,string file,string stage){
        var contacts=engine.Run("solve",file,"--contacts").Obj("contacts");
        var pairs=contacts.Items("pairs").Cast<Json>().ToArray();
        int n=geometry.Parts.Count;
        Require(contacts.Text("complete")=="True"&&pairs.Length==n*(n-1)/2,"COVERAGE","The rest contact check did not cover the entire assembly.");
        var foot=geometry.Find(Stop);
        string seat=null;double gap=double.PositiveInfinity;
        foreach(var pair in pairs){
            string a=pair.Text("a"),b=pair.Text("b");
            if(a!=Stop&&b!=Stop)continue;
            string name=a==Stop?b:a;
            if(Group(name)>=0)continue;
            var q=pair.Obj("query");
            Require(q!=null&&q.ContainsKey("solid_distance_m"),"COVERAGE","Missing stop clearance against "+name+".");
            double separation=q.Number("solid_distance_m");
            if(separation>Tolerance){gap=Math.Min(gap,separation);continue;}
            var bed=geometry.Find(name);
            Require(seat==null&&separation<=ShapeTolerance&&q.Text("containment")=="False"&&
                Math.Abs(foot.Lower.Y-bed.Upper.Y)<=ShapeTolerance,
                "STOP_INTERFERENCE","The stop has unintended contact with “"+name+"”. Check the stop and its mounting surface.");
            seat=name;
        }
        Require(seat!=null,"NO_SEAT","The stop has no contact with a horizontal support. Check its height and the support footprint.");
        Evidence[stage+"_rest_pairs"]=pairs.Length;
        if(!double.IsInfinity(gap))Evidence[stage+"_nearest_other_fixed_m"]=gap;
        if(stage=="original")originalPairs=pairs;
        else if(seat==Support){candidatePairs=pairs;VerifySeat(pairs);}
        return seat;
    }
    Json Bake(string model,string spec,out string path){
        path=engine.Fresh(".json");temporary.Add(path);
        try{return engine.Run("simulate",model,"--plan",Input(spec,".json"),"--out",path);}
        catch(InvalidDataException e){
            var code=e.Message.Split(' ')[0];
            if(code.StartsWith("SHAFT_",StringComparison.Ordinal))throw new Refusal(code,e.Message.Substring(code.Length).Trim());
            throw;
        }
    }
    static Json Row(Json run){return (Json)run.Items("report").First();}
    static double Bound(Json run){return Convert.ToDouble(Row(run).Items("effective_limits")[1]);}
    void CheckProposal(string candidate,bool playback=true){
        Require(CheckSeat(After,candidate,"candidate")==Support,"SUPPORT_CHANGED","The mounting part would change.");
        // Sweep the entire group against every OTHER stationary part all the way
        // to the unchanged joint ceiling. No ties with an unrelated part are allowed.
        var check=Data.Read(Plan);
        var body=(Json)check.Items("bodies")[0];
        body["obstacles"]=other;
        string path;
        double free=Bound(Bake(candidate,Data.Stringify(check),out path));
        Evidence["other_parts_clear_to_m"]=free;
        Evidence["other_pairs"]=other.Length*Members.Length;
        if(free<=Goal+Tolerance){
            string obstacle="a fixed part";
            foreach(string part in other){
                body["obstacles"]=new[]{part};
                if(Near(Bound(Bake(candidate,Data.Stringify(check),out path)),free)){obstacle=part;break;}
            }
            Evidence["blocking_part"]=obstacle;
            throw new Refusal("BLOCKED","The moving group would contact "+obstacle+" before or at the goal. Other geometry limits travel to "+Mm(free)+".");
        }
        // The replay must use exactly the saved physics plan, including velocity and losses.
        var replay=Bake(candidate,Plan,out path);
        var actual=Bound(replay);
        Evidence["verified_travel_m"]=actual;
        Require(Near(actual,Goal),"MISMATCH","The new first contact is "+Mm(actual)+", outside the requested tolerance.");
        var impacts=Row(replay).Items("impacts").Cast<Json>().ToArray();
        var hit=impacts.FirstOrDefault(r=>r.Text("obstacle")==Stop&&Near(r.Number("position"),Goal)&&r.Number("incoming")>0);
        Require(hit!=null,"UNREACHED","The simulated carriage never reaches the requested stop. Check velocity, duration, spring and damping.");
        FirstHit=hit.Number("time_s");
        Evidence["first_stop_impact"]=hit;Evidence["impact_count"]=impacts.Length;
        Evidence["moving_fixed_pairs"]=Members.Length*(other.Length+1);
        var rows=replay.Items("report").Cast<Json>().ToArray();
        Require(rows.Length==Bodies.Length,"RACK","Missing joint report.");
        if(RackCount>0){
            double mass=rows[0].ContainsKey("reflected_mass_kg")?rows[0].Number("reflected_mass_kg"):0;
            Require(mass>0||Bodies.Where(j=>j.ContainsKey("rack_deg_per_mm")).All(j=>Play(j)>0),"RACK","Missing rack drive inertia.");
            Evidence["reflected_mass_kg"]=mass;
        }
        var fits=new List<Json>();
        for(int i=0;i<Bodies.Length;i++){
            if(Play(Bodies[i])>0)Require(Play(rows[i])==Play(Bodies[i]),"RACK","Missing backlash response.");
            if(!Bodies[i].ContainsKey("shaft_fit"))continue;
            var fit=rows[i].Obj("shaft_fit");
            Require(fit!=null&&fit.Items("radial_gap_mm").Length==2,"SHAFT_REPORT","Missing attachment evidence.");
            fit["joint"]=Bodies[i].Text("name");fit["specification"]=Bodies[i].Obj("shaft_fit");
            fits.Add(fit);
        }
        if(fits.Count>0)Evidence["shaft_fits"]=fits;
        if(playback)Playback=Motion.Decode(After,path,replay);
    }
    public void Evaluate(double millimetres,double margin=0,bool allowResize=false,double volume=0,
        Fabrication limits=null,Action<int,int> progress=null){
        try{
            RequestedMm=millimetres;
            Goal=millimetres/1000;
            Require(Goal>Tolerance&&!Double.IsInfinity(Goal),"TARGET","Enter a positive travel in millimetres.");
            Evidence["target_m"]=Goal;
            Setup();
            if(Bodies.Length>1&&(limits==null||!limits.Active))limits=new Fabrication(0,0,0);
            ConfigureLimits(limits);
            Require(Goal+AxialError<Limit-Tolerance,"JOINT_LIMIT","The joint ends at "+Mm(Limit)+". To keep a distinct physical stop, choose a shorter travel.");
            string original=Input(Original,".ax"),unused;
            Support=CheckSeat(Before,original,"original");Evidence["support"]=Support;
            Current=Bound(Bake(original,Plan,out unused));
            Evidence["original_travel_m"]=Current;
            Require(Current<Limit-Tolerance,"NO_STOP","The joint limit is reached without a distinct physical stop.");
            Delta=Near(Goal,Current)?0:Goal-Current;
            Evidence["translation_m"]=Delta;
            Evidence["stop_displacement_m"]=new[]{Axis.X*Delta,0,Axis.Z*Delta};
            StartingSeat(allowResize,margin,volume);
            Proposal=Delta==0?Original:Shift();
            if(Widened)Proposal=Resize(Proposal);
            if(Relocated>=0)Proposal=MoveGroup(Proposal);
            if(Indexed>=0)Proposal=Reindex(Proposal);
            Require(Data.Utf8.GetByteCount(Proposal)+Data.Utf8.GetByteCount(Plan)+32<=1048576,"BUDGET","The proposed project exceeds 1 MiB.");
            After=engine.Evaluate(Proposal);
            Compare();
            CheckProposal(Input(Proposal,".ax"));
            if(HasLimits){
                CheckLimits(progress);
                if(progress!=null)progress(0,CaseCount);
                CheckContinuous();
            }
            temporary.Remove(Playback.FileName);
            Evidence["status"]=Proposal==Original?"already_met":"verified";
        }catch(OperationCanceledException){throw;}
        catch(Exception ex){
            var refusal=ex as Refusal;
            Failure=ex.Message;
            Evidence["status"]=refusal==null?"unverified":"refused";
            var open=ex as RangeProof.Open;
            Evidence["code"]=open!=null?"CONTINUOUS_"+open.Code:refusal==null?"EVALUATION":refusal.Code;
            if(Evidence.Text("code")=="ANGULAR_CONFLICT")ConflictScene=After;
            Evidence["reason"]=Failure;After=null;Proposal=null;Playback=null;
        }finally{
            foreach(var path in temporary)File.Delete(path);
        }
    }
}
}
