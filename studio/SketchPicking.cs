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
        panel.Children.Add(T(f.Blend.Inside?"Add material along the inside corner.":"Remove material along the highlighted boundary.",13,"#526478"));
        var style=Options(panel,"Finish",new[]{"Fillet","Chamfer"},(int)f.Corner-1);
        var amount=InputField(panel,"Size",Data.F(f.CornerSize),"mm");
        System.Windows.Automation.AutomationProperties.SetName(style,"Edge finish");
        System.Windows.Automation.AutomationProperties.SetName(amount,"Finish size");
        var hint=T("",13,"#087564");hint.Margin=new Thickness(0,10,0,16);panel.Children.Add(hint);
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
                f.Corner=(EdgeFinish)(style.SelectedIndex+1);f.CornerSize=Data.Parse(amount.Text);
                f.Blend.Check(f.Corner,f.CornerSize);
                hint.Text=(style.SelectedIndex==0?"Radius":"Chamfer")+"   ·   "+Data.F(Math.Round(f.Blend.Run(f.Corner,f.CornerSize),4))+
                    " mm setback on each face.";
                hint.Foreground=B("#087564");apply.IsEnabled=true;
            }catch(ArgumentException ex){hint.Text=ex.Message;hint.Foreground=B("#AD3532");apply.IsEnabled=false;}
        };
        style.SelectionChanged+=(s,e)=>update();amount.TextChanged+=(s,e)=>update();update();
        if(dialog.ShowDialog()!=true)return;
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
            if(carried&&!changed&&(f.Blend==null||old.Corner==f.Corner&&old.CornerSize==f.CornerSize))continue;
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
        if(old.Polygon&&next.Polygon&&old.Nodes.Count==next.Nodes.Count&&!old.Dressed&&!next.Dressed){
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
        var target=shift+(edge.Count>0?edge.B:(edge.A+edge.B)*.5);
        int vertex=FaceAt(part,edge.N,target);
        if(vertex<0)return false;
        var patch=SurfacePick.Create(part,vertex,part.Mesh.Positions[vertex],false).Patch;
        if(patch==null)return false;
        var hit=patch.Edges.FirstOrDefault(e=>e.Count==edge.Count&&(e.A-edge.A-shift).Length<1e-5&&
            (e.M-edge.M).Length<1e-6&&(e.B-edge.B-shift).Length<1e-5);
        if(hit==null)return false;
        if(changed)f.Blend=hit;
        if(hit.Count>0)return hit.Inside==edge.Inside;
        // Check the two tangency lines against the original supporting faces.
        var n=hit.N;var q=hit.M;
        double cos=Vector3D.DotProduct(n,q),sign=hit.Inside?-1:1;
        double run=hit.Run(f.Corner,f.CornerSize)*sign/Math.Sin(hit.Turn);
        foreach(double t in new[]{.5,.25,.75}){
            var x=hit.A+(hit.B-hit.A)*t;
            if(FaceAt(part,n,x+(cos*n-q)*run)>=0&&FaceAt(part,q,x+(cos*q-n)*run)>=0)return true;
        }
        throw new ArgumentException("The setback extends past an adjoining face. Reduce the edge finish.");
    }
}
}
