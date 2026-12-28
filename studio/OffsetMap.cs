using System;
using System.Linq;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Media;
using System.Windows.Shapes;
using Json=System.Collections.Generic.Dictionary<string,object>;

namespace AxiomStudio {
partial class Studio {
    sealed partial class TravelReview {
        double[] zone;
        double span,originX,originY,pixelsPerMm;
        void ShowZone(Json proof){
            zone=proof.Items("stop_collision_xz_mm").Select(x=>Convert.ToDouble(x)).ToArray();
            span=Result.Evidence.Obj("manufacturing").Number("stop_xz_plus_minus_mm");
            Button("Detail").IsEnabled=true;
            Label("MeasureTitle").Text="STOP OFFSETS THAT CAUSE CONTACT";
            Label("Measurements").Visibility=Label("Ranges").Visibility=Visibility.Visible;
            Label("Measurements").Foreground=B("#AA412B");
            Label("Measurements").Text="X   "+Num(zone[0])+" to "+Num(zone[1])+" mm       /       Z   "+Num(zone[2])+" to "+Num(zone[3])+" mm";
            Label("Ranges").Text="The drawing and all "+Result.CaseCount+" endpoint cases passed. The highlighted region lies within the specified limits.";
            Label("Footnote").Text="No changes applied. Save the report to keep the failing placement.";
            detail=true;DrawSection();
        }
        void DrawZone(Canvas canvas){
            Button("Detail").Content="Offset map";
            if(!detail)return;
            StyleButton(Button("Detail"),"#223B54","White");Frame(Button("Original"));
            double w=canvas.ActualWidth,h=canvas.ActualHeight;
            double size=Math.Min(w-112,h-49);
            if(size<20)return;
            pixelsPerMm=size/(2*span);originX=w/2;originY=h/2-4;
            double left=originX-size/2,top=originY-size/2;
            Action<FrameworkElement,double,double> add=(v,x,y)=>{
                Canvas.SetLeft(v,x);Canvas.SetTop(v,y);canvas.Children.Add(v);
            };
            add(new Rectangle{Width=size,Height=size,Fill=Brushes.White,Stroke=B("#89A5BC")},left,top);
            for(int i=1;i<8;i++){
                double step=size*i/8;
                var ink=B(i==4?"#829FB9":"#E1E9F0");
                add(new Line{Y2=size,Stroke=ink},left+step,top);
                add(new Line{X2=size,Stroke=ink},left,top+step);
            }
            for(int i=-1;i<=1;i++){
                var x=T(Num(i*span),12);x.Width=56;x.TextAlignment=TextAlignment.Center;
                var z=T(Num(i*span),12);z.Width=45;z.TextAlignment=TextAlignment.Right;
                add(x,originX+size*i/2-28,top+size+8);add(z,left-56,originY-size*i/2-9);
                for(int j=-1;j<=1;j++)if(Math.Abs(i)==Math.Abs(j)){
                    add(new Ellipse{Width=10,Height=10,Fill=B("#087F75"),Stroke=Brushes.White,StrokeThickness=1.5},
                        originX+size*i/2-5,originY-size*j/2-5);
                }
            }
            add(T("Z (mm)",12,"#25445D",true),left-57,top+size*.25-8);
            add(T("X (mm)",12,"#25445D",true),left+size*.71-8,top+size+8);
            add(new Rectangle{Width=Math.Max(1,(zone[1]-zone[0])*pixelsPerMm),Height=Math.Max(1,(zone[3]-zone[2])*pixelsPerMm),
                Stroke=B("#B03A24"),Fill=B("#FFFDB7A4"),StrokeThickness=1.5},
                originX+zone[0]*pixelsPerMm,originY-zone[3]*pixelsPerMm);
            var witness=Result.Evidence.Obj("continuous").Obj("counterexample");
            add(new Ellipse{Width=9,Height=9,Fill=B("#B03A24"),Stroke=Brushes.White},
                originX+witness.Number("stop_x_mm")*pixelsPerMm-4.5,originY-witness.Number("stop_z_mm")*pixelsPerMm-4.5);
            LeaveMap(canvas,null);
            canvas.MouseLeave-=LeaveMap;canvas.MouseLeave+=LeaveMap;
            canvas.MouseMove-=ReadMap;canvas.MouseMove+=ReadMap;
        }
        void LeaveMap(object sender,System.Windows.Input.MouseEventArgs args){
            if(zone!=null&&detail)Label("SectionCaption").Text="Green   nominal and endpoints      /      Red   stop contacts obstacle";
        }
        void ReadMap(object sender,System.Windows.Input.MouseEventArgs args){
            if(zone==null||!detail||pixelsPerMm<=0)return;
            var p=args.GetPosition((Canvas)sender);
            double x=(p.X-originX)/pixelsPerMm,z=(originY-p.Y)/pixelsPerMm;
            if(Math.Abs(x)>span||Math.Abs(z)>span){LeaveMap(sender,args);return;}
            bool hit=x>=zone[0]&&x<=zone[1]&&z>=zone[2]&&z<=zone[3];
            Label("SectionCaption").Text="X  "+Num(x)+" mm     Z  "+Num(z)+" mm      /      "+
                (hit?"Inside contact region":"Outside this pair’s contact region");
        }
    }
}
}
