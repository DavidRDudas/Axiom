using System;
using System.Collections.Generic;
using System.Linq;
using System.Windows;

namespace AxiomStudio {
enum CenterRule { Free, CenterU, CenterV, Both }

// Each horizontal edge shares a V coordinate, each vertical edge shares U.
// Solve the two equality graphs independently, before constructing any meshes.
static class SketchConstraints {
    public static List<Point> Solve(IList<Point> nodes,string edges,string pins,int changed,Point desired){
        var pts=nodes.ToArray();
        for(int axis=0;axis<2;axis++){
            var visited=new bool[pts.Length];
            for(int seed=0;seed<pts.Length;seed++){
                if(visited[seed])continue;
                var group=new List<int>{seed};visited[seed]=true;
                char linked=axis==0?'V':'H';
                for(int k=0;k<group.Count;k++){
                    int i=group[k],prev=(i+pts.Length-1)%pts.Length,next=(i+1)%pts.Length;
                    if(edges[prev]==linked&&!visited[prev]){group.Add(prev);visited[prev]=true;}
                    if(edges[i]==linked&&!visited[next]){group.Add(next);visited[next]=true;}
                }
                double? fixedValue=null;
                foreach(int j in group){
                    if(pins[j]!='L')continue;
                    double value=axis==0?nodes[j].X:nodes[j].Y;
                    if(fixedValue.HasValue&&fixedValue.Value!=value)
                        throw new ArgumentException("This edge joins two incompatible fixed points. Release a point first.");
                    fixedValue=value;
                }
                var driver=group.Contains(changed)?desired:nodes[seed];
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
        Nodes=solved;
        Edges=edges.All(c=>c=='-')?"":new string(edges);
        Pins=pins.All(c=>c=='-')?"":new string(pins);
    }
    public void AppendNode(Point p){
        // Inserting before the closing edge changes its endpoints.
        if(Edges.Length!=0)Edges=Edges.Substring(0,Nodes.Count-1)+"--";
        if(Pins.Length!=0)Pins+="-";
        Nodes.Add(p);
    }
    public void RemoveNode(int i){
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
