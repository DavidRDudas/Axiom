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
    sealed class PairedCalibration {
        readonly Studio host;
        internal readonly Window Window;
        internal readonly ComboBox Samples=new ComboBox(),Sensor=new ComboBox();
        internal readonly CheckBox Match=new CheckBox{Content="Require the same construction",Margin=new Thickness(0,10,0,6)};
        internal readonly Dictionary<string,TextBox> Fields=new Dictionary<string,TextBox>();
        readonly StackPanel form=new StackPanel(),results=new StackPanel();
        readonly Button save;
        readonly Json[] cases;
        readonly TextBlock note;
        bool loading,edited;
        Json selected;
        internal Json Report;
        static string F(double value){return value.ToString("#,0.###",CultureInfo.InvariantCulture);}
        static void Title(Panel panel,string text){
            var h=T(text,15,"#006B64",true);h.Margin=new Thickness(0,10,0,5);panel.Children.Add(h);
        }
        static ScrollViewer Scroll(UIElement item){
            return new ScrollViewer{Content=item,VerticalScrollBarVisibility=ScrollBarVisibility.Auto,HorizontalScrollBarVisibility=ScrollBarVisibility.Disabled};
        }
        Panel Row(){var row=new UniformGrid{Rows=1};form.Children.Add(row);return row;}
        void Input(Panel panel,string id,string label,int height=0){
            var cell=new StackPanel{Margin=new Thickness(0,0,9,5)};
            var field=new TextBox{Margin=new Thickness(0,3,0,0)};
            if(height>0){
                field.Height=height;field.AcceptsReturn=true;field.VerticalContentAlignment=VerticalAlignment.Top;
                field.VerticalScrollBarVisibility=ScrollBarVisibility.Auto;
            }
            field.TextChanged+=(s,e)=>Changed();
            cell.Children.Add(T(label,12,"#445E77",true));cell.Children.Add(field);
            Fields.Add(id,field);panel.Children.Add(cell);
        }
        internal PairedCalibration(Studio studio){
            host=studio;
            cases=Data.Read(Data.Load(Data.Local("Examples/calibration-cases.json"))).Items("cases").Cast<Json>().ToArray();
            var root=new DockPanel();
            Window=host.Dialog("Axiom Studio    /    Paired calibration",Math.Min(1070,SystemParameters.WorkArea.Width-40),
                Math.Min(808,SystemParameters.WorkArea.Height-42),new Border{Background=B("#FFFFFF"),Padding=new Thickness(20,15,20,15),Child=root});
            Window.MinWidth=800;Window.MinHeight=540;
            var header=new DockPanel{Margin=new Thickness(0,0,0,12)};
            DockPanel.SetDock(header,Dock.Top);root.Children.Add(header);
            Samples.ItemsSource=cases.Select(c=>c.Text("id")+"     /     "+c.Text("group")+(c.Text("group").EndsWith("%")?" cork":"")).ToArray();
            Samples.MinWidth=220;Samples.VerticalAlignment=VerticalAlignment.Center;
            DockPanel.SetDock(Samples,Dock.Right);header.Children.Add(Samples);
            var intro=new StackPanel();header.Children.Add(intro);
            intro.Children.Add(T("Paired calibration",23,"#19344C",true));
            intro.Children.Add(T("Estimate axial release from a radial measurement and independent reference tests.",13,"#52697B"));
            var footer=new StackPanel{Orientation=Orientation.Horizontal,Margin=new Thickness(0,12,0,0)};
            DockPanel.SetDock(footer,Dock.Bottom);root.Children.Add(footer);
            var run=Btn("Estimate",Predict);Accent(run);run.IsDefault=true;
            var reset=Btn("Restore case",LoadCase);Frame(reset);
            save=Btn("Save report",Save);Frame(save);
            var close=Btn("Close",()=>Window.Close());Frame(close);close.IsCancel=true;
            foreach(var b in new[]{run,reset,save,close}){b.Margin=new Thickness(0,0,8,0);footer.Children.Add(b);}
            var cols=new UniformGrid{Columns=2,Rows=1};root.Children.Add(cols);cols.Children.Add(Scroll(form));
            cols.Children.Add(new Border{Background=B("#F0F5F7"),CornerRadius=new CornerRadius(10),
                Padding=new Thickness(18,10,18,14),Margin=new Thickness(10,0,0,0),Child=Scroll(results)});
            Title(form,"Radial measurement");
            Sensor.ItemsSource=new[]{"Split fixture reaction   /   N","Integrated normal load   /   N","Mean pressure   /   MPa","Outer hoop strain   /   µε"};
            Sensor.Margin=new Thickness(0,0,9,4);form.Children.Add(Sensor);
            note=T("",12,"#496174");form.Children.Add(note);
            var geom=Row();
            Input(geom,"bore_mm","Bore Ø  ·  mm");Input(geom,"length_mm","Length  ·  mm");
            Input(geom,"outer_mm","Hub Ø  ·  mm");Input(geom,"modulus_mpa","E  ·  MPa");
            Title(form,"Target and absolute reading errors");
            var target=Row();
            Input(target,"id","Target ID");Input(target,"radial","Reading");Input(target,"radial_error","Radial ±");Input(target,"release_error_n","Axial ± N");
            Title(form,"Reference tests");
            Input(form,"pairs","One line per test      /      ID     radial reading     axial release N",176);
            form.Children.Add(T("Use 3 to 128 independent rows with the same fixture, geometry, surface and dwell conditions. Radial values and errors use the selected sensor units.",12,"#496174"));
            form.Children.Add(Match);
            form.Children.Add(T("For published cases, this also excludes other construction types. An unsupported group has no estimate.",12,"#496174"));
            Match.Checked+=(s,e)=>LoadCase();Match.Unchecked+=(s,e)=>LoadCase();
            Sensor.SelectionChanged+=(s,e)=>{
                if(loading)return;
                loading=true;
                foreach(var key in new[]{"radial","radial_error","pairs","release_error_n"})Fields[key].Clear();
                SetupSensor();loading=false;Changed();
            };
            Samples.SelectionChanged+=(s,e)=>LoadCase();
            Samples.SelectedIndex=0;
        }
        void SetupSensor(){
            var kind=Sensor.SelectedIndex;
            foreach(var k in new[]{"bore_mm","length_mm"})Fields[k].IsEnabled=kind>=2;
            foreach(var k in new[]{"outer_mm","modulus_mpa"})Fields[k].IsEnabled=kind==3;
            note.Text=new[]{"One half of a cylindrical bore under uniform pressure.",
                "Sum of the magnitudes of normal forces over the whole interface.",
                "Assumes uniform pressure on a cylinder. Enter dimensions below.",
                "Elastic open sleeve with free ends and zero axial stress. Use tensile strain above the unloaded reading."}[kind];
            note.Margin=new Thickness(0,0,10,7);
        }
        void Clear(){Report=null;results.Children.Clear();save.IsEnabled=false;}
        void Changed(){
            if(loading)return;
            edited=true;Match.IsEnabled=false;Clear();
            results.Children.Add(T("Inputs changed. Estimate again to see a private result. Restore the case to reattach the study.",14));
        }
        void LoadCase(){
            if(loading)return;
            loading=true;selected=cases[Samples.SelectedIndex];edited=false;Match.IsEnabled=true;
            var req=selected.Obj("request");
            Sensor.SelectedIndex=0;SetupSensor();
            foreach(var f in Fields.Values)f.Clear();
            foreach(var k in new[]{"id","radial"})Fields[k].Text=req.Obj("target").Text(k);
            foreach(var k in new[]{"radial_error","release_error_n"})Fields[k].Text=req.Text(k);
            var same=selected.Items("same_ids").Cast<string>().ToArray();
            var refs=req.Items("references").Cast<Json>().Where(r=>Match.IsChecked!=true||same.Contains(r.Text("id")));
            Fields["pairs"].Text=String.Join("\r\n",refs.Select(r=>r.Text("id")+"   "+r.Text("radial")+"   "+r.Text("release_n")));
            loading=false;Predict();
        }
        double Read(string name){return Data.Parse(Fields[name].Text);}
        Json Request(){
            object sensor;
            int mode=Sensor.SelectedIndex;
            if(mode<2)sensor=mode==0?"split_n":"normal_n";
            else{
                var dimensions=new Json{{"bore_mm",Read("bore_mm")},{"length_mm",Read("length_mm")}};
                if(mode==3){dimensions["outer_mm"]=Read("outer_mm");dimensions["modulus_mpa"]=Read("modulus_mpa");}
                sensor=new Json{{mode==2?"pressure_mpa":"hoop_microstrain",dimensions}};
            }
            var pairs=new List<Json>();
            foreach(string line in Fields["pairs"].Text.Split(new[]{'\r','\n'},StringSplitOptions.RemoveEmptyEntries)){
                if(line.Trim()=="")continue;
                var values=line.Split(new[]{' ','\t',','},StringSplitOptions.RemoveEmptyEntries);
                if(values.Length!=3)throw new ArgumentException("Each row needs an ID, a radial reading and an axial force.");
                pairs.Add(new Json{{"id",values[0]},{"radial",Data.Parse(values[1])},{"release_n",Data.Parse(values[2])}});
            }
            return new Json{{"sensor",sensor},{"target",new Json{{"id",Fields["id"].Text.Trim()},{"radial",Read("radial")}}},
                {"references",pairs},{"radial_error",Read("radial_error")},{"release_error_n",Read("release_error_n")}};
        }
        internal void Predict(){
            Clear();
            try{
                if(!edited&&Match.IsChecked==true&&selected.Items("same_ids").Length<3){
                    Title(results,"No matching reference tests");
                    results.Children.Add(T("This study supplies fewer than three matching references outside the selected group. Uncheck the filter to inspect the cross-material error.",14,"#934320"));
                    return;
                }
                var engine=host.engine;engine.Begin();
                string file=engine.Input(Data.Stringify(Request()),".json");
                try{Report=engine.Run("calibrate",file);}finally{File.Delete(file);}
                var p=Report.Obj("prediction");
                Title(results,"Conditional axial estimate");
                var predicted=p.Number("release_n");
                results.Children.Add(T(F(predicted)+" N",28,"#163952",true));
                Metric("Instrument range",Range(p,"reading_bounds_n"));
                Metric("Reference range",Range(p,"reference_range_n"));
                results.Children.Add(T("The first range varies only the reading errors you entered. The second uses the lowest and highest reference ratios at the target load. Neither has a confidence level.",12,"#496174"));
                if(!edited){
                    var observed=selected.Number("observed_n");
                    var comparison=new Json{{"id",selected.Text("id")},{"held_out",selected.Text("group")},
                        {"same_construction",Match.IsChecked==true},{"source",selected.Text("source")},{"observed_n",observed},
                        {"scope","Chart estimates of group medians. Plunger displacement proxy."}};
                    Report["comparison"]=comparison;
                    Title(results,"Published group   /   "+selected.Text("id"));
                    Metric("Displacement force   ≈",F(observed)+" N");
                    Metric("Absolute error",F(Math.Abs(predicted/observed-1)*100)+"%","#984118");
                    if(selected.Items("same_ids").Length==0)
                        results.Children.Add(T("No reference shares this construction. Transfer is exploratory.",13,"#984118",true));
                    results.Children.Add(T("Approximate box plot medians. Groups are matched by type. Individual tests are unpaired. The axial test uses a plunger.",12,"#496174"));
                    results.Children.Add(T(selected.Text("source"),12,"#496174"));
                }
                Title(results,"Calibration details");
                Metric("Reference groups or tests",p.Items("contributions").Length.ToString());
                Metric("Integrated normal load",F(p.Number("normal_load_n"))+" N");
                if(p.Text("mean_pressure_mpa")!="")Metric("Mean pressure",F(p.Number("mean_pressure_mpa"))+" MPa");
                Metric("Median effective friction",F(p.Number("median_friction")));
                if(p.Items("warnings").Contains("OUTSIDE_REFERENCE_LOADS"))
                    results.Children.Add(T("Target load is outside the reference range.",13,"#984118",true));
                results.Children.Add(T("Requires the target’s radial reading. Experimental estimate only.",12,"#496174"));
                save.IsEnabled=true;
            }catch(Exception ex){Clear();results.Children.Add(T(ex.Message,14,"#983619",true));}
        }
        static string Range(Json p,string key){
            var v=p.Items(key).Select(x=>F(Convert.ToDouble(x,CultureInfo.InvariantCulture))).ToArray();
            return v[0]+" – "+v[1]+" N";
        }
        void Metric(string name,string value,string color="#193F57"){
            var row=new DockPanel{Margin=new Thickness(0,3,0,3)};
            var label=T(value,14,color,true);DockPanel.SetDock(label,Dock.Right);
            row.Children.Add(label);row.Children.Add(T(name,13,"#456275"));results.Children.Add(row);
        }
        void Save(){
            if(Report==null)return;
            var d=new SaveFileDialog{Title="Save paired estimate",Filter="JSON report|*.json",FileName="paired-report.json"};
            if(d.ShowDialog(Window)!=true)return;
            try{Data.Save(d.FileName,Data.Stringify(Report),false);}
            catch(Exception e){MessageBox.Show(Window,e.Message,"Choose a new filename");}
        }
    }
}
}
