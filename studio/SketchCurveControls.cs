using System;
using System.Collections.Generic;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Shapes;

namespace AxiomStudio {
partial class Studio {
    sealed partial class SketchEditor {
        int movingHandle=-1;
        void CurveControls(SketchFeature f){
            if(f.Nodes.Count<2)return;
            var span=f.Segment(node);
            fields.Children.Add(Caption("OUTGOING SEGMENT"));
            var select=Choice(fields,"Segment",new[]{"Line","Arc","Cubic spline"},span==null?0:(int)span.Kind,k=>{
                var d=f.Nodes[(node+1)%f.Nodes.Count]-f.Nodes[node];
                if(k==0)f.Curves.Remove(node);
                else if(d.Length<.01){RebuildFields();status.Text="Separate the endpoints first.";return;}
                else if(k==1)f.Curves[node]=new CurveSpan(-Math.Round(d.Length*.2,3));
                else {
                    var offset=CurveSpan.Left(d)*(-d.Length*.2);
                    f.Curves[node]=new CurveSpan(d/3+offset,-d/3+offset);
                }
                RebuildFields();
            });
            select.IsEnabled=f.Corner==EdgeFinish.Sharp;
            if(!select.IsEnabled)select.ToolTip="Set Corners to Sharp to draw a curved span.";
            if(span==null)return;
            instructions.Text="Drag the gold handle to reshape this span. Pick a numbered knot to edit its outgoing segment.";
            if(span.Kind==SegmentKind.Arc){
                Field("Arc rise",span.Rise);
                fields.Children.Add(T("Signed distance from the chord midpoint. Positive bends to the left.",12,"#526478"));return;
            }
            Field("Start ΔU",span.Out.X);Field("Start ΔV",span.Out.Y);
            Field("End ΔU",span.In.X);Field("End ΔV",span.In.Y);
            var prev=f.Segment((node+f.Nodes.Count-1)%f.Nodes.Count);
            if(prev!=null&&prev.Kind==SegmentKind.Spline){
                var smooth=Btn("Match previous tangent",()=>{f.Smooth(node);RebuildFields();});
                Frame(smooth);fields.Children.Add(smooth);
            }
        }
        void ReadSpan(SketchFeature f){
            var s=f.Segment(node);if(s==null)return;
            if(s.Kind==SegmentKind.Arc)f.Curves[node]=new CurveSpan(Read("Arc rise"));
            else f.Curves[node]=new CurveSpan(new Vector(Read("Start ΔU"),Read("Start ΔV")),new Vector(Read("End ΔU"),Read("End ΔV")));
        }
        IEnumerable<Point> HandlesFor(SketchFeature f){
            var span=f.Segment(node);
            if(span==null||node>=f.Nodes.Count||f.Nodes.Count<2)yield break;
            Point a=f.Nodes[node],b=f.Nodes[(node+1)%f.Nodes.Count];
            if((a-b).Length<.01)yield break;
            yield return span.Handle(a,b,0);
            if(span.Kind==SegmentKind.Spline)yield return span.Handle(a,b,1);
        }
        void DrawHandlesFor(SketchFeature f){
            int k=0;
            foreach(var pos in HandlesFor(f)){
                var span=f.Segment(node);
                var anchor=f.Nodes[(node+k)%f.Nodes.Count];
                if(span.Kind==SegmentKind.Arc){
                    var other=f.Nodes[(node+1)%f.Nodes.Count];
                    LineAt(Screen(anchor),Screen(other),"#587A90");anchor+=(other-anchor)*.5;
                }
                var p=Screen(pos);
                LineAt(Screen(anchor),p,"#FFC15D");
                Mark(new Rectangle{Width=11,Height=11,Fill=B("#FFCA73"),Stroke=B("#152C40"),RadiusX=2,RadiusY=2},p.X-5.5,p.Y-5.5);
                k++;
            }
        }
        void MoveHandle(Point p){
            var f=Current;var span=f.Segment(node);
            Point a=f.Nodes[node],b=f.Nodes[(node+1)%f.Nodes.Count];
            if(span.Kind==SegmentKind.Arc){
                inputs["Arc rise"].Text=Data.F(Math.Round(Vector.Multiply(p-(a+(b-a)*.5),CurveSpan.Left(b-a)),3));
            }else{
                var key=movingHandle==0?"Start":"End";
                Vector d=p-(movingHandle==0?a:b);
                inputs[key+" ΔU"].Text=Data.F(Math.Round(d.X,3));inputs[key+" ΔV"].Text=Data.F(Math.Round(d.Y,3));
            }
        }
    }
}
}
