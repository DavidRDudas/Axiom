using System;
using System.Collections.Generic;
using System.Linq;
using System.Text;

namespace AxiomStudio {
sealed partial class SketchFeature {
    public Plane3 Plane;
    public Blend3 Blend;
    public bool Picked {get{return Plane!=null||Blend!=null;}}
    public string SideName {get{return Plane!=null?"Face":Face.ToString();}}
}
sealed partial class SketchPlan {
    const string Mark6="# Studio sketch v6 ";
    public bool Version6 {get{return Items.Any(f=>f.Path3!=null);}}
    const string Mark5="# Studio sketch v5 ";
    public bool Version5 {get{return Items.Any(f=>f.Coupled);}}
    const string Mark4="# Studio sketch v4 ";
    public bool Version4 {get{return Items.Any(f=>f.Curved||f.Variable||f.Chain!=null||f.Path3!=null);}}
    const string Mark3="# Studio sketch v3 ";
    public string Seed,SeedName;
    public int SeedGenus;
    public string ResultName {get{return Seed==null?"part":"studioResult";}}
    public int Holes {get{return SeedGenus+Items.Skip(1).Count(f=>f.Blend==null&&!f.Add&&f.Depth==0);}}
    public bool Advanced {get{return Version4||Seed!=null||Items.Any(f=>f.Picked||f.Relations.Count!=0);}}
    public static SketchPlan FromSource(string text,Part p){
        int genus;
        if(p==null||!int.TryParse(p.Stats.Text("genus"),out genus)||text.Contains("studioResult")||text.Contains("studioTool")||text.Contains("studioStep"))
            throw new ArgumentException("Choose a single named solid without reserved Studio identifiers.");
        var m=new SketchPlan{Seed=text.Replace("\r\n","\n"),SeedName=p.Name,SeedGenus=genus,Margin=1};
        m.Items.Add(new SketchFeature{Shape="Source"});
        return m;
    }
    void SaveAdvanced(StringBuilder s){
        if(Seed!=null)s.Append("# seed "+SeedName+" "+SeedGenus+" "+Seed.Length+"\n");
        for(int i=0;i<Items.Count;i++){
            var f=Items[i];
            foreach(var r in f.Relations)s.Append("# relation "+i+" "+r.Kind+" "+r.A+" "+r.B+" "+Plane3.F(r.Value)+" "+r.EndA+" "+r.EndB+"\n");
            foreach(var e in f.Curves)s.Append("# span "+i+" "+e.Key+" "+e.Value.Save()+"\n");
            if(f.Plane!=null)s.Append("# plane "+i+" "+f.Plane.Save()+"\n");
            if(f.Blend!=null)s.Append("# blend "+i+" "+f.Blend.Save()+"\n");
            if(f.Variable)s.Append("# radii "+i+" "+Plane3.F(f.MiddleRadius)+" "+Plane3.F(f.EndRadius)+"\n");
            if(f.Path3!=null)s.Append("# path "+i+" "+f.Path3.Save()+"\n");
            if(f.Chain!=null)s.Append("# chain "+i+" "+f.Chain.Save()+"\n");
            if(f.FootRadius!=0)s.Append("# foot "+i+" "+Plane3.F(f.FootRadius)+"\n");
        }
        s.Append("# geometry\n");
        if(Seed!=null)s.Append(Seed+"\n");
    }
    bool ReadAdvanced(string[] lines,string body){
        int k=1+2*Items.Count,size=0;
        if(k>=lines.Length)return false;
        if(lines[k].StartsWith("# seed ",StringComparison.Ordinal)){
            var a=lines[k++].Split(' ');
            if(a.Length!=5||!int.TryParse(a[3],out SeedGenus)||SeedGenus<0||SeedGenus>350000||
                !int.TryParse(a[4],out size)||size<=0||size>1048576)return false;
            SeedName=a[2];
        }
        while(k<lines.Length&&lines[k]!="# geometry"){
            var a=lines[k++].Split(' ');int index;
            if(a.Length<4||a[0]!="#"||!int.TryParse(a[2],out index)||index<0||index>=Items.Count)return false;
            var f=Items[index];
            if(a[1]=="radii"&&a.Length==5&&f.Blend!=null){
                f.MiddleRadius=Data.Parse(a[3]);f.EndRadius=Data.Parse(a[4]);
            }else if(a[1]=="chain"&&f.Blend!=null)f.Chain=EdgeRun.Load(a);
            else if(a[1]=="path"&&f.Blend!=null&&f.Path3==null)f.Path3=CreasePath.Load(a);
            else if(a[1]=="foot"&&a.Length==4&&f.Chain!=null)f.FootRadius=Data.Parse(a[3]);
            else if(a[1]=="span"){
                int knot;
                if(!int.TryParse(a[3],out knot)||knot<0||knot>=f.Nodes.Count||f.Curves.ContainsKey(knot))return false;
                f.Curves.Add(knot,CurveSpan.Read(a));
            }else if(a[1]=="relation"){
                RelationKind kind;int x,y,u,v;
                if(a.Length!=9||f.Relations.Count>=96||!Enum.TryParse(a[3],out kind)||
                    !int.TryParse(a[4],out x)||!int.TryParse(a[5],out y)||!int.TryParse(a[7],out u)||!int.TryParse(a[8],out v))return false;
                f.Relations.Add(new SketchRelation(kind,x,y,Data.Parse(a[6]),u,v));
            }else if(a[1]=="plane"&&index>0&&!f.Picked)f.Plane=Plane3.Load(a,3);
            else if(a[1]=="blend"&&index>0&&!f.Picked)f.Blend=Blend3.Load(a);
            else return false;
        }
        if(k==lines.Length)return false;
        if(size>0){
            int start=lines.Take(k+1).Sum(l=>l.Length+1);
            if(size>body.Length-start)return false;
            Seed=body.Substring(start,size);
        }
        return true;
    }
    public SketchPlan Prefix(int index){
        var p=Copy();p.Items.RemoveRange(index,p.Items.Count-index);return p;
    }
    public string PrefixSource(int index){
        return index==1&&Seed!=null?Seed:Prefix(index).Program();
    }
    public string PickTool(SketchFeature f){
        if(f.Blend!=null)return f.FinishTool();
        double lo=f.Add?-Math.Min(.05,Margin/4):f.Depth==0?-f.Plane.Span-1:-f.Depth;
        return f.Plane.Place(f.Solid((f.Add?f.Depth:1)-lo,lo,!f.Add));
    }
}
}
