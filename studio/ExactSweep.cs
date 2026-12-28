using System;
using System.Collections.Generic;
using System.Linq;
using I=System.Numerics.BigInteger;

namespace AxiomStudio {
// All decisions use integer projections, in the local (travel, height, transverse)
// frame. Coordinates are binary64 values lifted exactly, without decimal snapping.
sealed partial class RangeProof {
    const int Bits=192;
    static readonly I Unit=I.One<<Bits;
    static I Exact(double v){
        if(v==0)return I.Zero;
        long bits=BitConverter.DoubleToInt64Bits(v);
        int exponent=(int)((bits>>52)&2047);
        int shift=exponent-1023-52+Bits;
        if(exponent==2047||shift<1)throw new Open("PRECISION","A coordinate exceeds the exact arithmetic scale.");
        I value=(I)((bits&0xfffffffffffffL)|0x10000000000000L)<<shift;
        return bits<0?-value:value;
    }
    static I Metres(double v){return Exact(v)*1000;}
    // Presentation only. Never use a rounded display value to accept a proof.
    static double Display(I v){return (double)v/(double)Unit;}
    struct P {
        public readonly I X,Y,Z;
        public P(I x,I y,I z){X=x;Y=y;Z=z;}
        public static P operator -(P a,P b){return new P(a.X-b.X,a.Y-b.Y,a.Z-b.Z);}
        public static P operator +(P a,P b){return new P(a.X+b.X,a.Y+b.Y,a.Z+b.Z);}
        public static P Cross(P a,P b){return new P(a.Y*b.Z-a.Z*b.Y,a.Z*b.X-a.X*b.Z,a.X*b.Y-a.Y*b.X);}
        public I Dot(P v){return X*v.X+Y*v.Y+Z*v.Z;}
        public bool Zero {get{return X.IsZero&&Y.IsZero&&Z.IsZero;}}
    }
    static readonly P[] Basis={new P(1,0,0),new P(0,1,0),new P(0,0,1)};
    struct Box {
        public P Lo,Hi;
        public Box(P lo,P hi){Lo=lo;Hi=hi;}
        public static Box Around(I x,I z){return new Box(new P(-x,0,-z),new P(x,0,z));}
        public static Box Bounds(IEnumerable<P> vertices){
            var p=vertices.ToArray();
            return new Box(new P(p.Min(v=>v.X),p.Min(v=>v.Y),p.Min(v=>v.Z)),
                           new P(p.Max(v=>v.X),p.Max(v=>v.Y),p.Max(v=>v.Z)));
        }
        public Box Pad(I d){var p=new P(d,d,d);return new Box(Lo-p,Hi+p);}
        public bool Apart(Box b,Box move){
            return Hi.Y+move.Hi.Y<b.Lo.Y||b.Hi.Y<Lo.Y+move.Lo.Y||Hi.X+move.Hi.X<b.Lo.X||Lo.X+move.Lo.X>b.Hi.X||
                Hi.Z+move.Hi.Z<b.Lo.Z||Lo.Z+move.Lo.Z>b.Hi.Z;
        }
    }
    sealed class Face {
        public readonly P A,B,C,N;
        public readonly P[] Edges;
        public readonly Box Bounds;
        public Face(P a,P b,P c){
            A=a;B=b;C=c;
            Edges=new[]{b-a,c-b,a-c};N=P.Cross(b-a,c-a);
            Bounds=Box.Bounds(new[]{a,b,c});
            if(N.Zero)throw new Open("DEGENERATE","A mesh contains a degenerate triangle.");
        }
        public void Project(P n,out I lo,out I hi){
            I a=n.Dot(A),b=n.Dot(B),c=n.Dot(C);
            lo=I.Min(a,I.Min(b,c));hi=I.Max(a,I.Max(b,c));
        }
    }
    sealed class Solid {
        public readonly string Name;
        public readonly P[] Vertices;
        public readonly Face[] Faces;
        public readonly Box Bounds;
        public Solid(string name,P[] vertices){
            Name=name;Vertices=vertices;Bounds=Box.Bounds(vertices);
            Faces=new Face[vertices.Length/3];
            for(int i=0;i<vertices.Length;i+=3)Faces[i/3]=new Face(vertices[i],vertices[i+1],vertices[i+2]);
        }
        public Face[] AtY(I height){
            return Faces.Where(f=>f.Bounds.Lo.Y==height&&f.Bounds.Hi.Y==height).ToArray();
        }
    }
    Solid Read(Part part){
        if(part==null||part.Stats.Text("watertight")!="True"||part.Stats.Text("passes_basic_checks")!="True")
            throw new Open("MESH","A closed, validated solid is required.");
        var v=part.Mesh.Positions;
        P[] points=new P[v.Count];
        for(int i=0;i<points.Length;i++){
            var p=v[i];
            points[i]=new P(sign*Metres(alongX?p.X:p.Z),Metres(p.Y),Metres(alongX?p.Z:p.X));
        }
        return new Solid(part.Name,points);
    }
    // A strict separating projection proves disjoint surfaces for every offset
    // in the closed rectangle. Losing separation is inconclusive until replay.
    static bool Separates(Face a,Face b,Box move,P n){
        if(n.Zero)return false;
        I al,ah,bl,bh;
        a.Project(n,out al,out ah);b.Project(n,out bl,out bh);
        I x0=n.X*move.Lo.X,x1=n.X*move.Hi.X,z0=n.Z*move.Lo.Z,z1=n.Z*move.Hi.Z;
        I y0=n.Y*move.Lo.Y,y1=n.Y*move.Hi.Y;
        return ah+I.Max(x0,x1)+I.Max(y0,y1)+I.Max(z0,z1)<bl||
            al+I.Min(x0,x1)+I.Min(y0,y1)+I.Min(z0,z1)>bh;
    }
    static bool Separated(Face a,Face b,Box move){
        if(Separates(a,b,move,a.N)||Separates(a,b,move,b.N))return true;
        foreach(var e in a.Edges){
            foreach(var f in b.Edges)if(Separates(a,b,move,P.Cross(e,f)))return true;
            foreach(var axis in Basis)if(Separates(a,b,move,P.Cross(e,axis)))return true;
        }
        foreach(var f in b.Edges)foreach(var axis in Basis)
            if(Separates(a,b,move,P.Cross(f,axis)))return true;
        return false;
    }
    bool Clear(Solid a,Solid b,Box move){
        if(a.Bounds.Apart(b.Bounds,move))return true;
        foreach(var f in a.Faces){
            if(f.Bounds.Apart(b.Bounds,move))continue;
            foreach(var g in b.Faces){
                if(++pairs>pairBudget)throw new Open("BUDGET","The triangle comparison budget was exhausted.");
                if((pairs&1023)==0)cancel();
                if(f.Bounds.Apart(g.Bounds,move))continue;
                if(++projections>projectionBudget)throw new Open("BUDGET","The projection budget was exhausted.");
                if(!Separated(f,g,move))return false;
            }
        }
        return true;
    }
    // On the two extreme axial planes only the YZ triangles matter. Their
    // configuration obstacle is convex. The same pair must overlap at BOTH
    // transverse extremes to certify every intermediate displacement.
    static bool FacesMeet(Face a,Face b,I z){
        var move=new Box(new P(0,0,z),new P(0,0,z));
        foreach(var edge in a.Edges.Concat(b.Edges))
            if(Separates(a,b,move,new P(0,-edge.Z,edge.Y)))return false;
        return true;
    }
    bool ContactPatch(Solid member,Solid stop,I lateral){
        foreach(var a in member.Faces){
            if(a.Bounds.Lo.X!=member.Bounds.Hi.X)continue;
            foreach(var b in stop.Faces){
                if(b.Bounds.Hi.X!=stop.Bounds.Lo.X)continue;
                if(++projections>projectionBudget)throw new Open("BUDGET","The face comparison budget was exhausted.");
                if(FacesMeet(a,b,lateral)&&FacesMeet(a,b,-lateral))return true;
            }
        }
        return false;
    }
}
}
