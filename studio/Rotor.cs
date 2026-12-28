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
    sealed class RotorPlanner {
        readonly Studio host;
        internal readonly Window Window;
        internal readonly ComboBox Samples=new ComboBox();
        internal readonly Dictionary<string,TextBox> Fields=new Dictionary<string,TextBox>();
        readonly StackPanel form=new StackPanel(),results=new StackPanel();
        readonly Button save,open,run,stress;
        bool loading;
        string layout;
        readonly StackPanel service=new StackPanel();
        readonly StackPanel bedding=new StackPanel();
        bool Bedded{get{return Samples.SelectedIndex>=7;}}
        int LayoutIndex{get{return Lifecycle?(Samples.SelectedIndex-4)%3:Samples.SelectedIndex;}}
        bool Lifecycle{get{return Samples.SelectedIndex>=4;}}
        Json RotorRequest(){var q=Report.Obj("request");return Lifecycle?q.Obj("rotor"):q;}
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
        void ServiceRow(params string[] fields){
            var row=new UniformGrid{Rows=1};service.Children.Add(row);
            for(int i=0;i<fields.Length;i+=2)Input(row,"service."+fields[i],fields[i+1]);
        }
        internal RotorPlanner(Studio studio,int initial=0){
            host=studio;
            var root=new DockPanel();
            Window=host.Dialog("Axiom Studio    /    Rotor design",Math.Min(1130,SystemParameters.WorkArea.Width-40),
                Math.Min(866,SystemParameters.WorkArea.Height-42),new Border{Background=B("#FFFFFF"),Padding=new Thickness(20,15,20,15),Child=root});
            Window.MinWidth=800;Window.MinHeight=540;
            var header=new DockPanel{Margin=new Thickness(0,0,0,12)};
            DockPanel.SetDock(header,Dock.Top);root.Children.Add(header);
            Samples.ItemsSource=new[]{"Compare both layouts","Between bearings","Overhung disk","Tighter damage limit","Lifecycle  /  Both layouts","Lifecycle  /  Between bearings","Lifecycle  /  Overhung disk","Bedding-in  /  Both layouts","Bedding-in  /  Between bearings","Bedding-in  /  Overhung disk"};
            Samples.MinWidth=252;Samples.VerticalAlignment=VerticalAlignment.Center;
            DockPanel.SetDock(Samples,Dock.Right);header.Children.Add(Samples);
            var intro=new StackPanel();header.Children.Add(intro);
            intro.Children.Add(T("Rotor design",23,"#19344C",true));
            intro.Children.Add(T("Compare shafts and guards under changing loads and speeds.",13,"#52697B"));
            var footer=new StackPanel{Orientation=Orientation.Horizontal,Margin=new Thickness(0,12,0,0)};
            DockPanel.SetDock(footer,Dock.Bottom);root.Children.Add(footer);
            run=Btn("Redesign",Predict);Accent(run);run.IsDefault=true;
            var reset=Btn("Restore case",LoadCase);Frame(reset);
            save=Btn("Save report",Save);Frame(save);
            open=Btn("Open proposal",()=>{Proposed=Report.Text("source");Window.Close();});Frame(open);
            stress=Btn("+25% load",IncreaseLoad);Frame(stress);
            stress.ToolTip="Start from the selected design, raise the radial loads by 25% and redesign";
            var close=Btn("Close",()=>Window.Close());Frame(close);close.IsCancel=true;
            foreach(var b in new[]{run,reset,stress,save,open,close}){b.Margin=new Thickness(0,0,8,0);footer.Children.Add(b);}
            var cols=new UniformGrid{Columns=2,Rows=1};root.Children.Add(cols);cols.Children.Add(Scroll(form));
            cols.Children.Add(new Border{Background=B("#F0F5F7"),CornerRadius=new CornerRadius(10),
                Padding=new Thickness(18,10,18,14),Margin=new Thickness(10,0,0,0),Child=Scroll(results)});
            form.Children.Add(service);
            Title(service,"After service   /   unloaded run-up from rest");
            ServiceRow("end_rpm","Target rpm","ramp_s","Ramp s","hold_s","Hold s","ramp_pct","Ramp ± %");
            Title(service,"Sleeves and uncertainty   /   relative half-widths");
            ServiceRow("rate_mm3_nm","K  (10⁻⁶ mm³/N m)","wear_limit_mm","Wear limit mm","wear_pct","K ± %");
            ServiceRow("load_pct","Each load ± %","coefficient_pct","Fatigue coeff. ± %","damping_pct","Damping ± %");
            service.Children.Add(T("K is an assumed wear rate. A value of 0.3 means 0.0000003 mm³ per N m. Enter the blocks in service order.",12,"#496174"));
            service.Children.Add(bedding);
            Title(bedding,"Bedding-in   /   new sleeves");
            var row=new UniformGrid{Rows=1};bedding.Children.Add(row);
            Input(row,"service.bedding.initial_multiple","Starting rate × steady K");
            Input(row,"service.bedding.decay_m","Decay distance m");
            bedding.Children.Add(T("After one decay distance, 37% of the excess rate remains. Use 1× for constant wear.",12,"#496174"));
            Title(form,"Starting design   /   shaft and guard");
            AddRow("start.diameter_mm","Diameter mm","start.span_mm","Span mm","start.gap_mm","Gap mm","overhang_mm","Overhang mm");
            AddRow("min_gap_mm","Min. gap mm","max_damage","Damage limit","gap_cost_g_per_mm","Gap cost g/mm","budget","Trial budget");
            Title(form,"Two duty blocks   /   steady speeds from rest");
            foreach(string i in new[]{"1","2"})AddRow(i+"rpm","Up to rpm",i+"radial_n","Radial N",i+"cycles","Cycles");
            AddRow("unbalance_gmm","Imbalance g·mm","damping","Damping ratio","support_n_mm","Support N/mm");
            AddRow("shaft_fraction","Shaft mass fraction","material.stress_factor","Stress factor");
            Title(form,"Manufacturing variation   /   ± half-widths");
            AddRow("variation.diameter_mm","Diameter mm","variation.span_mm","Span mm","variation.overhang_mm","Overhang mm","variation.gap_mm","Gap mm");
            AddRow("variation.mass_pct","Modal mass %","variation.unbalance_pct","Imbalance %","variation.support_pct","Support %");
            Title(form,"Material and fatigue   /   Basquin stress curve");
            AddRow("material.modulus_mpa","Modulus MPa","material.yield_mpa","Yield MPa","material.ultimate_mpa","Ultimate MPa");
            AddRow("material.coefficient_mpa","Coefficient MPa","material.exponent","Positive exponent");
            Title(form,"Catalog   /   increasing values separated by spaces");
            AddRow("diameters_mm","Shaft diameters mm","spans_mm","Bearing spans mm");
            AddRow("gaps_mm","Guard gaps mm");
            form.Children.Add(T("The first two layouts start between the bearings. Overhang applies to the outboard disk only. Clear support stiffness and set its variation to zero for rigid supports.",12,"#496174"));
            Samples.SelectionChanged+=(s,e)=>LoadCase();Samples.SelectedIndex=initial;
        }
        void AddRow(params string[] items){
            var row=Row();for(int i=0;i<items.Length;i+=2)Input(row,items[i],items[i+1]);
        }
        Json Example(){
            if(!Lifecycle)return Data.Read(Data.Load(Data.Local("Examples/rotor.json")));
            var input=Data.Read(Data.Load(Data.Local(Bedded?"Examples/bedding.json":"Examples/lifecycle.json")));
            var q=input.Obj("rotor");q["service"]=input.Obj("service");return q;
        }
        void Clear(){Report=null;results.Children.Clear();save.IsEnabled=stress.IsEnabled=open.IsEnabled=false;}
        void Changed(){
            if(loading)return;
            Clear();results.Children.Add(T("Inputs changed. Choose Redesign for a new result.",14));
        }
        static string Str(object v){return Convert.ToString(v,CultureInfo.InvariantCulture);}
        static Json Block(Json q,string key){return q.Items("duty").Cast<Json>().ElementAt(key[0]-'1');}
        void LoadCase(){
            loading=true;var q=Example();
            service.Visibility=Lifecycle?Visibility.Visible:Visibility.Collapsed;
            bedding.Visibility=Bedded?Visibility.Visible:Visibility.Collapsed;
            int index=LayoutIndex;
            layout=index==2?"overhung":"between";
            foreach(var pair in Fields){
                var k=pair.Key;var parts=k.Split('.');
                if(parts[0]=="service"&&!Lifecycle)continue;
                if(parts.Length==3){
                    if(Bedded)pair.Value.Text=q.Obj("service").Obj("bedding").Text(parts[2]);
                    continue;
                }
                if(k=="service.rate_mm3_nm")pair.Value.Text=Data.F(q.Obj("service").Number("rate_mm3_nm")*1e6);
                else if(parts.Length==2)pair.Value.Text=q.Obj(parts[0]).Text(parts[1]);
                else if(Char.IsDigit(k[0]))pair.Value.Text=Block(q,k).Text(k.Substring(1));
                else if(q.Obj("catalog").ContainsKey(k))pair.Value.Text=String.Join(" ",q.Obj("catalog").Items(k).Select(Str));
                else pair.Value.Text=q.Text(k);
            }
            if(index==3)Fields["max_damage"].Text="0.1";
            loading=false;Predict();
        }
        Json Request(){
            var q=Example();
            q.Obj("start")["layout"]=layout;
            int index=LayoutIndex;
            if(index==1||index==2)q.Obj("catalog")["layouts"]=new[]{layout};
            foreach(var pair in Fields){
                var k=pair.Key;var parts=k.Split('.');var raw=pair.Value.Text.Trim();
                if(parts[0]=="service"&&!Lifecycle)continue;
                if(parts.Length==3){
                    if(Bedded)q.Obj("service").Obj("bedding")[parts[2]]=Data.Parse(raw);
                    continue;
                }
                if(k=="service.rate_mm3_nm")q.Obj("service")["rate_mm3_nm"]=Data.Parse(raw)/1e6;
                else if(parts.Length==2)q.Obj(parts[0])[parts[1]]=Data.Parse(raw);
                else if(Char.IsDigit(k[0])){
                    var field=k.Substring(1);
                    if(field=="cycles")Block(q,k)[field]=Int64.Parse(raw,CultureInfo.InvariantCulture);
                    else Block(q,k)[field]=Data.Parse(raw);
                }
                else if(q.Obj("catalog").ContainsKey(k))q.Obj("catalog")[k]=raw.Split(new[]{' ','\t'},StringSplitOptions.RemoveEmptyEntries).Select(Data.Parse).ToArray();
                else if(k=="budget")q[k]=Int32.Parse(raw,CultureInfo.InvariantCulture);
                else if(k=="support_n_mm"&&raw=="")q[k]=null;
                else q[k]=Data.Parse(raw);
            }
            if(Lifecycle){
                var svc=q.Obj("service");q.Remove("service");
                return new Json{{"rotor",q},{"service",svc}};
            }
            return q;
        }
        internal void IncreaseLoad(){
            if(!stress.IsEnabled)return;
            var d=Report.Obj("prediction").Obj("selected").Obj("design");
            loading=true;layout=d.Text("layout");
            foreach(var k in new[]{"diameter_mm","span_mm","gap_mm"})Fields["start."+k].Text=d.Text(k);
            foreach(string i in new[]{"1","2"})Fields[i+"radial_n"].Text=Data.F(Block(RotorRequest(),i).Number("radial_n")*1.25);
            loading=false;Predict();
        }
        internal void Predict(){
            Clear();
            try{
                var engine=host.engine;engine.Begin();
                string path=engine.Input(Data.Stringify(Request()),".json");
                try{Report=engine.Run(Lifecycle?"lifecycle":"rotor",path);}finally{File.Delete(path);}
                Display();save.IsEnabled=true;
            }catch(Exception e){Clear();results.Children.Add(T(e.Message,14,"#983619",true));}
        }
        static string Dim(Json d){
            return F(d.Number("diameter_mm"))+" / "+F(d.Number("span_mm"))+" / "+F(d.Number("gap_mm"));
        }
        static string Faults(Json a){
            return String.Join(", ",a.Items("failures").Cast<string>().Select(s=>s.Replace('_',' ').ToLowerInvariant()));
        }
        static string Damage(Json a){
            return a.Text("damage")==""?"outside model":a.Number("damage").ToString("G4",CultureInfo.InvariantCulture);
        }
        static string NameOf(Json d){return d.Text("layout")=="between"?"Between bearings":"Overhung disk";}
        internal SpindleInspector InspectModes(){
            var design=Report.Obj("prediction").Obj("selected").Obj("design");
            return new SpindleInspector(host,Window,RotorRequest(),design);
        }
        void Display(){
            var p=Report.Obj("prediction");var s=p.Obj("selected");
            var steps=p.Items("trace").Cast<Json>().ToArray();var first=steps[0].Obj("envelope");
            if(Report.Text("status")=="candidate"){
                var d=s.Obj("design");var a=s.Obj("envelope");var nominal=s.Obj("nominal");
                var rpm=a.Items("critical_rpm");
                Title(results,"Selected assembly   /   "+F(s.Number("rotating_g"))+" g rotating");
                results.Children.Add(T(NameOf(d)+"    Ø "+F(d.Number("diameter_mm"))+" mm",23,"#123D54",true));
                Metric("Span / radial gap",F(d.Number("span_mm"))+" / "+F(d.Number("gap_mm"))+" mm");
                Metric("Critical speed range",F(Math.Round(Convert.ToDouble(rpm[0])))+" – "+F(Math.Round(Convert.ToDouble(rpm[1])))+" rpm");
                var modes=Btn("Inspect whirl modes",()=>InspectModes().Window.ShowDialog());
                Frame(modes);modes.Margin=new Thickness(0,6,8,6);
                results.Children.Add(modes);
                if(Lifecycle)ServiceResult(s);
                Metric("Steady gap   /   nominal → bound",F(nominal.Number("remaining_gap_mm"))+" → "+F(a.Number("remaining_gap_mm"))+" mm","#006B64");
                Metric("Miner damage   /   nominal → bound",Damage(nominal)+" → "+Damage(a));
                Metric("Bending stress bound",F(a.Number("peak_stress_mpa"))+" MPa");
                foreach(Json b in a.Items("blocks")){
                    Metric("Up to "+F(b.Number("speed_ceiling_rpm"))+" rpm","Orbit ≤ "+F(b.Number("orbit_mm"))+" mm   /   gap ≥ "+F(b.Number("gap_mm"))+" mm");
                }
                open.IsEnabled=Report.Text("source").Length>0;
                stress.IsEnabled=RotorRequest().Items("duty").Cast<Json>().All(b=>b.Number("radial_n")<=8000);
            }else{
                Title(results,Report.Text("status")=="budget"?"Trial budget exhausted":"No design meets all limits");
                results.Children.Add(T("No assembly proposed. Check the constraints and catalog.",13,"#923E27"));
            }
            Metric("Feasible / evaluated / catalog",p.Text("feasible")+" / "+p.Text("evaluated")+" / "+p.Text("possible"));
            Metric(Lifecycle?"Lost under uncertainty":"Lost to manufacturing variation",p.Text("nominal_only"),"#914223");
            Title(results,"Initial check   /   "+NameOf(steps[0].Obj("design")));
            Metric("Steady gap / Miner damage",F(first.Number("remaining_gap_mm"))+" mm    /    "+Damage(first));
            var why=Faults(first);
            results.Children.Add(T(why==""?"Meets modeled limits":why,14,why==""?"#006B64":"#934320",true));
            if(Lifecycle){
                var start=steps[0].Obj("lifecycle");var a=start.Obj("adverse");
                Metric("Steady screen alone",Convert.ToBoolean(start["steady_passed"])?"Pass":"Fail");
                Metric("Worn / run-up gaps",F(a.Number("worn_gap_mm"))+" / "+F(a.Number("passage_gap_mm"))+" mm");
            }
            Title(results,"Changes   /   diameter, span, gap in mm");
            foreach(var t in steps.Take(36)){
                var fail=Faults(t.Obj("envelope"));
                Metric(t.Text("edit")+(fail==""?"":"  *"),Dim(t.Obj("design")),fail==""?"#006B64":"#934320");
            }
            results.Children.Add(T("* Failed trial. Save the report for all changes and alternatives.",12,"#496174"));
            Title(results,"Physical evidence   /   reference rigs only");
            if(Lifecycle){
                results.Children.Add(T("Probe motion error averaged 0.66% on five runs of one rig. Critical speed error averaged 11.15% on 12 reserved configurations of a different rig. Fatigue error was 60.88% on 69 failures. Wear coefficients transferred poorly between contact types.",13,"#934320",true));
                results.Children.Add(T("The estimates screen designs. Ten run-up scenarios cannot guarantee clearance. Test the proposed rotor before relying on its life or motion.",12,"#496174"));
                return;
            }
            results.Children.Add(T("A calibrated sweep averaged 0.84% motion error at seven speeds. The fatigue calculation averaged 72.94% error on 69 failures. Two of 77 specimens failed before damage reached 0.5.",13,"#934320",true));
            results.Children.Add(T("Use these estimates to compare designs. The guard gap covers steady rotation only. Actual hardware, operating life, run-up and contact need testing.",12,"#496174"));
        }
        static string Fraction(Json row,string name){
            return row.Number(name).ToString("G4",CultureInfo.InvariantCulture);
        }
        void ServiceResult(Json s){
            var x=s.Obj("lifecycle");var a=x.Obj("adverse");var n=x.Obj("nominal");
            var w=a.Items("wear_mm");var peak=a.Obj("peak");
            Title(results,"Service order   /   fatigue and wear");
            Metric("Damage   /   nominal → bound",Fraction(n,"sequence")+" → "+Fraction(a,"sequence"));
            Metric("Reversed order   /   comparison",Fraction(n,"reversed")+" → "+Fraction(a,"reversed"));
            Metric("Sleeve wear   /   left, right",F(Convert.ToDouble(w[0])*1000)+" / "+F(Convert.ToDouble(w[1])*1000)+" µm");
            if(Bedded){
                var extra=a.Items("bedding_mm");
                Metric("Included bedding-in wear",F(Convert.ToDouble(extra[0])*1000)+" / "+F(Convert.ToDouble(extra[1])*1000)+" µm","#006B64");
            }
            Metric("Remaining steady gap with wear",F(a.Number("worn_gap_mm"))+" mm","#006B64");
            Title(results,"Run-up   /   "+x.Text("scenarios")+" scenarios");
            Metric("Largest disk orbit",F(peak.Number("radius_mm"))+" mm at "+F(Math.Round(peak.Number("speed_rpm")))+" rpm");
            Metric("Time to peak / ramp",F(peak.Number("time_s"))+" / "+F(a.Obj("rig").Number("ramp_s"))+" s");
            Metric("Smallest run-up gap",F(a.Number("passage_gap_mm"))+" mm","#006B64");
            results.Children.Add(T("Sampled run-ups and estimated wear. Hardware testing required.",12,"#914223",true));
            Title(results,"Steady service before wear");
        }
        void Metric(string name,string value,string color="#193F57"){
            var row=new DockPanel{Margin=new Thickness(0,3,8,3)};
            var label=T(value,14,color,true);DockPanel.SetDock(label,Dock.Right);
            row.Children.Add(label);row.Children.Add(T(name,13,"#456275"));results.Children.Add(row);
        }
        void Save(){
            if(Report==null)return;
            var d=new SaveFileDialog{Title="Save rotor design report",Filter="JSON report|*.json",FileName="rotor-report.json"};
            if(d.ShowDialog(Window)!=true)return;
            try{Data.Save(d.FileName,Data.Stringify(Report),false);}
            catch(Exception e){MessageBox.Show(Window,e.Message,"Choose a new filename");}
        }
    }
}
}
