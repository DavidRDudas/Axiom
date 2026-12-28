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
    sealed class ResonatorPlanner {
        readonly Studio host;
        internal readonly Window Window;
        internal readonly ComboBox Samples=new ComboBox();
        internal readonly Dictionary<string,TextBox> Fields=new Dictionary<string,TextBox>();
        readonly StackPanel form=new StackPanel(),results=new StackPanel();
        readonly Button save,open,run,stress;
        bool loading,edited;
        internal string Proposed;
        internal Json Report;
        static string F(double value){return value.ToString("#,0.###",CultureInfo.InvariantCulture);}
        static void Title(Panel panel,string text){
            var h=T(text,15,"#006B64",true);h.Margin=new Thickness(0,10,0,5);panel.Children.Add(h);
        }
        static ScrollViewer Scroll(UIElement item){
            return new ScrollViewer{Content=item,VerticalScrollBarVisibility=ScrollBarVisibility.Auto,HorizontalScrollBarVisibility=ScrollBarVisibility.Disabled};
        }
        Panel Row(){var row=new UniformGrid{Rows=1};form.Children.Add(row);return row;}
        void Input(Panel panel,string id,string label){
            var cell=new StackPanel{Margin=new Thickness(0,0,9,5)};
            var field=new TextBox{Margin=new Thickness(0,3,0,0)};
            field.TextChanged+=(s,e)=>Changed();
            cell.Children.Add(T(label,12,"#445E77",true));cell.Children.Add(field);
            Fields.Add(id,field);panel.Children.Add(cell);
        }
        internal ResonatorPlanner(Studio studio){
            host=studio;
            var root=new DockPanel();
            Window=host.Dialog("Axiom Studio    /    Assembly design",Math.Min(1130,SystemParameters.WorkArea.Width-40),
                Math.Min(866,SystemParameters.WorkArea.Height-42),new Border{Background=B("#FFFFFF"),Padding=new Thickness(20,15,20,15),Child=root});
            Window.MinWidth=800;Window.MinHeight=540;
            var header=new DockPanel{Margin=new Thickness(0,0,0,12)};
            DockPanel.SetDock(header,Dock.Top);root.Children.Add(header);
            Samples.ItemsSource=new[]{"Balanced   /   55 Hz","Lightest feasible","Favor tuning accuracy","Test rig   /   54 Hz","Test rig   /   55 Hz","Test rig   /   56 Hz","Test rig   /   57 Hz"};
            Samples.MinWidth=220;Samples.VerticalAlignment=VerticalAlignment.Center;
            DockPanel.SetDock(Samples,Dock.Right);header.Children.Add(Samples);
            var intro=new StackPanel();header.Children.Add(intro);
            intro.Children.Add(T("Assembly design",23,"#19344C",true));
            intro.Children.Add(T("Tune a flexure assembly for frequency, mass and clearance.",13,"#52697B"));
            var footer=new StackPanel{Orientation=Orientation.Horizontal,Margin=new Thickness(0,12,0,0)};
            DockPanel.SetDock(footer,Dock.Bottom);root.Children.Add(footer);
            run=Btn("Redesign",Predict);Accent(run);run.IsDefault=true;
            var reset=Btn("Restore case",LoadCase);Frame(reset);
            save=Btn("Save report",Save);Frame(save);
            open=Btn("Open proposal",()=>{Proposed=Report.Text("source");Window.Close();});Frame(open);
            stress=Btn("+20% load",IncreaseLoad);Frame(stress);
            stress.ToolTip="Start from the selected design, raise the tip load by 20% and redesign";
            var close=Btn("Close",()=>Window.Close());Frame(close);close.IsCancel=true;
            foreach(var b in new[]{run,reset,stress,save,open,close}){b.Margin=new Thickness(0,0,8,0);footer.Children.Add(b);}
            var cols=new UniformGrid{Columns=2,Rows=1};root.Children.Add(cols);cols.Children.Add(Scroll(form));
            cols.Children.Add(new Border{Background=B("#F0F5F7"),CornerRadius=new CornerRadius(10),
                Padding=new Thickness(18,10,18,14),Margin=new Thickness(10,0,0,0),Child=Scroll(results)});
            Title(form,"Design brief");
            AddRow("target_hz","Target Hz","band_hz","Band ± Hz","grams_per_hz","Penalty g/Hz","budget","Trial budget");
            AddRow("tip_load_n","Tip load N","min_gap_mm","Min gap mm","max_mass_g","Max mass g");
            AddRow("max_stress_mpa","Max stress MPa","clamp_capacity_nmm","Clamp limit N·mm","max_height_mm","Height limit mm");
            Title(form,"Reference blade and magnets");
            AddRow("blade.span_mm","Span mm","blade.mass_g","Free mass g","blade.width_mm","Width mm","blade.thickness_mm","Thickness mm");
            AddRow("blade.modulus_mpa","Modulus MPa","blade.bare_hz","Bare Hz (optional)","disk.mass_g","One disk g");
            AddRow("disk.diameter_mm","Disk diameter mm","disk.thickness_mm","Disk thickness mm");
            Title(form,"Starting assembly");
            AddRow("span_mm","Span mm","station_mm","Position mm","pairs","Pairs","spacer_mm","Spacer mm");
            Title(form,"Catalog   /   increasing values separated by spaces");
            AddRow("spans_mm","Free spans mm","pair_counts","Disk pair counts");
            AddRow("stations_mm","Positions from clamp mm");
            AddRow("spacers_mm","Spacer heights mm");
            form.Children.Add(T("Penalty is the extra mass in grams you would accept to eliminate 1 Hz of error. Clear Bare Hz to use nominal stiffness.",12,"#496174"));
            Samples.SelectionChanged+=(s,e)=>LoadCase();
            Samples.SelectedIndex=0;
        }
        void AddRow(params string[] items){
            var row=Row();for(int i=0;i<items.Length;i+=2)Input(row,items[i],items[i+1]);
        }
        static Json DefaultBrief(){return Data.Read(Data.Load(Data.Local("Examples/resonator.json")));}
        void Clear(){
            Report=null;results.Children.Clear();save.IsEnabled=stress.IsEnabled=open.IsEnabled=false;
        }
        void Changed(){
            if(loading)return;
            edited=true;Clear();
            results.Children.Add(T("Inputs changed. Choose Redesign for a new result. Restore the case to see its physical comparison.",14));
        }
        static string Str(object v){return Convert.ToString(v,CultureInfo.InvariantCulture);}
        void LoadCase(){
            loading=true;edited=false;
            var q=DefaultBrief();
            foreach(var name in new[]{"limits","start","blade","disk","catalog"}){
                var prefix=name=="blade"||name=="disk"?name+".":"";
                foreach(var pair in q.Obj(name)){
                    Fields[prefix+pair.Key].Text=name=="catalog"?String.Join(" ",q.Obj(name).Items(pair.Key).Select(Str)):Str(pair.Value);
                }
            }
            var i=Samples.SelectedIndex;
            Fields["budget"].Text=q.Text("budget");
            Fields["grams_per_hz"].Text=i==1?"0":i==2?"10000":q.Text("grams_per_hz");
            if(i>=3){
                Fields["target_hz"].Text=(51+i).ToString();
                Fields["spans_mm"].Text=Fields["span_mm"].Text="140";
                Fields["pair_counts"].Text="1";
            }
            loading=false;Predict();
        }
        static int Whole(string text){
            int v;if(!Int32.TryParse(text,NumberStyles.Integer,CultureInfo.InvariantCulture,out v))throw new ArgumentException("Enter whole numbers for pair counts and budget.");
            return v;
        }
        Json Request(){
            var q=DefaultBrief();
            foreach(var name in new[]{"limits","start","blade","disk","catalog"}){
                var prefix=name=="blade"||name=="disk"?name+".":"";
                var obj=q.Obj(name);
                foreach(var key in obj.Keys.ToArray()){
                    var raw=Fields[prefix+key].Text.Trim();
                    if(name=="catalog"){
                        var values=raw.Split(new[]{' ','\t'},StringSplitOptions.RemoveEmptyEntries);
                        if(key=="pair_counts")obj[key]=values.Select(Whole).ToArray();
                        else obj[key]=values.Select(Data.Parse).ToArray();
                    }else if(key=="pairs")obj[key]=Whole(raw);
                    else if(key=="bare_hz"&&raw=="")obj[key]=null;
                    else obj[key]=Data.Parse(raw);
                }
            }
            q["grams_per_hz"]=Data.Parse(Fields["grams_per_hz"].Text);
            q["budget"]=Whole(Fields["budget"].Text);
            return q;
        }
        internal void IncreaseLoad(){
            if(!stress.IsEnabled)return;
            var d=Report.Obj("prediction").Obj("selected").Obj("design");
            var next=Report.Obj("request").Obj("limits").Number("tip_load_n")*1.2;
            loading=true;
            foreach(var pair in d)Fields[pair.Key].Text=Str(pair.Value);
            Fields["tip_load_n"].Text=Data.F(next);
            loading=false;edited=true;Predict();
        }
        internal void Predict(){
            Clear();
            try{
                var engine=host.engine;engine.Begin();
                string path=engine.Input(Data.Stringify(Request()),".json");
                try{Report=engine.Run("resonator",path);}finally{File.Delete(path);}
                Display();save.IsEnabled=true;
            }catch(Exception e){Clear();results.Children.Add(T(e.Message,14,"#983619",true));}
        }
        static string State(Json design){
            return F(design.Number("span_mm"))+" / "+F(design.Number("station_mm"))+" / "+design.Text("pairs")+" / "+F(design.Number("spacer_mm"));
        }
        static string Label(Json f){
            return f.Text("code").ToLowerInvariant().Replace('_',' ')+"   "+F(f.Number("value"))+"   (limit "+F(f.Number("limit"))+")";
        }
        void Display(){
            var p=Report.Obj("prediction");var first=p.Obj("baseline");var best=p.Obj("selected");
            var status=Report.Text("status");
            if(status=="candidate"){
                var d=best.Obj("design");
                Title(results,"Selected assembly   /   "+Report.Obj("geometry").Items("parts").Length+" parts");
                results.Children.Add(T(F(best.Number("frequency_hz"))+" Hz     "+F(best.Number("mass_g"))+" g",24,"#123D54",true));
                Metric("Span / position / pairs / spacer",State(d),"#006B64");
                Metric("Tip displacement",F(best.Number("tip_mm"))+" mm");
                Metric("Smallest loaded gap",F(Math.Min(best.Number("tip_gap_mm"),best.Number("stack_gap_mm")))+" mm");
                Metric("Bending stress / moment",F(best.Number("stress_mpa"))+" MPa   /   "+F(best.Number("root_moment_nmm"))+" N·mm");
                open.IsEnabled=Report.Text("source").Length>0;
                stress.IsEnabled=Report.Obj("request").Obj("limits").Number("tip_load_n")>0&&Report.Obj("request").Obj("limits").Number("tip_load_n")*1.2<=100;
                if(!edited&&d.Number("span_mm")==140&&d.Number("pairs")==1){
                    var data=Data.Read(Data.Load(Data.Local("Examples/resonator-observed.json")));
                    foreach(System.Collections.IList pair in data.Items("station_mm_and_hz")){
                        if(Convert.ToDouble(pair[0])!=d.Number("station_mm"))continue;
                        var measured=Convert.ToDouble(pair[1]);
                        Metric("Published frequency",F(measured)+" Hz","#006B64");
                        results.Children.Add(T("Same free blade and disk loading. The study used its own clamp. Bare frequency supplied.",12,"#496174"));
                        Report["comparison"]=new Json{{"measured_hz",measured},{"source",data.Text("source")}};
                    }
                }
            }else{
                Title(results,status=="budget"?"Trial budget exhausted":"No design meets every limit");
                results.Children.Add(T(status=="budget"?"Increase the budget to finish the search. Partial results cannot be opened.":"Check the closest trial and adjust the limits or catalog.",14,"#923E27",true));
            }
            Metric("Feasible / evaluated / catalog",p.Text("feasible")+" / "+p.Text("evaluated")+" / "+p.Text("possible"));
            Title(results,"Initial diagnosis   /   "+F(first.Number("frequency_hz"))+" Hz");
            if(first.Items("failures").Length==0)results.Children.Add(T("Initial design meets the limits.",13,"#496174"));
            foreach(Json f in first.Items("failures"))Metric(Label(f),f.Text("remedy"),"#934320");
            if(p.Items("pareto").Length>0){
                Title(results,"Trade-offs   /   mass and absolute tuning error");
                foreach(Json item in p.Items("pareto").Take(30))Metric(State(item.Obj("design")),F(item.Number("mass_g"))+" g     "+F(item.Number("error_hz"))+" Hz");
                if(p.Items("pareto").Length>30)results.Children.Add(T("First 30 shown. Save the report for the complete list.",12));
            }
            var path=p.Items("trace").Cast<Json>().ToArray();
            Title(results,status=="candidate"?"Redesign history":"Closest trial history");
            foreach(var step in path)
                Metric(step.Text("edit")+(step.Items("failures").Length>0?"  *":""),State(step.Obj("design"))+"     "+F(step.Number("frequency_hz"))+" Hz");
            results.Children.Add(T("* Trial failed at least one limit. Only the selected design is proposed.",12,"#496174"));
            if(status!="candidate"){
                foreach(Json f in path.Last().Items("failures"))Metric(Label(f),f.Text("remedy"),"#934320");
            }
            results.Children.Add(T("Static tip load and first bending mode only. No dynamic clearance, fatigue or attachment approval. Rerun after changing geometry.",12,"#924125",true));
        }
        void Metric(string name,string value,string color="#193F57"){
            var row=new DockPanel{Margin=new Thickness(0,3,8,3)};
            var label=T(value,14,color,true);DockPanel.SetDock(label,Dock.Right);
            row.Children.Add(label);row.Children.Add(T(name,13,"#456275"));results.Children.Add(row);
        }
        void Save(){
            if(Report==null)return;
            var d=new SaveFileDialog{Title="Save assembly design report",Filter="JSON report|*.json",FileName="resonator-report.json"};
            if(d.ShowDialog(Window)!=true)return;
            try{Data.Save(d.FileName,Data.Stringify(Report),false);}
            catch(Exception e){MessageBox.Show(Window,e.Message,"Choose a new filename");}
        }
    }
}
}
