using System;
using System.Collections.Generic;
using System.Linq;
using System.Windows;

namespace AxiomStudio {
// Relation numbers are one-based in the proposed sketch, including a
// rejected relation. Keep numerical witnesses separate from direct conflicts.
sealed class ConstraintIssue : ArgumentException {
    public readonly string Code;
    public readonly int[] RelationIds,Relaxations;
    public readonly int Trials;
    public ConstraintIssue(string code,string message,int[] ids,int[] relax=null,int trials=0):base(message){
        Code=code;RelationIds=ids;Relaxations=relax??new int[0];Trials=trials;
    }
}

sealed partial class SketchSolver {
    readonly string edgeRules,fixedPoints;
    public int[] Dependent=new int[0];
    public int[] Partial=new int[0];
    // Modified Gram-Schmidt with reorthogonalization keeps insertion
    // order, so the highlighted rule is the one that adds no local rank.
    int RowRank(double[,] jac){
        var vectors=new List<double[]>();
        var dependent=new List<int>();var partial=new List<int>();
        int row=0;
        for(int i=0;i<rules.Count;i++){
            int before=vectors.Count;
            int count=rules[i].Kind>=RelationKind.Midpoint?2:1;
            for(int k=0;k<count;k++,row++){
                var v=new double[initial.Length];
                for(int h=0;h<v.Length;h++)v[h]=jac[row,h];
                for(int pass=0;pass<2;pass++)foreach(var q in vectors){
                    double dot=0;
                    for(int h=0;h<v.Length;h++)dot+=v[h]*q[h];
                    if(dot!=0)for(int h=0;h<v.Length;h++)v[h]-=dot*q[h];
                }
                double length=Math.Sqrt(v.Sum(x=>x*x));
                if(length<1e-6)continue;
                for(int h=0;h<v.Length;h++)v[h]/=length;
                vectors.Add(v);
            }
            if(vectors.Count==before)dependent.Add(i+1);
            else if(vectors.Count<before+count)partial.Add(i+1);
        }
        Dependent=dependent.ToArray();Partial=partial.ToArray();
        return vectors.Count;
    }
    string Label(int i){return "R"+(i+1)+" "+rules[i].Describe();}
    static bool SameDimension(SketchRelation a,SketchRelation b,out double target){
        target=b.Value;
        if(a.Kind!=b.Kind||!a.Dimensions)return false;
        if(a.A==b.A&&a.B==b.B&&a.EndA==b.EndA&&a.EndB==b.EndB)return true;
        if(a.A!=b.B||a.B!=b.A||a.EndA!=b.EndB||a.EndB!=b.EndA||a.Kind==RelationKind.Tangent)return false;
        if(a.Kind!=RelationKind.Distance)target=-target;
        return true;
    }
    ConstraintIssue DirectIssue(){
        for(int i=0;i<rules.Count;i++){
            var r=rules[i];
            if(r.Kind<=RelationKind.OffsetV){
                for(int axis=0;axis<2;axis++){
                    if(r.Kind!=(axis==0?RelationKind.OffsetU:RelationKind.OffsetV))continue;
                    if(r.B>=0&&Math.Abs(r.Value)>1e-6&&SketchConstraints.Groups(basis.Length,edgeRules,axis).Any(g=>g.Contains(r.A)&&g.Contains(r.B)))
                        return new ConstraintIssue("linked_offset",Label(i)+" conflicts with the "+(axis==0?"vertical":"horizontal")+
                            " alignment. Set the offset to zero or release the alignment.",new[]{i+1});
                }
                if(map[2*r.A]<0&&map[2*r.A+1]<0&&(r.B<0||map[2*r.B]<0&&map[2*r.B+1]<0)){
                    double[] residual=new double[1];r.Evaluate(basis,residual,0);
                    if(Math.Abs(residual[0])>1e-6)return new ConstraintIssue("fixed_dimension",
                        Label(i)+" conflicts with locked coordinates. Release a fixed point or use "+
                        Data.F(Math.Round(residual[0]+r.Value,6))+" mm.",new[]{i+1});
                }
            }
            for(int j=0;j<i;j++){
                double target;
                if(!SameDimension(r,rules[j],out target))continue;
                double diff=r.Kind==RelationKind.Angle?Math.IEEERemainder(r.Value-target,360):r.Value-target;
                if(Math.Abs(diff)>2e-6)return new ConstraintIssue("inconsistent_dimensions",
                    Label(j)+" conflicts with "+Label(i)+". Edit one target or remove the duplicate.",new[]{j+1,i+1});
            }
        }
        return null;
    }
    bool Satisfied(List<SketchRelation> subset){
        var probe=new SketchSolver(basis,edgeRules,fixedPoints,subset);
        var result=probe.SolveCore(false);
        if(result==null)return false;
        try{new SketchSolver(result,edgeRules,fixedPoints,subset).Verify();return true;}
        catch(ArgumentException){return false;}
    }
    ConstraintIssue ExplainFailure(){
        var known=DirectIssue();if(known!=null)return known;
        int trials=0,budget=Math.Min(24,Math.Max(2,256/Math.Max(1,initial.Length)));
        var ids=Enumerable.Range(0,rules.Count).ToList();
        var relaxed=new List<int>();
        // First try the last edit, then other single omissions. Only report
        // a relaxation after rechecking the whole remaining system.
        for(int i=rules.Count-1;i>=0&&trials<budget;i--){
            trials++;
            if(Satisfied(ids.Where(k=>k!=i).Select(k=>rules[k]).ToList()))relaxed.Add(i+1);
        }
        if(relaxed.Count!=0){
            var list=String.Join(" or ",relaxed.Take(3).Select(id=>"R"+id));
            return new ConstraintIssue("relaxation_found","Solve stopped. Removing "+list+
                " individually produced a solution. Check "+Label(relaxed[0]-1)+".",
                relaxed.ToArray(),relaxed.ToArray(),trials);
        }
        return new ConstraintIssue("unresolved","No solution found after "+trials+
            " checks. Try moving the starting points or releasing a fixed point. A conflict is unproven.",new int[0],null,trials);
    }
}

sealed partial class SketchFeature {
    public int[] Dependent=new int[0],PartlyDependent=new int[0];
    public void RecordRank(SketchSolver solver){
        Degrees=solver.Freedom;Dependent=solver.Dependent;PartlyDependent=solver.Partial;
    }
    public string DependencyNotice(){
        if(Dependent.Length==0&&PartlyDependent.Length==0)return "";
        var notes=new List<string>();
        if(Dependent.Length>0)notes.Add("Locally redundant "+String.Join(", ",Dependent.Take(4).Select(i=>"R"+i)));
        if(PartlyDependent.Length>0)notes.Add("Partly redundant "+String.Join(", ",PartlyDependent.Take(4).Select(i=>"R"+i)));
        return String.Join("   ·   ",notes);
    }
}
}
