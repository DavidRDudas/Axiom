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
    sealed class RemovalTests {
        readonly Studio host;
        internal readonly Window Window;
        internal readonly ComboBox Samples=new ComboBox();
        internal readonly Dictionary<string,TextBox> Fields=new Dictionary<string,TextBox>();
        readonly Json[] samples;
        readonly StackPanel form=new StackPanel(),results=new StackPanel();
        readonly Button save;
        internal Json Report;
        Json sample;
        bool filling,edited,metal;
        static string F(double n){return n.ToString("#,0.###",CultureInfo.InvariantCulture);}
        static void Heading(Panel p,string text){
            var t=T(text,15,"#006D66",true);t.Margin=new Thickness(0,10,0,5);p.Children.Add(t);
        }
        static ScrollViewer Scroll(UIElement content){
            return new ScrollViewer{Content=content,VerticalScrollBarVisibility=ScrollBarVisibility.Auto,
                HorizontalScrollBarVisibility=ScrollBarVisibility.Disabled};
        }
        internal RemovalTests(Studio studio){
            host=studio;
            var root=new DockPanel();
            Window=host.Dialog("Axiom Studio    /    Removal tests",Math.Min(1060,SystemParameters.WorkArea.Width-32),
                Math.Min(795,SystemParameters.WorkArea.Height-36),new Border{Background=B("#FFFFFF"),Padding=new Thickness(22,16,22,16),Child=root});
            Window.MinWidth=790;Window.MinHeight=535;
            samples=Data.Read(Data.Load(Data.Local("Examples/removal-cases.json"))).Items("cases").Cast<Json>().ToArray();
            var header=new DockPanel{Margin=new Thickness(0,0,0,14)};
            DockPanel.SetDock(header,Dock.Top);root.Children.Add(header);
            Samples.ItemsSource=samples.Select(x=>x.Text("label")).ToArray();
            Samples.VerticalAlignment=VerticalAlignment.Center;Samples.MinWidth=280;
            DockPanel.SetDock(Samples,Dock.Right);header.Children.Add(Samples);
            var title=new StackPanel();header.Children.Add(title);
            title.Children.Add(T("Removal force",23,"#18354C",true));
            title.Children.Add(T("Experimental estimates   /   Select a case or edit its inputs.",13,"#52697B"));
            var footer=new StackPanel{Orientation=Orientation.Horizontal,Margin=new Thickness(0,14,0,0)};
            DockPanel.SetDock(footer,Dock.Bottom);root.Children.Add(footer);
            var run=Btn("Predict",Predict);Accent(run);run.IsDefault=true;
            var reset=Btn("Restore case",Select);Frame(reset);
            save=Btn("Save report",Save);Frame(save);
            var close=Btn("Close",()=>Window.Close());Frame(close);close.IsCancel=true;
            var paired=Btn("Paired calibration",()=>{var tool=new PairedCalibration(host);tool.Window.Owner=Window;tool.Window.ShowDialog();});Frame(paired);
            foreach(var b in new[]{run,reset,save,paired,close}){b.Margin=new Thickness(0,0,9,0);footer.Children.Add(b);}
            var columns=new UniformGrid{Rows=1,Columns=2};root.Children.Add(columns);
            columns.Children.Add(Scroll(form));
            columns.Children.Add(new Border{Child=Scroll(results),Background=B("#F0F5F7"),
                Padding=new Thickness(20,12,20,16),CornerRadius=new CornerRadius(12),Margin=new Thickness(10,0,0,0)});
            Samples.SelectionChanged+=(s,e)=>Select();
            Samples.SelectedIndex=25;
        }
        void Field(Panel p,string key,string label,string value,int height=0){
            var box=new TextBox{Text=value,Margin=new Thickness(0,4,10,8)};
            if(height>0){
                box.AcceptsReturn=true;box.Height=height;box.VerticalScrollBarVisibility=ScrollBarVisibility.Auto;
                box.VerticalContentAlignment=VerticalAlignment.Top;
            }
            box.TextChanged+=(s,e)=>{
                if(filling)return;
                edited=true;Clear();
                results.Children.Add(T("Inputs changed. Predict again or restore the case to view published measurements.",14));
            };
            var cell=new StackPanel();cell.Children.Add(T(label,12,"#456275",true));cell.Children.Add(box);
            p.Children.Add(cell);Fields.Add(key,box);
        }
        Panel Row(){
            var row=new UniformGrid{Rows=1};form.Children.Add(row);return row;
        }
        static string Lines(object[] pairs){
            return String.Join("\r\n",pairs.Select(row=>String.Join("   ",((System.Collections.IEnumerable)row)
                .Cast<object>().Select(x=>Convert.ToString(x,CultureInfo.InvariantCulture)))));
        }
        void Select(){
            filling=true;edited=false;form.Children.Clear();Fields.Clear();
            sample=samples[Samples.SelectedIndex];
            var r=sample.Obj("request");var contact=r.Obj("contact");
            var f=contact.Obj("fit")??contact.Obj("compression");metal=contact.Obj("fit")!=null;
            Heading(form,metal?"Cylindrical fit   /   mm":"Compliant insert   /   mm");
            var dims=Row();
            Field(dims,"d",metal?"Shaft Ø":"Free Ø",f.Text(metal?"diameter_mm":"free_mm"));
            Field(dims,"bore","Bore Ø",f.Text(metal?"bore_min_mm":"bore_mm"));
            Field(dims,"length","Contact length",f.Text("length_mm"));
            if(metal){
                var wall=Row();
                Field(wall,"inner_mm","Shaft inside Ø",f.Text("inner_mm"));
                Field(wall,"outer_mm","Hub outside Ø",f.Text("outer_mm"));
                foreach(string side in new[]{"shaft","hub"}){
                    var material=Row();var m=f.Obj(side);
                    Field(material,side+"E",side=="shaft"?"Shaft E  ·  MPa":"Hub E  ·  MPa",m.Text("modulus_mpa"));
                    Field(material,side+"Y","Yield MPa  ·  optional",m.Text("yield_mpa"));
                    Field(material,side+"v","Poisson ratio",m.Text("poisson"));
                }
                form.Children.Add(T("Keeps this case’s surface history, installation and dwell settings. Comparison uses the first cycle.",12,"#52697B"));
            }else{
                Heading(form,"Pressure curve");
                Field(form,"curve","Compression fraction     /     mean pressure in MPa",Lines(f.Items("curve")),112);
                bool synthetic=sample.Text("material")=="injected"||sample.Text("material")=="co-extruded";
                form.Children.Add(T(synthetic?"Exploratory use of a cork curve on a synthetic closure. Supply a measured curve for your material.":
                    "One pair per line, starting at 0   0. Use increasing strains and nondecreasing pressures. No strain extrapolation.",12,synthetic?"#913C17":"#52697B"));
            }
            Heading(form,"Axial friction");
            var friction=Row();
            Field(friction,"mu","Nominal coefficient",f.Text(metal?"friction_initial":"static_friction"));
            Field(friction,"weight","Reference weight  ·  0 to 1",r.Text("reference_weight"));
            Field(form,"refs","Reference pairs     /     total normal N     then     removal N",Lines(r.Items("references")),metal?120:76);
            form.Children.Add(T(metal?"Defaults to 19 steel references. Weight 0 keeps nominal friction. Check surface compatibility before transferring.":
                r.Items("references").Length>0?"Six external 24 h groups supply effective friction. Pressure is estimated. Weight 0 restores nominal friction.":
                "Optional. Supply 3 to 128 independent pairs. Friction affects axial removal only.",12,"#52697B"));
            filling=false;Predict();
        }
        double Number(string key){return Data.Parse(Fields[key].Text);}
        double[][] Pairs(string key){
            var rows=Fields[key].Text.Split(new[]{'\r','\n'},StringSplitOptions.RemoveEmptyEntries);
            return rows.Where(line=>line.Trim().Length>0).Select(line=>{
                var values=line.Split(new[]{' ','\t',','},StringSplitOptions.RemoveEmptyEntries);
                if(values.Length!=2)throw new ArgumentException("Use two numbers per line.");
                return values.Select(Data.Parse).ToArray();
            }).ToArray();
        }
        Json Request(){
            var r=Data.Read(Data.Stringify(sample.Obj("request")));
            var c=r.Obj("contact");
            var f=c.Obj("fit")??c.Obj("compression");
            f["length_mm"]=Number("length");
            if(metal){
                f["diameter_mm"]=Number("d");f["bore_min_mm"]=f["bore_max_mm"]=Number("bore");
                f["friction_initial"]=f["friction_run_in"]=Number("mu");
                foreach(string k in new[]{"inner_mm","outer_mm"})f[k]=Number(k);
                foreach(string side in new[]{"shaft","hub"}){
                    var m=f.Obj(side);m["modulus_mpa"]=Number(side+"E");
                    m["poisson"]=Number(side+"v");
                    if(Fields[side+"Y"].Text.Trim()=="")m.Remove("yield_mpa");else m["yield_mpa"]=Number(side+"Y");
                }
            }else{
                f["free_mm"]=Number("d");f["bore_mm"]=Number("bore");
                f["static_friction"]=Number("mu");f["curve"]=Pairs("curve");
            }
            r["references"]=Pairs("refs");r["reference_weight"]=Number("weight");
            return r;
        }
        void Clear(){Report=null;save.IsEnabled=false;results.Children.Clear();}
        internal void Predict(){
            Clear();
            try{
                var engine=host.engine;engine.Begin();
                string file=engine.Input(Data.Stringify(Request()),".json");
                try{Report=engine.Run("removal",file);}finally{File.Delete(file);}
                if(!edited){
                    var comparison=new Json();
                    foreach(var key in new[]{"label","source","endpoint","observed_n","comparison_n","samples","text_n","material"})
                        if(sample.ContainsKey(key))comparison[key]=sample[key];
                    Report["comparison"]=comparison;
                }
                ShowEstimate();save.IsEnabled=true;
            }catch(Exception e){Clear();results.Children.Add(T(e.Message,14,"#953918",true));}
        }
        void Metric(string name,string value,string color="#193F57"){
            var row=new DockPanel{Margin=new Thickness(0,3,0,3)};
            var label=T(value,14,color,true);DockPanel.SetDock(label,Dock.Right);
            row.Children.Add(label);row.Children.Add(T(name,13,"#456275"));results.Children.Add(row);
        }
        void Bar(string label,double force,double scale,string color){
            Metric(label,F(force)+" N",color);
            var grid=new Grid{Background=B("#DEEAEE"),Height=8,Margin=new Thickness(0,1,0,8)};
            var ratio=scale==0?0:force/scale;
            grid.ColumnDefinitions.Add(new ColumnDefinition{Width=new GridLength(ratio,GridUnitType.Star)});
            grid.ColumnDefinitions.Add(new ColumnDefinition{Width=new GridLength(1-ratio,GridUnitType.Star)});
            grid.Children.Add(new Border{Background=B(color)});results.Children.Add(grid);
        }
        void ShowEstimate(){
            var p=Report.Obj("prediction");var cycles=p.Items("cycles").Cast<Json>().ToArray();
            var c=cycles[0];var comparison=Report.Obj("comparison");
            bool radial=comparison.Text("endpoint")=="split_reaction_n";
            bool observed=comparison.Text("observed_n")!="";
            double predicted=c.Number(radial?"split_reaction_n":"release_n");
            double actual=observed?comparison.Number("observed_n"):0;
            double baseline=comparison.Text("comparison_n")==""?c.Number("original_release_n"):comparison.Number("comparison_n");
            double scale=Math.Max(predicted,Math.Max(actual,radial?0:baseline));
            Heading(results,radial?"Split fixture   /   radial force":"Axial removal   /   first cycle");
            results.Children.Add(T(F(predicted)+" N",29,"#163952",true));
            Bar("Axiom",predicted,scale,"#006F65");
            if(!radial&&(metal||comparison!=null||baseline!=predicted))
                Bar(comparison.Text("comparison_n")!=""?"Common friction  ·  0.20":"Nominal friction",baseline,scale,"#668095");
            if(observed){
                Bar("Measured",actual,scale,"#315692");
                Metric("Absolute error",F(Math.Abs(predicted-actual))+" N   /   "+F(100*Math.Abs(predicted/actual-1))+"%","#913C17");
            }else if(comparison!=null)results.Children.Add(T("No published force mean for this group.",13,"#913C17"));
            if(radial)results.Children.Add(T("The fixture measures force on one half of the bore. Axial removal was unmeasured.",13,"#52697B"));
            Heading(results,"Contact state");
            Metric("Mean pressure",F(c.Number("mean_pressure_mpa"))+" MPa");
            Metric("Integrated normal load",F(c.Number("normal_load_n"))+" N");
            if(!metal){
                Metric("Compression",F(100*c.Number("strain"))+"%");
                Metric(radial?"Axial estimate only":"Split fixture estimate",F(c.Number(radial?"release_n":"split_reaction_n"))+" N");
            }
            if(c.Text("effective_friction")!="")Metric("Effective axial friction",F(c.Number("effective_friction")));
            if(p.Text("reference_median")!=""){
                Metric("Median reference friction",F(p.Number("reference_median")));
                var range=c.Items("sensitivity_n").Select(x=>Convert.ToDouble(x,CultureInfo.InvariantCulture)).ToArray();
                Metric("Axial sensitivity",F(range[0])+" – "+F(range[1])+" N");
                results.Children.Add(T("Range over nominal and reference friction at fixed load. No statistical coverage guarantee.",12,"#52697B"));
            }
            for(int i=1;i<cycles.Length;i++)Metric("Axial removal   /   cycle "+(i+1),F(cycles[i].Number("release_n"))+" N");
            if(comparison!=null){
                Heading(results,metal?"Published specimen   /   development":radial?"Manufacturer batch   /   group mean":
                    comparison.ContainsKey("samples")?"Production sample   /   24 hours":"Commercial closures   /   group mean");
                if(comparison.Text("samples")!="")Metric("Table 1   /   "+comparison.Text("material"),comparison.Text("samples")+" tests");
                if(comparison.Text("text_n")!="")results.Children.Add(T("The authors’ text gives "+comparison.Text("text_n")+" N. The comparison uses their Table 1.",12,"#913C17"));
                results.Children.Add(T(comparison.Text("source"),12,"#496174"));
            }
            if(p.Items("warnings").Length>0){
                Heading(results,"Model notes");
                results.Children.Add(T(String.Join("   ·   ",p.Items("warnings").Select(x=>x.ToString().Replace('_',' ').ToLowerInvariant())),12,"#84411D"));
            }
        }
        void Save(){
            if(Report==null)return;
            var d=new SaveFileDialog{Title="Save removal estimate",Filter="JSON report|*.json",FileName="removal-report.json"};
            if(d.ShowDialog(Window)!=true)return;
            try{Data.Save(d.FileName,Data.Stringify(Report),false);}
            catch(Exception e){MessageBox.Show(Window,e.Message,"Choose a new filename");}
        }
    }
}
}
