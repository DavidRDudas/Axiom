using System;
using System.Collections.Generic;
using System.Linq;
using System.Text.RegularExpressions;
using System.Windows.Media.Media3D;
using Json=System.Collections.Generic.Dictionary<string,object>;

namespace AxiomStudio {
sealed partial class TravelStudy {
    // UI units for the mounting constraints are mm, mm² and cm³.
    public Bearing StartSeat,EndSeat,BaseSeat;
    public double WidthBefore,WidthAfter,ExtraVolume,RequiredMargin;
    public string Foundation;
    public bool Widened {get{return WidthAfter>WidthBefore;}}
    public int Locked {get{return Evidence.Items("locked_parts").Length;}}
    const double MarginPrecision=1e-7; // mm
    bool transverseZ;
    double volumeBudget;
    Json[] originalPairs;
    static string Num(double x){return x.ToString("0.#####");}
    static double Transverse(Point3D p,bool z){return z?p.Z:p.X;}
    Vector3D Growth(Part old,Point3D vertex){
        double amount=Math.Sign(Transverse(vertex,transverseZ)-Transverse(old.Center,transverseZ))*
            (WidthAfter-WidthBefore)/2000;
        if(ScaleProfile)amount=(Transverse(vertex,transverseZ)-Transverse(old.Center,transverseZ))*
            ((WidthAfter-WidthBefore)/WidthBefore);
        return transverseZ?new Vector3D(0,0,amount):new Vector3D(amount,0,0);
    }
    void StartingSeat(bool allowResize,double margin,double volume){
        Require(margin>=0&&margin<=1000000,"MARGIN","Use an edge margin from 0 to 1,000,000 mm.");
        Require(!(allowResize||HasLimits)||(volume>=0&&volume<=1e12),"VOLUME","Enter a nonnegative added volume limit up to 10¹² cm³.");
        transverseZ=Axis.X!=0;RequiredMargin=margin;volumeBudget=volume;
        var bed=Before.Find(Support);
        WidthBefore=WidthAfter=(Transverse(bed.Upper,transverseZ)-Transverse(bed.Lower,transverseZ))*1000;
        StartSeat=Bearing.Measure(Before.Find(Stop),bed,transverseZ);
        Evidence["original_mount"]=StartSeat.Report();
        Evidence["required_margin_mm"]=margin;Evidence["allow_support_resize"]=allowResize;
        Evidence["width_axis"]=transverseZ?"Z":"X";
        Evidence["original_width_mm"]=WidthBefore;
        if(allowResize||HasLimits)Evidence["volume_budget_cm3"]=volume;
        Require(StartSeat.Area>1e-8,"NO_AREA","The original stop has no measurable mounting area.");
        // The stop only travels along the slider. Its transverse footprint is invariant.
        // Symmetric growth contributes half its width to each side.
        double missing=margin+SideReserve-StartSeat.SideGap;
        if(HasLimits){
            limitsReport["nominal_only_width_mm"]=Math.Max(WidthBefore,WidthBefore+2*(margin-StartSeat.SideGap));
            limitsReport["transverse_reserve_mm"]=SideReserve;
            Require(allowResize||missing<=MarginPrecision,"LOCKED_MARGIN",
                "The fixed support leaves at most "+Num(StartSeat.SideGap-SideReserve)+" mm at the transverse limit. Allow widening or reduce the margin.");
        }
        if(allowResize&&missing>MarginPrecision){
            WidthAfter=WidthBefore+2*missing;
            Evidence["requested_width_mm"]=WidthAfter;
        }
        Evidence["locked_parts"]=Before.Parts.Where(p=>(p.Name!=Stop||Delta==0)&&
            (p.Name!=Support||!Widened)).Select(p=>p.Name).ToArray();
    }
    string ScaleBed(string text,double current){
        var bed=Before.Find(Support);
        double center=1000*Transverse(bed.Center,transverseZ);
        string ratio=(WidthAfter/current).ToString("0.#################",System.Globalization.CultureInfo.InvariantCulture);
        string factor=transverseZ?"1,1,"+ratio:ratio+",1,1";
        text=Offset(text,Support,transverseZ?0:-center,transverseZ?-center:0);
        text=TransformPart(text,Support," | scale("+factor+")");
        return Offset(text,Support,transverseZ?0:center,transverseZ?center:0);
    }
    string Resize(string text){
        if(ScaleProfile)return ScaleBed(text,WidthBefore);
        // Edit only a literal transverse size or the parameter created by this tool.
        // The engine rebuild and vertex correspondence are the final authority.
        string id=Regex.Escape(Support);
        var binding=Regex.Matches(text,@"(?m)^[ \t]*"+id+@"[ \t]*=[ \t]*(?:beveled_)?box\((?<x>[^,()\r\n]+),(?:[^,()\r\n]+),(?<z>[^,()\r\n]+)(?:,[^,()\r\n]+)?\)(?<tail>[^#\r\n]*)");
        Require(binding.Count==1,"SUPPORT_BINDING","Widening requires a single axis-aligned box or beveled box with an editable width on "+Support+".");
        var match=binding[0];var arg=match.Groups[transverseZ?"z":"x"];
        string name=Support+"MountWidth",value=Data.F(WidthAfter);
        string marker="# Studio mount • "+Support;
        var owned=Regex.Match(text,@"(?m)^param "+Regex.Escape(name)+@" = (\d+(?:\.\d+)?)mm  "+Regex.Escape(marker)+@"\r?$");
        if(arg.Value.Trim()==name&&owned.Success){
            var v=owned.Groups[1];return text.Remove(v.Index,v.Length).Insert(v.Index,value);
        }
        var literal=Regex.Match(arg.Value,@"^[ \t]*(\d+(?:\.\d+)?)mm[ \t]*$");
        Require(literal.Success&&Math.Abs(Data.Parse(literal.Groups[1].Value)-WidthBefore)<MarginPrecision,
            "SUPPORT_BINDING","The support width must be a direct millimetre dimension. Computed and shared parameters stay locked.");
        Require(!Regex.IsMatch(text,@"\b"+Regex.Escape(name)+@"\b"),"NAME_CONFLICT","Rename the existing "+name+" parameter first.");
        string nl=text.Contains("\r\n")?"\r\n":"\n";
        return text.Remove(arg.Index,arg.Length).Insert(arg.Index,name)
            .Insert(match.Index,"param "+name+" = "+value+"mm  "+marker+nl);
    }
    // Keep all earlier fixed contacts with the resized support, allowing only
    // plane-separated neighbors. No new contacts or pre-existing penetrations.
    string[] Neighbors(Scene scene,Json[] pairs,out string below){
        var bed=scene.Find(Support);
        var adjacent=new List<string>();below=null;
        foreach(var pair in pairs){
            var a=pair.Text("a");var b=pair.Text("b");
            if(a!=Support&&b!=Support)continue;
            string name=a==Support?b:a;
            if(name==Stop||Group(name)>=0)continue;
            var q=pair.Obj("query");
            Require(q!=null&&q.ContainsKey("solid_distance_m"),"COVERAGE","Missing support contact query.");
            double distance=q.Number("solid_distance_m");
            if(distance>Tolerance)continue;
            var neighbor=scene.Find(name);
            bool under=Math.Abs(bed.Lower.Y-neighbor.Upper.Y)<=ShapeTolerance;
            bool over=Math.Abs(bed.Upper.Y-neighbor.Lower.Y)<=ShapeTolerance;
            Require(distance<=ShapeTolerance&&q.Text("containment")=="False"&&(under||over),
                "SUPPORT_INTERFERENCE","The support would interfere with "+name+". Only separate top and bottom contacts are allowed.");
            if(under){
                Require(below==null,"FOUNDATION","The resized support needs one continuous foundation.");
                below=name;
            }
            adjacent.Add(name);
        }
        Require(below!=null,"FOUNDATION","Widening requires a fixed base under "+Support+".");
        return adjacent.OrderBy(n=>n,StringComparer.Ordinal).ToArray();
    }
    void VerifySeat(Json[] pairs){
        var bed=After.Find(Support);
        EndSeat=Bearing.Measure(After.Find(Stop),bed,transverseZ);
        Evidence["candidate_mount"]=EndSeat.Report();
        Evidence["candidate_width_mm"]=WidthAfter;
        Require(EndSeat.Full,"PARTIAL_SEAT","Only "+Num(EndSeat.Area)+" of "+Num(EndSeat.Footprint)+
            " mm² is supported. The entire stop footprint must rest on "+Support+".");
        Require(EndSeat.Margin+MarginPrecision>=RequiredMargin,"EDGE_MARGIN",
            "The nearest mounting edge is "+Num(EndSeat.Margin)+" mm away. The goal is "+Num(RequiredMargin)+
            " mm."+(EndSeat.SideGap+MarginPrecision<RequiredMargin?" Allow support widening or reduce the margin.":" Check the end of the support and any cutouts."));
        if(!Widened&&!HasLimits)return;
        ExtraVolume=(bed.Stats.Number("signed_volume")-Before.Find(Support).Stats.Number("signed_volume"))*1e6;
        Evidence["added_volume_cm3"]=ExtraVolume;
        string prior;
        var neighbors=Neighbors(Before,originalPairs,out prior);
        var revised=Neighbors(After,pairs,out Foundation);
        Require(prior==Foundation&&neighbors.SequenceEqual(revised),"SUPPORT_CONTACTS","The resized support changes its fixed neighbors.");
        Evidence["foundation"]=Foundation;Evidence["fixed_support_neighbors"]=neighbors;
        BaseSeat=Bearing.Measure(bed,After.Find(Foundation),transverseZ);
        Evidence["foundation_mount"]=BaseSeat.Report();
        Require(BaseSeat.Full&&BaseSeat.Margin+MarginPrecision>=RequiredMargin,"FOUNDATION_MARGIN",
            "Widening "+Support+" leaves "+Num(BaseSeat.Margin)+" mm at the base edge. The required margin is "+Num(RequiredMargin)+" mm.");
        Require((!Widened||ExtraVolume>0)&&ExtraVolume<=volumeBudget+1e-9,"VOLUME_BUDGET",
            "The support adds "+Num(ExtraVolume)+" cm³. The allowed increase is "+Num(volumeBudget)+" cm³.");
    }
}
}
