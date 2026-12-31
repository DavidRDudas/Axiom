using System;
using System.Collections.Generic;
using System.Linq;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;

namespace AxiomStudio {
partial class Studio {
    sealed partial class SketchEditor {
        void Sync(string label,double value){
            TextBox field;
            if(!inputs.TryGetValue(label,out field)||Data.Parse(field.Text)==value)return;
            rebuilding=true;field.Text=Data.F(value);rebuilding=false;
        }
        ComboBox Choice(Panel into,string label,string[] options,int selected,Action<int> change){
            var combo=Options(into,label,options,selected);
            AutomationProperties.SetName(combo,label);
            combo.SelectionChanged+=(s,e)=>{
                if(!rebuilding&&combo.SelectedIndex>=0)change(combo.SelectedIndex);
            };
            return combo;
        }
        void SupportList(Panel panel){
            if(Current.Plane!=null){
                var n=Current.Plane.N;
                panel.Children.Add(T(String.Format("Picked face   ·   normal ({0:0.###}, {1:0.###}, {2:0.###})",n.X,n.Y,n.Z),12,"#087564",true));
                return;
            }
            var labels=new List<string>();var faces=new List<SketchFace>();var parents=new List<int>();
            foreach(SketchFace side in Enum.GetValues(typeof(SketchFace))){
                if(side>=SketchFace.Front&&Model.Stock.Shape!="Rectangle")continue;
                labels.Add(side+"  ·  Base");faces.Add(side);parents.Add(0);
            }
            for(int i=1;i<index;i++){
                var f=Model.Items[i];if(!f.Add||f.Picked)continue;
                labels.Add(f.Face+"  ·  Pad "+(i+1));faces.Add(f.Face);parents.Add(i);
            }
            var active=Enumerable.Range(0,labels.Count).First(i=>faces[i]==Current.Face&&parents[i]==Current.Parent);
            Choice(panel,"Support",labels.ToArray(),active,k=>{
                var f=Current;
                f.Face=faces[k];f.Parent=parents[k];
                var center=Model.Support(f).Bounds().Center;
                Vector move;
                try{move=center-f.Bounds().Center;}
                catch(ArgumentException){RebuildFields();return;}
                if(f.Polygon){
                    if(f.Pins.IndexOf('L')<0)for(int j=0;j<f.Nodes.Count;j++){
                        var v=f.Nodes[j]+move;
                        f.Nodes[j]=new Point(Math.Round(v.X,3),Math.Round(v.Y,3));
                    }
                }else{
                    f.X=Math.Round(center.X,3);f.Y=Math.Round(center.Y,3);
                }
                RebuildFields();FitSheet();
            });
        }
        char Edge(SketchFeature f){return f.Edges.Length>node?f.Edges[node]:'-';}
        bool IsFixed(SketchFeature f){return f.Pins.Length>node&&f.Pins[node]=='L';}
        void EdgeControls(SketchFeature f){
            relations=Choice(fields,"Next edge",new[]{"Free","Horizontal","Vertical"},"-HV".IndexOf(Edge(f)),i=>{
                try{
                    f.Constrain(node,f.Nodes[node],"-HV"[i],IsFixed(f));
                    RebuildFields();
                }catch(ArgumentException ex){
                    RebuildFields();status.Text=ex.Message;status.Foreground=B("#A34620");
                }
            });
            Choice(fields,"Point",new[]{"Movable","Fixed"},IsFixed(f)?1:0,i=>{
                try{f.Constrain(node,f.Nodes[node],Edge(f),i==1);RebuildFields();}
                catch(ArgumentException ex){RebuildFields();status.Text=ex.Message;}
            });
            inputs["U"].IsEnabled=inputs["V"].IsEnabled=!IsFixed(f);
        }
        void RelationControls(SketchFeature f){
            fields.Children.Add(Caption("GEOMETRIC RELATIONS"));
            var kind=Options(fields,"Relation",SketchRelation.Labels,0);
            var points=Enumerable.Range(1,f.Nodes.Count).Select(i=>"Point "+i).ToArray();
            var ends=new[]{"Next point"}.Concat(points).ToArray();
            var endA=Options(fields,"First end",ends);
            var other=Options(fields,"Reference",points.Concat(new[]{"Origin"}).ToArray(),(node+1)%f.Nodes.Count);
            var endB=Options(fields,"Other end",ends);
            AutomationProperties.SetName(kind,"Relation");
            AutomationProperties.SetName(other,"Reference");
            AutomationProperties.SetName(endA,"First end");AutomationProperties.SetName(endB,"Other end");
            var dim=InputField(fields,"Target","10","mm / °");
            AutomationProperties.SetName(dim,"Relation value");
            var hint=T("",12,"#526478");fields.Children.Add(hint);
            var apply=Btn("Add relation",()=>{
                try{
                    var r=new SketchRelation((RelationKind)kind.SelectedIndex,node,other.SelectedIndex==points.Length?-1:other.SelectedIndex,
                        dim.IsEnabled?Data.Parse(dim.Text):0,endA.IsEnabled?endA.SelectedIndex-1:-1,endB.IsEnabled?endB.SelectedIndex-1:-1);
                    f.Relate(f.Relations.Concat(new[]{r}).ToList());RebuildFields();
                }catch(ArgumentException ex){status.Text=ex.Message;status.Foreground=B("#A34620");}
            });
            Action update=()=>{
                var r=new SketchRelation((RelationKind)kind.SelectedIndex,node,other.SelectedIndex,0);
                dim.IsEnabled=r.Dimensions;
                endA.IsEnabled=r.TwoEdges;endB.IsEnabled=r.SecondEdge;
                ((UIElement)endA.Parent).Visibility=endA.IsEnabled?Visibility.Visible:Visibility.Collapsed;
                ((UIElement)endB.Parent).Visibility=endB.IsEnabled?Visibility.Visible:Visibility.Collapsed;
                ((UIElement)dim.Parent).Visibility=dim.IsEnabled?Visibility.Visible:Visibility.Collapsed;
                hint.Text=(r.TwoEdges?"Edge ":"Point ")+(node+1)+" to "+(r.SecondEdge?"edge ":"point ")+(other.SelectedIndex+1)+
                    (r.SecondEdge?"   ·   Edges start at the numbered point.":"");
                if(other.SelectedIndex==points.Length)hint.Text=r.SecondEdge?"Choose a point to start the second line.":"Point "+(node+1)+" to the origin.";
                if(r.Kind==RelationKind.Tangent)hint.Text="Point "+(node+1)+" is the circle center. Enter its radius and select a line.";
                if(r.Dimensions&&other.SelectedIndex>=0){
                    var v=(other.SelectedIndex==points.Length?new Point():f.Nodes[other.SelectedIndex])-f.Nodes[node];
                    dim.Text=Data.F(Math.Round(r.Kind==RelationKind.Distance?v.Length:r.Kind==RelationKind.OffsetU?v.X:r.Kind==RelationKind.OffsetV?v.Y:r.Kind==RelationKind.Tangent?5:90,3));
                }
            };
            kind.SelectionChanged+=(s,e)=>update();other.SelectionChanged+=(s,e)=>update();update();
            apply.Margin=new Thickness(0,6,0,2);Frame(apply);fields.Children.Add(apply);
            int ruleId=0;
            foreach(var rule in f.Relations){
                ruleId++;
                var strip=new DockPanel{Margin=new Thickness(0,4,0,0)};
                var remove=Btn("×",()=>{
                    try{
                        f.Relate(f.Relations.Where(r=>r!=rule).ToList());
                        if(f.Relations.Count==0)f.Nodes=f.Nodes.Select(p=>new Point(Math.Round(p.X,3),Math.Round(p.Y,3))).ToList();
                        RebuildFields();
                    }catch(ArgumentException ex){status.Text=ex.Message;}
                });
                remove.ToolTip="Remove relation";StyleButton(remove,"#FFF0EE","#A34620");
                DockPanel.SetDock(remove,Dock.Right);strip.Children.Add(remove);
                bool redundant=f.Dependent.Contains(ruleId)||f.PartlyDependent.Contains(ruleId);
                var label=T("R"+ruleId+"  "+rule.Describe(),12,redundant?"#A34620":"#086C62",true);
                label.ToolTip=rule.Describe();
                if(rule.Dimensions){
                    var grid=new StackPanel();grid.Children.Add(label);
                    var line=new DockPanel();var value=new TextBox{Text=Data.F(rule.Value),Padding=new Thickness(5,3,4,3)};
                    AutomationProperties.SetName(value,"Dimension "+(f.Relations.IndexOf(rule)+1));
                    var set=Btn("Set",()=>{
                        try{
                            var next=new SketchRelation(rule.Kind,rule.A,rule.B,Data.Parse(value.Text),rule.EndA,rule.EndB);
                            f.Relate(f.Relations.Select(v=>v==rule?next:v).ToList());RebuildFields();
                        }catch(ArgumentException ex){status.Text=ex.Message;status.Foreground=B("#A34620");}
                    });
                    Frame(set);DockPanel.SetDock(set,Dock.Right);line.Children.Add(set);line.Children.Add(value);
                    grid.Children.Add(line);strip.Children.Add(grid);
                }else strip.Children.Add(label);
                fields.Children.Add(strip);
            }
        }
        void FeatureControls(SketchFeature f){
            if(!f.Polygon){
                fields.Children.Add(Divider());relations=Caption("CONSTRAINTS");fields.Children.Add(relations);
                Choice(fields,index==0?"Origin":"On support",new[]{"Free","Center U","Center V","Center both"},(int)f.Alignment,k=>{
                    f.Alignment=(CenterRule)k;RebuildFields();
                });
                inputs["Center U"].IsEnabled=!f.CenterU;
                inputs["Center V"].IsEnabled=!f.CenterV;
                if(!f.Round){
                    Choice(fields,"Sides",new[]{"Independent","Equal"},f.Square?1:0,k=>{f.Square=k==1;RebuildFields();});
                    inputs["Length"].IsEnabled=!f.Square;
                }
            }
            if(f.Curved)return;
            bool rim=!f.Polygon;
            fields.Children.Add(Divider());finishes=Caption("EDGE FINISH   /   mm");fields.Children.Add(finishes);
            var kinds=Enum.GetNames(typeof(EdgeFinish));
            if(!f.Round){
                Choice(fields,"Corners",kinds,(int)f.Corner,k=>{
                    f.Corner=(EdgeFinish)k;f.CornerSize=k==0?0:f.Setback>0?f.Setback:1;
                    if(k==0)f.CornerAt=0;
                    RebuildFields();
                });
                if(f.Corner!=EdgeFinish.Sharp){
                    var targets=new[]{"All corners"}.Concat(f.Polygon?
                        Enumerable.Range(1,f.Nodes.Count).Select(i=>"Point "+i):
                        new[]{"Lower left","Lower right","Upper right","Upper left"});
                    Choice(fields,"Apply to",targets.ToArray(),f.CornerAt,k=>{f.CornerAt=k;Refresh();});
                    Field("Corner size",f.CornerSize);
                }
            }
            if(rim){
                Choice(fields,index==0||f.Add?"Outer rim":"Entry rim",kinds,(int)f.Rim,k=>{
                    f.Rim=(EdgeFinish)k;f.RimSize=k==0?0:f.Lip>0?f.Lip:1;RebuildFields();
                });
                if(f.Rim!=EdgeFinish.Sharp)Field("Rim size",f.RimSize);
            }
            fields.Children.Add(T("Fillet size is the arc radius. Chamfer size is the setback along each edge.",12,"#577087"));
        }
    }
}
}
