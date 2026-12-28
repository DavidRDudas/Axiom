using System;
using System.Collections.Generic;
using System.Linq;
using I=System.Numerics.BigInteger;
using Json=System.Collections.Generic.Dictionary<string,object>;

namespace AxiomStudio {
sealed partial class RangeProof {
    // Dyadic angles in degrees, at the same scale as lengths in mm. Use a
    // bounded fixed-point calculation instead of relying on library trig ulps.
    static I AtanInverse(int divisor){
        I sum=0,power=divisor;
        for(int k=0;k<64;k++){
            I term=(I.One<<Bits)/(power*(2*k+1));
            sum+=(k%2==0?term:-term);
            power*=divisor*divisor;
        }
        return sum;
    }
    static readonly I Pi=16*AtanInverse(5)-4*AtanInverse(239);
    const int TrigError=4096;
    // Reduce to [-45,45] before evaluating 60 terms. Machin's identity
    // costs <1300 integer units. On this arc each Taylor recurrence contracts.
    static void SinCos(I degrees,out I sn,out I cs){
        degrees%=360*Unit;
        if(degrees<0)degrees+=360*Unit;
        int q=(int)((degrees+45*Unit)/(90*Unit));
        I x=(degrees-q*90*Unit)*Pi/(180*Unit);
        I s=0,c=Unit,t=Unit;
        for(int i=1;i<=60;i++){
            t=t*x/(Unit*i);
            if((i&2)!=0){if((i&1)==1)s-=t;else c-=t;}
            else if((i&1)==1)s+=t;else c+=t;
        }
        switch(q%4){
            case 1:sn=c;cs=-s;break;
            case 2:sn=-s;cs=-c;break;
            case 3:sn=-c;cs=s;break;
            default:sn=s;cs=c;break;
        }
    }
    static P Times(P p,I n){return new P(p.X*n,p.Y*n,p.Z*n);}
    static P Divide(P p,I n){return new P(p.X/n,p.Y/n,p.Z/n);}
    static I Up(I n,I d){return (n+d-1)/d;}
    struct Span {
        public readonly I Lo,Hi;
        public Span(I lo,I hi){Lo=lo;Hi=hi;}
        public I Mid {get{return (Lo+Hi)/2;}}
        public Span Left {get{return new Span(Lo,Mid);}}
        public Span Right {get{return new Span(Mid,Hi);}}
    }
    sealed class Pose {
        public Solid Shape;
        public Box Offsets,Arc;
        public I Angle,Error,Drift,Zero;
        public bool SplitZero;
    }
    int arcNodes,arcVertices,arcLeaves,arcPairs,deepest,tightLeaves;
    const int MaxVertices=2000000,MaxDepth=24;
    readonly List<Json> arcReports=new List<Json>();
    bool returning,historyBand;
    Span peaks;
    I RackPosition(Span rack){return returning?I.Min(rack.Mid,peaks.Mid):rack.Mid;}
    I StopPlacement {get{return returning?I.Zero:s;}}
    // On the first return from peak P, absolute driven angle is
    // min(K*P, K*q+play). It is monotone in both q and P. Bound both
    // endpoints independently and use the same P for every witness.
    I BranchAngle(Sweep r,I value,I peak){
        if(!returning||!r.Coupled)return AngleAt(r,value);
        I k=I.Abs(r.Ratio);
        return r.Ratio.Sign*I.Min(k*peak,k*value+r.Play*Unit)/Unit;
    }
    static I AngleAt(Sweep r,I value){
        return r.Coupled?value*r.Ratio/Unit:value;
    }
    Pose ArcPose(Sweep r,Span interval,Span rack,bool linked,Span bias){
        if(!r.Rotary){
            var shift=linked&&r.Group==0?new Box(new P(returning?I.Min(peaks.Lo,rack.Lo):rack.Lo,0,0),new P(rack.Hi,0,0)):r.Offsets;
            return new Pose{Shape=r.Part,Offsets=shift,
                Arc=new Box(r.Part.Bounds.Lo+shift.Lo,r.Part.Bounds.Hi+shift.Hi)};
        }
        arcVertices+=r.Part.Vertices.Length;
        Need(arcVertices<=MaxVertices,"ANGULAR_BUDGET","Angular vertex budget exhausted.");
        I center=BranchAngle(r,interval.Mid,peaks.Mid),angle=center+bias.Mid,sn,cs;
        SinCos(angle,out sn,out cs);
        var v=new P[r.Part.Vertices.Length];
        for(int i=0;i<v.Length;i++){
            P p=r.Part.Vertices[i]-r.Pivot;
            P radial=p-Times(r.Axis,p.Dot(r.Axis));
            P rotated=Divide(Times(radial,cs)+Times(P.Cross(r.Axis,radial),sn),Unit);
            v[i]=r.Part.Vertices[i]-radial+rotated;
        }
        // The vertex travels no farther than radius times arc length in
        // radians. Include the angle conversion and fixed-point rounding.
        I travelHalf=I.Max(I.Abs(center-BranchAngle(r,interval.Lo,peaks.Lo)),I.Abs(center-BranchAngle(r,interval.Hi,peaks.Hi)));
        I zeroHalf=I.Max(bias.Hi-bias.Mid,bias.Mid-bias.Lo);
        I half=travelHalf+zeroHalf+2;
        I drift=Up(r.Radius*half*(Pi+TrigError),180*Unit*Unit);
        // A driven midpoint also truncates the angle product by <1 unit.
        I error=Up(r.Radius*(2*TrigError+1),Unit)+2;
        I h=Up(half*(Pi+TrigError),180*Unit);
        Box arc=r.Bounds;
        if(h<Unit){
            // Component change <= |velocity at midpoint| h + R h²/2.
            // Near a radial extremum the first-order component vanishes.
            I remainder=error+Up(error*h,Unit)+Up(r.Radius*h*h,2*Unit*Unit);
            var ends=new P[2*v.Length];
            for(int i=0;i<v.Length;i++){
                P t=P.Cross(r.Axis,v[i]-r.Pivot);
                P delta=new P(r.Axis.X.IsZero?remainder+Up(I.Abs(t.X)*h,Unit):0,
                    r.Axis.Y.IsZero?remainder+Up(I.Abs(t.Y)*h,Unit):0,
                    r.Axis.Z.IsZero?remainder+Up(I.Abs(t.Z)*h,Unit):0);
                ends[2*i]=v[i]-delta;ends[2*i+1]=v[i]+delta;
            }
            arc=Box.Bounds(ends);
        }
        return new Pose{Shape=new Solid(r.Part.Name,v),Angle=angle,Drift=drift,Error=error,Arc=arc,Zero=bias.Mid,SplitZero=zeroHalf>travelHalf};
    }
    // For a confirmed conflict, a rotated vertex must be strictly inside a
    // solid box after accounting for all trigonometric rounding. The witness
    // uses the late stop placement and the nominal bed.
    void AngularWitness(Sweep turn,Pose rotated,Sweep box,Pose other,Span rack,bool linked){
        if(!turn.Rotary||box.Rotary||!BoxSolid(box.Part))return;
        P zero=new P();
        I guard=rotated.Error+Metres(1e-8);
        var shape=box.Part.Bounds;
        var allowed=other.Offsets;
        if(box.Group<0){
            P d=box.Part.Name==study.Stop?new P(StopPlacement,0,0):zero;
            allowed=new Box(d,d);
        }else if(box.Group==0&&linked){
            P d=new P(RackPosition(rack),0,0);allowed=new Box(d,d);
        }
        P shrink=new P(guard,guard,guard);
        foreach(var v in rotated.Shape.Vertices){
            P l=v-shape.Hi+shrink,h=v-shape.Lo-shrink;
            P lo=new P(I.Max(l.X,allowed.Lo.X),I.Max(l.Y,allowed.Lo.Y),I.Max(l.Z,allowed.Lo.Z));
            P hi=new P(I.Min(h.X,allowed.Hi.X),I.Min(h.Y,allowed.Hi.Y),I.Min(h.Z,allowed.Hi.Z));
            if(lo.X>hi.X||lo.Y>hi.Y||lo.Z>hi.Z)continue;
            P shift=Divide(lo+hi,2);
            Conflict(turn,rotated,box,shift,rack,linked,new Json{
                {"rotated_vertex_mm",World(v)},{"contact_point_mm",World(v)},
                {"scope","rotated vertex strictly inside a solid box at an allowed configuration"}});
        }
    }
    static Box RotationPad(Sweep r,Pose p){
        I d=p.Error+p.Drift;
        P off=new P(r.Axis.X.IsZero?d:0,r.Axis.Y.IsZero?d:0,r.Axis.Z.IsZero?d:0);
        return new Box(new P()-off,off);
    }
    bool ArcNode(Sweep a,Sweep b,Span x,Span y,Span ax,Span by,int depth){
        cancel();
        Need(arcNodes<arcBudget,"ANGULAR_BUDGET","The angular subdivision budget was exhausted.");
        arcNodes++;
        deepest=Math.Max(deepest,depth);
        bool linked=a.Coupled||b.Coupled;
        Span rack=a.Coupled?x:y;
        Pose u=ArcPose(a,x,rack,linked,ax),v=ArcPose(b,y,rack,linked,by);
        var p=RotationPad(a,u);var q=RotationPad(b,v);
        var relative=new Box(u.Offsets.Lo-v.Offsets.Hi+p.Lo-q.Hi,
                             u.Offsets.Hi-v.Offsets.Lo+p.Hi-q.Lo).Pad(Metres(1e-8));
        if(u.Arc.Apart(v.Arc,new Box().Pad(Metres(1e-8))))tightLeaves++;
        else if(!u.Shape.Bounds.Apart(v.Shape.Bounds,relative)){
            if(!historyBand){
                AngularWitness(a,u,b,v,rack,linked);
                AngularWitness(b,v,a,u,rack,linked);
            }
            if(!Clear(u.Shape,v.Shape,relative)){
                if(!historyBand){
                    if(a.Rotary)Crossing(a,u,b,v,rack,linked);
                    else Crossing(b,v,a,u,rack,linked);
                }
                if(depth>=MaxDepth||u.Drift+v.Drift<=Metres(1e-8)/2)return false;
                bool splitX=a.Rotary&&(!b.Rotary||u.Drift>=v.Drift);
                // Split a shaft's local zero independently. Only a driver
                // split also constrains the displacement of the other shaft.
                bool splitA=splitX&&u.SplitZero,splitB=!splitX&&v.SplitZero;
                bool both=a.Coupled&&b.Coupled;
                bool cutX=!splitA&&!splitB&&(splitX||both);
                bool cutY=!splitA&&!splitB&&(!splitX||both);
                // A tangent can be unresolved in one child. Still search the
                // other for a strict penetration before returning inconclusive.
                bool left=ArcNode(a,b,cutX?x.Left:x,cutY?y.Left:y,splitA?ax.Left:ax,splitB?by.Left:by,depth+1);
                bool right=ArcNode(a,b,cutX?x.Right:x,cutY?y.Right:y,splitA?ax.Right:ax,splitB?by.Right:by,depth+1);
                return left&&right;
            }
        }
        arcLeaves++;
        return true;
    }
    bool AngularClear(Sweep a,Sweep b){
        bool clear=BranchClear(a,b);
        if(a.Play.IsZero&&b.Play.IsZero)return clear;
        returning=true;
        try{clear=BranchClear(a,b)&&clear;}
        finally{returning=false;}
        // Later reversals can start anywhere in the play band. Ignore the
        // correlation between shaft histories for separation only. A pair
        // in this superset is not necessarily an attainable witness.
        historyBand=true;
        try{return clear&&BranchClear(a,b);}
        finally{historyBand=false;}
    }
    Span Bias(Sweep r){
        if(!r.Coupled)return new Span();
        I play=historyBand?r.Ratio.Sign*r.Play:I.Zero;
        return new Span(-shaftZero+I.Min(play,0),shaftZero+I.Max(play,0));
    }
    bool BranchClear(Sweep a,Sweep b){
        int start=arcNodes,leaves=arcLeaves;
        arcPairs++;
        var entry=new Json{{"parts",new[]{a.Part.Name,b.Part.Name}},{"linked",a.Coupled||b.Coupled}};
        entry["stroke"]=historyBand?"all_play_states":returning?"return":"outbound";
        arcReports.Add(entry);
        try{
            bool clear=ArcNode(a,b,a.Interval,b.Interval,Bias(a),Bias(b),0);
            entry["status"]=clear?"verified":"unresolved";
            return clear;
        }finally{
            if(!entry.ContainsKey("status"))entry["status"]=report.Obj("joint_contact")==null?"incomplete":"refused";
            entry["nodes"]=arcNodes-start;entry["clear_intervals"]=arcLeaves-leaves;
        }
    }
}
}
