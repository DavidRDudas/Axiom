using System;
using System.Linq;
using System.Collections.Generic;
using System.Windows.Media.Media3D;
using Json=System.Collections.Generic.Dictionary<string,object>;

namespace AxiomStudio {
sealed partial class TravelStudy {
    public int Indexed=-1;
    public double Phase;
    public string IndexedJoint {get{return Indexed<0?"":Bodies[Indexed].Text("name");}}
    public int PhaseGroup(Json pair){
        if(pair==null||!pair.ContainsKey("other_group"))return -1;
        int first=(int)pair.Number("hinge_group"),second=(int)pair.Number("other_group");
        if(!Bodies[first].ContainsKey("rack_deg_per_mm")||!Bodies[second].ContainsKey("rack_deg_per_mm"))return -1;
        if(Bodies[first].Point("axis").Y==0||Bodies[second].Point("axis").Y==0)return -1;
        int group=Math.Max(first,second);
        Json body=Bodies[group];
        return body.Items("members").Length>1?group:-1;
    }
    bool IndexMember(string name){
        return Indexed>=0&&Group(name)==Indexed&&name!=Bodies[Indexed].Text("pivot_part");
    }
    Point3D ShaftCenter {get{return Before.Find(Bodies[Indexed].Text("pivot_part")).Center;}}
    string Reindex(string text){
        // Rotate the attachments in the drawing. The hub itself, both shaft
        // centres, transmission ratios and the plan stay unchanged.
        Point3D c=ShaftCenter;
        var parts=Bodies[Indexed].Items("members").Cast<string>().Where(IndexMember).ToArray();
        foreach(string name in parts){
            text=Offset(text,name,-c.X*1000,-c.Z*1000);
            text=TransformPart(text,name," | rotate(0deg,"+Data.F(Phase)+"deg,0deg)");
            text=Offset(text,name,c.X*1000,c.Z*1000);
        }
        Evidence["locked_parts"]=Evidence.Items("locked_parts").Cast<string>().Where(n=>!IndexMember(n)).ToArray();
        Evidence["indexed_parts"]=parts;
        return text;
    }
    TravelStudy TryPhase(int group,double cap,double goal,double margin,bool widen,double volume,
        Fabrication settings,Action<int,int> progress,Action<double> onPhase){
        var tried=new List<Json>();
        var repair=new Json{{"joint",Bodies[group].Text("name")},{"axis","world +Y"},
            {"max_abs_deg",cap},{"step_deg",15},{"attempts",tried},{"status","no_verified_phase"}};
        Evidence["phase_repair"]=repair;
        // The nominal pass filters candidates. Only a fresh full review with
        // the supplied tolerances can authorize Apply. Keep trials isolated.
        for(int angle=15;angle<=cap;angle+=15)foreach(int direction in new[]{1,-1}){
            engine.CheckCancelled();
            double degrees=angle*direction;
            if(onPhase!=null)onPhase(degrees);
            var row=new Json{{"angle_deg",degrees}};
            tried.Add(row);
            var trial=new TravelStudy(engine,Before,Original,Plan){Indexed=group,Phase=degrees};
            if(settings!=null&&settings.Active){
                trial.Evaluate(goal,margin,widen,volume);
                row["nominal_status"]=trial.Evidence.Text("status");
                row["nominal_code"]=trial.Evidence.Text("code");
                if(!trial.Approved)continue;
                System.IO.File.Delete(trial.Playback.FileName);
                trial=new TravelStudy(engine,Before,Original,Plan){Indexed=group,Phase=degrees};
            }
            trial.Evaluate(goal,margin,widen,volume,settings,progress);
            row["status"]=trial.Evidence.Text("status");row["code"]=trial.Evidence.Text("code");
            if(!trial.Approved){
                var pose=trial.Evidence.Obj("continuous").Obj("joint_contact");
                if(pose!=null)row["joint_contact"]=pose;
                continue;
            }
            repair["original_conflict"]=Evidence.Obj("continuous");
            repair["status"]="verified";repair["selected_deg"]=degrees;
            trial.Evidence["phase_repair"]=repair;
            return trial;
        }
        Failure+=" No verified 15° step within ±"+Num(cap)+"°.";
        Evidence["reason"]=Failure;
        return this;
    }
}
}
