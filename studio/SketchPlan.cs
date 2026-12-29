using System;
using System.Collections.Generic;
using System.Linq;
using System.Text;
using System.Windows;

namespace AxiomStudio {

// A single extruded profile followed by an ordered list of cuts. Local (U,V)
// corresponds to model (X,-Z). Lengths in the editor are always millimetres.
sealed class SketchFeature {
    public string Shape;
    public double X,Y,W,H,Depth;
    public bool Bottom;
    public List<Point> Nodes=new List<Point>();
    public bool Round {get{return Shape=="Circle";}}
    public bool Polygon {get{return Shape=="Polygon";}}
    public double HalfV {get{return (Round?W:H)*.5;}}
    public Point Center {get{return new Point(X,Y);}}
    public SketchFeature Copy(){
        var f=(SketchFeature)MemberwiseClone();f.Nodes=new List<Point>(Nodes);return f;
    }
    public IEnumerable<Point> Corners(){
        if(Polygon)return Nodes;
        return new[]{new Point(X-W/2,Y-HalfV),new Point(X+W/2,Y-HalfV),
            new Point(X+W/2,Y+HalfV),new Point(X-W/2,Y+HalfV)};
    }
    public string Description(int index){
        return index==0?"Extrude  ·  "+Data.F(Depth)+" mm":
            (Depth==0?"Through cut":(Bottom?"Bottom pocket":"Top pocket")+"  ·  "+Data.F(Depth)+" mm");
    }
    public static string Length(double x){return Data.F(x)+"mm";}
    public string Solid(double height,double low){
        string size=Length(height);
        if(Round)return "cylinder("+Length(W/2)+", "+size+", 96) | translate("+
            Length(X)+", "+Length(low+height/2)+", "+Length(-Y)+")";
        var pts=Corners().ToArray();
        double twiceArea=0;
        for(int i=0;i<pts.Length;i++)
            twiceArea+=Vector.CrossProduct((Vector)pts[i],(Vector)pts[(i+1)%pts.Length]);
        if(twiceArea<0)Array.Reverse(pts);
        return "extrude("+size+", "+String.Join(", ",pts.Select(p=>Length(p.X)+", "+Length(p.Y)))+")"+
            (low==0?"":" | translate(0, "+Length(low)+", 0)");
    }
}

sealed class SketchPlan {
    const string Mark="# Studio sketch v1 ";
    public const int MaxCuts=32, MaxNodes=64;
    public double Margin=3;
    public List<SketchFeature> Items=new List<SketchFeature>();
    public SketchFeature Stock {get{return Items[0];}}
    public SketchPlan Copy(){
        return new SketchPlan{Margin=Margin,Items=Items.Select(f=>f.Copy()).ToList()};
    }
    public static SketchPlan Blank(){
        var p=new SketchPlan();
        p.Items.Add(new SketchFeature{Shape="Rectangle",W=96,H=56,Depth=8});
        return p;
    }
    // Rebuild the complete program and require an exact match before enabling
    // graphical rewrites. A hand-edited expression or comment remains intact.
    public static SketchPlan Read(string body){
        if(!body.StartsWith(Mark,StringComparison.Ordinal))return null;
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
            SketchFeature fix;
            return p.Check(out fix)==null&&p.Program()==body.Replace("\r\n","\n")?p:null;
        }catch(ArgumentException){return null;}
    }
    public string Program(){
        var s=new StringBuilder(Mark+Data.F(Margin)+"\n");
        foreach(var f in Items){
            s.Append("# feature "+f.Shape+" "+String.Join(" ",new[]{f.X,f.Y,f.W,f.H,f.Depth}.Select(Data.F))+
                (f.Bottom?" bottom":" top"));
            foreach(var pt in f.Nodes)s.Append(" "+Data.F(pt.X)+" "+Data.F(pt.Y));
            s.Append("\n");
        }
        s.Append("finish(1,0.03,0.45,0.46,0.32,0.32)\n");
        s.Append("base = "+Stock.Solid(Stock.Depth,0)+"\n");
        string previous="base";
        for(int i=1;i<Items.Count;i++){
            var f=Items[i];
            // Extend beyond the stock to avoid coincident cutting caps.
            double low=f.Depth==0||f.Bottom?-1:Stock.Depth-f.Depth;
            double high=f.Depth==0||!f.Bottom?Stock.Depth+1:f.Depth;
            s.Append("tool"+i+" = "+f.Solid(high-low,low)+"\n");
            s.Append("cut"+i+" = difference("+previous+", tool"+i+")\n");
            previous="cut"+i;
        }
        return s.Append("part = material("+previous+", 1)\n").ToString();
    }

    static double Distance(Point p,Point a,Point b){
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
    static bool Crosses(Point a,Point b,Point c,Point d){
        if(Side(a,b,c)*Side(a,b,d)<0&&Side(c,d,a)*Side(c,d,b)<0)return true;
        return Math.Min(Math.Min(Distance(a,c,d),Distance(b,c,d)),Math.Min(Distance(c,a,b),Distance(d,a,b)))<1e-8;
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
        repair=null;
        if(Items.Count==0||Items.Count>MaxCuts+1)return "Start with one profile and use at most 32 cuts.";
        if(!Valid(Margin)||Margin<.01)return "Enter a minimum edge margin from 0.01 to 10,000 mm.";
        var s=Stock;var larger=s.Copy();
        for(int i=0;i<Items.Count;i++){
            var f=Items[i];
            if((!f.Round&&!f.Polygon&&f.Shape!="Rectangle")||
                !new[]{f.W,f.H,f.X,f.Y,f.Depth}.All(Valid)||f.Nodes.Any(v=>!Valid(v.X)||!Valid(v.Y)))
                return "Use finite dimensions up to 10,000 mm with at most three decimal places.";
            if(i==0&&f.Depth<.01)return "Extrusion height must be at least 0.01 mm.";
            if(f.Polygon){
                if(i!=0||f.Nodes.Count<3||f.Nodes.Count>MaxNodes)return "Draw 3 to 64 corners to close the outline.";
                int count=f.Nodes.Count;
                for(int j=0;j<count;j++){
                    var a=f.Nodes[j];var b=f.Nodes[(j+1)%count];var c=f.Nodes[(j+2)%count];
                    if((a-b).Length<.01||Math.Abs(Side(a,b,c))<1e-8)return "Remove repeated or collinear corners.";
                    for(int k=j+2;k<count;k++){
                        if(j==0&&k==count-1)continue;
                        if(Crosses(a,b,f.Nodes[k],f.Nodes[(k+1)%count]))return "The outline crosses itself. Move or remove a corner.";
                    }
                }
            }else if(f.Nodes.Count!=0||f.W<.01||(!f.Round&&f.H<.01))return "Enter positive dimensions of at least 0.01 mm.";
            if(i==0)continue;
            if(f.Depth<0||f.Depth>0&&(f.Depth<.01||s.Depth-f.Depth<.01))
                return "Cut "+i+" needs a shallower pocket. Use zero for a through cut.";
            for(int j=1;j<i;j++){
                if(Gap(f,Items[j])+1e-9<Margin)
                    return "Cuts "+j+" and "+i+" are too close. Move them apart to leave "+Data.F(Margin)+" mm.";
            }
            if(s.Polygon){
                if(!Fits(s.Nodes,f,Margin))return "Move cut "+i+" inside the outline with "+Data.F(Margin)+" mm to spare.";
            }else if(s.Round){
                double r=f.Round?(f.Center-s.Center).Length+f.W/2:f.Corners().Max(pt=>(pt-s.Center).Length);
                larger.W=Grow(larger.W,2*(r+Margin)/Math.Cos(Math.PI/96));
            }else{
                larger.W=Grow(larger.W,2*(Math.Abs(f.X-s.X)+f.W/2+Margin));
                larger.H=Grow(larger.H,2*(Math.Abs(f.Y-s.Y)+f.HalfV+Margin));
            }
        }
        if(larger.W!=s.W||larger.H!=s.H){
            if(!Valid(larger.W)||!Valid(larger.H))return "The required stock exceeds 10,000 mm. Move the cuts inward.";
            repair=larger;
            return "To leave "+Data.F(Margin)+" mm around the cuts, grow the base to "+
                (s.Round?"Ø"+Data.F(larger.W):Data.F(larger.W)+" × "+Data.F(larger.H))+" mm. Hole positions stay fixed.";
        }
        return null;
    }
}
}
