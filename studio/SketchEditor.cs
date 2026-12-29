using System;
using System.Collections.Generic;
using System.Linq;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Media;

namespace AxiomStudio {
partial class Studio {
    sealed partial class SketchEditor {
        public Window Dialog;
        public SketchPlan Model;
        readonly int index;
        SketchFeature Current {get{return Model.Items[index];}}
        SketchFeature repair;
        readonly Canvas sheet=new Canvas{Background=B("#14283A"),ClipToBounds=true};
        readonly StackPanel fields=new StackPanel();
        readonly Dictionary<string,TextBox> inputs=new Dictionary<string,TextBox>();
        readonly TextBlock status=T("",12),cursor=T("",12,"#81F2DE",true);
        readonly TextBlock instructions=T("",12,"#B9CDDD");
        readonly Button accept,fix;
        readonly ComboBox shape,snap;
        bool rebuilding;
        int node;
        public SketchEditor(Window owner,SketchPlan model,int at,int ownerSketchCount){
            Model=model;index=at;
            var root=new DockPanel{Background=Brushes.White};
            Dialog=new Window{Title=index==0?"Sketch and extrude":"Sketch cut "+index,
                Owner=owner,Resources=owner.Resources,Content=root,Width=990,Height=714,MinWidth=790,MinHeight=540,
                WindowStartupLocation=WindowStartupLocation.CenterOwner,Background=Brushes.White,
                FontFamily=new FontFamily("Segoe UI"),FontSize=13,UseLayoutRounding=true};
            var bar=new DockPanel{Margin=new Thickness(20,12,16,12)};
            var heading=new Border{Background=B("#0D1B2B"),Child=bar};
            DockPanel.SetDock(heading,Dock.Top);root.Children.Add(heading);
            var title=T(index==0?"Sketch   /   Extrude":"Sketch   /   Cut "+index,17,"White",true);
            bar.Children.Add(title);
            var snapPanel=new StackPanel{Orientation=Orientation.Horizontal};
            DockPanel.SetDock(snapPanel,Dock.Right);
            bar.LastChildFill=false;bar.Children.Add(snapPanel);
            snapPanel.Children.Add(T("Grid snap    ",12,"#BDCCDB"));
            snap=new ComboBox{ItemsSource=new[]{"1 mm","5 mm","0.1 mm","Off"},SelectedIndex=0,MinWidth=84};
            AutomationProperties.SetName(snap,"Grid snap");snapPanel.Children.Add(snap);
            var frame=Btn("Fit",FitSheet,"fit");Frame(frame);
            frame.Margin=new Thickness(12,0,0,0);snapPanel.Children.Add(frame);

            var panel=new DockPanel{Margin=new Thickness(19,18,19,14),Width=260};
            DockPanel.SetDock(panel,Dock.Right);root.Children.Add(panel);
            var footer=new StackPanel();DockPanel.SetDock(footer,Dock.Bottom);panel.Children.Add(footer);
            status.Margin=new Thickness(0,12,0,10);footer.Children.Add(status);
            fix=Btn("Apply repair",Repair,"check");StyleButton(fix,"#FFF0CE","#855105","#FFD488");
            fix.Margin=new Thickness(0,0,0,8);footer.Children.Add(fix);
            var commit=new DockPanel();
            var cancel=Btn("Cancel",()=>Dialog.DialogResult=false);cancel.IsCancel=true;
            Frame(cancel);cancel.Margin=new Thickness(0,0,8,0);commit.Children.Add(cancel);
            accept=Btn(index==0?"Extrude":"Apply cut",()=>{
                if(Refresh())Dialog.DialogResult=true;
            },"check");
            Accent(accept);accept.IsDefault=true;commit.Children.Add(accept);footer.Children.Add(commit);
            var prop=new StackPanel();
            panel.Children.Add(new ScrollViewer{Content=prop,VerticalScrollBarVisibility=ScrollBarVisibility.Auto,
                HorizontalScrollBarVisibility=ScrollBarVisibility.Disabled});
            prop.Children.Add(Caption(index==0?"BASE PROFILE   /   mm":"CUT PROFILE   /   mm"));
            var choices=index==0?new[]{"Rectangle","Circle","Polygon"}:new[]{"Circle","Rectangle"};
            shape=Options(prop,"Shape",choices,Array.IndexOf(choices,Current.Shape));
            AutomationProperties.SetName(shape,"Profile shape");
            shape.SelectionChanged+=(s,e)=>{
                if(rebuilding)return;
                Current.Shape=(string)shape.SelectedItem;
                if(!Current.Polygon)Current.Nodes.Clear();
                node=0;RebuildFields();
            };
            prop.Children.Add(fields);
            if(at>0){
                var side=Options(prop,"Start face",new[]{"Top","Bottom"},Current.Bottom?1:0);
                AutomationProperties.SetName(side,"Cut start face");
                side.SelectionChanged+=(s,e)=>{Current.Bottom=side.SelectedIndex==1;Refresh();};
                prop.Children.Add(T("Set depth to 0 for a through cut.",12,"#577087"));
                if(at<ownerSketchCount){
                    var remove=Btn("Remove cut",()=>{
                        var next=Model.Copy();next.Items.RemoveAt(index);
                        SketchFeature unused;var reason=next.Check(out unused);
                        if(reason!=null){status.Text=reason;return;}
                        Model=next;Dialog.DialogResult=true;
                    });
                    remove.Margin=new Thickness(0,15,0,0);StyleButton(remove,"#FFF0EE","#AD3532");
                    prop.Children.Add(remove);
                }
            }
            var stage=new DockPanel();
            var guide=new DockPanel{Margin=new Thickness(16,9,16,9)};
            cursor.Margin=new Thickness(15,0,0,0);DockPanel.SetDock(cursor,Dock.Right);
            guide.Children.Add(cursor);guide.Children.Add(instructions);
            var strip=new Border{Child=guide,Background=B("#0D1B2B"),MinHeight=52};
            DockPanel.SetDock(strip,Dock.Bottom);stage.Children.Add(strip);
            stage.Children.Add(sheet);root.Children.Add(stage);
            SetupSheet();RebuildFields();
        }
        void Field(string label,double value){
            var box=InputField(fields,label,Data.F(value),"mm");
            AutomationProperties.SetName(box,label+" mm");
            inputs.Add(label,box);
            box.TextChanged+=(s,e)=>{if(!rebuilding)Refresh();};
        }
        void RebuildFields(){
            rebuilding=true;fields.Children.Clear();inputs.Clear();
            var f=Current;
            if(f.Polygon){
                instructions.Text="Click to add corners. Drag a node to move it. The last segment closes automatically.";
                var row=new DockPanel{Margin=new Thickness(0,12,0,4)};
                var clear=Btn("Clear",()=>{f.Nodes.Clear();node=0;RebuildFields();});
                Frame(clear);DockPanel.SetDock(clear,Dock.Right);row.Children.Add(clear);
                var back=Btn("Remove node",()=>{
                    f.Nodes.RemoveAt(node);node=Math.Max(0,node-1);RebuildFields();
                });
                Frame(back);back.IsEnabled=f.Nodes.Count!=0;row.Children.Add(back);fields.Children.Add(row);
                if(f.Nodes.Count!=0){
                    var picker=Options(fields,"Corner",Enumerable.Range(1,f.Nodes.Count).Select(i=>"Point "+i).ToArray(),node);
                    picker.SelectionChanged+=(s,e)=>{
                        if(!rebuilding&&picker.SelectedIndex>=0){node=picker.SelectedIndex;RebuildFields();}
                    };
                    Field("U",f.Nodes[node].X);Field("V",f.Nodes[node].Y);
                }
            }else{
                instructions.Text=(f.Round?"Drag from the center to the rim.":"Drag between opposite corners.")+"   Click to place. Scroll to zoom.";
                Field("Center U",f.X);Field("Center V",f.Y);
                Field(f.Round?"Diameter":"Width",f.W);
                if(!f.Round)Field("Length",f.H);
            }
            fields.Children.Add(Divider());
            fields.Children.Add(Caption(index==0?"EXTRUSION":"CUT SETTINGS"));
            Field(index==0?"Height":"Depth",f.Depth);
            Field("Min. margin",Model.Margin);
            rebuilding=false;Refresh();
        }
        double Read(string label){return Data.Parse(inputs[label].Text);}
        bool Refresh(){
            var f=Current;
            repair=null;
            string problem;
            try{
                double depth=Read(index==0?"Height":"Depth"), margin=Read("Min. margin");
                if(f.Polygon){
                    if(f.Nodes.Count>0)f.Nodes[node]=new Point(Read("U"),Read("V"));
                }else{
                    f.X=Read("Center U");f.Y=Read("Center V");
                    f.W=Read(f.Round?"Diameter":"Width");f.H=f.Round?f.W:Read("Length");
                }
                Model.Margin=margin;f.Depth=depth;
                problem=Model.Check(out repair);
            }catch(ArgumentException e){problem=e.Message;}
            status.Text=problem??(index==0?"Extrudes upward along Y.":"Cuts from the "+(f.Bottom?"underside.":"top face."));
            status.Foreground=B(problem==null?"#087564":"#A34620");
            accept.IsEnabled=problem==null;
            StyleButton(accept,problem==null?"#087F75":"#DCE5EB",problem==null?"White":"#5C7182");
            fix.Visibility=repair==null?Visibility.Collapsed:Visibility.Visible;
            if(!rebuilding)Draw();
            return problem==null;
        }
        void Repair(){
            if(repair==null)return;
            Model.Items[0]=repair;RebuildFields();FitSheet();
            status.Text="Base resized. Apply to rebuild all features or cancel to discard.";
        }
    }
}
}
