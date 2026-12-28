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
    sealed class MetalPlanner {
        readonly Studio host;
        internal readonly Window Window;
        internal readonly ComboBox Samples=new ComboBox();
        internal readonly Dictionary<string,TextBox> Fields=new Dictionary<string,TextBox>();
        readonly StackPanel form=new StackPanel(),results=new StackPanel();
        readonly Button save,open,run;
        bool loading,edited;
        bool Fit {get{return Samples.SelectedIndex==0;}}
        internal string Proposed;
        string initialHistory;
        readonly Json[] cases;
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
                field.HorizontalScrollBarVisibility=ScrollBarVisibility.Auto;
            }
            field.TextChanged+=(s,e)=>Changed();
            cell.Children.Add(T(label,12,"#445E77",true));cell.Children.Add(field);
            Fields.Add(id,field);panel.Children.Add(cell);
        }
        internal MetalPlanner(Studio studio){
            host=studio;
            cases=Data.Read(Data.Load(Data.Local("Examples/preload-cases.json"))).Items("cases").Cast<Json>().ToArray();
            var root=new DockPanel();
            Window=host.Dialog("Axiom Studio    /    Metal design",Math.Min(1070,SystemParameters.WorkArea.Width-40),
                Math.Min(808,SystemParameters.WorkArea.Height-42),new Border{Background=B("#FFFFFF"),Padding=new Thickness(20,15,20,15),Child=root});
            Window.MinWidth=800;Window.MinHeight=540;
            var header=new DockPanel{Margin=new Thickness(0,0,0,12)};
            DockPanel.SetDock(header,Dock.Top);root.Children.Add(header);
            Samples.ItemsSource=new[]{"Automatic press fit"}.Concat(cases.Select(c=>c.Text("label"))).ToArray();
            Samples.MinWidth=220;Samples.VerticalAlignment=VerticalAlignment.Center;
            DockPanel.SetDock(Samples,Dock.Right);header.Children.Add(Samples);
            var intro=new StackPanel();header.Children.Add(intro);
            intro.Children.Add(T("Metal design",23,"#19344C",true));
            intro.Children.Add(T("Size a press fit or forecast installed bolt tension from earlier lots.",13,"#52697B"));
            var footer=new StackPanel{Orientation=Orientation.Horizontal,Margin=new Thickness(0,12,0,0)};
            DockPanel.SetDock(footer,Dock.Bottom);root.Children.Add(footer);
            run=Btn("Search",Predict);Accent(run);run.IsDefault=true;
            var reset=Btn("Restore case",LoadCase);Frame(reset);
            save=Btn("Save report",Save);Frame(save);
            open=Btn("Open proposal",()=>{Proposed=Report.Text("source");Window.Close();});Frame(open);
            var close=Btn("Close",()=>Window.Close());Frame(close);close.IsCancel=true;
            foreach(var b in new[]{run,reset,save,open,close}){b.Margin=new Thickness(0,0,8,0);footer.Children.Add(b);}
            var cols=new UniformGrid{Columns=2,Rows=1};root.Children.Add(cols);cols.Children.Add(Scroll(form));
            cols.Children.Add(new Border{Background=B("#F0F5F7"),CornerRadius=new CornerRadius(10),
                Padding=new Thickness(18,10,18,14),Margin=new Thickness(10,0,0,0),Child=Scroll(results)});
            Samples.SelectionChanged+=(s,e)=>LoadCase();Samples.SelectedIndex=0;
        }
        void Clear(){
            results.Children.Clear();Report=null;open.IsEnabled=save.IsEnabled=false;
        }
        void Changed(){
            if(loading)return;
            edited=true;Clear();
            results.Children.Add(T("Inputs changed. Run again to see your result. Restore the case to recover the original comparison.",14));
        }
        void Field(Panel row,string id,string label,object value){
            Input(row,id,label);Fields[id].Text=Convert.ToString(value,CultureInfo.InvariantCulture);
        }
        void Pair(Panel row,string id,string label,Json obj){
            var values=obj.Items(id);
            Field(row,id+"0",label+" min",values[0]);Field(row,id+"1",label+" max",values[1]);
        }
        static string JoinValues(IEnumerable<object> values){
            return String.Join("   ",values.Select(v=>Convert.ToString(v,CultureInfo.InvariantCulture)));
        }
        void LoadCase(){
            loading=true;edited=false;form.Children.Clear();Fields.Clear();
            open.Visibility=Fit?Visibility.Visible:Visibility.Collapsed;
            run.Content=Fit?"Search designs":"Forecast";
            if(Fit){
                var sample=Data.Read(Data.Load(Data.Local("Examples/fitplan.json")));
                var g=sample.Obj("search");var f=sample.Obj("friction").Obj("specified");
                Title(form,"Starting geometry   /   opposite-end push");
                var geom=Row();
                Field(geom,"d","Bore · mm",sample["diameter_mm"]);Field(geom,"D","Hub Ø · mm",sample["outer_mm"]);
                Field(geom,"l","Length · mm",sample["length_mm"]);Field(geom,"u","Overlap · µm",sample["overlap_um"]);
                var proc=Row();
                Field(proc,"tol","Total ± µm",sample["tolerance_um"]);Pair(proc,"seating_um","Seat µm",sample);
                Title(form,"Material and surface assumptions");
                foreach(var part in new[]{"shaft","hub"}){
                    var m=sample.Obj(part);var row=Row();
                    Field(row,part+"E",part=="shaft"?"Shaft E · MPa":"Hub E · MPa",m["modulus_mpa"]);
                    Field(row,part+"v","Poisson ratio",m["poisson"]);
                    Field(row,part+"y","Yield · MPa",m["yield_mpa"]);
                }
                var friction=Row();Field(friction,"mu","Friction",f["nominal"]);Pair(friction,"limits","Friction",f);
                Title(form,"Release window and maximum rest pressure");
                var goal=Row();Field(goal,"min","Minimum N",g["min_release_n"]);Field(goal,"max","Maximum N",g["max_release_n"]);
                Field(goal,"pressure","Pressure MPa",g["max_rest_mpa"]);
                Title(form,"Search interval   /   whole units");
                var bounds=Row();Pair(bounds,"lengths_mm","mm",g);Pair(bounds,"overlaps_um","µm",g);
                form.Children.Add(T("Length in mm. Diametral interference, combined tolerance and seating loss in µm. Limit of 4,096 combinations.",12,"#496174"));
            }else{
                var sample=cases[Samples.SelectedIndex-1].Obj("request");
                Title(form,"Installation   /   "+(sample.Text("procedure")=="snug_steel"?"Snug steel joint":"Skidmore calibrator"));
                Field(Row(),"assembly","Assembly",sample.Text("assembly"));
                Field(Row(),"target","Target lot ID",sample.Text("target_lot"));
                Field(Row(),"weeks","Outdoor exposure before installation · weeks",JoinValues(sample.Items("weeks")));
                Title(form,"Prior tests   /   one lot per line");
                Field(Row(),"grid","Weeks shared by reference lots",JoinValues(sample.Items("history").Select(v=>((System.Collections.IList)v)[0])));
                Input(Row(),"history","Lot ID followed by mean installed tension in kN at each week",108);
                var lots=new[]{sample}.Concat(sample.Items("other_lots").Cast<Json>());
                initialHistory=Fields["history"].Text=String.Join("\r\n",lots.Select(v=>v.Text("reference_lot",v.Text("id"))+"   "+
                    JoinValues(v.Items("history").Select(r=>F(Convert.ToDouble(((System.Collections.IList)r)[1]))))));
                form.Children.Add(T("Use matching products and test procedures. Values shown to 0.001 kN. Editing the history uses the typed precision. Separate values with spaces. Start reference histories at week zero. Lot IDs cannot include spaces.",12,"#496174"));
            }
            loading=false;Predict();
        }
        double N(string id){return Data.Parse(Fields[id].Text);}
        double[] Values(string id){return new[]{N(id+"0"),N(id+"1")};}
        int[] Grid(string id){
            return Values(id).Select(x=>{
                if(x!=Math.Truncate(x))throw new ArgumentException("Use whole numbers for the search limits.");
                return checked((int)x);
            }).ToArray();
        }
        Json Material(string id){return new Json{{"modulus_mpa",N(id+"E")},{"poisson",N(id+"v")},{"yield_mpa",N(id+"y")}};}
        static string[] Words(string line){return line.Split(new[]{' ','\t'},StringSplitOptions.RemoveEmptyEntries);}
        Json Request(){
            if(Fit){
                var specified=new Json{{"nominal",N("mu")},{"limits",Values("limits")}};
                var grid=new Json{{"lengths_mm",Grid("lengths_mm")},{"overlaps_um",Grid("overlaps_um")},
                    {"min_release_n",N("min")},{"max_release_n",N("max")},{"max_rest_mpa",N("pressure")}};
                return new Json{{"diameter_mm",N("d")},{"outer_mm",N("D")},{"length_mm",N("l")},{"overlap_um",N("u")},
                    {"shaft",Material("shaft")},{"hub",Material("hub")},{"tolerance_um",N("tol")},{"seating_um",Values("seating_um")},
                    {"friction",new Json{{"specified",specified}}},{"loading","push"},{"support","opposite_end"},{"search",grid}};
            }
            var weeks=Words(Fields["grid"].Text).Select(Data.Parse).ToArray();
            var lots=new List<Json>();
            var original=cases[Samples.SelectedIndex-1].Obj("request");
            var history=new[]{original}.Concat(original.Items("other_lots").Cast<Json>()).ToArray();
            foreach(var row in Fields["history"].Text.Split(new[]{'\r','\n'},StringSplitOptions.RemoveEmptyEntries)){
                var cols=Words(row);
                if(cols.Length!=weeks.Length+1)throw new ArgumentException("Each reference needs one ID and one mean per exposure week.");
                var values=Fields["history"].Text==initialHistory
                    ?history[lots.Count].Items("history").Select(r=>Convert.ToDouble(((System.Collections.IList)r)[1])).ToArray()
                    :cols.Skip(1).Select(Data.Parse).ToArray();
                lots.Add(new Json{{"id",cols[0]},{"history",weeks.Select((w,i)=>new[]{w,values[i]}).ToArray()}});
            }
            if(lots.Count==0)throw new ArgumentException("Add at least one prior lot.");
            return new Json{{"reference_lot",lots[0]["id"]},{"history",lots[0]["history"]},{"other_lots",lots.Skip(1).ToArray()},
                {"assembly",Fields["assembly"].Text},{"procedure",cases[Samples.SelectedIndex-1].Obj("request").Text("procedure")},
                {"weeks",Words(Fields["weeks"].Text).Select(Data.Parse).ToArray()},{"target_lot",Fields["target"].Text.Trim()}};
        }
        internal void Predict(){
            Clear();
            try{
                var engine=host.engine;engine.Begin();
                string file=engine.Input(Data.Stringify(Request()),".json");
                try{Report=engine.Run(Fit?"fitplan":"preload",file);}finally{File.Delete(file);}
                if(Fit)ShowDesign(Report.Obj("prediction"));else ShowBolts(Report.Obj("prediction"));
                save.IsEnabled=true;
            }catch(Exception e){Clear();results.Children.Add(T(e.Message,14,"#983619",true));}
        }
        static string Release(Json obj){
            return String.Join(" – ",obj.Items("release_range_n").Select(x=>F(Convert.ToDouble(x)/1000)))+" kN";
        }
        void ShowDesign(Json p){
            var start=p.Obj("baseline");var best=p.Obj("selected");
            Title(results,best==null?"No feasible candidate":"Shortest feasible engagement");
            if(best!=null){
                results.Children.Add(T(best.Text("length_mm")+" mm   /   "+best.Text("overlap_um")+" µm",27,"#143E56",true));
                results.Children.Add(T("Engagement length   /   diametral interference",13,"#52697B"));
            }
            Metric("Feasible designs",F(p.Number("feasible"))+" of "+F(p.Number("evaluated")));
            Metric("Starting release",Release(start));
            if(best!=null){
                Metric("Proposed release",Release(best),"#006B64");
                Metric("Max rest pressure",F(best.Number("max_rest_mpa"))+" MPa");
                Metric("Shaft stress bound",F(best.Number("shaft_stress_bound_mpa"))+" MPa");
                Metric("Hub stress bound",F(best.Number("hub_stress_bound_mpa"))+" MPa");
                open.IsEnabled=Report.Text("source").Length>0;
            }
            Title(results,"Rejections   /   reasons can overlap");
            foreach(var item in p.Obj("rejected"))Metric(item.Key.ToLowerInvariant().Replace('_',' '),F(Convert.ToDouble(item.Value)));
            results.Children.Add(T("The model assumes elastic, round parts and constant friction within the entered bounds. Check the design independently before manufacturing.",13,"#924125",true));
            if(best!=null)results.Children.Add(T("Open the proposal to edit both unloaded blanks, shown with a 5 mm gap. Repeat the search after changing dimensions.",13,"#496174"));
        }
        void ShowBolts(Json p){
            var observed=new object[0];
            if(!edited){
                var example=cases[Samples.SelectedIndex-1];observed=example.Items("observed");
                Report["comparison"]=new Json{{"observed_kn",observed},{"source",example.Text("source")}};
            }
            Title(results,"Installed tension   /   group mean in kN");
            var table=new UniformGrid{Columns=edited?3:4,Margin=new Thickness(0,6,0,10)};
            results.Children.Add(table);
            foreach(var h in new[]{"Week","Curve","Fresh","Test"}.Take(table.Columns))table.Children.Add(T(h,13,"#496174",true));
            int i=0;double curve=0,fresh=0;
            foreach(Json v in p.Items("estimates")){
                foreach(var k in new[]{"weeks","preload_kn","fresh_kn"})table.Children.Add(T(F(v.Number(k)),15,"#163952"));
                if(!edited){
                    var measured=Convert.ToDouble(observed[i++]);
                    table.Children.Add(T(F(measured),15,"#006B64",true));
                    curve+=Math.Abs(v.Number("preload_kn")/measured-1);fresh+=Math.Abs(v.Number("fresh_kn")/measured-1);
                }
            }
            if(!edited){
                Metric("Curve mean absolute % error",F(100*curve/i)+"%");
                Metric("Fresh mean absolute % error",F(100*fresh/i)+"%");
                Title(results,Samples.SelectedIndex<=2?"Later lot   /   same product":"Transfer test   /   different supplier and length");
                results.Children.Add(T("University of Toronto, 2005. Test values are included only in the comparison. The historical fresh value can outperform the exposure curve.",13,"#496174"));
            }
            Title(results,"Interpretation");
            results.Children.Add(T("Curve fits an exponential trend to earlier lots. Fresh holds their week-zero tension constant. Exposure occurs before final installation.",13,"#496174"));
            results.Children.Add(T("Experimental group estimates only. Individual bolt capacity and long-term retention are outside this test.",13,"#924125",true));
        }
        void Metric(string name,string value,string color="#193F57"){
            var row=new DockPanel{Margin=new Thickness(0,3,0,3)};
            var label=T(value,14,color,true);DockPanel.SetDock(label,Dock.Right);
            row.Children.Add(label);row.Children.Add(T(name,13,"#456275"));results.Children.Add(row);
        }
        void Save(){
            if(Report==null)return;
            var d=new SaveFileDialog{Title="Save metal design report",Filter="JSON report|*.json",FileName="metal-report.json"};
            if(d.ShowDialog(Window)!=true)return;
            try{Data.Save(d.FileName,Data.Stringify(Report),false);}
            catch(Exception e){MessageBox.Show(Window,e.Message,"Choose a new filename");}
        }
    }
}
}
