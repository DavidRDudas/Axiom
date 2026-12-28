using System;
using System.Linq;
using System.Collections.Generic;
using I=System.Numerics.BigInteger;
using Json=System.Collections.Generic.Dictionary<string,object>;

namespace AxiomStudio {
sealed partial class RangeProof {
    // Free joints span their whole product of limits. Rack-driven hinges
    // share the primary displacement in the angular subdivision.
    sealed class Sweep {
        public Solid Part;
        public Box Offsets;
        public Box Bounds;
        public bool Rotary;
        public P Axis,Pivot;
        public I Radius,Ratio,Play;
        public bool Coupled {get{return !Ratio.IsZero;}}
        public Span Interval;
        public int Group;
        public Sweep(Solid part,Box offsets,int group){
            Part=part;Offsets=offsets;Group=group;
            Bounds=new Box(part.Bounds.Lo+offsets.Lo,part.Bounds.Hi+offsets.Hi);
        }
    }
    int crossPairs;
    P Local(I x,I y,I z){return alongX?new P(sign*x,y,z):new P(sign*z,y,x);}
    double[] World(P p){
        return alongX?new[]{Display(sign*p.X),Display(p.Y),Display(p.Z)}
            :new[]{Display(p.Z),Display(p.Y),Display(sign*p.X)};
    }
    Sweep JointSweep(Solid part,int group,I late){
        if(group==0)return new Sweep(part,new Box(new P(),new P(late,0,0)),0);
        var body=study.Bodies[group];
        var axis=body.Point("axis");
        var n=Local(Math.Sign(axis.X),Math.Sign(axis.Y),Math.Sign(axis.Z));
        if(body.Text("kind")=="slider"){
            var limits=body.Items("limits");
            var points=limits.Select(v=>{
                I t=Metres(Convert.ToDouble(v));
                return new P(n.X*t,n.Y*t,n.Z*t);
            });
            return new Sweep(part,Box.Bounds(points),group);
        }
        // A full turn of every vertex stays within its axial slab and a
        // cylinder about the pivot. Round the radius up in integer units.
        var pivot=study.After.Find(body.Text("pivot_part"));
        var lowCorner=pivot.Lower;var highCorner=pivot.Upper;
        P center=Local(Metres((lowCorner.X+highCorner.X)*.5),Metres((lowCorner.Y+highCorner.Y)*.5),
            Metres((lowCorner.Z+highCorner.Z)*.5));
        I max=0;
        foreach(var v in part.Vertices){
            var r=P.Cross(n,v-center);
            max=I.Max(max,r.Dot(r));
        }
        I radius=Root(max)+1;
        var l=part.Bounds.Lo;var h=part.Bounds.Hi;
        var low=new P(n.X.IsZero?center.X-radius:l.X,n.Y.IsZero?center.Y-radius:l.Y,n.Z.IsZero?center.Z-radius:l.Z);
        var high=new P(n.X.IsZero?center.X+radius:h.X,n.Y.IsZero?center.Y+radius:h.Y,n.Z.IsZero?center.Z+radius:h.Z);
        var interval=new Span(-180*Unit,180*Unit);
        I ratio=0,play=0;
        if(body.ContainsKey("rack_deg_per_mm")){
            ratio=Exact(body.Number("rack_deg_per_mm"));
            Need(!ratio.IsZero,"RACK","The rack ratio must be nonzero.");
            if(body.ContainsKey("rack_backlash_deg"))play=Exact(body.Number("rack_backlash_deg"));
            interval=new Span(0,late);
        }else if(body.Items("limits").Length==2){
            var stops=body.Items("limits");
            I start=Exact(Convert.ToDouble(stops[0])),end=Exact(Convert.ToDouble(stops[1]));
            Need(start<=0&&end>=0&&start<end,"ANGLE","Hinge range must contain zero.");
            start=I.Max(start,-360*Unit);
            interval=new Span(start,I.Min(end,start+360*Unit));
        }
        // Cross products transform as pseudovectors under axis swapping.
        return new Sweep(part,new Box(),group){Rotary=true,Bounds=new Box(low,high),
            Axis=Times(n,alongX?sign:-sign),Pivot=center,Radius=radius,Interval=interval,Ratio=ratio,Play=play};
    }
    static bool CommonShift(I a,I b,I c,I d,I lo,I hi,out I x,out I y){
        // x in [a,b], y in [c,d], and x - y in [lo,hi].
        x=y=0;
        lo=I.Max(lo,a-d);hi=I.Min(hi,b-c);
        if(lo>hi)return false;
        I gap=(lo+hi)/2;
        x=(I.Max(a,c+gap)+I.Min(b,d+gap))/2;y=x-gap;
        return true;
    }
    bool BoxConflict(Sweep first,Sweep second){
        if(!BoxSolid(first.Part)||!BoxSolid(second.Part))return false;
        var l=second.Part.Bounds.Lo-first.Part.Bounds.Hi;
        var h=second.Part.Bounds.Hi-first.Part.Bounds.Lo;
        var a=first.Offsets.Lo;var z=first.Offsets.Hi;
        // For a bed or stop use the unchanged nominal drawing for the witness.
        var c=second.Group<0?new P():second.Offsets.Lo;
        var d=second.Group<0?new P():second.Offsets.Hi;
        I x,y,u,v,p,q;
        if(!CommonShift(a.X,z.X,c.X,d.X,l.X,h.X,out x,out y)||
           !CommonShift(a.Y,z.Y,c.Y,d.Y,l.Y,h.Y,out u,out v)||
           !CommonShift(a.Z,z.Z,c.Z,d.Z,l.Z,h.Z,out p,out q))return false;
        report["joint_contact"]=new Json{
            {"parts",new[]{first.Part.Name,second.Part.Name}},
            {"first_translation_mm",World(new P(x,u,p))},{"second_translation_mm",World(new P(y,v,q))},
            {"stop_offset_mm",World(new P(first.Group==0?s:0,0,0))},
            {"scope","independent positions inside joint limits, no time synchronization assumed"}};
        return true;
    }
    void JointPair(Sweep a,Sweep b){
        cancel();
        var relative=new Box(a.Offsets.Lo-b.Offsets.Hi,a.Offsets.Hi-b.Offsets.Lo);
        I pad=Metres(1e-8);
        bool rotary=a.Rotary||b.Rotary;
        bool clear=rotary?(a.Bounds.Apart(b.Bounds,new Box().Pad(pad))||AngularClear(a,b)):
                Clear(a.Part,b.Part,relative.Pad(pad));
        if(!clear){
            string pair=a.Part.Name+" and "+b.Part.Name;
            report["candidate_pair"]=new[]{a.Part.Name,b.Part.Name};
            if(!rotary&&BoxConflict(a,b))
                throw new Open("JOINT_CONFLICT","The allowed joint positions bring "+pair+" into contact. The report gives both translations. Playback timing may differ.");
            throw new Open("JOINT_SEPARATION","Could not certify separation of "+pair+
                (rotary?" within the angular subdivision limits.":" across the independent slider ranges."));
        }
        if(b.Group<0)movingPairs++;else crossPairs++;
    }
    void CheckGroups(Solid[] fixedParts,Solid stop,Solid bed,I late){
        peaks=new Span(late-2*s,late);
        var checks=new List<Json>();report["joint_ranges"]=checks;
        var earlier=new List<Sweep>();
        int expected=0;
        for(int i=0;i<study.Bodies.Length;i++){
            var body=study.Bodies[i];
            var group=body.Items("members").Cast<string>().Select(n=>JointSweep(solids[n],i,late)).ToArray();
            var summary=new Json{{"joint",body.Text("name")},{"members",body.Items("members")},
                {"axis",body.Items("axis")},{"kind",body.Text("kind")},
                {"coverage",i==0?"start through latest contact":group[0].Rotary?"full-turn enclosure":"entire independent stroke"}};
            if(!group[0].Rotary)summary["range_mm"]=i==0?new[]{0.0,Display(late)}:
                body.Items("limits").Select(x=>1000*Convert.ToDouble(x)).ToArray();
            else{
                var hinge=group[0];
                summary["range_deg"]=new[]{Display(AngleAt(hinge,hinge.Interval.Lo)),Display(AngleAt(hinge,hinge.Interval.Hi))};
                if(hinge.Coupled){
                    summary["coverage"]="rack-driven arc";
                    summary["zero_error_deg"]=new[]{Display(-shaftZero),Display(shaftZero)};
                    summary["rack_deg_per_mm"]=body.Number("rack_deg_per_mm");
                    if(hinge.Play>0)summary["rack_backlash_deg"]=Display(hinge.Play);
                }else if(body.Items("limits").Length==2)summary["coverage"]="limited hinge arc";
            }
            checks.Add(summary);
            if(i>0)foreach(var moving in group){
                foreach(var part in fixedParts){
                    var offset=part==bed?Box.Around(b,b+w):new Box();
                    JointPair(moving,new Sweep(part,offset,-1));
                }
                JointPair(moving,new Sweep(stop,Box.Around(s,s),-1));
                foreach(var other in earlier)JointPair(other,moving);
            }
            expected+=group.Length*earlier.Count;
            earlier.AddRange(group);
        }
        Need(movingPairs==earlier.Count*(fixedParts.Length+1)&&crossPairs==expected,"COVERAGE","Incomplete moving pair coverage.");
    }
}
}
