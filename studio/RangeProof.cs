using System;
using System.Collections.Generic;
using System.Linq;
using I=System.Numerics.BigInteger;
using Json=System.Collections.Generic.Dictionary<string,object>;

namespace AxiomStudio {
// Certificate over the frozen drawing, manufacturing inputs and independent
// world-joint ranges. Every inconclusive gate fails closed.
sealed partial class RangeProof {
    internal sealed class Open : Exception {
        public readonly string Code;
        public Open(string code,string message):base(message){Code=code;}
    }
    static void Need(bool condition,string code,string message){
        if(!condition)throw new Open(code,message);
    }
    readonly TravelStudy study;
    readonly Json report;
    readonly Json exact=new Json();
    readonly Action cancel;
    readonly int sign;
    readonly bool alongX;
    readonly Dictionary<string,Solid> solids=new Dictionary<string,Solid>();
    readonly I s,b,w,shaftZero;
    readonly int pairBudget,projectionBudget,arcBudget;
    int pairs,projections,movingPairs,staticPairs;
    public string CandidatePart,CandidateObstacle;
    public RangeProof(TravelStudy study,Fabrication errors,Json report,Action cancel,
        int pairBudget=3000000,int projectionBudget=150000,int arcBudget=4096){
        this.arcBudget=arcBudget;
        this.study=study;this.report=report;this.cancel=cancel;
        this.pairBudget=pairBudget;this.projectionBudget=projectionBudget;
        alongX=study.Axis.X!=0;sign=Math.Sign(study.Axis.X+study.Axis.Z);
        shaftZero=Exact(errors.ZeroError);s=Exact(errors.Stop);b=Exact(errors.Bed);w=Exact(errors.Width)/2;
    }
    static bool BoxSolid(Solid solid){
        var l=solid.Bounds.Lo;var h=solid.Bounds.Hi;
        return solid.Faces.Length==12&&solid.Faces.All(f=>{
            var u=f.Bounds.Lo;var v=f.Bounds.Hi;
            return (u.X==v.X&&(u.X==l.X||u.X==h.X))||(u.Y==v.Y&&(u.Y==l.Y||u.Y==h.Y))||
                   (u.Z==v.Z&&(u.Z==l.Z||u.Z==h.Z));
        })&&SixVolume(solid)==6*(h.X-l.X)*(h.Y-l.Y)*(h.Z-l.Z);
    }
    // Exact configuration obstacle for a pair of solid axis-aligned boxes.
    // Returned coordinates are the stop's world X,Z offsets in millimetres.
    void ContactZone(Solid a,Solid obstacle){
        if(a.Name!=study.Stop||s.IsZero||!BoxSolid(a)||!BoxSolid(obstacle))return;
        P l=obstacle.Bounds.Lo-a.Bounds.Hi,h=obstacle.Bounds.Hi-a.Bounds.Lo;
        if(l.Y>0||h.Y<0)return;
        I lo=I.Max(-s,sign>0?l.X:-h.X),hi=I.Min(s,sign>0?h.X:-l.X);
        I left=I.Max(-s,l.Z),right=I.Min(s,h.Z);
        if(lo>hi||left>right)return;
        report["stop_collision_xz_mm"]=alongX
            ?new[]{Display(lo),Display(hi),Display(left),Display(right)}
            :new[]{Display(left),Display(right),Display(lo),Display(hi)};
    }
    void Separate(Solid a,Solid fixedPart,Box motion,bool moving){
        cancel();
        if(!Clear(a,fixedPart,motion)){
            CandidatePart=a.Name;CandidateObstacle=fixedPart.Name;
            ContactZone(a,fixedPart);
            report["candidate_pair"]=new[]{a.Name,fixedPart.Name};
            throw new Open("SEPARATION","Continuous separation of "+a.Name+" and "+fixedPart.Name+" could not be established.");
        }
        if(moving)movingPairs++;else staticPairs++;
    }
    I FirstContact(Solid stop,Solid[] members){
        // Align the member's leading plane with the trailing plane of the stop.
        // Earlier members must have a disjoint swept volume. A shared patch on
        // one face pair makes the axial gap an attained bound for every offset.
        I gap=0;
        Solid witness=null;
        foreach(var member in members.OrderByDescending(p=>p.Bounds.Hi.X)){
            I distance=stop.Bounds.Lo.X-member.Bounds.Hi.X;
            if(distance<=s||!ContactPatch(member,stop,s))continue;
            gap=distance;witness=member;break;
        }
        Need(witness!=null,"FIRST_CONTACT","No common pair of flat stop faces covers the entire lateral range.");
        I early=gap-s,late=gap+s;
        report["first_contact_member"]=witness.Name;
        report["travel_mm"]=new[]{Display(early),Display(late)};
        exact["travel_mm"]=new[]{early.ToString(),late.ToString()};
        Need(early>=Exact(study.RequestedMm)&&late+Metres(1e-8)<Metres(study.Limit),
             "STROKE","The exact travel interval does not fit between the requested minimum and the joint limit.");
        Need(I.Abs(gap-Metres(study.Goal))<=Metres(1e-8),"STROKE","The contact plane differs from the drawing target.");
        foreach(var member in members){
            if(stop.Bounds.Lo.X-member.Bounds.Hi.X>=gap){movingPairs++;continue;}
            // In the stop frame, travel minus the axial error never exceeds gap.
            var relative=new Box(new P(-s,0,-s),new P(gap,0,s));
            Separate(member,stop,relative,true);
        }
        return late;
    }
    public void Verify(double reachMetres){
        report["triangle_budget"]=pairBudget;report["projection_budget"]=projectionBudget;
        report["arithmetic"]="exact dyadic predicates on binary64 drawing coordinates, bounds displayed as doubles";
        report["fraction_bits_mm"]=Bits;
        report["exact"]=exact;
        exact["length_divisor"]=Unit.ToString();
        exact["volume_divisor"]=(6000*Unit*Unit*Unit).ToString();
        try{
            Need(study.After.Triangles<=40000,"BUDGET","Continuous verification supports up to 40,000 triangles.");
            foreach(var p in study.After.Parts){cancel();solids.Add(p.Name,Read(p));}
            var stop=solids[study.Stop];var bed=solids[study.Support];
            var members=study.Members.Select(n=>solids[n]).ToArray();
            Mount(stop,bed,solids[study.Foundation],Read(study.Before.Find(study.Support)));
            var fixedParts=solids.Values.Where(p=>study.Group(p.Name)<0&&p!=stop).ToArray();
            var seats=study.Evidence.Items("fixed_support_neighbors").Cast<string>().ToArray();
            foreach(var part in fixedParts){
                if(part==bed)continue;
                Separate(stop,part,Box.Around(s,s).Pad(Metres(1e-8)),false);
                if(!seats.Contains(part.Name))Separate(bed,part,Box.Around(b,b+w).Pad(Metres(1e-8)),false);
            }
            I late=FirstContact(stop,members);
            report["free_excursion_mm"]=reachMetres*1000;
            exact["free_excursion_mm"]=Metres(reachMetres).ToString();
            Need(Metres(reachMetres)>late+Metres(1e-8),"REACH","The same drive must move past the entire interval before its first reversal.");
            foreach(var moving in members)foreach(var part in fixedParts){
                I x=part==bed?b:0,z=part==bed?b+w:0;
                Separate(moving,part,new Box(new P(-x,0,-z),new P(late+x,0,z)).Pad(Metres(1e-8)),true);
            }
            CheckGroups(fixedParts,stop,bed,late);
        }finally{
            report["angular"]=new Json{{"node_budget",arcBudget},{"vertex_budget",MaxVertices},{"max_depth",MaxDepth},
                {"edge_test_budget",EdgeBudget},{"edge_tests",edgeTests},{"edge_candidates",edgeCandidates},
                {"arc_bounds_clear",tightLeaves},{"visited_nodes",arcNodes},{"clear_intervals",arcLeaves},{"transformed_vertices",arcVertices},
                {"deepest",deepest},{"refined_pairs",arcPairs},{"pairs",arcReports}};
            report["moving_moving_pairs"]=crossPairs;
            report["mounting_budget"]=MountBudget;report["mounting_comparisons"]=mountPairs;
            report["triangle_pairs"]=pairs;report["projected_pairs"]=projections;
            report["moving_fixed_pairs"]=movingPairs;report["stationary_clear_pairs"]=staticPairs;
        }
    }
}
}
