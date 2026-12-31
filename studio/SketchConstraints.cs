using System;
using System.Collections.Generic;
using System.Linq;
using System.Windows;

namespace AxiomStudio {
enum CenterRule { Free, CenterU, CenterV, Both }

// Each horizontal edge shares a V coordinate, each vertical edge shares U.
// Solve the two equality graphs independently, before constructing any meshes.
static class SketchConstraints {
    public static IEnumerable<List<int>> Groups(int count,string edges,int axis){
        char linked=axis==0?'V':'H';
        var seen=new bool[count];
        for(int seed=0;seed<count;seed++){
            if(seen[seed])continue;
            var group=new List<int>{seed};seen[seed]=true;
            for(int k=0;k<group.Count&&edges.Length!=0;k++){
                int i=group[k],prev=(i+count-1)%count,next=(i+1)%count;
                if(edges[prev]==linked&&!seen[prev]){group.Add(prev);seen[prev]=true;}
                if(edges[i]==linked&&!seen[next]){group.Add(next);seen[next]=true;}
            }
            yield return group;
        }
    }
    public static List<Point> Solve(IList<Point> nodes,string edges,string pins,int changed,Point desired){
        var pts=nodes.ToArray();
        for(int axis=0;axis<2;axis++){
            foreach(var group in Groups(pts.Length,edges,axis)){
                double? fixedValue=null;int first=-1;
                foreach(int j in group){
                    if(pins[j]!='L')continue;
                    double value=axis==0?nodes[j].X:nodes[j].Y;
                    if(fixedValue.HasValue&&fixedValue.Value!=value)
                        throw new ConstraintIssue("fixed_alignment","Fixed points P"+(first+1)+" and P"+(j+1)+
                            " disagree on "+(axis==0?"U":"V")+". Release one point or the alignment.",new int[0]);
                    fixedValue=value;first=j;
                }
                var driver=group.Contains(changed)?desired:nodes[group[0]];
                double target=fixedValue??(axis==0?driver.X:driver.Y);
                foreach(int j in group){
                    if(axis==0)pts[j].X=target;else pts[j].Y=target;
                }
            }
        }
        return pts.ToList();
    }
}

sealed partial class SketchFeature {
    public string Edges="",Pins="";
    public List<SketchRelation> Relations=new List<SketchRelation>();
    public int Degrees=-1;
    public void Relate(List<SketchRelation> next){
        var solver=new SketchSolver(Nodes,Edges,Pins,next);
        var solved=solver.Solve();
        new SketchSolver(solved,Edges,Pins,next).Verify();
        Relations=next;Nodes=solved;RecordRank(solver);
    }
    public CenterRule Alignment;
    public bool Square;
    public bool CenterU {get{return Alignment==CenterRule.CenterU||Alignment==CenterRule.Both;}}
    public bool CenterV {get{return Alignment==CenterRule.CenterV||Alignment==CenterRule.Both;}}
    public bool Extended {get{return SideWall||Add||Parent!=0||Dressed||Square||
        Alignment!=CenterRule.Free||Edges!=""||Pins!="";}}
    public void Constrain(int index,Point desired,char edge,bool pin){
        int n=Nodes.Count;
        var edges=Edges.PadRight(n,'-').ToCharArray();
        var pins=Pins.PadRight(n,'-').ToCharArray();
        edges[index]=edge;pins[index]=pin?'L':'-';
        var solved=SketchConstraints.Solve(Nodes,new string(edges),new string(pins),index,desired);
        if(Relations.Count!=0){
            var solver=new SketchSolver(solved,new string(edges),new string(pins),Relations);
            solved=solver.Solve();RecordRank(solver);
        }
        Nodes=solved;
        Edges=edges.All(c=>c=='-')?"":new string(edges);
        Pins=pins.All(c=>c=='-')?"":new string(pins);
    }
    public void AppendNode(Point p){
        if(Curves.ContainsKey(Nodes.Count-1))throw new ArgumentException("Set the closing span to Line before appending another point.");
        // Inserting before the closing edge changes its endpoints.
        if(Edges.Length!=0)Edges=Edges.Substring(0,Nodes.Count-1)+"--";
        if(Pins.Length!=0)Pins+="-";
        Nodes.Add(p);
    }
    public void RemoveNode(int i){
        var keep=new SortedDictionary<int,CurveSpan>();
        foreach(var pair in Curves)if(pair.Key!=i&&pair.Key!=(i+Nodes.Count-1)%Nodes.Count)
            keep.Add(pair.Key>i?pair.Key-1:pair.Key,pair.Value);
        Curves=keep;
        if(Edges.Length>0){
            var e=Edges.Remove(i,1).ToCharArray();
            if(e.Length>0)e[(i+e.Length-1)%e.Length]='-';
            Edges=new string(e);
        }
        if(Pins.Length>0)Pins=Pins.Remove(i,1);
        if(CornerAt==i+1){CornerAt=0;Corner=EdgeFinish.Sharp;CornerSize=0;}
        else if(CornerAt>i+1)CornerAt--;
        Nodes.RemoveAt(i);
    }
    public string CheckRules(){
        if(Edges.Length>0&&(Edges.Length!=Nodes.Count||Edges.Any(c=>"-HV".IndexOf(c)<0))||
            Pins.Length>0&&(Pins.Length!=Nodes.Count||Pins.Any(c=>"-L".IndexOf(c)<0)))
            return "Invalid point or edge constraint.";
        if(Relations.Count!=0){
            if(!Polygon)return "Geometric relations require polygon points.";
            new SketchSolver(Nodes,Edges,Pins,Relations).Verify();
        }
        for(int i=0;i<Edges.Length;i++){
            Point a=Nodes[i],b=Nodes[(i+1)%Nodes.Count];
            if(Edges[i]=='H'&&a.Y!=b.Y||Edges[i]=='V'&&a.X!=b.X)return "Unsatisfied polygon constraint.";
        }
        if(Polygon&&Alignment!=CenterRule.Free||Square&&Shape!="Rectangle")return "Constraint doesn't match this profile.";
        return null;
    }
    public string RuleLine(bool initial){
        return "# rule "+Face+" "+Parent+" "+(initial?"Base":Add?"Pad":"Cut")+" "+Corner+" "+
            Data.F(CornerSize)+" "+CornerAt+" "+Rim+" "+Data.F(RimSize)+" "+Alignment+" "+
            (Square?"Square":"Free")+" "+(Edges==""?"_":Edges)+" "+(Pins==""?"_":Pins)+"\n";
    }
    public bool LoadRule(string line){
        string[] a=line.Split(' ');
        if(a.Length!=14||a[0]!="#"||a[1]!="rule"||
            !Enum.TryParse(a[2],out Face)||!Enum.IsDefined(typeof(SketchFace),Face)||
            !Int32.TryParse(a[3],out Parent)||!Enum.TryParse(a[5],out Corner)||!Enum.IsDefined(typeof(EdgeFinish),Corner)||
            !Int32.TryParse(a[7],out CornerAt)||!Enum.TryParse(a[8],out Rim)||!Enum.IsDefined(typeof(EdgeFinish),Rim)||
            !Enum.TryParse(a[10],out Alignment)||!Enum.IsDefined(typeof(CenterRule),Alignment))return false;
        Add=a[4]=="Pad";Square=a[11]=="Square";
        CornerSize=Data.Parse(a[6]);RimSize=Data.Parse(a[9]);
        Edges=a[12]=="_"?"":a[12];Pins=a[13]=="_"?"":a[13];
        return true;
    }
}
}
