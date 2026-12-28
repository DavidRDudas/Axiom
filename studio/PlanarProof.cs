using System;
using System.Linq;
using System.Collections.Generic;
using I=System.Numerics.BigInteger;
using Json=System.Collections.Generic.Dictionary<string,object>;

namespace AxiomStudio {
sealed partial class RangeProof {
    // Horizontal faces can have disjoint islands, reentrant corners and holes.
    // Keep the source triangulation. Only unpaired directed edges bound the seat.
    struct V : IEquatable<V> {
        public readonly I X,Z;
        public V(I x,I z){X=x;Z=z;}
        public V(P p):this(p.X,p.Z){}
        public bool Equals(V p){return X==p.X&&Z==p.Z;}
        public override bool Equals(object o){return o is V&&Equals((V)o);}
        public override int GetHashCode(){return unchecked(397*X.GetHashCode()^Z.GetHashCode());}
        public static V operator -(V a,V b){return new V(a.X-b.X,a.Z-b.Z);}
        public static V operator +(V a,V b){return new V(a.X+b.X,a.Z+b.Z);}
        public I Dot(V v){return X*v.X+Z*v.Z;}
        public I Cross(V v){return X*v.Z-Z*v.X;}
    }
    sealed class Patch {
        public readonly List<V[]> Triangles=new List<V[]>();
        public readonly List<V[]> Edges=new List<V[]>();
        public readonly I Height,Area2;
        public readonly string Name;
        public readonly int Holes,Islands;
        public Patch(Solid part,bool top){
            Name=part.Name;
            Height=top?part.Bounds.Hi.Y:part.Bounds.Lo.Y;
            var seen=new HashSet<Tuple<V,V>>();
            int side=0;
            foreach(var f in part.Faces){
                var gap=top?Height-f.Bounds.Lo.Y:f.Bounds.Hi.Y-Height;
                if(!gap.IsZero){
                    Need(gap>Metres(1e-12),"CAP",Name+" has ambiguous near-horizontal mounting triangles.");
                    continue;
                }
                var tri=new[]{new V(f.A),new V(f.B),new V(f.C)};
                I area=(tri[1]-tri[0]).Cross(tri[2]-tri[0]);
                if(side==0)side=area.Sign;
                Need(area.Sign==side&&side!=0,"CAP",Name+" has inconsistent face orientation.");
                Area2+=I.Abs(area);Triangles.Add(tri);
                for(int i=0;i<3;i++)Need(seen.Add(Tuple.Create(tri[i],tri[(i+1)%3])),
                    "CAP","Repeated directed mounting edge on "+Name+".");
            }
            Need(Triangles.Count>0&&Triangles.Count<=8192,"CAP","A horizontal bearing patch is required on "+Name+".");
            var next=new Dictionary<V,V>();
            foreach(var t in Triangles)for(int i=0;i<3;i++){
                V a=t[i],b=t[(i+1)%3];
                if(seen.Contains(Tuple.Create(b,a)))continue;
                Need(!next.ContainsKey(a),"CAP","Branching boundary on "+Name+".");
                next.Add(a,b);Edges.Add(new[]{a,b});
            }
            foreach(var e in Edges){
                V start=e[0],a=start,b;I area=0;
                if(!next.ContainsKey(a))continue;
                do{
                    Need(next.TryGetValue(a,out b),"CAP","Open boundary on "+Name+".");
                    next.Remove(a);area+=a.Cross(b);a=b;
                }while(!a.Equals(start));
                Need(!area.IsZero,"CAP","Collapsed boundary on "+Name+".");
                if(area.Sign==side)Islands++;else Holes++;
            }
            Need(Islands>0,"CAP","Missing outer contour on "+Name+".");
        }
        public Json Describe(){
            return new Json{{"part",Name},{"triangles",Triangles.Count},{"boundary_edges",Edges.Count},
                {"islands",Islands},{"holes",Holes},{"area_mm2",Area(Area2)}};
        }
    }
    static double Area(I twice){return (double)twice/(double)(2*Unit*Unit);}
    static I Root(I n){
        if(n<=1)return n;
        I x=I.One<<((n.ToByteArray().Length*8+1)/2);
        while(true){I y=(x+n/x)/2;if(y>=x)return x;x=y;}
    }
    static void AppendHull(List<V> stack,V p,int floor){
        while(stack.Count>=floor+2){
            V a=stack[stack.Count-2],b=stack[stack.Count-1];
            if((b-a).Cross(p-a)>0)break;
            stack.RemoveAt(stack.Count-1);
        }
        stack.Add(p);
    }
    // Minkowski difference of a seat segment and a footprint triangle, plus
    // the whole relative placement box. Distance to zero bounds the margin.
    static I ClearanceSquared(V[] foot,V[] edge,V[] offsets){
        var points=(from q in edge from p in foot from d in offsets select q-p+d)
            .Distinct().OrderBy(p=>p.X).ThenBy(p=>p.Z).ToArray();
        var hull=new List<V>();
        foreach(var p in points)AppendHull(hull,p,0);
        int floor=hull.Count-1;
        for(int i=points.Length-2;i>=0;i--)AppendHull(hull,points[i],floor);
        bool inside=hull.Count>=4;
        I best=points[0].Dot(points[0]);
        for(int i=1;i<hull.Count;i++){
            V a=hull[i-1],b=hull[i],d=b-a;
            I cross=a.Cross(b),along=-a.Dot(d),len=d.Dot(d);
            if(cross<0)inside=false;
            I dist=along<=0?a.Dot(a):along>=len?b.Dot(b):cross*cross/len;
            best=I.Min(dist,best);
        }
        // Flooring squared distances is exact for comparisons to integer squares.
        return inside?I.Zero:best;
    }
    const int MountBudget=250000;
    int mountPairs;
    void MountWork(){
        if(++mountPairs>MountBudget)throw new Open("BUDGET","Mounting comparison budget exhausted.");
        if((mountPairs&255)==0)cancel();
    }
    bool Included(V p,Patch seat){
        foreach(var t in seat.Triangles){
            MountWork();
            I a=(t[1]-t[0]).Cross(p-t[0]),b=(t[2]-t[1]).Cross(p-t[1]),c=(t[0]-t[2]).Cross(p-t[2]);
            if((a>=0&&b>=0&&c>=0)||(a<=0&&b<=0&&c<=0))return true;
        }
        return false;
    }
    static V[] Corners(I x,I z){return new[]{new V(-x,-z),new V(-x,z),new V(x,-z),new V(x,z)}.Distinct().ToArray();}
    bool OnTop(Solid part,Patch seat){
        if(I.Abs(part.Bounds.Lo.Y-seat.Height)>Metres(1e-10))return false;
        var offsets=Corners(b,b+w);
        foreach(var face in part.AtY(part.Bounds.Lo.Y)){
            var p=new V(face.A);
            if(!Included(p,seat))continue;
            bool inside=true;
            foreach(var edge in seat.Edges){
                MountWork();
                if(ClearanceSquared(new[]{p},edge,offsets)==0){inside=false;break;}
            }
            if(inside)return true;
        }
        return false;
    }
    public double[] Placement;
    void SuggestPlacement(V[] tri,V[] edge,bool lower){
        // Aim the triangle centroid at the limiting edge. This candidate is
        // only a diagnostic. The CLI must rebuild it and confirm any refusal.
        var delta=new V((edge[0].X+edge[1].X)/2,(edge[0].Z+edge[1].Z)/2);
        delta=delta-new V((tri[0].X+tri[1].X+tri[2].X)/3,(tri[0].Z+tri[1].Z+tri[2].Z)/3);
        Placement=new double[5];
        foreach(int axis in new[]{0,1}){
            I d=(axis==0)==alongX?sign*delta.X:delta.Z;
            I stop=lower?I.Zero:I.Max(-s,I.Min(s,d));
            Placement[axis]=Display(stop);
            Placement[2+axis]=Display(I.Max(-b,I.Min(b,lower?d:stop-d)));
        }
        CandidatePart=lower?study.Support:study.Stop;
    }
    // Keep both width extremes of each bed vertex in a common integer
    // denominator. Their convex hull contains every interpolated point.
    V[] WidthEnvelope(V[] vertices,bool bed,I denominator,I centerSum){
        if(w.IsZero)return vertices;
        var points=new List<V>();
        foreach(var v in vertices){
            I q=2*v.Z-centerSum;
            I displacement=!bed?I.Zero:study.ScaleProfile?w*q:w*q.Sign;
            var z=v.Z*denominator;
            points.Add(new V(v.X*denominator,z-displacement));
            if(!displacement.IsZero)points.Add(new V(v.X*denominator,z+displacement));
        }
        return points.ToArray();
    }
    I BoundMargin(Patch foot,Patch seat,I reserve,bool lower){
        Need(I.Abs(foot.Height-seat.Height)<=Metres(1e-10),"SEATING","The bearing planes of "+foot.Name+" and "+seat.Name+" do not coincide.");
        var bed=solids[study.Support].Bounds;
        I denominator=study.ScaleProfile&&w>0?bed.Hi.Z-bed.Lo.Z:I.One;
        I centerSum=bed.Hi.Z+bed.Lo.Z;
        var offsets=Corners(reserve*denominator,reserve*denominator);
        var envelopes=seat.Edges.Select(e=>WidthEnvelope(e,!lower,denominator,centerSum)).ToArray();
        I best=-1;
        V[] nearest=null,boundary=null;
        foreach(var t in foot.Triangles){
            // A connected triangle starting inside cannot leave the seat
            // without meeting an outer edge or a hole boundary.
            Need(Included(t[0],seat),"CAP","A footprint starts outside "+seat.Name+".");
            var footprint=WidthEnvelope(t,lower,denominator,centerSum);
            for(int i=0;i<seat.Edges.Count;i++){
                MountWork();
                I d=ClearanceSquared(footprint,envelopes[i],offsets);
                if(best<0||d<best){best=d;nearest=t;boundary=seat.Edges[i];}
                if(best.IsZero)break;
            }
            if(best.IsZero)break;
        }
        Need(best>=0,"CAP","Missing boundary on "+seat.Name+".");
        I gap=Root(best)/denominator;
        if(gap.IsZero||gap<Exact(study.RequiredMargin)){
            SuggestPlacement(nearest,boundary,lower);
            report["limiting_interface"]=new[]{foot.Name,seat.Name};
            report["margin_lower_bound_mm"]=Display(gap);
            throw new Open("MARGIN_BOUND","Cannot guarantee the edge margin of "+foot.Name+" on "+seat.Name+" across the full range.");
        }
        return gap;
    }
}
}
