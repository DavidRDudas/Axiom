using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text.RegularExpressions;
using System.Windows.Media.Media3D;
using Json=System.Collections.Generic.Dictionary<string,object>;

namespace AxiomStudio {
// Independent bilateral errors in millimetres relative to the proposed drawing.
// Each placement input applies separately to X and Z. Y seating stays fixed.
sealed class Fabrication {
    public readonly double Stop,Bed,Width,ZeroError;
    public readonly bool ScaleProfile;
    public Fabrication(double stop,double bed,double width,bool scaleProfile=false,double zeroError=0){
        ZeroError=zeroError;Stop=stop;Bed=bed;Width=width;ScaleProfile=scaleProfile;
    }
    public bool Active {get{return Stop!=0||Bed!=0||Width!=0||ZeroError!=0;}}
    public int Count {get{return (Stop==0?1:4)*(Bed==0?1:4)*(Width==0?1:2);}}
    static double[] Ends(double d){return d==0?new[]{0.0}:new[]{d,-d};}
    public IEnumerable<double[]> Cases(){
        foreach(double w in Ends(Width))
        foreach(double bx in Ends(Bed))
        foreach(double bz in Ends(Bed))
        foreach(double sx in Ends(Stop))
        foreach(double sz in Ends(Stop))
            yield return new[]{sx,sz,bx,bz,w};
    }
}

sealed partial class TravelStudy {
    Fabrication errors;
    Json limitsReport;
    Vector3D stopError,bedError;
    public bool ScaleProfile {get{return errors!=null&&errors.ScaleProfile;}}
    public bool HasLimits {get{return errors!=null;}}
    public int CaseCount {get{return errors==null?0:errors.Count;}}
    public double MinimumTravel,MaximumTravel,MinimumEdge,MinimumBase,MaximumVolume;
    public Bearing Tightest,FailedSeat;
    public double TightestWidth;
    double AxialError {get{return HasLimits?errors.Stop/1000:0;}}
    double SideReserve {get{return HasLimits?errors.Stop+errors.Bed+errors.Width/2:0;}}

    void ConfigureLimits(Fabrication limits){
        if(limits==null||(!limits.Active&&Bodies.Length==1))return;
        foreach(double d in new[]{limits.Stop,limits.Bed,limits.Width})
            Require(d==0||(d>=1e-6&&d<=1e6),"TOLERANCE","Use zero or a positive ± value between 0.000001 and 1,000,000 mm.");
        Require(limits.ZeroError==0||(RackCount>0&&limits.ZeroError>=1e-6&&limits.ZeroError<=90),
            "SHAFT_ZERO","Use zero or a positive shaft zero error up to 90° on a rack drive.");
        errors=limits;
        limitsReport=new Json{
            {"scope","dimensional endpoint cross-checks at nominal shaft angles, see continuous for full-range decision"},
            {"shaft_zero_plus_minus_deg",errors.ZeroError},
            {"stop_xz_plus_minus_mm",errors.Stop},{"support_xz_plus_minus_mm",errors.Bed},
            {"width_model",ScaleProfile?"centered transverse scale including holes":"symmetric side movement"},
            {"support_width_plus_minus_mm",errors.Width},{"expected_cases",errors.Count},
            {"minimum_travel_mm",Goal*1000},{"unadjusted_short_travel_mm",(Goal-AxialError)*1000},
            {"status","incomplete"}
        };
        Evidence["manufacturing"]=limitsReport;
        // The travel field is a lower limit in this mode. Moving the stop away
        // by one placement allowance recenters the requested travel range.
        Goal+=AxialError;
        // Leave one printed increment on the safe side of an exact minimum
        // when an assembly has no stop placement allowance.
        if(Bodies.Length>1&&errors.Stop==0){
            Goal+=1e-12;
            limitsReport["drawing_guard_mm"]=1e-9;
        }
        limitsReport["drawing_travel_mm"]=Goal*1000;
    }
    static string Offset(string text,string part,double x,double z){
        if(x==0&&z==0)return text;
        return TransformPart(text,part," | translate("+Data.F(x)+"mm,0mm,"+Data.F(z)+"mm)");
    }
    static string TransformPart(string text,string part,string operation){
        var matches=Regex.Matches(text,@"(?m)^[ \t]*"+Regex.Escape(part)+@"[ \t]*=[ \t]*(?<expr>[^#\r\n]+)");
        Require(matches.Count==1,"LIMIT_BINDING","Placement checks require a standalone binding for "+part+".");
        var expr=matches[0].Groups["expr"];var body=expr.Value.TrimEnd();
        Require(body.EndsWith(")")&&!text.Substring(expr.Index+expr.Length).TrimStart().StartsWith("|"),
            "LIMIT_BINDING","Use a complete single-line binding for "+part+".");
        return text.Insert(expr.Index+body.Length,operation);
    }
    // A trial is isolated from the nominal source, visible scene and playback.
    // Check every displacement against the original assembly, including the
    // support if a width deviation makes it narrower than the input drawing.
    TrialResult RunLimit(double[] d,Json row){
        var t=new TravelStudy(engine,Before,Original,Plan);
        t.Setup();
        t.Support=Support;t.transverseZ=transverseZ;t.originalPairs=originalPairs;
        t.RequiredMargin=RequiredMargin;t.volumeBudget=volumeBudget;t.errors=errors;
        t.WidthBefore=WidthBefore;t.WidthAfter=WidthAfter+d[4];
        t.stopError=new Vector3D(d[0]/1000,0,d[1]/1000);
        t.bedError=new Vector3D(d[2]/1000,0,d[3]/1000);
        t.Delta=Delta;t.Relocated=Relocated;t.HingeMove=HingeMove;
        t.Indexed=Indexed;t.Phase=Phase;
        t.Goal=Goal+Vector3D.DotProduct(Axis,t.stopError);
        row["width_mm"]=t.WidthAfter;
        row["expected_travel_mm"]=t.Goal*1000;
        try{
            Require(t.WidthAfter>0,"LIMIT_WIDTH","The width tolerance permits a nonpositive support width.");
            var variant=d[4]==0?Proposal:ScaleProfile?t.ScaleBed(Proposal,WidthAfter):t.Resize(Proposal);
            variant=Offset(variant,Stop,d[0],d[1]);
            t.Proposal=Offset(variant,Support,d[2],d[3]);
            t.After=engine.Evaluate(t.Proposal);
            t.Compare();
            t.CheckProposal(t.Input(t.Proposal,".ax"),false);
            double travel=t.Evidence.Number("verified_travel_m")*1000;
            row["travel_mm"]=travel;
            row["first_impact_s"]=t.FirstHit;
            row["swept_pairs"]=t.Evidence["moving_fixed_pairs"];
            row["max_vertex_error_m"]=t.Evidence["max_vertex_error_m"];
            row["other_clear_to_m"]=t.Evidence["other_parts_clear_to_m"];
            row["status"]="passed";
            return new TrialResult{Seat=t.EndSeat,Width=t.WidthAfter,Travel=travel,Base=t.BaseSeat.Margin,Added=t.ExtraVolume};
        }finally{
            if(t.EndSeat!=null){
                if(!row.ContainsKey("status"))FailedSeat=t.EndSeat;
                row["contact_mm2"]=t.EndSeat.Area;
                row["stop_edge_mm"]=t.EndSeat.Margin;
            }
            if(t.BaseSeat!=null){
                row["base_edge_mm"]=t.BaseSeat.Margin;
                row["base_contact_mm2"]=t.BaseSeat.Area;
                row["volume_delta_cm3"]=t.ExtraVolume;
            }
            if(t.Evidence.ContainsKey("blocking_part"))row["blocking_part"]=t.Evidence["blocking_part"];
            foreach(string file in t.temporary)File.Delete(file);
        }
    }
    sealed class TrialResult {
        public Bearing Seat;
        public double Width,Travel,Base,Added;
    }
    void CheckLimits(Action<int,int> progress){
        var cases=new List<Json>();
        limitsReport["cases"]=cases;
        MinimumTravel=MaximumTravel=Evidence.Number("verified_travel_m")*1000;
        MinimumEdge=EndSeat.Margin;MinimumBase=BaseSeat.Margin;MaximumVolume=ExtraVolume;
        Tightest=EndSeat;TightestWidth=WidthAfter;
        foreach(var d in errors.Cases()){
            int index=cases.Count+1;
            if(progress!=null)progress(index,CaseCount);
            var row=new Json{{"index",index},{"stop_x_mm",d[0]},{"stop_z_mm",d[1]},
                {"support_x_mm",d[2]},{"support_z_mm",d[3]},{"width_error_mm",d[4]}};
            cases.Add(row);
            try{
                var r=RunLimit(d,row);
                MinimumTravel=Math.Min(MinimumTravel,r.Travel);MaximumTravel=Math.Max(MaximumTravel,r.Travel);
                if(r.Seat.Margin<MinimumEdge){
                    MinimumEdge=r.Seat.Margin;Tightest=r.Seat;TightestWidth=r.Width;
                    limitsReport["tightest_stop_case"]=index;
                }
                MinimumBase=Math.Min(MinimumBase,r.Base);MaximumVolume=Math.Max(MaximumVolume,r.Added);
            }catch(OperationCanceledException){throw;}
            catch(Exception ex){
                var refusal=ex as Refusal;
                row["status"]=refusal==null?"unverified":"refused";
                row["reason"]=ex.Message;row["code"]=refusal==null?"EVALUATION":refusal.Code;
                limitsReport["failed_case"]=index;
                string message="Tolerance case "+index+" of "+CaseCount+". "+ex.Message;
                if(refusal==null)throw new InvalidDataException(message,ex);
                limitsReport["status"]="refused";
                throw new Refusal(refusal.Code,message);
            }
        }
        Require(cases.Count==CaseCount,"COVERAGE","The tolerance study did not finish all combinations.");
        limitsReport["status"]="passed";
        limitsReport["travel_range_mm"]=new[]{MinimumTravel,MaximumTravel};
        limitsReport["minimum_stop_edge_mm"]=MinimumEdge;
        limitsReport["minimum_base_edge_mm"]=MinimumBase;
        limitsReport["maximum_added_cm3"]=MaximumVolume;
    }
}
}
