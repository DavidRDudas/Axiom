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
            var labels=new List<string>();var faces=new List<SketchFace>();var parents=new List<int>();
            foreach(SketchFace side in Enum.GetValues(typeof(SketchFace))){
                if(side>=SketchFace.Front&&Model.Stock.Shape!="Rectangle")continue;
                labels.Add(side+"  ·  Base");faces.Add(side);parents.Add(0);
            }
            for(int i=1;i<index;i++){
                var f=Model.Items[i];if(!f.Add)continue;
                labels.Add(f.Face+"  ·  Pad "+(i+1));faces.Add(f.Face);parents.Add(i);
            }
            var active=Enumerable.Range(0,labels.Count).First(i=>faces[i]==Current.Face&&parents[i]==Current.Parent);
            Choice(panel,"Support",labels.ToArray(),active,k=>{
                var f=Current;
                f.Face=faces[k];f.Parent=parents[k];
                var center=Model.Support(f).Bounds().Center;
                var move=center-f.Bounds().Center;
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
                f.Constrain(node,f.Nodes[node],Edge(f),i==1);RebuildFields();
            });
            inputs["U"].IsEnabled=inputs["V"].IsEnabled=!IsFixed(f);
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
