using System;
using System.IO;
using System.Linq;
using System.Collections.Generic;
using System.Globalization;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Controls.Primitives;
using Microsoft.Win32;
using Json=System.Collections.Generic.Dictionary<string,object>;

namespace AxiomStudio {
partial class Studio {
    // A standalone worksheet. No scene selection, fit approval or source rewrite.
    sealed class ShaftLoads {
        readonly Studio host;
        internal readonly Window Window;
        internal readonly Dictionary<string,TextBox> Boxes=new Dictionary<string,TextBox>();
        readonly StackPanel inputs=new StackPanel(),results=new StackPanel();
        readonly Button save;
        readonly CheckBox local;
        readonly StackPanel references=new StackPanel();
        internal Json Report;
        bool filling,study;
        internal string Comparison;
        static TextBlock Label(string text){
            var label=T(text,12,"#496174",true);label.Margin=new Thickness(0,0,0,4);return label;
        }
        void Group(string text){
            var heading=T(text,14,"#006D66",true);heading.Margin=new Thickness(0,9,0,4);inputs.Children.Add(heading);
        }
        void Fields(StackPanel target,params string[] fields){
            var line=new UniformGrid{Rows=1,Columns=fields.Length/2};
            target.Children.Add(line);
            for(int i=0;i<fields.Length;i+=2){
                string key=fields[i],caption=fields[i+1];
                var box=new TextBox{ToolTip=caption};
                Boxes.Add(key,box);
                var cell=new StackPanel{Margin=new Thickness(0,3,10,3)};
                cell.Children.Add(Label(caption));cell.Children.Add(box);line.Children.Add(cell);
                box.TextChanged+=(s,e)=>{
                    if(filling)return;
                    if(key!="interference_um")study=false;
                    if(new[]{"diameter_mm","outer_mm","length_mm","shaft_rz_um","hub_rz_um",
                        "modulus_mpa","poisson","yield_mpa"}.Contains(key)){
                        local.IsChecked=false;
                        foreach(var name in new[]{"x1","f1","x2","f2"})Boxes[name].Clear();
                    }
                    Invalidate();
                };
            }
        }
        static ScrollViewer Scroll(UIElement child){
            return new ScrollViewer{Content=child,VerticalScrollBarVisibility=ScrollBarVisibility.Auto,
                HorizontalScrollBarVisibility=ScrollBarVisibility.Disabled};
        }
        internal ShaftLoads(Studio owner){
            host=owner;
            var root=new DockPanel();
            var sheet=new Border{Background=B("#FFFFFF"),Padding=new Thickness(22,16,22,16),Child=root};
            Window=owner.Dialog("Axiom Studio    /    Shaft loads",Math.Min(974,SystemParameters.WorkArea.Width-32),
                Math.Min(816,SystemParameters.WorkArea.Height-36),sheet);
            Window.MinWidth=720;Window.MinHeight=490;
            var head=new StackPanel{Margin=new Thickness(0,0,0,10)};
            DockPanel.SetDock(head,Dock.Top);root.Children.Add(head);
            head.Children.Add(T("Press-fit retention",23,"#1B334B",true));
            head.Children.Add(T("Solid shaft and concentric hub of the same material. This worksheet is separate from the open model.",13,"#496174"));
            var footer=new StackPanel{Orientation=Orientation.Horizontal,Margin=new Thickness(0,12,0,0)};
            DockPanel.SetDock(footer,Dock.Bottom);root.Children.Add(footer);
            var run=Btn("Calculate",Calculate);Accent(run);run.IsDefault=true;
            var demo=Btn("Design example",()=>Preset(false));Frame(demo);
            var bench=Btn("S355 experiment",()=>Preset(true));Frame(bench);
            save=Btn("Save report",Save);Frame(save);
            var close=Btn("Close",()=>Window.Close());close.IsCancel=true;Frame(close);
            foreach(var b in new[]{run,demo,bench,save,close}){
                b.Margin=new Thickness(0,0,9,0);footer.Children.Add(b);
            }
            var columns=new Grid();
            columns.ColumnDefinitions.Add(new ColumnDefinition{Width=new GridLength(1.18,GridUnitType.Star)});
            columns.ColumnDefinitions.Add(new ColumnDefinition());
            root.Children.Add(columns);
            columns.Children.Add(Scroll(inputs));
            var card=new Border{Background=B("#F1F6F8"),CornerRadius=new CornerRadius(10),
                Margin=new Thickness(12,0,0,0),Padding=new Thickness(17),Child=Scroll(results)};
            Grid.SetColumn(card,1);columns.Children.Add(card);

            Group("Joint dimensions");
            Fields(inputs,"diameter_mm","Shaft Ø  ·  mm","outer_mm","Hub Ø  ·  mm","length_mm","Engagement  ·  mm");
            Fields(inputs,"interference_um","Ø overlap  ·  µm","tolerance_um","Total ±  ·  µm","max_length_mm","Length cap  ·  mm");
            Boxes["tolerance_um"].ToolTip="Sum of shaft and bore diameter half-tolerances, in µm";
            Group("Material and contact");
            Fields(inputs,"modulus_mpa","E  ·  MPa","poisson","Poisson ratio","yield_mpa","Yield  ·  MPa");
            Fields(inputs,"shaft_rz_um","Shaft Rz  ·  µm","hub_rz_um","Hub Rz  ·  µm","low","Min friction","high","Max friction");
            Group("Combined load and reversal");
            Fields(inputs,"axial_n","Axial  ·  N","torque_nm","Torque  ·  N·m","factor","Load factor");
            Fields(inputs,"span_mm","Free shaft span  ·  mm","play_deg","Unloaded play  ·  °");
            local=new CheckBox{Content="Use two matching axial tests",Margin=new Thickness(0,12,0,4)};
            local.Checked+=Toggle;local.Unchecked+=Toggle;
            inputs.Children.Add(local);inputs.Children.Add(references);
            Fields(references,"x1","Ø 1  ·  µm","f1","Force 1  ·  N","x2","Ø 2  ·  µm","f2","Force 2  ·  N");
            references.Children.Add(T("Use fresh tests with identical dimensions, finish and assembly process. Enter diametral overlap for Ø 1 and Ø 2.",12,"#496174"));
            references.Visibility=Visibility.Collapsed;
            Preset(false);
        }
        void Toggle(object sender,RoutedEventArgs e){
            references.Visibility=local.IsChecked==true?Visibility.Visible:Visibility.Collapsed;
            if(!filling){study=false;Invalidate();}
        }
        void Invalidate(){
            save.IsEnabled=false;Report=null;Comparison=null;results.Children.Clear();
            results.Children.Add(T("Choose Calculate to update the estimate.",14,"#496174"));
        }
        internal void Preset(bool bench){
            study=bench;
            filling=true;
            try{
                var f=Data.Read(Data.Load(Data.Local("Examples/retention.json"))).Obj("fit");
                foreach(var field in f)if(field.Key!="friction")Boxes[field.Key].Text=f.Text(field.Key);
                Boxes["low"].Text=Data.F(Convert.ToDouble(f.Items("friction")[0]));
                Boxes["high"].Text=Data.F(Convert.ToDouble(f.Items("friction")[1]));
                foreach(var k in new[]{"x1","f1","x2","f2"})Boxes[k].Clear();
                local.IsChecked=bench;
                if(bench){
                    foreach(var key in new[]{"shaft_rz_um","hub_rz_um","tolerance_um","axial_n","torque_nm","span_mm","play_deg"})
                        Boxes[key].Text="0";
                    Boxes["length_mm"].Text="30";Boxes["interference_um"].Text="45";
                    Boxes["low"].Text="0.2";Boxes["factor"].Text="1";
                    Boxes["x1"].Text="15";Boxes["f1"].Text="66100";Boxes["x2"].Text="30";Boxes["f2"].Text="124500";
                }
            }finally{filling=false;}
            Calculate();
        }
        double Value(string k){return Data.Parse(Boxes[k].Text);}
        internal void Calculate(){
            Invalidate();
            try{
                var f=new Json();
                foreach(var name in Boxes.Keys)if(name.Contains("_")||name=="poisson"||name=="factor")f.Add(name,Value(name));
                f.Add("friction",new[]{Value("low"),Value("high")});
                var request=new Json{{"fit",f}};
                if(local.IsChecked==true)request.Add("axial_references_um_n",new[]{new[]{Value("x1"),Value("f1")},new[]{Value("x2"),Value("f2")}});
                var engine=host.engine;
                engine.Begin();
                string file=engine.Input(Data.Stringify(request),".json");
                try{
                    var response=engine.Run("retention",file);
                    Present(response);Report=response;save.IsEnabled=true;
                }finally{File.Delete(file);}
            }catch(Exception ex){
                results.Children.Clear();results.Children.Add(T(ex.Message,14,"#AF441A",true));
            }
        }
        static string N(double v){return v.ToString(Math.Abs(v)>=100?"#,0.##":"0.####",CultureInfo.InvariantCulture);}
        static string Range(Json obj,string key){
            return String.Join(" – ",obj.Items(key).Select(n=>N(Convert.ToDouble(n))));
        }
        void Line(string text){
            var t=T(text,13,"#29465C");t.Margin=new Thickness(0,2,0,3);results.Children.Add(t);
        }
        void Heading(string text){
            var t=T(text,14,"#006D66",true);t.Margin=new Thickness(0,12,0,3);results.Children.Add(t);
        }
        void Present(Json doc){
            results.Children.Clear();
            var estimate=doc.Obj("estimate");var current=estimate.Obj("current");var next=estimate.Obj("proposed");
            var flags=current.Items("flags").Select(o=>o.ToString()).ToArray();
            results.Children.Add(Label("STATIC ESTIMATE   /   CURRENT LENGTH"));
            var messages=new Dictionary<string,string>{{"SLIP","Slip risk"},{"YIELD_RISK","Possible yielding"},
                {"POSSIBLE_CLEARANCE","Contact can be lost"},{"ZERO_MIN_FRICTION","No minimum friction"}};
            var label=current.Number("required_n")==0?"No external load":"Within model limits";
            results.Children.Add(T(flags.Length==0?label:String.Join("  ·  ",flags.Select(k=>messages[k])),
                19,flags.Length==0?"#006D66":"#A1441D",true));
            var axial=doc.Obj("axial_only");
            if(axial!=null){
                Heading("Axial test estimate   /   "+(axial.Text("extrapolated")=="True"?"extrapolated":"in range"));
                Line(N(axial.Number("force_n")/1000)+" kN at "+N(doc.Obj("fit").Number("interference_um"))+" µm overlap");
                if(study){
                    // Read measured outcomes only after the CLI returns a prediction.
                    var observed=Data.Read(Data.Load(Data.Local("Examples/retention-observed.json")));
                    var pairs=observed.Items("fresh_um_kn").Cast<System.Collections.IEnumerable>().Select(p=>p.Cast<object>().ToArray());
                    var point=pairs.FirstOrDefault(p=>Convert.ToDouble(p[0])==Value("interference_um"));
                    if(point!=null){
                        var measured=Convert.ToDouble(point[1]);
                        double error=100*(axial.Number("force_n")/1000/measured-1);
                        Comparison="Measured "+N(measured)+" kN   ·   "+(error>0?"+":"")+N(error)+"% error";
                        Line(Comparison);
                        doc.Add("comparison",new Json{{"source",observed.Text("source")},{"fresh_kn",measured},{"error_pct",error}});
                    }
                    Line("S355   ·   Try 45, 60, 75, 85, 100 or 115 µm and calculate again.");
                }
                Line("Fresh axial tests only. Excluded from torque and length calculations.");
            }
            Heading("Elastic model");
            Line("Smoothing allowance    "+N(estimate.Number("smoothing_um"))+" µm");
            Line("Pressure    "+Range(estimate,"pressure_mpa")+" MPa");
            Line("Axial alone    "+Range(current,"axial_limit_n")+" N");
            Line("Torque alone    "+Range(current,"torque_limit_nm")+" N·m");
            Line("Combined demand    "+N(current.Number("required_n"))+" N");
            Line("Grip margin    "+N(current.Number("grip_margin_n"))+" N");
            Line("Stress screen    "+N(current.Number("yield_screen_mpa"))+" MPa");
            if(flags.Length!=0){
                Heading("Length search");
                if(next==null)Line("No longer engagement meets both checks within the cap.");
                else{
                    Line(N(next.Number("length_mm"))+" mm gives "+N(next.Number("grip_margin_n"))+" N of grip margin. Recheck available space.");
                    var use=Btn("Use "+N(next.Number("length_mm"))+" mm in worksheet",()=>{Boxes["length_mm"].Text=Data.F(next.Number("length_mm"));Calculate();});
                    Frame(use);results.Children.Add(use);
                }
            }
            Heading("Elastic response if the hub holds");
            Line("Shaft twist    "+N(estimate.Number("shaft_twist_deg"))+"°");
            Line("Play plus twist on reversal    "+N(estimate.Number("reversal_span_deg"))+"°");
            Line("Advisory only. No approval for wear, local yielding, fatigue or impact. Zero Rz omits smoothing.");
        }
        void Save(){
            if(Report==null)return;
            var d=new SaveFileDialog{Title="Save new shaft report",Filter="JSON report|*.json",FileName="shaft-loads.json"};
            if(d.ShowDialog(Window)!=true)return;
            try{Data.Save(d.FileName,Data.Stringify(Report),false);}
            catch(Exception e){MessageBox.Show(Window,e.Message,"Choose a new filename");}
        }
    }
}
}
