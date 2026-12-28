using System;
using System.Collections.Generic;
using System.Linq;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Media;
using System.Windows.Shapes;
using Json=System.Collections.Generic.Dictionary<string,object>;

namespace AxiomStudio {
partial class Studio {
    sealed partial class TravelReview {
        bool detail,failureView;
        static string ShiftText(object[] shift){
            return "X "+Num(Convert.ToDouble(shift[0]))+"    Y "+Num(Convert.ToDouble(shift[1]))+
                "    Z "+Num(Convert.ToDouble(shift[2]))+" mm";
        }
        void ShowMissingFoot(){
            var seat=Result.FailedSeat;
            failureView=detail=true;
            Button("Detail").IsEnabled=true;
            Label("MeasureTitle").Text="CONTACT AT THE FAILING PLACEMENT";
            Label("Measurements").Visibility=Label("Ranges").Visibility=Visibility.Visible;
            Label("Measurements").Foreground=B("#AA412B");
            Label("Measurements").Text=Num(100*seat.Area/seat.Footprint)+"% supported     /     "+
                (seat.Footprint-seat.Area).ToString("0.######")+" mm² unsupported";
            Label("Ranges").Text="The drawing and all "+Result.CaseCount+" endpoint checks passed. The opening crosses the footprint between limits.";
            Label("Footnote").Text="No changes applied. Save the report for the placement and contact area.";
            DrawSection();
        }
        static string Num(double v){return v.ToString("0.####");}
        // Show only the two mating faces, at the same scale for both designs.
        // Local coordinates follow the center of the stop and have +Z down.
        void DrawSection(){
            var canvas=Get<Canvas>("Section");
            var caption=Label("SectionCaption");
            canvas.Children.Clear();
            canvas.Visibility=caption.Visibility=detail?Visibility.Visible:Visibility.Collapsed;
            view.Visibility=Get<DockPanel>("Scrub").Visibility=detail?Visibility.Collapsed:Visibility.Visible;
            if(Result!=null&&Result.ConflictScene!=null)Get<DockPanel>("Scrub").Visibility=Visibility.Collapsed;
            Button("Detail").Content=detail?"3D assembly":"Mount detail";
            Frame(Button("Detail"));Frame(Button("Tight"));Frame(Button("BaseFit"));
            if(failureView){
                Button("Detail").Content="Lost contact";
                if(detail){
                    Frame(Button("Original"));StyleButton(Button("Detail"),"#223B54","White");
                    caption.Text="Gold   supported      /      Red   unsupported      /      Blue   bed";
                    var failed=Result.FailedSeat;
                    DrawBearing(canvas,failed,failed.FootFaces.SelectMany(t=>t).ToArray());
                }
                return;
            }
            if(zone!=null){DrawZone(canvas);return;}
            Get<CheckBox>("ReturnStroke").Visibility=progress.IsEnabled&&!detail&&Result.HasPlay?Visibility.Visible:Visibility.Collapsed;
            Button("ShaftView").Visibility=progress.IsEnabled&&!detail&&Result.Indexed>=0?Visibility.Visible:Visibility.Collapsed;
            Button("ShaftView").Content=shafts?"Show assembly":"Show shafts";
            if(!progress.IsEnabled)return;
            if(tight)StyleButton(Button("Tight"),"#087F75","White");
            if(baseFit)StyleButton(Button("BaseFit"),"#087F75","White");
            var seat=baseFit?Result.BaseSeat:tight?Result.Tightest:proposed?Result.EndSeat:Result.StartSeat;
            var measurements=Label("Measurements");
            measurements.Visibility=Visibility.Visible;
            measurements.Text="Contact  "+Num(seat.Area)+" mm²     /     Edge margin  "+Num(seat.Margin)+
                " mm     /     Width  "+Num(tight?Result.TightestWidth:proposed?Result.WidthAfter:Result.WidthBefore)+" mm";
            measurements.Foreground=B(seat.Full&&seat.Margin+1e-7>=Result.RequiredMargin?"#00766D":"#AD502C");
            Label("Footnote").Text=detail?"Top view centered on the stop. The line marks the shortest distance to the support edge.":
                "Joint limit "+Mm(Result.Limit)+"   ·   Drag to inspect travel. Playback uses the simulated timing.";
            if(Result.HasLimits)Label("Footnote").Text=tight?
                "Limit position with the smallest stop margin. Playback uses the nominal drawing.":
                shafts&&!detail?ShaftNote():
                Result.RackCount>0?"Drag to inspect the rack drive. Apply and play runs all joints together.":
                Result.Bodies.Length>1?"Drag to inspect the main slider. Apply and play runs all joints together.":
                Result.CaseCount+" endpoint checks plus continuous bounds on placement, width and stroke. The base stays fixed.";
            if(shafts&&!detail&&proposed&&Result.Evidence.Items("shaft_fits").Length>0){
                var fits=Result.Evidence.Items("shaft_fits").Cast<Json>();
                measurements.Text=String.Join("     /     ",fits.Select(f=>f.Text("joint")+"   "+Num(f.Number("engagement_mm"))+
                    " mm engaged   ·   "+Num(f.Number("wall_lower_mm"))+" mm min. wall"));
            }
            if(!detail)return;
            if(baseFit){
                Label("Footnote").Text="Nominal bed footprint on the base. The range check includes every opening and outer edge.";
                caption.Text="Gold   "+Result.Support+" footprint      /      Blue   "+Result.Foundation+" surface";
                DrawBearing(canvas,seat,seat.SeatFaces.SelectMany(t=>t).ToArray());
                return;
            }
            caption.Text="Gold   "+Result.Stop+" footprint      /      Blue   "+Result.Support+" surface";
            var points=new[]{Result.StartSeat,Result.EndSeat,Result.Tightest??Result.EndSeat}.SelectMany(s=>s.FootFaces.SelectMany(t=>t).Concat(new[]{s.EdgePoint})).ToArray();
            DrawBearing(canvas,seat,points);
        }
        void DrawBearing(Canvas canvas,Bearing seat,Point[] points){
            if(canvas.ActualWidth<2||canvas.ActualHeight<2)return;
            double x0=points.Min(p=>p.X),x1=points.Max(p=>p.X),z0=points.Min(p=>p.Y),z1=points.Max(p=>p.Y);
            double w=canvas.ActualWidth,h=canvas.ActualHeight;
            double scale=.75*Math.Min(w/(x1-x0),h/(z1-z0));
            Func<Point,Point> screen=p=>new Point(w/2+(p.X-(x0+x1)/2)*scale,h/2+(p.Y-(z0+z1)/2)*scale);
            Func<List<Point[]>,string,Geometry> surface=(triangles,color)=>{
                var geometry=new StreamGeometry{FillRule=FillRule.Nonzero};
                using(var g=geometry.Open()){
                    foreach(var tri in triangles){
                        g.BeginFigure(screen(tri[0]),true,true);
                        g.LineTo(screen(tri[1]),true,false);g.LineTo(screen(tri[2]),true,false);
                    }
                }
                geometry.Freeze();canvas.Children.Add(new Path{Data=geometry,Fill=B(color)});
                return geometry;
            };
            var support=surface(seat.SeatFaces,"#537292");
            var foot=surface(seat.FootFaces,"#FFC957");
            if(!seat.Full){
                var lost=Geometry.Combine(foot,support,GeometryCombineMode.Exclude,null);
                canvas.Children.Add(new Path{Data=lost,Fill=B("#D84328")});
            }
            if(!seat.Full||seat.Margin<=0)return;
            var a=screen(seat.FootPoint);var b=screen(seat.EdgePoint);
            canvas.Children.Add(new Line{X1=a.X,Y1=a.Y,X2=b.X,Y2=b.Y,Stroke=Brushes.White,StrokeThickness=2});
            foreach(var p in new[]{a,b}){
                var dot=new Ellipse{Fill=B("#152F49"),Stroke=Brushes.White,StrokeThickness=2,Width=10,Height=10};
                Canvas.SetLeft(dot,p.X-5);Canvas.SetTop(dot,p.Y-5);canvas.Children.Add(dot);
            }
            var tag=new Border{Background=B("#14283C"),CornerRadius=new CornerRadius(5),
                Padding=new Thickness(9,5,9,5),Child=T(Num(seat.Margin)+" mm",14,"White",true)};
            tag.Measure(new Size(double.PositiveInfinity,double.PositiveInfinity));
            double x=(a.X+b.X)*.5,y=(a.Y+b.Y)*.5;
            Canvas.SetLeft(tag,Math.Max(0,Math.Min(w-tag.DesiredSize.Width,x<w/2?x-tag.DesiredSize.Width-12:x+12)));
            Canvas.SetTop(tag,Math.Max(0,Math.Min(h-tag.DesiredSize.Height,y-tag.DesiredSize.Height/2)));
            canvas.Children.Add(tag);
        }
    }
}
}
