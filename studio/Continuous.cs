using System;
using System.Collections.Generic;
using System.Linq;
using Json=System.Collections.Generic.Dictionary<string,object>;

namespace AxiomStudio {
sealed partial class TravelStudy {
    public double RequestedMm {get;private set;}
    public double VolumeLimit {get{return volumeBudget;}}
    Json[] candidatePairs;

    // Every non-contacting pair needs an outside starting state. The box of
    // errors and displacements is connected, so disjoint surfaces then rule
    // out any transition into containment.
    void CheckStartingSolids(){
        var adjacent=Evidence.Items("fixed_support_neighbors").Cast<string>().ToArray();
        foreach(var pair in candidatePairs){
            string a=pair.Text("a"),b=pair.Text("b");
            bool moving=Group(a)!=Group(b);
            if(!moving){
                if(a!=Stop&&b!=Stop&&a!=Support&&b!=Support)continue;
                if(a==Support||b==Support){
                    string part=a==Support?b:a;
                    if(part==Stop||adjacent.Contains(part))continue;
                }
            }
            var q=pair.Obj("query");
            if(q.Text("containment")!="False"||q.Text("surfaces_meet")!="False"||!(q.Number("solid_distance_m")>0))
                throw new RangeProof.Open("INITIAL","Missing disjoint starting state for "+a+" and "+b+".");
        }
    }
    // Until first entry the numerical drift is independent of the stop.
    // Reaching past the farthest allowed plane implies crossing every nearer
    // plane, even if the crossing is between integration sample times.
    double FreeExcursion(){
        var free=Data.Read(Plan);
        ((Json)free.Items("bodies")[0])["obstacles"]=new string[0];
        string path;
        var run=Bake(Input(Proposal,".ax"),Data.Stringify(free),out path);
        var keys=Motion.Decode(After,path,run).Channels.First().Keys;
        double peak=0;
        foreach(var k in keys){if(k[1]<peak)break;peak=k[1];}
        return peak;
    }
    static double ClampError(double v,double limit){return Math.Max(-limit,Math.Min(limit,v));}
    void TryWitness(RangeProof proof,Json report){
        string varying=proof.CandidatePart;
        if(varying!=Stop&&varying!=Support)return;
        var d=proof.Placement??new double[5];
        int at=varying==Stop?0:2;
        if(proof.Placement==null){
            var obstacle=After.Find(proof.CandidateObstacle);
            var delta=(obstacle.Center-After.Find(varying).Center)*1000;
            double bound=at==0?errors.Stop:errors.Bed;
            d[at]=ClampError(delta.X,bound);d[at+1]=ClampError(delta.Z,bound);
        }
        var witness=new Json{{"stop_x_mm",d[0]},{"stop_z_mm",d[1]},{"support_x_mm",d[2]},
            {"support_z_mm",d[3]},{"width_error_mm",d[4]}};
        try{RunLimit(d,witness);}
        catch(Refusal ex){
            witness["code"]=ex.Code;witness["reason"]=ex.Message;
            report["counterexample"]=witness;
            report["status"]="refused";
            throw new Refusal("INTERIOR_"+ex.Code,"At X "+Num(d[at])+" mm and Z "+Num(d[at+1])+" mm offset on “"+varying+"”, the model fails. "+ex.Message);
        }
    }
    void CheckContinuous(){
        var report=new Json{{"status","incomplete"},{"scope","all independent X/Z placements, support widths, stroke coordinates and rack shaft zero offsets"},
            {"shaft_zero_plus_minus_deg",errors.ZeroError},
            {"model","rigid planar placement and affine transverse width on the nominal mesh"},
            {"stop",Stop},{"support",Support},{"foundation",Foundation},{"width_axis",transverseZ?"Z":"X"},
            {"width_model",limitsReport.Text("width_model")},{"sweep_padding_m",1e-8},{"motion","first reach in the applied numerical drift model"}};
        if(HasPlay)report["motion"]="outbound, first monotone return and the full play envelope for later reversals within the stroke";
        Evidence["continuous"]=report;
        RangeProof proof=null;
        try{
            CheckStartingSolids();
            proof=new RangeProof(this,errors,report,engine.CheckCancelled);
            proof.Verify(FreeExcursion());
            engine.CheckCancelled();
            report["status"]="verified";
        }catch(RangeProof.Open ex){
            report["status"]="unresolved";report["reason"]=ex.Message;report["code"]=ex.Code;
            if(report.Obj("joint_contact")!=null){
                report["status"]="refused";
                throw new Refusal(ex.Code,ex.Message);
            }
            if(proof!=null)TryWitness(proof,report);
            throw;
        }
    }
}
}
