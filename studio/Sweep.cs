using System;
using System.IO;
using System.Linq;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Controls.Primitives;
using Microsoft.Win32;
using Json=System.Collections.Generic.Dictionary<string,object>;

namespace AxiomStudio {
partial class Studio {
    sealed partial class SpindleInspector {
        internal sealed class SweepInspector {
            readonly Studio host;
            internal readonly Window Window;
            internal Json Report;
            internal readonly TextBox Factor=new TextBox();
            readonly StackPanel form=new StackPanel(),output=new StackPanel(),inputs=new StackPanel();
            internal readonly ComboBox Condition=new ComboBox(),Law=new ComboBox();
            internal readonly TextBox Mass=new TextBox(),Radius=new TextBox(),Angle=new TextBox();
            readonly Json template=Data.Read(Data.Load(Data.Local("Examples/sweep.json")));
            readonly Button save;
            static void Note(Panel p,string text,bool alert=false){
                var t=T(text,13,alert?"#913D1C":Gray);t.Margin=new Thickness(0,4,0,6);p.Children.Add(t);
            }
            static string Kind(Json row){
                return row.Text("condition")=="healthy"?"Healthy supports":"Underhang bearing · rolling element fault";
            }
            void Box(Panel panel,TextBox box,string title,string value){
                var s=new StackPanel{Margin=new Thickness(0,0,8,0)};
                s.Children.Add(T(title,12,Gray,true));s.Children.Add(box);box.Margin=new Thickness(0,4,0,5);
                box.Text=value;box.TextChanged+=(a,b)=>Clear();panel.Children.Add(s);
            }
            internal SweepInspector(Studio app,Window owner){
                host=app;var root=new DockPanel();
                Window=host.Dialog("Axiom Studio    /    Bearing conditions",Math.Min(1080,SystemParameters.WorkArea.Width-36),
                    Math.Min(766,SystemParameters.WorkArea.Height-44),new Border{Background=B("#FFFFFF"),Padding=new Thickness(22,14,22,16),Child=root});
                Window.Owner=owner;Window.MinWidth=900;Window.MinHeight=540;
                var head=T("Bearing conditions   /   speed and applied weight",22,"#153A53",true);
                DockPanel.SetDock(head,Dock.Top);head.Margin=new Thickness(0,0,0,10);root.Children.Add(head);
                var bar=new StackPanel{Orientation=Orientation.Horizontal,Margin=new Thickness(0,10,0,0)};
                DockPanel.SetDock(bar,Dock.Bottom);root.Children.Add(bar);
                var run=Btn("Predict",Analyze);Accent(run);bar.Children.Add(run);
                save=Btn("Save report",Save);var close=Btn("Close",()=>Window.Close());close.IsCancel=true;
                var bridge=Btn("Across speeds",()=>new BridgeInspector(host,Window).Window.ShowDialog());
                foreach(var b in new[]{bridge,save,close}){Frame(b);b.Margin=new Thickness(8,0,0,0);bar.Children.Add(b);}
                var sc=Scroll(form);sc.Width=411;sc.Margin=new Thickness(0,0,14,0);root.Children.Add(sc);
                root.Children.Add(new Border{Background=B("#F0F5F7"),CornerRadius=new CornerRadius(10),Padding=new Thickness(16,10,16,12),Child=Scroll(output)});
                Header(form,"UFRJ   /   recorded trial series");
                Note(form,"Compare the same weight across two speed bands and two bearing states. Choose a row to inspect its calibration.");
                Condition.ItemsSource=template.Items("bands").Cast<Json>().Select(x=>Kind(x)+"   /   "+F(x.Number("rpm")/60)+" Hz").ToArray();
                form.Children.Add(Condition);
                Header(form,"Response law");
                Law.ItemsSource=new[]{"Cubic   /   load-dependent response","Linear   /   proportional response"};form.Children.Add(Law);
                Header(form,"Target   /   one loaded plane");
                var row=new UniformGrid{Columns=3};form.Children.Add(row);
                Box(row,Mass,"Weight · g","20");Box(row,Angle,"Angle · °","0");Box(row,Radius,"Error · g","0");
                Note(form,"Angle is relative to the assumed common trial direction. Error is a radius on the weight vector.");
                Box(form,Factor,"Model error fraction   ·   optional","0.3999205415443017");
                Note(form,"Initial allowance from 16 paired 20 g trials using the linear model. Editing load or law clears it.");
                form.Children.Add(inputs);
                Note(form,"Native radial amplitudes. Phases are relative to the tachometer fundamental. Speeds within a band share one calibration.");
                Law.SelectedIndex=1;Condition.SelectedIndex=0;
                Condition.SelectionChanged+=(s,e)=>{ShowInputs();Clear();};
                Law.SelectionChanged+=(s,e)=>{Factor.Clear();Clear();};
                Mass.TextChanged+=(s,e)=>Factor.Clear();Angle.TextChanged+=(s,e)=>Factor.Clear();ShowInputs();Analyze();
            }
            void ShowInputs(){
                inputs.Children.Clear();
                var b=(Json)template.Items("bands")[Condition.SelectedIndex];
                Header(inputs,"Baseline and individual trials");
                ShowRecord("0",b.Obj("baseline"));
                foreach(Json t in b.Items("trials"))ShowRecord(((Json)t.Items("weights")[0]).Text("magnitude"),t.Obj("measurement"));
            }
            void ShowRecord(string weight,Json r){
                var p=r.Items("readings").Cast<Json>().Select(s=>s.Obj("value"));
                Note(inputs,weight+" g    ·    "+F(r.Number("rpm"))+" rpm\n"+
                    String.Join("     ",p.Select((z,i)=>(i==0?"A":"B")+"  "+F(z.Number("magnitude"))+" ∠ "+F(z.Number("phase_deg"))+"°")));
            }
            void Clear(){
                Report=null;save.IsEnabled=false;output.Children.Clear();Note(output,"Predict after editing to update all four conditions.");
            }
            internal void Analyze(){
                try{
                    Clear();
                    var q=Data.Read(Data.Stringify(template));q["law"]=Law.SelectedIndex==0?"cubic":"linear";
                    if(!String.IsNullOrWhiteSpace(Factor.Text))q["discrepancy_factor"]=Value(Factor);
                    foreach(Json t in q.Items("targets")){
                        var w=(Json)t.Items("weights")[0];
                        w["magnitude"]=Value(Mass);w["phase_deg"]=Value(Angle);t["weight_radius"]=new[]{Value(Radius),0.0};
                    }
                    host.engine.Begin();var f=host.engine.Input(Data.Stringify(q),".json");
                    try{Report=host.engine.Run("spindle","--sweep",f);}finally{File.Delete(f);}
                    output.Children.Clear();
                    var rows=Report.Obj("estimate").Items("forecasts").Cast<Json>();
                    foreach(var a in rows.OrderByDescending(x=>x.Number("band_index")==Condition.SelectedIndex)){
                        int i=(int)a.Number("band_index");var band=(Json)q.Items("bands")[i];
                        Header(output,Kind(band)+"    /   "+F(band.Number("rpm")/60)+" Hz");
                        var values=a.Items("probes").Cast<Json>().Select((z,j)=>{
                            var bounds=z.Items("amplitude_range");double angle=z.Number("phase_half_width_deg");
                            var phase=angle>=180||z["phase_deg"]==null?"phase unresolved":F(z.Number("phase_deg"))+"° ± "+F(angle)+"°";
                            return (j==0?"A":"B")+"    "+F(z.Number("magnitude"))+"   ["+F(Convert.ToDouble(bounds[0]))+", "+F(Convert.ToDouble(bounds[1]))+"]     "+phase;
                        });
                        Note(output,String.Join("\n",values));
                        if(a.Text("outside_drive_range")=="True")Note(output,"Outside the measured weight range.",true);
                    }
                    Note(output,"Ranges use reading and placement errors plus any model allowance entered. Speed drift or installation changes can exceed them. Experimental estimates only.",true);
                    save.IsEnabled=true;
                }catch(Exception e){Clear();output.Children.Clear();Note(output,e.Message,true);}
            }
            void Save(){
                if(Report==null)return;
                var d=new SaveFileDialog{Title="Save bearing predictions",Filter="JSON report|*.json",FileName="bearing-conditions.json"};
                if(d.ShowDialog(Window)!=true)return;
                try{Data.Save(d.FileName,Data.Stringify(Report),false);}catch(Exception e){MessageBox.Show(Window,e.Message,"Choose a new filename");}
            }
        }
    }
}
}
