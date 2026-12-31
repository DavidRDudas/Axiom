using System;
using System.Collections.Generic;
using System.Linq;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Media;
using System.Windows.Shapes;

namespace AxiomStudio {
partial class Studio {
    sealed partial class SketchEditor {
        Point center,start;
        double pixels=4;
        bool movingNode,drag;
        Point Screen(Point p){
            return new Point(sheet.ActualWidth/2+(p.X-center.X)*pixels,sheet.ActualHeight/2-(p.Y-center.Y)*pixels);
        }
        Point Plane(Point p){
            return new Point(center.X+(p.X-sheet.ActualWidth/2)/pixels,center.Y-(p.Y-sheet.ActualHeight/2)/pixels);
        }
        Point Snap(Point v){
            double q=new[]{1.0,5.0,.1,.001}[snap.SelectedIndex];
            return new Point(Math.Round(q*Math.Round(v.X/q),3),Math.Round(q*Math.Round(v.Y/q),3));
        }
        void SetupSheet(){
            sheet.Cursor=Cursors.Cross;
            sheet.Loaded+=(s,e)=>FitSheet();sheet.SizeChanged+=(s,e)=>Draw();
            sheet.MouseWheel+=(s,e)=>{
                Point p=e.GetPosition(sheet),before=Plane(p);
                pixels=Math.Min(10000,Math.Max(.005,pixels*Math.Pow(1.2,e.Delta/120.0)));
                center+=before-Plane(p);Draw();
            };
            sheet.MouseLeftButtonDown+=(s,e)=>{
                if(Begin(e.GetPosition(sheet)))sheet.CaptureMouse();
            };
            sheet.MouseMove+=(s,e)=>{
                var p=e.GetPosition(sheet);var v=Snap(Plane(p));
                cursor.Text=Data.F(v.X)+" , "+Data.F(v.Y)+" mm";
                if(sheet.IsMouseCaptured)Stroke(p);
            };
            sheet.MouseLeftButtonUp+=(s,e)=>{
                if(!sheet.IsMouseCaptured)return;
                Stroke(e.GetPosition(sheet));sheet.ReleaseMouseCapture();
            };
        }
        bool Begin(Point screen){
            start=Snap(Plane(screen));drag=false;movingNode=false;
            movingHandle=-1;
            if(Current.Polygon){
                int handle=0;
                foreach(var pos in HandlesFor(Current)){
                    if((Screen(pos)-screen).Length<9){movingHandle=handle;return true;}
                    handle++;
                }
                var nodes=Current.Nodes;
                for(int i=0;i<nodes.Count;i++){
                    if((Screen(nodes[i])-screen).Length<10){
                        movingNode=true;node=i;RebuildFields();return true;
                    }
                }
                if(Current.Relations.Count>0){status.Text="Remove geometric relations before inserting points.";return false;}
                if(nodes.Count>=SketchPlan.MaxNodes){status.Text="Limit of 64 points reached.";return false;}
                if(Current.Segment(nodes.Count-1)!=null){status.Text="Change the closing span to Line before adding a point.";return false;}
                node=nodes.Count;Current.AppendNode(start);
                movingNode=true;RebuildFields();return true;
            }
            Stroke(screen);return true;
        }
        void Stroke(Point screen){
            Point v=Snap(Plane(screen));
            if((v-start).Length*pixels>=2)drag=true;
            var f=Current;
            rebuilding=true;
            if(movingHandle>=0){if(drag)MoveHandle(v);}
            else if(movingNode){
                if(drag){inputs["U"].Text=Data.F(v.X);inputs["V"].Text=Data.F(v.Y);}
            }else{
                Point c=start;
                if(drag&&f.Round)inputs["Diameter"].Text=Data.F(Math.Round(2*(v-start).Length,3));
                if(drag&&!f.Round){
                    c=start+(v-start)*.5;
                    inputs["Width"].Text=Data.F(Math.Abs(v.X-start.X));
                    inputs["Length"].Text=Data.F(Math.Abs(v.Y-start.Y));
                }
                inputs["Center U"].Text=Data.F(Math.Round(c.X,3));inputs["Center V"].Text=Data.F(Math.Round(c.Y,3));
            }
            rebuilding=false;Refresh();
        }
        static bool Drawable(SketchFeature f){
            return Math.Abs(f.X)<=10000&&Math.Abs(f.Y)<=10000&&f.W>=0&&f.W<=10000&&f.H>=0&&f.H<=10000&&
                f.Nodes.All(p=>Math.Abs(p.X)<=10000&&Math.Abs(p.Y)<=10000);
        }
        IEnumerable<SketchFeature> VisibleProfiles(){
            var f=Current;
            if(index>0)yield return Model.Support(f);
            if(f.Plane!=null){
                foreach(var loop in f.Plane.Loops.Skip(1))yield return new SketchFeature{Shape="Polygon",Nodes=loop};
                yield return f;yield break;
            }
            foreach(var p in Model.Items.Skip(1)){
                if(p==f||p.Picked||p.Face!=f.Face)continue;
                if(index==0||p.Parent==f.Parent)yield return p;
            }
            if(index>0)yield return f;
        }
        void FitSheet(){FrameSheet(false);}
        void FrameSheet(bool profileOnly){
            var bounds=Rect.Empty;
            var visible=VisibleProfiles().Concat(index==0?new[]{Current}:new SketchFeature[0]);
            foreach(var f in visible.Where(f=>Drawable(f)&&(!profileOnly||f==Current)))
            {
                try{foreach(var p in f.Curved?f.CurvePoints():f.Corners())bounds.Union(p);}
                catch(ArgumentException){foreach(var p in f.Corners())bounds.Union(p);}
                if(f==Current)foreach(var h in HandlesFor(f))bounds.Union(h);
            }
            if(bounds.IsEmpty)bounds=new Rect(-48,-28,96,56);
            center=new Point(bounds.Left+bounds.Width/2,bounds.Top+bounds.Height/2);
            pixels=Math.Max(.005,Math.Min(sheet.ActualWidth/Math.Max(10,bounds.Width),sheet.ActualHeight/Math.Max(10,bounds.Height))*.70);
            Draw();
        }
        void LineAt(Point a,Point b,string color){
            sheet.Children.Add(new Line{X1=a.X,Y1=a.Y,X2=b.X,Y2=b.Y,Stroke=B(color),StrokeThickness=1});
        }
        void Mark(FrameworkElement item,double x,double y){
            item.IsHitTestVisible=false;
            Canvas.SetLeft(item,x);Canvas.SetTop(item,y);sheet.Children.Add(item);
        }
        void Contour(SketchFeature f,bool selected,bool ghost){
            if(!Drawable(f))return;
            var pt=Screen(f.Center);
            var color=ghost?"#FFCE81":selected?"#76FFDF":"#99B8CD";
            Shape path;
            IEnumerable<Point> outline;
            try{outline=f.Outline();}catch(ArgumentException){outline=f.Corners();color="#FF906F";}
            path=new Polygon{Points=new PointCollection(outline.Select(Screen))};
            Mark(path,0,0);
            path.Stroke=B(color);path.StrokeThickness=selected?2:1.5;
            if(ghost)path.StrokeDashArray=new DoubleCollection{5,4};
            else path.Fill=B(f==Model.Stock||f.Add||f.Depth==0&&!Model.Items.Contains(f)?"#3040CDAC":f.Depth==0?"#14283A":"#985D513F");
            if(f.Lip>0&&f.Lip<=10000&&!ghost){
                try{
                    bool flared=f!=Model.Stock&&!f.Add;
                    var lip=new Polygon{Points=new PointCollection(f.Outline(flared?-f.Lip:f.Lip).Select(Screen)),
                        Stroke=B("#FFCA73"),StrokeThickness=1.5,StrokeDashArray=new DoubleCollection{3,2}};
                    Mark(lip,0,0);
                }catch(ArgumentException){/* The dimensions panel reports the invalid inset. */}
            }
            if(!selected)return;
            if(f.Polygon){
                DrawHandlesFor(f);
                foreach(var r in f.Relations){
                    if(r.EndA>=0)LineAt(Screen(f.Nodes[r.A]),Screen(f.Nodes[r.EndA]),"#7D92AF");
                    if(r.EndB>=0)LineAt(Screen(f.Nodes[r.B]),Screen(f.Nodes[r.EndB]),"#7D92AF");
                    if(r.Kind==RelationKind.Tangent){
                        var p=Screen(f.Nodes[r.A]);double radius=pixels*r.Value;
                        Mark(new Ellipse{Width=radius*2,Height=radius*2,Stroke=B("#FFCA73"),StrokeDashArray=new DoubleCollection{3,4}},p.X-radius,p.Y-radius);
                    }
                }
                foreach(var r in f.Relations.Where(r=>r.Kind==RelationKind.Distance&&r.B>=0)){
                    var a=Screen(f.Nodes[r.A]);var b=Screen(f.Nodes[r.B]);var mid=a+(b-a)/2;
                    var value=T(" "+Data.F(r.Value)+" mm ",12,"#AAFFED",true);
                    value.Background=B("#14283A");Mark(value,mid.X-22,mid.Y+6);
                }
                for(int i=0;i<f.Nodes.Count;i++){
                    var p=Screen(f.Nodes[i]);
                    Mark(new Ellipse{Width=10,Height=10,Fill=B(i==node?"#FFCA73":"#76FFDF")},p.X-5,p.Y-5);
                    bool locked=f.Pins.Length>i&&f.Pins[i]=='L';
                    Mark(T((i+1)+(locked?" fixed":""),11,"#D2F5F4"),p.X+8,p.Y+(f.Curved?-20:6));
                    if(f.Edges.Length>i&&f.Edges[i]!='-'){
                        var q=Screen(f.Nodes[(i+1)%f.Nodes.Count]);
                        Mark(T(f.Edges[i].ToString(),12,"#FFCE81",true),(p.X+q.X)/2+6,(p.Y+q.Y)/2-19);
                    }
                }
            }else{
                LineAt(new Point(pt.X-6,pt.Y),new Point(pt.X+6,pt.Y),color);
                LineAt(new Point(pt.X,pt.Y-6),new Point(pt.X,pt.Y+6),color);
                var caption=T((f.Round?"Ø ":"")+Data.F(f.W)+(f.Round?"":" × "+Data.F(f.H))+" mm",13,"#AAFFED",true);
                caption.Measure(new Size(double.PositiveInfinity,double.PositiveInfinity));
                Mark(caption,pt.X-caption.DesiredSize.Width/2,pt.Y-f.HalfV*pixels-25);
            }
        }
        void Draw(){
            sheet.Children.Clear();
            double w=sheet.ActualWidth,h=sheet.ActualHeight;
            if(w<1||h<1)return;
            double unit=Math.Pow(10,Math.Floor(Math.Log10(60/pixels)));
            if(unit*pixels<15)unit*=5;else if(unit*pixels<30)unit*=2;
            double step=unit*pixels;
            var zero=Screen(new Point());
            for(double x=zero.X%step;x<w;x+=step)LineAt(new Point(x,0),new Point(x,h),"#233C50");
            for(double y=zero.Y%step;y<h;y+=step)LineAt(new Point(0,y),new Point(w,y),"#233C50");
            LineAt(new Point(zero.X,0),new Point(zero.X,h),"#467888");
            LineAt(new Point(0,zero.Y),new Point(w,zero.Y),"#467888");
            if(index==0)Contour(Current,true,false);
            foreach(var f in VisibleProfiles())Contour(f,f==Current,false);
            if(repair!=null)Contour(repair,false,true);
            var axes=new[]{"X     V = −Z","X     V = −Z","X     V = Y","−X     V = Y","−Z     V = Y","Z     V = Y"};
            Mark(T(Current.Plane!=null?"FACE VIEW    /    U →    V ↑    ·    origin at face bounds center":Current.Face.ToString().ToUpperInvariant()+" VIEW    /    U = "+axes[(int)Current.Face],11,"#9BBACD",true),16,14);
            Mark(T("Grid   "+Data.F(unit)+" mm",12,"#B9D1DE"),16,h-32);
        }
    }
}
}
