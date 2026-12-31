using System;
using System.Collections.Generic;
using System.Linq;
using System.Windows;

namespace AxiomStudio {
enum RelationKind { Distance, OffsetU, OffsetV, Parallel, Perpendicular, EqualLength, Angle, Tangent, OnLine, Midpoint, Mirror, Coincident }

// An edge number names its first vertex. The final edge wraps to vertex zero.
sealed class SketchRelation {
    public readonly RelationKind Kind;
    public readonly int A,B,EndA,EndB;
    public readonly double Value;
    public static readonly string[] Labels={"Distance","U offset","V offset","Parallel","Perpendicular",
        "Equal length","Signed angle","Tangent to circle","Point on line","Midpoint","Mirror about U axis","Coincident"};
    public SketchRelation(RelationKind kind,int a,int b,double value,int endA=-1,int endB=-1){
        Kind=kind;A=a;B=b;Value=value;EndA=endA;EndB=endB;
    }
    public bool Dimensions {get{return Kind<=RelationKind.OffsetV||Kind==RelationKind.Angle||Kind==RelationKind.Tangent;}}
    public bool TwoEdges {get{return Kind>=RelationKind.Parallel&&Kind<=RelationKind.Angle;}}
    public bool SecondEdge {get{return TwoEdges||Kind==RelationKind.Tangent||Kind==RelationKind.OnLine||Kind==RelationKind.Midpoint;}}
    public string Describe(){
        return Labels[(int)Kind]+"   "+(TwoEdges?"E":"P")+(A+1)+(EndA<0?"":"–"+(EndA+1))+" / "+
            (B==-1?"Origin":(SecondEdge?"E":"P")+(B+1)+(EndB<0?"":"–"+(EndB+1)))+
            (Dimensions?"   "+Data.F(Value)+(Kind==RelationKind.Angle?"°":" mm"):"");
    }
    public void Check(int count){
        int x=EndA<0?(A+1)%count:EndA,y=EndB<0?(B+1)%count:EndB;
        if(!Enum.IsDefined(typeof(RelationKind),Kind)||A<0||B< -1||A>=count||B>=count||B<0&&SecondEdge||
            EndA< -1||EndB< -1||EndA>=count||EndB>=count||!TwoEdges&&EndA>=0||!SecondEdge&&EndB>=0||
            TwoEdges&&(x==A||A==B&&x==y)||!TwoEdges&&A==B||SecondEdge&&(y==B||!TwoEdges&&y==A))
            throw new ArgumentException("Choose distinct references for this relation.");
        if(!Dimensions&&Value!=0||!(Math.Abs(Value)<=10000)||(Kind==RelationKind.Distance||Kind==RelationKind.Tangent)&&Value<.001||
            Kind==RelationKind.Angle&&Math.Abs(Value)>180)
            throw new ArgumentException("Use a positive distance or a signed angle between −180° and 180°.");
    }
    public int Evaluate(Point[] p,double[] r,int k){
        Point a=p[A],b=B<0?new Point():p[B];
        if(Kind==RelationKind.Distance)r[k++]=(b-a).Length-Value;
        else if(Kind==RelationKind.OffsetU)r[k++]=b.X-a.X-Value;
        else if(Kind==RelationKind.OffsetV)r[k++]=b.Y-a.Y-Value;
        else if(Kind==RelationKind.Mirror){r[k++]=b.X-a.X;r[k++]=b.Y+a.Y;}
        else if(Kind==RelationKind.Coincident){r[k++]=b.X-a.X;r[k++]=b.Y-a.Y;}
        else {
            Vector v=p[EndB<0?(B+1)%p.Length:EndB]-b;
            if(Kind==RelationKind.Midpoint){r[k++]=b.X+v.X/2-a.X;r[k++]=b.Y+v.Y/2-a.Y;}
            else if(Kind==RelationKind.OnLine||Kind==RelationKind.Tangent){
                double d=Vector.CrossProduct(v,a-b)/Math.Max(1e-12,v.Length);
                r[k++]=Kind==RelationKind.Tangent?Math.Abs(d)-Value:d;
            }
            else{
                Vector u=p[EndA<0?(A+1)%p.Length:EndA]-a;
                if(Kind==RelationKind.EqualLength)r[k++]=u.Length-v.Length;
                else{
                    double theta=Math.Atan2(Vector.CrossProduct(u,v),Vector.Multiply(u,v));
                    double target=Kind==RelationKind.Perpendicular?Math.PI*.5:Value*Math.PI/180;
                    r[k++]=10*Math.IEEERemainder(theta-target,Kind==RelationKind.Angle?2*Math.PI:Math.PI);
                }
            }
        }
        return k;
    }
}

// Eliminate equality components and locks first. Minimize the remaining
// simultaneous geometric residuals with a damped Gauss-Newton step.
sealed class SketchSolver {
    readonly Point[] basis;
    readonly IList<SketchRelation> rules;
    readonly int[] map;
    readonly double[] initial;
    readonly int rows;
    const double Tolerance=0.000001;
    public int Freedom,Iterations;
    public double Error;
    public SketchSolver(IList<Point> points,string edges,string pins,IList<SketchRelation> relations){
        if(points.Count<1||points.Count>64||relations.Count>96)
            throw new ArgumentException("Use up to 64 points and 96 relations.");
        rules=relations;basis=points.ToArray();
        foreach(var r in rules)r.Check(basis.Length);
        rows=rules.Sum(r=>r.Kind>=RelationKind.Midpoint?2:1);
        map=Enumerable.Repeat(-1,points.Count*2).ToArray();
        var vars=new List<double>();
        for(int axis=0;axis<2;axis++){
            foreach(var component in SketchConstraints.Groups(basis.Length,edges,axis)){
                if(pins.Length>0&&component.Any(v=>pins[v]=='L'))continue;
                foreach(int v in component)map[2*v+axis]=vars.Count;
                vars.Add(axis==0?basis[component[0]].X:basis[component[0]].Y);
            }
        }
        initial=vars.ToArray();
    }
    Point[] Unpack(double[] x){
        var p=(Point[])basis.Clone();
        for(int i=0;i<map.Length;i++)if(map[i]>=0){
            if(i%2==0)p[i/2].X=x[map[i]];else p[i/2].Y=x[map[i]];
        }
        return p;
    }
    double[] Residual(double[] x){
        var p=Unpack(x);var r=new double[rows];int k=0;
        foreach(var rule in rules)k=rule.Evaluate(p,r,k);
        return r;
    }
    double[,] Jacobian(double[] x,double[] r){
        var j=new double[rows,x.Length];
        for(int i=0;i<x.Length;i++){
            double save=x[i];x[i]+=1e-6;
            var test=Residual(x);x[i]=save;
            int row=0;
            foreach(var rule in rules){
                int count=rule.Kind>=RelationKind.Midpoint?2:1;
                for(int k=0;k<count;k++,row++){
                    double d=test[row]-r[row];
                    if(rule.Kind==RelationKind.Angle||rule.Kind==RelationKind.Parallel||rule.Kind==RelationKind.Perpendicular)
                        d=Math.IEEERemainder(d,(rule.Kind==RelationKind.Angle?20:10)*Math.PI);
                    j[row,i]=d*1e6;
                }
            }
        }
        return j;
    }
    static int Rank(double[,] a){
        int m=a.GetLength(0),n=a.GetLength(1),rank=0;
        for(int k=0;k<n&&rank<m;k++){
            int p=rank;
            for(int i=rank+1;i<m;i++)if(Math.Abs(a[i,k])>Math.Abs(a[p,k]))p=i;
            if(Math.Abs(a[p,k])<1e-6)continue;
            for(int h=k;h<n;h++){double t=a[p,h];a[p,h]=a[rank,h];a[rank,h]=t;}
            for(int i=rank+1;i<m;i++){
                double f=a[i,k]/a[rank,k];
                for(int h=k;h<n;h++)a[i,h]-=f*a[rank,h];
            }
            rank++;
        }
        return rank;
    }
    static double[] Step(double[,] j,double[] r,double lambda){
        int n=j.GetLength(1);
        var a=new double[n,n];var b=new double[n];
        for(int k=0;k<r.Length;k++)for(int i=0;i<n;i++){
            if(j[k,i]==0)continue;
            b[i]-=j[k,i]*r[k];
            for(int h=0;h<=i;h++)a[i,h]+=j[k,i]*j[k,h];
        }
        // Cholesky solve for J'J + lambda I.
        for(int i=0;i<n;i++){
            a[i,i]+=lambda;
            for(int h=0;h<=i;h++){
                double v=a[i,h];
                for(int k=0;k<h;k++)v-=a[i,k]*a[h,k];
                a[i,h]=i==h?Math.Sqrt(v):v/a[h,h];
            }
            for(int k=0;k<i;k++)b[i]-=a[i,k]*b[k];
            b[i]/=a[i,i];
        }
        for(int i=n-1;i>=0;i--){
            for(int k=i+1;k<n;k++)b[i]-=a[k,i]*b[k];
            b[i]/=a[i,i];
        }
        return b;
    }
    public void Verify(){
        var r=Residual(initial);
        Error=r.Select(Math.Abs).DefaultIfEmpty(0).Max();
        if(!(Error<=Tolerance))throw new ArgumentException("Unsatisfied geometric relation. Edit or remove a constraint.");
    }
    public List<Point> Solve(){
        var x=(double[])initial.Clone();double damping=.001;
        for(Iterations=0;Iterations<=64;Iterations++){
            var r=Residual(x);
            Error=r.Select(Math.Abs).DefaultIfEmpty(0).Max();
            var j=Jacobian(x,r);
            if(Error<=Tolerance*.25){
                Freedom=x.Length-Rank(j);
                var result=Unpack(x.Select(v=>Math.Round(v,9)).ToArray());
                return result.ToList();
            }
            if(x.Length==0||damping>1e10||Iterations==64)break;
            var delta=Step(j,r,damping);
            var trial=x.Select((v,i)=>v+delta[i]).ToArray();
            if(trial.All(v=>Math.Abs(v)<=10000)&&Residual(trial).Sum(v=>v*v)<r.Sum(v=>v*v)){
                x=trial;damping=Math.Max(damping*.25,1e-10);
            }else damping*=10;
        }
        throw new ArgumentException("Relations conflict or did not converge. Check dimensions and fixed points.");
    }
}
}
