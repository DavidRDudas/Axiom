using System;
using System.Linq;
using System.Collections.Generic;
using System.Windows.Media.Media3D;
using Json=System.Collections.Generic.Dictionary<string,object>;

namespace AxiomStudio {
sealed partial class RangeProof {
    // Shift the entire free hinge's full-turn bounds clear of the blocking
    // box, with a 0.1 mm reserve. Candidate generation never authorizes edits.
    void SuggestMove(Sweep turn,Sweep box){
        var axis=study.Bodies[turn.Group].Point("axis");
        if(axis.Y==0||turn.Coupled)return;
        var group=study.Bodies[turn.Group].Items("members").Cast<string>()
            .Select(name=>JointSweep(solids[name],turn.Group,0).Bounds).ToArray();
        var all=Box.Bounds(group.SelectMany(p=>new[]{p.Lo,p.Hi}));
        var a=all.Lo-box.Bounds.Hi;
        var b=all.Hi-box.Bounds.Lo;
        var moves=new List<double[]>();
        foreach(var d in new[]{new P(-a.X,0,0),new P(-b.X,0,0),new P(0,0,-a.Z),new P(0,0,-b.Z)}){
            var value=World(d);
            for(int i=0;i<3;i++)
                value[i]=Math.Sign(value[i])*Math.Ceiling((Math.Abs(value[i])+.1)*100)/100;
            moves.Add(value);
        }
        report["hinge_shifts_mm"]=moves.OrderBy(m=>m.Sum(x=>Math.Abs(x))).ToArray();
    }
}
sealed partial class TravelStudy {
    public int Relocated=-1;
    public Vector3D HingeMove;
    public int RackCount {get{return Bodies.Count(j=>j.ContainsKey("rack_deg_per_mm"));}}
    public string MovedJoint {get{return Relocated<0?"":Bodies[Relocated].Text("name");}}
    string MoveGroup(string text){
        foreach(string name in Bodies[Relocated].Items("members").Cast<string>())
            text=Offset(text,name,HingeMove.X*1000,HingeMove.Z*1000);
        Evidence["locked_parts"]=Evidence.Items("locked_parts").Cast<string>()
            .Where(name=>Group(name)!=Relocated).ToArray();
        return text;
    }
    public TravelStudy Review(double goal,double margin,bool widen,double volume,Fabrication settings,
        Action<int,int> progress,double shiftLimit,double phaseLimit=0,Action<double> onPhase=null){
        if(!(phaseLimit>=0&&phaseLimit<=90))throw new ArgumentException("Use a phase limit from 0 to 90 degrees.");
        if(!(shiftLimit>=0&&shiftLimit<=1000))throw new ArgumentException("Use a hinge shift limit from 0 to 1000 mm.");
        Evaluate(goal,margin,widen,volume,settings,progress);
        var proof=Evidence.Obj("continuous");
        if(phaseLimit>0&&Evidence.Text("code")=="ANGULAR_CONFLICT"){
            int indexed=PhaseGroup(proof.Obj("joint_contact"));
            if(indexed>=0)return TryPhase(indexed,phaseLimit,goal,margin,widen,volume,settings,progress,onPhase);
        }
        var choices=proof.Items("hinge_shifts_mm");
        if(shiftLimit==0||choices.Length==0||Evidence.Text("code")!="ANGULAR_CONFLICT")return this;
        int group=(int)proof.Obj("joint_contact").Number("hinge_group");
        var tried=new List<Json>();
        var repair=new Json{{"joint",Bodies[group].Text("name")},{"max_shift_mm",shiftLimit},
            {"reserve_mm",.1},{"attempts",tried},{"status","no_verified_shift"}};
        Evidence["hinge_repair"]=repair;
        foreach(double[] step in choices){
            engine.CheckCancelled();
            double distance=step.Sum(x=>Math.Abs(x));
            if(distance>shiftLimit||distance==0)continue;
            var next=new TravelStudy(engine,Before,Original,Plan){
                Relocated=group,HingeMove=new Vector3D(step[0]/1000,0,step[2]/1000)};
            next.Evaluate(goal,margin,widen,volume,settings,progress);
            tried.Add(new Json{{"shift_mm",step},{"status",next.Evidence.Text("status")},{"code",next.Evidence.Text("code")}});
            if(!next.Approved)continue;
            repair["original_conflict"]=proof;
            repair["status"]="verified";repair["selected_mm"]=step;
            next.Evidence["hinge_repair"]=repair;
            return next;
        }
        Failure+=" No verified shift within "+Num(shiftLimit)+" mm.";
        Evidence["reason"]=Failure;
        return this;
    }
}
}
