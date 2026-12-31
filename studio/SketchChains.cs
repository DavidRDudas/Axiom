using System;
using System.Collections.Generic;
using System.Linq;
using System.Windows;
using System.Windows.Media.Media3D;

namespace AxiomStudio {
// Traverse the actual cap in pick order. Keep version 4's convex mask
// for existing constant runs. Coupled runs use the native surface builder.
sealed class EdgeRun {
    public readonly Plane3 Cap;
    public readonly int Count;
    public readonly double Junction;
    public List<Point> Loop {get{return Cap.Loops[0];}}
    public EdgeRun(Plane3 plane,int count,double junction){
        Cap=plane;Count=count;Junction=junction;
    }
    public static Plane3 Ordered(Patch3 patch,Blend3 first){
        if(patch==null||first.Count!=0||first.Inside)return null;
        var src=patch.Plane;
        var loop=src.Loops[0];
        if(loop.Count<3||loop.Count>32)return null;
        int start=loop.FindIndex(p=>(src.World(p)-first.A).Length<1e-5);
        if(start<0||(src.World(loop[(start+1)%loop.Count])-first.B).Length>1e-5)return null;
        var cap=new Plane3{N=src.N,O=src.O,Span=src.Span};
        cap.Loops.Add(loop.Skip(start).Concat(loop.Take(start)).ToList());
        return cap;
    }
    public bool Closed {get{return Count==Loop.Count;}}
    public double TurnAt(int i){
        int n=Loop.Count;
        return Vector.CrossProduct(Loop[i]-Loop[(i+n-1)%n],Loop[(i+1)%n]-Loop[i]);
    }
    public bool Reflex {get{return Enumerable.Range(0,Loop.Count).Any(i=>TurnAt(i)<0);}}
    public Vector3D Station(double t){
        double pos=t*Count;
        int i=Math.Min(Count-1,(int)pos);
        return Cap.World(Loop[i]+(Loop[(i+1)%Loop.Count]-Loop[i])*(pos-i));
    }
    public string Save(){return Count+" "+Plane3.F(Junction)+" "+Cap.Save();}
    public static EdgeRun Load(string[] a){
        int count;
        if(a.Length<6||!int.TryParse(a[3],out count))throw new ArgumentException("Invalid edge count.");
        return new EdgeRun(Plane3.Load(a,5),count,Data.Parse(a[4]));
    }
    // Offset each supporting line by the same distance on active edges.
    // At a shared corner, round the upright with radius C and use C-d
    // at each station. Its center stays fixed as the top setback grows.
    List<Point> Section(double inset,double outside){
        int n=Loop.Count;
        var result=new List<Point>();
        for(int i=0;i<n;i++){
            int prev=(i+n-1)%n;
            Point p=Loop[i];
            Vector incoming=p-Loop[prev],outgoing=Loop[(i+1)%n]-p;
            var a=CurveSpan.Left(incoming);var b=CurveSpan.Left(outgoing);
            incoming.Normalize();
            double sin=Vector.CrossProduct(a,b),cos=Vector.Multiply(a,b);
            if(sin<1e-4)throw new ArgumentException("The connected finish needs a strictly convex outer loop.");
            double d1=prev<Count?inset:outside,d2=i<Count?inset:outside;
            if(Junction>0&&prev<Count&&i<Count){
                var center=p+(a+b)*(Junction/(1+cos));
                double sweep=Math.Atan2(sin,cos);
                int samples=(int)Math.Ceiling(sweep*24/Math.PI);
                for(int k=0;k<=samples;k++){
                    double t=sweep*k/samples;
                    var radial=k==samples?b:Math.Cos(t)*a-Math.Sin(t)*incoming;
                    result.Add(center-(Junction-inset)*radial);
                }
            }else result.Add(p+a*d1+incoming*((cos*d1-d2)/sin));
        }
        if(result.Count>512)throw new ArgumentException("Choose a shorter chain to stay below 512 contour points.");
        for(int i=0;i<result.Count;i++){
            var a=result[i];var b=result[(i+1)%result.Count];var c=result[(i+2)%result.Count];
            if((b-a).Length<1e-6||Vector.CrossProduct(b-a,c-b)<=0)
                throw new ArgumentException("Adjacent setbacks overlap. Reduce the radius or shorten the chain.");
        }
        return result;
    }
    public void Check(Blend3 edge,EdgeFinish style,double size,bool coupled=false){
        if(Cap.Loops.Count!=1||Loop.Count>32||Count<2||Count>Loop.Count||edge.Count!=0||edge.Inside||
            (edge.N-Cap.N).Length>1e-6||(Cap.World(Loop[0])-edge.A).Length>1e-5||
            (Cap.World(Loop[1])-edge.B).Length>1e-5||Math.Abs(edge.Turn-Math.PI/2)>1e-6)
            throw new ArgumentException("Choose consecutive outside edges on a cap with perpendicular walls.");
        if(!(size>=.01&&size<Cap.Span-.001))throw new ArgumentException("Use a setback smaller than the supporting depth.");
        if(coupled)return;
        if(Junction!=0&&(style!=EdgeFinish.Fillet||Junction<size*1.01||Junction>10000))
            throw new ArgumentException("Use a junction radius at least 1% larger than the edge radius, or zero for a miter.");
        Section(size,0);
        Section(0,0);
    }
    public void CheckSupport(Part part,Patch3 patch,double size){
        var top=Section(size,0);
        foreach(var loop in patch.Plane.Loops.Skip(1))foreach(var p in loop)
            for(int j=0;j<top.Count;j++)if(Vector.CrossProduct(top[(j+1)%top.Count]-top[j],p-top[j])<=1e-7)
                throw new ArgumentException("The connected finish reaches an opening. Reduce the setback.");
        for(int i=0;i<Loop.Count;i++){
            var a=Cap.World(Loop[i]);var b=Cap.World(Loop[(i+1)%Loop.Count]);
            var outward=Vector3D.CrossProduct(b-a,Cap.N);outward.Normalize();
            if(i<Count&&!patch.Edges.Any(e=>e.Count==0&&!e.Inside&&(a-e.A).Length<1e-5&&(b-e.B).Length<1e-5&&(e.M-outward).Length<1e-6))
                throw new ArgumentException("A connected edge has a sloped or interrupted wall.");
            foreach(var vertex in part.Mesh.Positions){
                var d=(Vector3D)vertex*1000-a;
                if(Vector3D.DotProduct(d,outward)>1e-5||Vector3D.DotProduct(d,Cap.N)>1e-5)
                    throw new ArgumentException("The picked face must bound the whole part. Select an outer cap.");
            }
        }
    }
    public string Tool(EdgeFinish style,double size){
        int steps=style==EdgeFinish.Fillet?12:1;
        var rows=new List<string>();
        // Extend the first and last chords outside stock so no clipping
        // plane terminates exactly on an existing triangle.
        double step=Math.PI*.5/steps;
        double beyond=.025*size*(1-Math.Cos(step));
        double extra=.025*size*Math.Sin(step);
        int points=0;
        for(int k=-1;k<=steps;k++){
            double d,y;
            if(k<=0){d=-beyond;y=k<0?-Cap.Span-1:-size-extra;}
            else if(k==steps){d=size+extra;y=beyond;}
            else {d=size*(1-Math.Cos(k*step));y=size*(Math.Sin(k*step)-1);}
            var loop=Section(d,-beyond);
            points=loop.Count;
            rows.Add(SketchFeature.Length(y)+", "+String.Join(", ",loop.Select(p=>
                SketchFeature.Length(p.X)+", "+SketchFeature.Length(p.Y))));
        }
        return Cap.Place("loft("+points+", "+String.Join(",\n    ",rows)+")");
    }
}

sealed partial class SketchFeature {
    public EdgeRun Chain;
    public double MiddleRadius,EndRadius,FootRadius;
    public bool Coupled {get{return Chain!=null&&Corner==EdgeFinish.Fillet&&(Variable||FootRadius!=0||Chain.Reflex);}}
    public double BranchEnd {get{return FootRadius==0?Chain.Junction:FootRadius;}}
    public string RimProgram(string input){
        var xyz=Chain.Loop.Select(p=>Chain.Cap.World(p)).SelectMany(p=>new[]{p.X,p.Y,p.Z});
        var values=new[]{CornerSize,Variable?MiddleRadius:CornerSize,Variable?EndRadius:CornerSize,
            Chain.Junction,BranchEnd}.Concat(xyz);
        return "blend_rim("+input+", "+Chain.Count+", "+String.Join(", ",values.Select(v=>Plane3.F(v)+"mm"))+")";
    }
    void CheckRim(){
        double r0=CornerSize,mid=Variable?MiddleRadius:r0,r1=Variable?EndRadius:r0;
        if(Chain.Closed&&r0!=r1)throw new ArgumentException("The first and last radii of a closed rim must agree.");
        if(new[]{r0,mid,r1}.Any(r=>!(r>=.01&&r<=10000&&r<Chain.Cap.Span-.001)))
            throw new ArgumentException("Each radius must be at least 0.01 mm and smaller than the stock depth.");
        if(Chain.Junction==0&&FootRadius==0)return;
        if(!(Chain.Junction>=.01&&Chain.Junction<=10000&&BranchEnd>=.01&&BranchEnd<=10000))
            throw new ArgumentException("Use positive branch radii or set the junction to zero for a miter.");
        for(int i=Chain.Closed?0:1;i<Chain.Count;i++){
            double t=2.0*i/Chain.Count;
            double local=t<=1?r0+(mid-r0)*t:mid+(r1-mid)*(t-1);
            if(Chain.TurnAt(i)>0&&Chain.Junction<1.01*local)
                throw new ArgumentException("Junction radius at corner "+(i+1)+" must be at least "+Data.F(Math.Ceiling(local*1010)/1000)+" mm.");
        }
    }
    public bool Variable {get{return MiddleRadius!=0||EndRadius!=0;}}
    public double RadiusAt(double t){
        if(!Variable)return CornerSize;
        double u=t<.5?t*2:t*2-1;
        double a=t<.5?CornerSize:MiddleRadius,b=t<.5?MiddleRadius:EndRadius;
        return a+(b-a)*u*u*(3-2*u);
    }
    public void CheckFinish(){
        Blend.Check(Corner,CornerSize);
        if(Path3!=null){CheckCurve();return;}
        if(Chain!=null)Chain.Check(Blend,Corner,CornerSize,Coupled);
        if(Coupled){CheckRim();return;}
        if(FootRadius!=0)throw new ArgumentException("A branch needs a connected fillet.");
        if(!Variable)return;
        if(Corner!=EdgeFinish.Fillet||Chain!=null||Blend.Count!=0)
            throw new ArgumentException("Variable radii need a straight edge or a connected fillet.");
        Blend.Check(Corner,MiddleRadius);Blend.Check(Corner,EndRadius);
        Blend3.Intervals(RadiusAt);
        if(Math.Min(Math.Min(CornerSize,EndRadius),MiddleRadius)<.01)
            throw new ArgumentException("Use radii of at least 0.01 mm.");
    }
    public string FinishTool(){
        if(Chain!=null)return Chain.Tool(Corner,CornerSize);
        return Blend.Tool(Corner,CornerSize,Variable?(Func<double,double>)RadiusAt:null);
    }
}
}
