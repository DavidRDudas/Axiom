using System;
using System.Linq;
using I=System.Numerics.BigInteger;
using Json=System.Collections.Generic.Dictionary<string,object>;

namespace AxiomStudio {
sealed partial class RangeProof {
    static I SixVolume(Solid s){
        I sum=0;
        foreach(var t in s.Faces)sum+=t.A.Dot(P.Cross(t.B,t.C));
        return I.Abs(sum);
    }
    // Width affects a single coordinate. Every oriented tetrahedron, including
    // the face-versus-vertex tests below, is affine in the width error.
    static int Convex(Solid s){
        int orientation=0;
        foreach(var f in s.Faces){
            bool strict=false;
            foreach(var v in s.Vertices){
                int side=f.N.Dot(v-f.A).Sign;
                if(side==0)continue;
                if(orientation==0)orientation=side;
                Need(side==orientation,"PROFILE",s.Name+" is outside the convex support model.");
                strict=true;
            }
            Need(strict,"PROFILE","The support collapses at a width limit.");
        }
        return orientation;
    }
    Solid WidthEnd(Solid bed,I half){
        I center2=bed.Bounds.Lo.Z+bed.Bounds.Hi.Z;
        var pts=new P[bed.Vertices.Length];
        for(int j=0;j<pts.Length;j++){
            P p=bed.Vertices[j];I side=2*p.Z-center2;
            Need(I.Abs(side)>2*I.Abs(half),"WIDTH","The width range reaches the center of the support profile.");
            pts[j]=new P(p.X,p.Y,p.Z+side.Sign*half);
        }
        return new Solid(bed.Name,pts);
    }
    void Mount(Solid stop,Solid bed,Solid foundation,Solid prior){
        var top=new Patch(bed,true);var bottom=new Patch(bed,false);
        var baseTop=new Patch(foundation,true);var foot=new Patch(stop,false);
        report["profiles"]=new Json{{"stop",foot.Describe()},{"bed_top",top.Describe()},
            {"bed_bottom",bottom.Describe()},{"foundation",baseTop.Describe()}};
        I stopMargin=BoundMargin(foot,top,s+b,false);
        I baseMargin=BoundMargin(bottom,baseTop,b,true);
        I initial=SixVolume(prior),nominal=SixVolume(bed);
        I low=nominal-initial,high=low,area=bottom.Area2;
        if(w>0&&study.ScaleProfile){
            // Positive transverse scaling is a homeomorphism. All boundary points
            // move by at most w. Area and volume scale by the same rational factor.
            I width=bed.Bounds.Hi.Z-bed.Bounds.Lo.Z;
            Need(width>2*w,"WIDTH","The minimum profile width must remain positive.");
            I reserve=(nominal*2*w+width-1)/width;
            low-=reserve;high+=reserve;
            area=area*(width-2*w)/width;
        }else if(w>0){
            Need(bed.Faces.Length<=256,"BUDGET","The symmetric widening check allows 256 support triangles.");
            var narrow=WidthEnd(bed,-w);var wide=WidthEnd(bed,w);
            Need(Convex(narrow)==Convex(wide),"PROFILE","The support changes orientation.");
            low=SixVolume(narrow)-initial;high=SixVolume(wide)-initial;
            area=I.Min(new Patch(narrow,false).Area2,new Patch(wide,false).Area2);
        }
        Need(low<=high,"VOLUME","The modeled width and signed volume are inconsistent.");
        I divisor=6000*Unit*Unit*Unit;
        exact["stop_min_mm"]=stopMargin.ToString();exact["base_min_mm"]=baseMargin.ToString();
        exact["volume_change_cm3"]=new[]{low.ToString(),high.ToString()};
        report["mounting"]=new Json{
            {"stop_min_mm",Display(stopMargin)},{"base_min_mm",Display(baseMargin)},
            {"stop_contact_mm2",Area(foot.Area2)},
            {"base_min_contact_mm2",Area(area)},
            {"volume_change_cm3",new[]{(double)low/(double)divisor,(double)high/(double)divisor}},
            {"seating_tolerance_m",1e-10}
        };
        Need(high<=Exact(study.VolumeLimit)*6000*Unit*Unit,"VOLUME_BOUND","The upper volume bound exceeds the material budget.");
        foreach(string name in study.Evidence.Items("fixed_support_neighbors").Cast<string>()){
            if(name==foundation.Name)continue;
            Need(OnTop(solids[name],top),"NEIGHBOR","Cannot guarantee continuous support contact for "+name+".");
        }
    }
}
}
