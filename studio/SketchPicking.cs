using System;
using System.Linq;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Media;
using System.Windows.Media.Media3D;
using System.Windows.Shapes;

namespace AxiomStudio {
partial class Studio {
    Blend3 chosenEdge;
    bool CanPick(){
        return surface!=null&&surface.Patch!=null&&plan==null&&scene.Parts.Count==1&&
            ClosedPart(surface.Owner,surface.Owner.Stats.Text("genus"));
    }
    void DrawEdge(){
        var layer=N<Canvas>("EdgeOverlay");layer.Children.Clear();
        if(chosenEdge==null||surface==null||mode!="Model")return;
        var e=chosenEdge;
        var path=new Polyline{Stroke=B("#75FFEF"),StrokeThickness=4,StrokeStartLineCap=PenLineCap.Round,StrokeEndLineCap=PenLineCap.Round};
        int n=Math.Max(1,e.Count);
        for(int i=0;i<=n;i++){
            double a=i*(Math.PI*2/n);
            var p=e.Count==0?(i==0?e.A:e.B):e.A+(e.B-e.A)*Math.Cos(a)+Vector3D.CrossProduct(e.N,e.B-e.A)*Math.Sin(a);
            path.Points.Add(Project((Point3D)(p*.001),Stage.ActualWidth,Stage.ActualHeight));
        }
        layer.Children.Add(path);
    }
    void DrawCrease(CreasePath path){
        var layer=N<Canvas>("EdgeOverlay");layer.Children.Clear();
        var curve=new Polyline{Stroke=B("#75FFEF"),StrokeThickness=4,StrokeLineJoin=PenLineJoin.Round};
        foreach(var node in path.Nodes)curve.Points.Add(Project((Point3D)(node*.001),Stage.ActualWidth,Stage.ActualHeight));
        layer.Children.Add(curve);
        var markers=new[]{path.Nodes[0],path.Middle(),path.Nodes.Last()};
        for(int i=0;i<(path.Closed?2:3);i++){
            var p=Project((Point3D)(markers[i]*.001),Stage.ActualWidth,Stage.ActualHeight);
            var label=T(path.Closed&&i==0?" Seam ":new[]{" Start "," Mid "," End "}[i],12,"#FFDD85",true);
            label.Background=B("#122537");Canvas.SetLeft(label,p.X-15);Canvas.SetTop(label,p.Y-19);layer.Children.Add(label);
        }
    }
    // Only for the dashed overlay. The kernel follows the shared seam and
    // checks the complete footprint on the actual terminating patch.
    static double[] StopPreview(Plane3 cap,Part part){
        var heights=Enumerable.Repeat(cap.Span,cap.Loops[0].Count).ToArray();
        var pts=part.Mesh.Positions;
        for(int i=0;i<pts.Count;i+=3){
            if(Math.Abs(Vector3D.DotProduct(pts[i+1]-pts[i],cap.N))>1e-8||
               Math.Abs(Vector3D.DotProduct(pts[i+2]-pts[i],cap.N))>1e-8)continue;
            for(int k=0;k<3;k++){
                var p=(Vector3D)pts[i+k]*1000;
                double depth=Vector3D.DotProduct(cap.O-p,cap.N);
                if(depth<1e-5)continue;
                var uv=cap.Local(p);
                for(int j=0;j<heights.Length;j++)if(depth<heights[j]&&(uv-cap.Loops[0][j]).Length<1e-5)heights[j]=depth;
            }
        }
        return heights;
    }
    void DrawRun(EdgeRun run,bool variable,double[] stops){
        DrawEdge();
        if(chosenEdge==null&&run==null)return;
        var layer=N<Canvas>("EdgeOverlay");
        if(run!=null){
            var path=new Polyline{Stroke=B("#75FFEF"),StrokeThickness=4,StrokeLineJoin=PenLineJoin.Round};
            for(int i=0;i<=run.Count;i++){
                var p=run.Cap.World(run.Loop[i%run.Loop.Count]);
                path.Points.Add(Project((Point3D)(p*.001),Stage.ActualWidth,Stage.ActualHeight));
            }
            layer.Children.Add(path);
            if(run.Junction>0&&stops!=null)for(int i=run.Closed?0:1;i<run.Count;i++){
                var p=run.Cap.World(run.Loop[i]);
                var a=Project((Point3D)(p*.001),Stage.ActualWidth,Stage.ActualHeight);
                var b=Project((Point3D)((p-run.Cap.N*stops[i])*.001),Stage.ActualWidth,Stage.ActualHeight);
                layer.Children.Add(new Line{X1=a.X,Y1=a.Y,X2=b.X,Y2=b.Y,Stroke=B("#FFCA67"),StrokeThickness=3,StrokeDashArray=new DoubleCollection{3,2}});
            }
        }
        if(variable){
            bool closed=run!=null&&run.Closed;
            for(int i=0;i<(closed?2:3);i++){
                Vector3D v=run!=null?run.Station(.5*i):chosenEdge.A+(chosenEdge.B-chosenEdge.A)*(.5*i);
                var p=Project((Point3D)(v*.001),Stage.ActualWidth,Stage.ActualHeight);
                var label=T(closed&&i==0?" Start / End ":new[]{" Start "," Mid "," End "}[i],12,"#FFDD85",true);
                label.Background=B("#122537");Canvas.SetLeft(label,p.X-15);Canvas.SetTop(label,p.Y-19);layer.Children.Add(label);
            }
        }
    }
    void EdgeOptions(){
        var choices=surface.Patch.Edges;
        if(choices.Count==0)return;
        if(!choices.Contains(chosenEdge))chosenEdge=choices[0];
        var combo=Options(Fields,"Edge",choices.Select((e,i)=>(i+1)+"   "+e.Label).ToArray(),choices.IndexOf(chosenEdge));
        combo.FontSize=12;
        System.Windows.Automation.AutomationProperties.SetName(combo,"Edge");
        combo.ToolTip="Click near a boundary or choose an edge. The cyan line shows the target.";
        combo.SelectionChanged+=(s,e)=>{
            if(combo.SelectedIndex>=0){chosenEdge=choices[combo.SelectedIndex];DrawEdge();}
        };
        DrawEdge();
    }
    void FaceActions(){
        int index=sketch==null?1:sketch.Items.Count;
        ActionButton("Extrude on face",()=>EditSketch(index,true),"layers");
        ActionButton("Sketch cut on face",()=>EditSketch(index),"combine",false);
        if(chosenEdge!=null)ActionButton("Fillet or chamfer edge",()=>EditBlend(index),"layers",false);
    }
    void EditFeature(int index){
        if(sketch.Items[index].Blend!=null)EditBlend(index);
        else if(index==0&&sketch.Seed!=null)Message("The original solid is preserved in Source. Undo its face features to return to it.");
        else EditSketch(index);
    }
    static SketchFeature EdgeFeature(Blend3 edge,EdgeFinish style,double size){
        return new SketchFeature{Shape="Blend",Add=edge.Inside,Blend=edge,Corner=style,CornerSize=size};
    }
    async void EditBlend(int index){
        if(busy||!LeaveFields())return;
        Stop();
        SketchPlan m;
        try{m=sketch==null?SketchPlan.FromSource(source,surface.Owner):sketch.Copy();}
        catch(ArgumentException ex){Error(ex.Message);return;}
        if(index>SketchPlan.MaxCuts){Error("This sketch supports up to 32 features after the base.");return;}
        bool editing=index<m.Items.Count;
        if(!editing)m.Items.Add(EdgeFeature(chosenEdge,EdgeFinish.Fillet,1));
        var f=m.Items[index];
        var panel=new StackPanel{Margin=new Thickness(22)};
        var dialog=new Window{Title="Edge finish",Owner=window,Resources=window.Resources,Content=panel,Width=425,ResizeMode=ResizeMode.NoResize,
            SizeToContent=SizeToContent.Height,WindowStartupLocation=WindowStartupLocation.CenterOwner,Background=Brushes.White,
            FontFamily=new FontFamily("Segoe UI"),FontSize=13};
        panel.Children.Add(T(f.Blend.Label,17,"#183146",true));
        panel.Children.Add(T(f.Blend.Inside?"Add material along the inside corner.":"Set the size and extent of the highlighted finish.",13,"#526478"));
        var style=Options(panel,"Finish",new[]{"Fillet","Chamfer"},(int)f.Corner-1);
        var amount=InputField(panel,"Size",Data.F(f.CornerSize),"mm");
        System.Windows.Automation.AutomationProperties.SetName(style,"Edge finish");
        System.Windows.Automation.AutomationProperties.SetName(amount,"Finish size");
        var cap=editing?(f.Chain==null?null:f.Chain.Cap):EdgeRun.Ordered(surface.Patch,f.Blend);
        if(cap!=null&&(f.Blend.Inside||Math.Abs(f.Blend.Turn-Math.PI/2)>1e-6))cap=null;
        var settings=new StackPanel();panel.Children.Add(settings);
        var trace=editing?f.Path3:CreasePath.Trace(surface.Owner,f.Blend);
        var stops=editing||cap==null?null:StopPreview(cap,surface.Owner);
        var scopes=new System.Collections.Generic.List<string>{"Single edge"};
        if(cap!=null)for(int i=2;i<=cap.Loops[0].Count;i++)scopes.Add(i==cap.Loops[0].Count?"Entire rim  ·  "+i+" edges":"Next "+i+" edges");
        if(trace!=null)scopes.Add("Follow curve");
        var scope=Options(settings,"Apply to",scopes.ToArray(),f.Path3!=null?scopes.Count-1:f.Chain==null?0:f.Chain.Count-1);
        scope.IsEnabled=scopes.Count>1;
        scope.ToolTip="Follow curve appears on a continuous sharp crease. Choose a segment away from a branch.";
        var variation=Options(settings,"Radius",new[]{"Constant","Variable"},f.Variable?1:0);
        var mid=InputField(settings,"Midpoint radius",Data.F(f.Variable?f.MiddleRadius:f.CornerSize),"mm");
        var end=InputField(settings,"End radius",Data.F(f.Variable?f.EndRadius:f.CornerSize),"mm");
        var junction=InputField(settings,"Junction radius",Data.F(f.Chain==null?0:f.Chain.Junction),"mm");
        var foot=InputField(settings,"Foot radius",f.FootRadius>0?Data.F(f.FootRadius):"","mm");
        foot.ToolTip="Radius where each upright reaches a shelf, side opening or the opposite face. Leave blank to keep the junction radius.";
        System.Windows.Automation.AutomationProperties.SetName(foot,"Foot radius");
        foreach(var c in new Control[]{scope,variation,mid,end,junction}){
            string role=c==scope?"Apply to":c==variation?"Radius mode":c==mid?"Midpoint radius":c==end?"End radius":"Junction radius";
            System.Windows.Automation.AutomationProperties.SetName(c,role);
        }
        var hint=T("",13,"#087564");hint.TextWrapping=TextWrapping.Wrap;hint.Margin=new Thickness(0,10,0,16);panel.Children.Add(hint);
        var row=new DockPanel();panel.Children.Add(row);
        if(editing){
            var remove=Btn("Remove",()=>{m.Items.RemoveAt(index);dialog.DialogResult=true;});
            StyleButton(remove,"#FFF0EE","#AD3532");row.Children.Add(remove);
        }
        var cancel=Btn("Cancel",()=>dialog.DialogResult=false);cancel.IsCancel=true;Frame(cancel);
        cancel.Margin=new Thickness(5,0,5,0);row.Children.Add(cancel);
        var apply=Btn("Apply finish",()=>dialog.DialogResult=true,"check");Accent(apply);apply.IsDefault=true;row.Children.Add(apply);
        Action update=()=>{
            try{
                bool follow=trace!=null&&scope.SelectedIndex==scopes.Count-1;
                int count=follow?1:scope.SelectedIndex+1;
                bool round=style.SelectedIndex==0;
                if(follow&&!round)throw new ArgumentException("Choose Fillet to follow a curve.");
                f.Path3=follow?trace:null;
                variation.IsEnabled=round&&(f.Blend.Count==0||follow);
                bool variable=variation.SelectedIndex==1&&variation.IsEnabled;
                bool closed=follow?trace.Closed:cap!=null&&count==cap.Loops[0].Count;
                end.IsEnabled=!closed;
                if(closed&&variable&&end.Text!=amount.Text)end.Text=amount.Text;
                ((UIElement)mid.Parent).Visibility=((UIElement)end.Parent).Visibility=variable?Visibility.Visible:Visibility.Collapsed;
                ((UIElement)junction.Parent).Visibility=round&&count>1?Visibility.Visible:Visibility.Collapsed;
                f.Corner=(EdgeFinish)(style.SelectedIndex+1);f.CornerSize=Data.Parse(amount.Text);
                f.MiddleRadius=variable?Data.Parse(mid.Text):0;f.EndRadius=variable?Data.Parse(end.Text):0;
                if(variable&&(f.MiddleRadius<=0||f.EndRadius<=0))throw new ArgumentException("Enter positive radii at each station.");
                f.Chain=count<2?null:new EdgeRun(cap,count,round?Data.Parse(junction.Text):0);
                bool branches=round&&count>1&&f.Chain.Junction>0;
                ((UIElement)foot.Parent).Visibility=branches?Visibility.Visible:Visibility.Collapsed;
                f.FootRadius=branches&&!String.IsNullOrWhiteSpace(foot.Text)?Data.Parse(foot.Text):0;
                if(branches&&!String.IsNullOrWhiteSpace(foot.Text)&&f.FootRadius<=0)
                    throw new ArgumentException("Enter a positive foot radius or leave it blank.");
                if(follow)DrawCrease(trace);
                else if(!editing||f.Chain!=null)DrawRun(f.Chain,variable,stops);
                else DrawEdge();
                f.CheckFinish();
                hint.Text=(style.SelectedIndex==0?"Radius":"Chamfer")+"   ·   "+Data.F(Math.Round(f.Blend.Run(f.Corner,f.CornerSize),4))+
                    " mm setback on each face.";
                if(variable)hint.Text="Size is the start radius. "+String.Format("Start ({0:0.###}, {1:0.###}, {2:0.###})  →  End ({3:0.###}, {4:0.###}, {5:0.###}) mm",f.Blend.A.X,f.Blend.A.Y,f.Blend.A.Z,f.Blend.B.X,f.Blend.B.Y,f.Blend.B.Z);
                if(count>1){
                    string law=variable?(closed?"Start and end share Size. ":"Size starts the run. ")+"Midpoint is halfway by edge count. ":"";
                    string turn=branches?"Branches stop at a shelf, an opening or the base. A blank foot keeps the junction radius.":"Set a junction radius to round the uprights, or use 0 for miters.";
                    hint.Text=round?law+turn+(branches&&f.Chain.Reflex?" Inside turns add material.":""):"Chamfer the highlighted edges together.";
                }
                if(follow)hint.Text=(trace.Closed?"Closed curve. Start and end share Size. ":"Open curve. Size sets the radius at Start. ")+
                    (trace.Nodes.Count-1)+" segments. The midpoint is halfway along the curve.";
                hint.Foreground=B("#087564");apply.IsEnabled=true;
            }catch(ArgumentException ex){hint.Text=ex.Message;hint.Foreground=B("#AD3532");apply.IsEnabled=false;}
        };
        style.SelectionChanged+=(s,e)=>update();amount.TextChanged+=(s,e)=>update();
        scope.SelectionChanged+=(s,e)=>update();variation.SelectionChanged+=(s,e)=>update();
        foot.TextChanged+=(s,e)=>update();
        mid.TextChanged+=(s,e)=>update();end.TextChanged+=(s,e)=>update();junction.TextChanged+=(s,e)=>update();update();
        bool accepted=dialog.ShowDialog()==true;
        DrawEdge();
        if(!accepted)return;
        if(m.Items.Count==1&&m.Seed!=null)await Change(m.Seed,null,"Restored source",m.SeedName);
        else await ApplySketch(m);
    }

    // Rebuild a changed support before using its saved frame. Reattach
    // only when the original feature supplies an unambiguous reference.
    void VerifyAttachments(SketchPlan m){
        for(int i=1;i<m.Items.Count;i++){
            var f=m.Items[i];if(!f.Picked)continue;
            string prefix=m.PrefixSource(i);
            var old=sketch!=null&&i<sketch.Items.Count?sketch.Items[i]:null;
            bool carried=old!=null&&old.Plane==f.Plane&&old.Blend==f.Blend;
            bool changed=carried&&prefix!=sketch.PrefixSource(i);
            if(carried&&!changed&&(f.Blend==null||old.Corner==f.Corner&&old.CornerSize==f.CornerSize&&old.Chain==f.Chain&&old.Path3==f.Path3&&old.MiddleRadius==f.MiddleRadius&&old.EndRadius==f.EndRadius&&old.FootRadius==f.FootRadius))continue;
            var before=prefix==source?scene:engine.Evaluate(prefix);
            if(before.Parts.Count!=1||!MatchAttachment(before.Parts[0],m,i,changed))
                throw new InvalidOperationException("Feature "+(i+1)+" lost its selected face or edge. Undo the earlier change or reselect the feature.");
            SketchFeature repair;
            var issue=m.Check(out repair);
            if(issue!=null)throw new InvalidOperationException(issue);
        }
    }
    static int FaceAt(Part part,Vector3D normal,Vector3D location){
        var p=part.Mesh.Positions;
        for(int i=0;i<p.Count;i+=3){
            var a=(Vector3D)p[i]*1000;
            if(Math.Abs(Vector3D.DotProduct(location-a,normal))>1e-5)continue;
            var n=Vector3D.CrossProduct(p[i+1]-p[i],p[i+2]-p[i]);n.Normalize();
            if((n-normal).Length>1e-7)continue;
            int j=0;
            for(;j<3;j++){
                var q=p[i+j];var d=p[i+(j+1)%3]-q;
                if(Vector3D.DotProduct(n,Vector3D.CrossProduct(d,location-(Vector3D)q*1000))< -1e-6*d.Length)break;
            }
            if(j==3)return i;
        }
        return -1;
    }
    static void Wall(SketchFeature stock,int k,out Vector3D mid,out Vector3D n){
        var a=stock.Nodes[k];var b=stock.Nodes[(k+1)%stock.Nodes.Count];var d=b-a;
        mid=new Vector3D((a.X+b.X)/2,stock.Depth/2,-(a.Y+b.Y)/2);
        n=new Vector3D(d.Y,0,d.X)*Math.Sign(Plane3.Area(stock.Nodes));n.Normalize();
    }
    void LocateParent(SketchPlan m,int index,Plane3 face,ref Vector3D anchor,ref Vector3D normal){
        var old=sketch.Stock;var next=m.Stock;
        if(old.Polygon&&next.Polygon&&old.Nodes.Count==next.Nodes.Count&&!old.Dressed&&!next.Dressed&&!old.Curved&&!next.Curved){
            for(int k=0;k<old.Nodes.Count;k++){
                Vector3D mid,n;Wall(old,k,out mid,out n);
                if((mid-face.O).Length<1e-5&&(n-normal).Length<1e-6&&face.Loops.Count==1){
                    Wall(next,k,out anchor,out normal);return;
                }
            }
        }
        for(int j=index-1;j>0;j--){
            var a=sketch.Items[j];var b=m.Items[j];
            if(!a.Add||!b.Add||a.Plane==null||b.Plane==null||a.Polygon||b.Polygon)continue;
            var end=a.Plane.World(a.Center)+a.Depth*a.Plane.N;
            if((end-face.O).Length<1e-5&&(normal-a.Plane.N).Length<1e-6&&face.Loops.Count==1){
                normal=b.Plane.N;anchor=b.Plane.World(b.Center)+b.Depth*normal;return;
            }
        }
    }
    static bool MapStockCorner(SketchFeature old,SketchFeature next,Vector3D v,out Vector3D mapped){
        mapped=v;
        if(old.Shape!="Rectangle"||next.Shape!="Rectangle"||old.Dressed||next.Dressed)return false;
        double x=v.X-old.X,z=v.Z+old.Y;
        if(Math.Abs(Math.Abs(x)-old.W/2)>1e-5||Math.Abs(Math.Abs(z)-old.H/2)>1e-5||
            Math.Min(Math.Abs(v.Y),Math.Abs(v.Y-old.Depth))>1e-5)return false;
        mapped=new Vector3D(next.X+Math.Sign(x)*next.W/2,v.Y>old.Depth*.5?next.Depth:0,-next.Y+Math.Sign(z)*next.H/2);
        return true;
    }
    bool MatchAttachment(Part part,SketchPlan m,int index,bool changed){
        var f=m.Items[index];var edge=f.Blend;var face=f.Plane;
        if(edge==null){
            var normal=face.N;var anchor=face.World(face.Loops[0][0]);
            if(changed)LocateParent(m,index,face,ref anchor,ref normal);
            int id=FaceAt(part,normal,anchor);
            if(id<0)return false;
            var picked=SurfacePick.Create(part,id,part.Mesh.Positions[id],false).Patch;
            if(picked==null)return false;
            if(changed)f.Plane=picked.Plane;
            return picked.Plane.Fits(f,m.Margin);
        }
        Vector3D shift=new Vector3D();
        if(changed&&sketch.Seed==null&&Math.Abs(edge.A.Y-sketch.Stock.Depth)<1e-6&&
            Math.Abs(edge.B.Y-sketch.Stock.Depth)<1e-6)shift.Y=m.Stock.Depth-sketch.Stock.Depth;
        var a=edge.A+shift;var b=edge.B+shift;
        Vector3D mappedA,mappedB;
        if(changed&&edge.Count==0&&MapStockCorner(sketch.Stock,m.Stock,edge.A,out mappedA)&&
            MapStockCorner(sketch.Stock,m.Stock,edge.B,out mappedB)){a=mappedA;b=mappedB;}
        var target=edge.Count>0?b:(a+b)*.5;
        int vertex=FaceAt(part,edge.N,target);
        if(vertex<0)return false;
        var patch=SurfacePick.Create(part,vertex,part.Mesh.Positions[vertex],false).Patch;
        if(patch==null)return false;
        var hit=patch.Edges.FirstOrDefault(e=>e.Count==edge.Count&&(e.A-a).Length<1e-5&&
            (e.M-edge.M).Length<1e-6&&(e.B-b).Length<1e-5);
        if(hit==null)return false;
        if(changed)f.Blend=hit;
        if(f.Path3!=null){
            var path=CreasePath.Trace(part,hit);
            if(path==null||path.Closed!=f.Path3.Closed||path.Nodes.Count!=f.Path3.Nodes.Count)return false;
            if(!changed&&path.Nodes.Where((p,k)=>(p-f.Path3.Nodes[k]).Length>1e-5).Any())return false;
            f.Path3=path;return true;
        }
        if(f.Chain!=null){
            var ordered=EdgeRun.Ordered(patch,hit);
            if(ordered==null)return false;
            var chain=new EdgeRun(ordered,f.Chain.Count,f.Chain.Junction);
            if(ordered.Loops[0].Count!=f.Chain.Loop.Count)return false;
            f.Chain=chain;
            f.CheckFinish();
            // Native reconstruction verifies every wall and triangulates
            // against the current openings, including the opposite face.
            if(!f.Coupled)chain.CheckSupport(part,patch,f.CornerSize);
            return true;
        }
        if(hit.Count>0)return hit.Inside==edge.Inside;
        // Check the two tangency lines against the original supporting faces.
        var n=hit.N;var q=hit.M;
        double cos=Vector3D.DotProduct(n,q),sign=hit.Inside?-1:1;
        foreach(double t in f.Variable?new[]{.125,.25,.375,.5,.625,.75,.875}:new[]{.5,.25,.75}){
            double run=hit.Run(f.Corner,f.RadiusAt(t))*sign/Math.Sin(hit.Turn);
            var x=hit.A+(hit.B-hit.A)*t;
            bool fits=FaceAt(part,n,x+(cos*n-q)*run)>=0&&FaceAt(part,q,x+(cos*q-n)*run)>=0;
            if(fits&&!f.Variable)return true;
            if(!fits&&f.Variable)throw new ArgumentException("The varying radius reaches beyond an adjoining face.");
        }
        if(f.Variable)return true;
        throw new ArgumentException("The setback extends past an adjoining face. Reduce the edge finish.");
    }
}
}
