using System;
using System.Collections.Generic;
using System.Linq;
using System.Text;
using System.Windows;

namespace AxiomStudio {

// All dimensions and local sketch coordinates are in millimetres.
sealed partial class SketchFeature {
    public string Shape;
    public double X,Y,W,H,Depth;
    public List<Point> Nodes=new List<Point>();
    public bool Round {get{return Shape=="Circle";}}
    public bool Polygon {get{return Shape=="Polygon";}}
    public double HalfV {get{return (Round?W:H)*.5;}}
    public Point Center {get{return new Point(X,Y);}}
    public SketchFeature Copy(){
        var f=(SketchFeature)MemberwiseClone();f.Nodes=new List<Point>(Nodes);
        f.Curves=new SortedDictionary<int,CurveSpan>(Curves);
        f.Relations=new List<SketchRelation>(Relations);return f;
    }
    public IEnumerable<Point> Corners(){
        if(Polygon)return Nodes;
        return new[]{new Point(X-W/2,Y-HalfV),new Point(X+W/2,Y-HalfV),
            new Point(X+W/2,Y+HalfV),new Point(X-W/2,Y+HalfV)};
    }
    public string Description(int index){
        if(index==0)return "Extrude  ·  "+Data.F(Depth)+" mm";
        return Face+"  ·  "+(Add?"Pad":Depth==0?"Through cut":"Pocket")+(Depth==0?"":"  ·  "+Data.F(Depth)+" mm");
    }
    public static string Length(double x){return Data.F(x)+"mm";}
    public string Solid(double height,double low,bool cutter=false){
        if(Lip>0)return RimSolid(height,low,cutter);
        string size=Length(height);
        if(Round)return "cylinder("+Length(W/2)+", "+size+", 96) | translate("+
            Length(X)+", "+Length(low+height/2)+", "+Length(-Y)+")";
        return "extrude("+size+", "+Coordinates(Outline())+")"+
            (low==0?"":" | translate(0, "+Length(low)+", 0)");
    }
}

sealed partial class SketchPlan {
    const string Mark="# Studio sketch v1 ";
    const string Mark2="# Studio sketch v2 ";
    public const int MaxCuts=32, MaxNodes=64;
    public double Margin=3;
    public List<SketchFeature> Items=new List<SketchFeature>();
    public SketchFeature Stock {get{return Items[0];}}
    public SketchPlan Copy(){
        return new SketchPlan{Margin=Margin,Seed=Seed,SeedName=SeedName,SeedGenus=SeedGenus,Items=Items.Select(f=>f.Copy()).ToList()};
    }
    public static SketchPlan Blank(){
        var p=new SketchPlan();
        p.Items.Add(new SketchFeature{Shape="Rectangle",W=96,H=56,Depth=8});
        return p;
    }
    // Rebuild the complete program and require an exact match before enabling
    // graphical rewrites. A hand-edited expression or comment remains intact.
    public static SketchPlan Read(string body){
        bool advanced=body.StartsWith(Mark3,StringComparison.Ordinal)||body.StartsWith(Mark4,StringComparison.Ordinal)||body.StartsWith(Mark5,StringComparison.Ordinal)||body.StartsWith(Mark6,StringComparison.Ordinal);
        bool extended=advanced||body.StartsWith(Mark2,StringComparison.Ordinal);
        if(!extended&&!body.StartsWith(Mark,StringComparison.Ordinal))return null;
        var lines=body.Replace("\r\n","\n").Split('\n');
        try{
            var p=new SketchPlan{Margin=Data.Parse(lines[0].Substring(Mark.Length))};
            foreach(var line in lines.Skip(1).TakeWhile(s=>s.StartsWith("# feature ",StringComparison.Ordinal))){
                if(p.Items.Count>MaxCuts||line.Length>4096)return null;
                var a=line.Split(' ');
                if(a.Length<9||(a.Length-9)%2!=0||a.Length>9+MaxNodes*2)return null;
                var f=new SketchFeature{Shape=a[2],X=Data.Parse(a[3]),Y=Data.Parse(a[4]),W=Data.Parse(a[5]),
                    H=Data.Parse(a[6]),Depth=Data.Parse(a[7]),Bottom=a[8]=="bottom"};
                for(int i=9;i<a.Length;i+=2)f.Nodes.Add(new Point(Data.Parse(a[i]),Data.Parse(a[i+1])));
                p.Items.Add(f);
            }
            if(extended){
                if(lines.Length<1+p.Items.Count*2)return null;
                for(int i=0;i<p.Items.Count;i++)if(!p.Items[i].LoadRule(lines[1+p.Items.Count+i]))return null;
            }
            if(advanced&&!p.ReadAdvanced(lines,body.Replace("\r\n","\n")))return null;
            SketchFeature fix;
            return p.Check(out fix)==null&&p.Program()==body.Replace("\r\n","\n")?p:null;
        }catch(ArgumentException){return null;}
    }
    public string Program(){
        bool extended=Advanced||Items.Any(f=>f.Extended)||Items.Skip(1).Any(f=>f.Polygon);
        var s=new StringBuilder((Version6?Mark6:Version5?Mark5:Version4?Mark4:Advanced?Mark3:extended?Mark2:Mark)+Data.F(Margin)+"\n");
        foreach(var f in Items){
            s.Append("# feature "+f.Shape+" "+String.Join(" ",new[]{f.X,f.Y,f.W,f.H,f.Depth}.Select(Data.F))+
                " "+f.Face.ToString().ToLowerInvariant());
            foreach(var pt in f.Nodes)s.Append(" "+Data.F(pt.X)+" "+Data.F(pt.Y));
            s.Append("\n");
        }
        if(extended)foreach(var f in Items)s.Append(f.RuleLine(f==Stock));
        if(Advanced)SaveAdvanced(s);
        if(Seed==null){
            s.Append("finish(1,0.03,0.45,0.46,0.32,0.32)\n");
            s.Append("base = "+Stock.Solid(Stock.Depth,0)+"\n");
        }
        string previous=SeedName??"base";
        for(int i=1;i<Items.Count;i++){
            var f=Items[i];
            string next=(Seed!=null?"studioStep":f.Add?"pad":"cut")+i;
            if(f.Path3!=null)s.Append(next+" = "+f.PathProgram(previous)+"\n");
            else if(f.Coupled)s.Append(next+" = "+f.RimProgram(previous)+"\n");
            else{
                string tool=(Seed==null?"tool":"studioTool")+i;
                s.Append(tool+" = "+(f.Picked?PickTool(f):Tool(f))+"\n");
                s.Append(next+" = "+(f.Chain!=null?"intersection":f.Add?"union":"difference")+"("+previous+", "+tool+")\n");
            }
            previous=next;
        }
        if(Seed!=null)return s.Append(ResultName+" = "+previous+" | translate(0, 0, 0)\n").ToString();
        return s.Append("part = material("+previous+", 1)\n").ToString();
    }

    public static double Distance(Point p,Point a,Point b){
        Vector d=b-a;
        double t=d.LengthSquared==0?0:Math.Max(0,Math.Min(1,Vector.Multiply(p-a,d)/d.LengthSquared));
        return (p-(a+t*d)).Length;
    }
    static double Gap(SketchFeature a,SketchFeature b){
        if(a.Round&&b.Round)return (a.Center-b.Center).Length-(a.W+b.W)/2;
        if(b.Round)return Gap(b,a);
        double x=Math.Max(0,Math.Abs(a.X-b.X)-b.W/2-(a.Round?0:a.W/2));
        double y=Math.Max(0,Math.Abs(a.Y-b.Y)-b.HalfV-(a.Round?0:a.HalfV));
        return Math.Sqrt(x*x+y*y)-(a.Round?a.W/2:0);
    }
    static double Side(Point a,Point b,Point p){return Vector.CrossProduct(b-a,p-a);}
    public static bool Crosses(Point a,Point b,Point c,Point d){
        if(Side(a,b,c)*Side(a,b,d)<0&&Side(c,d,a)*Side(c,d,b)<0)return true;
        return Math.Min(Math.Min(Distance(a,c,d),Distance(b,c,d)),Math.Min(Distance(c,a,b),Distance(d,a,b)))<1e-8;
    }
    public static bool Contains(SketchFeature f,Point p){
        return Fits(f.Outline(f.Lip),new SketchFeature{Shape="Circle",X=p.X,Y=p.Y},0);
    }
    static bool Fits(List<Point> pts,SketchFeature f,double margin){
        bool inside=false;
        var corners=f.Corners().ToArray();
        for(int i=0;i<pts.Count;i++){
            var a=pts[i];var b=pts[(i+1)%pts.Count];
            if((a.Y>f.Y)!=(b.Y>f.Y)&&a.X+(b.X-a.X)*(f.Y-a.Y)/(b.Y-a.Y)>f.X)inside=!inside;
            if(f.Round){
                if(Distance(f.Center,a,b)+1e-9<f.W/2+margin)return false;
            }else for(int j=0;j<4;j++){
                var c=corners[j];var d=corners[(j+1)%4];
                if(Crosses(a,b,c,d)||Distance(a,c,d)+1e-9<margin||Distance(c,a,b)+1e-9<margin)return false;
            }
        }
        return inside;
    }

    // Inputs are on a micrometre grid. Round an enlarged stock outward.
    static double Grow(double old,double required){
        return required<=old+1e-9?old:Math.Ceiling(required*1000-1e-8)/1000;
    }
    static bool Valid(double value){
        return Math.Abs(value)<=10000&&Math.Abs(value-Math.Round(value,3))<1e-9;
    }
    public string Check(out SketchFeature repair){
        try{return Validate(out repair);}
        catch(ArgumentException e){repair=null;return e.Message;}
    }
    string Validate(out SketchFeature repair){
        repair=null;
        if(Items.Count==0||Items.Count>MaxCuts+1)return "Start with one profile and use at most 32 additional features.";
        if(!Valid(Margin)||Margin<.01)return "Enter a minimum edge margin from 0.01 to 10,000 mm.";
        var s=Stock;
        if(Seed!=null&&(s.Shape!="Source"||s.Relations.Count!=0||s.Nodes.Count!=0||s.Dressed||Items.Count<2||Items.Skip(1).Any(f=>!f.Picked)))return "Pick a face on the source solid.";
        if(s.Add||s.Face!=SketchFace.Top||s.Parent!=0)return "The base must start on the horizontal plane.";
        SketchFeature larger=null;
        for(int i=0;i<Items.Count;i++){
            var f=Items[i];
            if(f.Curved&&!f.Polygon)return "Only polygon knots support curve segments.";
            if(i==0&&Seed!=null)continue;
            if(f.Picked&&(f.Face!=SketchFace.Top||f.Parent!=0))return "Invalid selected plane.";
            if(f.Blend!=null){
                if(f.Shape!="Blend"||f.Add!=f.Blend.Inside||f.Relations.Count!=0||f.Nodes.Count!=0)return "Invalid edge operation.";
                f.CheckFinish();continue;
            }
            if(i>0&&(f.Parent<0||f.Parent>=i||f.Parent!=0&&(Items[f.Parent].Picked||!Items[f.Parent].Add||Items[f.Parent].Face!=f.Face)))
                return "Choose an earlier extrusion with the same face direction.";
            if(f.SideWall&&(s.Round||s.Polygon))return "Side features require a rectangular base with a flat wall.";
            var constraint=f.CheckRules();
            if(constraint!=null)return constraint;
            var support=i==0?null:Support(f);
            var center=i==0?new Point():support.Bounds().Center;
            if(f.CenterU)f.X=Math.Round(center.X,3);
            if(f.CenterV)f.Y=Math.Round(center.Y,3);
            if(f.Square)f.H=f.W;
            if((!f.Round&&!f.Polygon&&f.Shape!="Rectangle")||
                !new[]{f.W,f.H,f.X,f.Y,f.Depth,f.CornerSize,f.RimSize}.All(Valid)||f.Nodes.Any(v=>f.Relations.Count>0?Math.Abs(v.X)>10000||Math.Abs(v.Y)>10000:!Valid(v.X)||!Valid(v.Y)))
                return "Use finite dimensions up to 10,000 mm with at most three decimal places.";
            if((i==0||f.Add)&&f.Depth<.01)return "Extrusion height must be at least 0.01 mm.";
            if(f.CornerAt<0||f.CornerAt>(f.Polygon?f.Nodes.Count:4)||
                f.Corner!=EdgeFinish.Sharp&&(f.Round||f.CornerSize<.01))
                return "Choose a valid corner and a size of at least 0.01 mm.";
            bool cut=i>0&&!f.Add;
            double axial=cut&&f.Depth==0?Span(f):f.Depth;
            if(f.Rim!=EdgeFinish.Sharp&&(f.Polygon||f.Lip<.01||f.Lip>=axial-.001||
                !cut&&f.Lip>=Math.Min(f.W/2,f.HalfV)-.001))
                return "Reduce the rim to fit the available depth and profile.";
            if(f.Polygon){
                if(f.Nodes.Count<(f.Curved?2:3)||f.Nodes.Count>MaxNodes)return "Draw 3 to 64 corners or close two knots with a curve.";
                var contourIssue=f.ValidateContour();
                if(contourIssue!=null)return contourIssue;
            }else if(f.Nodes.Count!=0||f.W<.01||(!f.Round&&f.H<.01))return "Enter positive dimensions of at least 0.01 mm.";
            if(f.Dressed){
                f.Outline();
                if(f.Lip>0)f.Outline(cut?-f.Lip:f.Lip);
            }
            if(i==0){larger=s.Copy();continue;}
            if(!f.Add&&(f.Depth<0||f.Depth>0&&(f.Depth<.01||Span(f)-f.Depth<.01)))
                return "Cut "+i+" needs a shallower pocket. Use zero for a through cut.";
            if(f.Plane!=null){
                if(!f.Plane.Fits(f,Margin))return "Move the profile inside the selected face and away from openings, or reduce the margin.";
                continue;
            }
            for(int j=1;j<i;j++){
                if(Items[j].Picked)continue;
                if(Interferes(i,j))
                    return "Features "+(j+1)+" and "+(i+1)+" are too close. Separate them by "+Data.F(Margin)+" mm or select the supporting pad.";
            }
            var footprint=f.Footprint();
            if(f.Parent!=0||f.SideWall||s.Polygon||s.Corner!=EdgeFinish.Sharp){
                if(support.W<=0&&!support.Polygon||!Fits(support.Outline(support.Lip),footprint,Margin))
                    return "Move feature "+(i+1)+" inside the flat face. Leave "+Data.F(Margin)+" mm or reduce the margin.";
            }else if(s.Round){
                double r=f.Round?(f.Center-s.Center).Length+footprint.W/2:footprint.Corners().Max(pt=>(pt-s.Center).Length);
                larger.W=Grow(larger.W,2*((r+Margin)/Math.Cos(Math.PI/96)+s.Lip));
            }else{
                larger.W=Grow(larger.W,2*(Math.Abs(footprint.X-s.X)+footprint.W/2+Margin+s.Lip));
                larger.H=Grow(larger.H,2*(Math.Abs(footprint.Y-s.Y)+footprint.HalfV+Margin+s.Lip));
            }
        }
        if(Seed!=null)return null;
        if(s.Square)larger.W=larger.H=Math.Max(larger.W,larger.H);
        if(larger.W!=s.W||larger.H!=s.H){
            if(!Valid(larger.W)||!Valid(larger.H))return "The required stock exceeds 10,000 mm. Move the cuts inward.";
            repair=larger;
            return "To leave "+Data.F(Margin)+" mm around the features, grow the base to "+
                (s.Round?"Ø"+Data.F(larger.W):Data.F(larger.W)+" × "+Data.F(larger.H))+" mm. Hole positions stay fixed.";
        }
        return null;
    }
}
}
