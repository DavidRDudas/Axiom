using System;
using System.Collections.Generic;
using I=System.Numerics.BigInteger;
using Json=System.Collections.Generic.Dictionary<string,object>;

namespace AxiomStudio {
sealed partial class RangeProof {
    const int EdgeBudget=150000;
    int edgeTests,edgeCandidates;

    static I MaxNorm(P v){return I.Max(I.Abs(v.X),I.Max(I.Abs(v.Y),I.Abs(v.Z)));}

    // All four points can have component error e from evaluating their pose.
    // Each determinant term has three factors with component errors <= 2e.
    // Bound every product containing at least one error before testing signs.
    static I Side(P a,P b,P c,P d,I e){
        P u=b-a,v=c-a,w=d-a;
        I determinant=P.Cross(u,v).Dot(w);
        if(determinant.IsZero||e.IsZero)return determinant;
        I x=MaxNorm(u),y=MaxNorm(v),z=MaxNorm(w),m=2*e;
        I bound=6*m*(x*y+x*z+y*z+m*(x+y+z+m));
        return I.Abs(determinant)>bound?determinant:I.Zero;
    }
    // The segment must straddle the open face plane. The three tetrahedra
    // around its supporting line must also have the same strict orientation.
    static bool Pierces(P p,P q,P a,P b,P c,I error,out P point){
        point=new P();
        I u=Side(a,b,c,p,error),v=Side(a,b,c,q,error);
        if(u.Sign*v.Sign!=-1)return false;
        int side=Side(p,q,a,b,error).Sign;
        if(side==0||Side(p,q,b,c,error).Sign!=side||Side(p,q,c,a,error).Sign!=side)return false;
        point=p+Divide(Times(q-p,u),u-v); // Display only.
        return true;
    }
    // At an independent slider pose try the centre of the feasible triangle
    // overlap on each axis. Failure to find a witness never certifies a gap.
    static bool Match(I l,I h,I start,I end,out I shift){
        l=I.Max(l,start);h=I.Min(h,end);shift=(l+h)/2;
        return l<=h;
    }
    bool CrossEdges(Face edge,P eShift,Face face,P fShift,I error,Json witness){
        P p=edge.A+eShift,a=face.A+fShift,b=face.B+fShift,c=face.C+fShift;
        for(int i=0;i<3;i++){
            P q=p+edge.Edges[i],point;
            if(++edgeTests>EdgeBudget)throw new Open("EDGE_BUDGET","The edge crossing budget was exhausted.");
            if(Pierces(p,q,a,b,c,error,out point)){
                witness["edge_mm"]=new[]{World(p),World(q)};
                witness["face_mm"]=new[]{World(a),World(b),World(c)};
                witness["contact_point_mm"]=World(point);
                witness["edge_index"]=i;
                return true;
            }
            p=q;
        }
        return false;
    }
    void Crossing(Sweep turn,Pose u,Sweep other,Pose v,Span rack,bool linked){
        // Witnesses use the nominal bed, the latest stop and a single common
        // displacement for all driven bodies. An independent hinge is at its
        // own midpoint. These are concrete configurations, not swept bounds.
        Box shifts=v.Offsets;
        if(other.Group<0||linked&&other.Group==0){
            P fixedShift=other.Group==0?new P(RackPosition(rack),0,0):
                other.Part.Name==study.Stop?new P(StopPlacement,0,0):new P();
            shifts=new Box(fixedShift,fixedShift);
        }
        if(v.Shape.Bounds.Apart(u.Shape.Bounds,shifts))return;
        I error=I.Max(u.Error,v.Error);
        for(int i=0;i<u.Shape.Faces.Length;i++){
            Face a=u.Shape.Faces[i];
            if(v.Shape.Bounds.Apart(a.Bounds,shifts))continue;
            for(int j=0;j<v.Shape.Faces.Length;j++){
                if(++pairs>pairBudget)throw new Open("BUDGET","The triangle comparison budget was exhausted.");
                if((pairs&1023)==0)cancel();
                Face b=v.Shape.Faces[j];
                if(b.Bounds.Apart(a.Bounds,shifts))continue;
                P low=a.Bounds.Lo-b.Bounds.Hi,high=a.Bounds.Hi-b.Bounds.Lo;
                I x,y,z;
                if(!Match(low.X,high.X,shifts.Lo.X,shifts.Hi.X,out x)||
                   !Match(low.Y,high.Y,shifts.Lo.Y,shifts.Hi.Y,out y)||
                   !Match(low.Z,high.Z,shifts.Lo.Z,shifts.Hi.Z,out z))continue;
                edgeCandidates++;
                P shift=new P(x,y,z);
                Json witness=new Json();
                bool first=CrossEdges(a,new P(),b,shift,error,witness);
                if(!first&&!CrossEdges(b,shift,a,new P(),error,witness))continue;
                witness["edge_part"]=first?turn.Part.Name:other.Part.Name;
                witness["face_part"]=first?other.Part.Name:turn.Part.Name;
                witness["edge_triangle"]=first?i:j;
                witness["face_triangle"]=first?j:i;
                witness["pose_error_mm"]=Display(error);
                witness["scope"]="strict edge crossing inside a triangle at an allowed configuration";
                if(other.Rotary){
                    witness["other_group"]=other.Group;
                    witness["other_hinge"]=study.Bodies[other.Group].Text("name");
                    witness["other_angle_deg"]=Display(v.Angle);
                    witness["other_zero_deg"]=Display(v.Zero);
                    witness["other_pivot_mm"]=World(other.Pivot);
                }
                Conflict(turn,u,other,shift,rack,linked,witness);
            }
        }
    }
    void Conflict(Sweep turn,Pose u,Sweep other,P shift,Span rack,bool linked,Json witness){
        string joint=study.Bodies[turn.Group].Text("name");
        witness["parts"]=new[]{turn.Part.Name,other.Part.Name};
        witness["hinge"]=joint;witness["hinge_group"]=turn.Group;
        witness["zero_deg"]=Display(u.Zero);witness["angle_deg"]=Display(u.Angle);witness["pivot_mm"]=World(turn.Pivot);
        witness["first_translation_mm"]=World(new P());witness["second_translation_mm"]=World(shift);
        witness["stroke"]=returning?"return":"outbound";
        if(returning)witness["reversal_mm"]=Display(peaks.Mid);
        witness["stop_offset_mm"]=World(new P(StopPlacement,0,0));witness["linked"]=linked;
        if(linked||other.Group==0)witness["rack_mm"]=Display(linked?RackPosition(rack):shift.X);
        report["joint_contact"]=witness;
        if(!linked)SuggestMove(turn,other);
        throw new Open("ANGULAR_CONFLICT",turn.Part.Name+(witness.ContainsKey("edge_part")?" crosses ":" enters ")+
            other.Part.Name+" at "+Display(u.Angle).ToString("0.####")+"° on "+joint+(returning?" on the return stroke.":"."));
    }
}
}
