using System;
using System.IO;
using System.Linq;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Controls.Primitives;
using System.Windows.Media;
using Microsoft.Win32;
using Json=System.Collections.Generic.Dictionary<string,object>;

namespace AxiomStudio {
partial class Studio {
    sealed partial class SpindleInspector {
        // Baseline and trials share one angular datum. Never change the parent rotor.
        internal sealed partial class BalanceInspector {
            readonly Studio host;
            readonly Func<Json> current;
            internal readonly Window Window;
            internal readonly ComboBox Source=new ComboBox(),Units=new ComboBox(),Support=new ComboBox();
            internal readonly TextBox Runs=new TextBox(),Weights=new TextBox(),Change=new TextBox();
            readonly TextBox rpm=new TextBox();
            readonly StackPanel input=new StackPanel(),measured=new StackPanel(),output=new StackPanel();
            readonly TextBlock hint,trialHint;
            readonly Button save;
            internal Json Report;
            Json response;

            void Clear(){
                Report=null;save.IsEnabled=false;output.Children.Clear();
                output.Children.Add(T("Choose Estimate to update the phase fit.",14,Gray));
            }
            void Entry(Panel parent,TextBox box,int height){
                box.FontFamily=new FontFamily("Consolas");box.FontSize=13;box.Height=height;
                box.Margin=new Thickness(0,5,4,5);
                box.AcceptsReturn=height>40;box.TextWrapping=TextWrapping.NoWrap;
                box.HorizontalScrollBarVisibility=ScrollBarVisibility.Auto;
                box.VerticalScrollBarVisibility=ScrollBarVisibility.Auto;
                box.TextChanged+=(s,e)=>Clear();parent.Children.Add(box);
            }
            internal BalanceInspector(Studio app,Window owner,Func<Json> snapshot){
                host=app;current=snapshot;
                var root=new DockPanel();
                Window=host.Dialog("Axiom Studio    /    Phase balance",Math.Min(1120,SystemParameters.WorkArea.Width-36),
                    Math.Min(818,SystemParameters.WorkArea.Height-44),
                    new Border{Background=B("#FFFFFF"),Padding=new Thickness(22,14,22,16),Child=root});
                Window.Owner=owner;Window.MinWidth=850;Window.MinHeight=500;
                var head=new StackPanel{Margin=new Thickness(0,0,0,12)};
                DockPanel.SetDock(head,Dock.Top);root.Children.Add(head);
                head.Children.Add(T("Phase balance",23,"#153A53",true));
                head.Children.Add(T("1× vibration    /    Match every probe and trial to the same shaft reference.",14,Gray));
                var bar=new StackPanel{Orientation=Orientation.Horizontal,Margin=new Thickness(0,12,0,0)};
                DockPanel.SetDock(bar,Dock.Bottom);root.Children.Add(bar);
                var run=Btn("Estimate",Analyze);Accent(run);run.IsDefault=true;bar.Children.Add(run);
                save=Btn("Save report",Save);
                var close=Btn("Close",()=>Window.Close());close.IsCancel=true;
                foreach(var b in new[]{save,Btn("Measurement checks",()=>InspectMeasurements().Window.ShowDialog()),Btn("Trial consistency",()=>InspectTransfer().Window.ShowDialog()),close}){Frame(b);b.Margin=new Thickness(8,0,0,0);bar.Children.Add(b);}
                var scroll=Scroll(input);scroll.Width=408;scroll.Margin=new Thickness(0,0,14,0);root.Children.Add(scroll);
                root.Children.Add(new Border{Background=B("#F0F5F7"),CornerRadius=new CornerRadius(10),Padding=new Thickness(16,9,16,12),Child=Scroll(output)});
                Header(input,"Measurement set");
                Source.ItemsSource=new[]{"Compressor trials · measured","Two-disk rotor · simulated","Current disk · paste readings"};
                input.Children.Add(Source);
                hint=T("",12,Gray);hint.Margin=new Thickness(0,6,5,0);input.Children.Add(hint);
                Header(input,"Readings    /    peak-to-peak µm @ degrees");
                trialHint=T("",12,Gray);input.Children.Add(trialHint);
                Entry(input,Runs,120);
                Support.ItemsSource=new[]{"Use nominal supports","Estimate left stiffness · 0.5–2×","Estimate right stiffness · 0.5–2×"};
                Support.SelectedIndex=0;Support.SelectionChanged+=(s,e)=>Clear();input.Children.Add(Support);
                input.Children.Add(measured);
                var line=new UniformGrid{Rows=1};measured.Children.Add(line);
                var speed=new StackPanel();line.Children.Add(speed);
                Header(speed,"Speed    /    rpm");Entry(speed,rpm,34);
                var units=new StackPanel();line.Children.Add(units);Header(units,"Plane units");
                Units.ItemsSource=new[]{"g at fixed radii","g·mm"};Units.SelectedIndex=0;
                Units.SelectionChanged+=(s,e)=>Clear();units.Children.Add(Units);
                Header(measured,"Trial additions    /    amount @ degrees");
                measured.Children.Add(T("One line per trial. Include all weights still present relative to the reference run.",12,Gray));
                Entry(measured,Weights,68);
                Header(input,"Known change    /    optional");
                input.Children.Add(T("One amount @ angle per plane, relative to the original reference. Leave blank to estimate only.",12,Gray));
                Entry(input,Change,36);
                Source.SelectionChanged+=(s,e)=>LoadSet();Source.SelectedIndex=0;
            }
            static string Row(Json q,string field,string key){
                return String.Join(", ",q.Items(field).Cast<Json>().Select(a=>a==null?"-":a.Text(key)+"@"+a.Text("phase_deg","0")));
            }
            void LoadSet(){
                Clear();response=null;Runs.Text=Weights.Text=Change.Text="";
                int i=Source.SelectedIndex;
                measured.Visibility=i==0?Visibility.Visible:Visibility.Collapsed;
                Support.SelectedIndex=0;Support.Visibility=i==0?Visibility.Collapsed:Visibility.Visible;
                try{
                    if(i==0){
                        var q=Data.Read(Data.Load(Data.Local("Examples/trials.json"),65536));
                        hint.Text="Texas A&M field case 1. Four compensated probes in OBX, OBY, IBX, IBY order. Sensor angles already applied.";
                        trialHint.Text="Reference first, then one line per trial. Separate probes with commas.";
                        var trials=q.Items("trials").Cast<Json>().ToArray();
                        Units.SelectedIndex=0;rpm.Text=q.Text("rpm");
                        Runs.Text=Row(q,"reference","peak_to_peak_um")+"\n"+String.Join("\n",trials.Select(v=>Row(v,"readings","peak_to_peak_um")));
                        Weights.Text=String.Join("\n",trials.Select(v=>Row(v,"additions","magnitude")));
                        Change.Text=Row(q,"change","magnitude");
                    }else if(i==1){
                        var q=Data.Read(Data.Load(Data.Local("Examples/balance.json"),65536));
                        response=q.Obj("response");
                        hint.Text="Simulated readings on a separate rotor. Plane units are g·mm. Probe order is disk 1, right housing, transverse disk 2.";
                        trialHint.Text="Start each line with rpm, then comma-separated probes. Use - for a missing probe.";
                        Runs.Text=String.Join("\n",q.Items("observations").Cast<Json>().Select(v=>v.Text("rpm")+", "+Row(v,"readings","peak_to_peak_um")));
                        Change.Text=Row(q,"change","magnitude");
                    }else{
                        hint.Text="Uses the current shaft, supports and damping. The disk amount and angle will be estimated in g·mm and degrees.";
                        trialHint.Text="One line per speed, in increasing order. Example format is 6000, 12.4@-85 for radial motion at the disk.";
                        return;
                    }
                    Analyze();
                }catch(Exception e){Error(e);}
            }
            static string[] Lines(TextBox box){
                return box.Text.Split(new[]{'\n','\r'},StringSplitOptions.RemoveEmptyEntries).Where(x=>x.Trim()!="").ToArray();
            }
            static Json Pair(string entry,bool vector){
                var p=entry.Split('@');
                if(p.Length!=2)throw new ArgumentException("Enter each value as amount@angle, using a decimal point.");
                return new Json{{vector?"magnitude":"peak_to_peak_um",Data.Parse(p[0])},{"phase_deg",Data.Parse(p[1])}};
            }
            static Json[] Pairs(string line,bool vector){return line.Split(',').Select(v=>Pair(v,vector)).ToArray();}
            Json Request(){
                var lines=Lines(Runs);
                var delta=String.IsNullOrWhiteSpace(Change.Text)?null:Pairs(Change.Text,true);
                if(Source.SelectedIndex==0){
                    var added=Lines(Weights);
                    if(added.Length<1||added.Length+1!=lines.Length)throw new ArgumentException("Use a reference reading followed by one reading row per trial.");
                    return new Json{{"kind","measured"},{"rpm",Value(rpm)},{"unit",Units.SelectedIndex==0?"grams_at_fixed_radius":"g_mm"},
                        {"reference",Pairs(lines[0],false)},{"change",delta},
                        {"trials",added.Select((a,i)=>new Json{{"additions",Pairs(a,true)},{"readings",Pairs(lines[i+1],false)}}).ToArray()}};
                }
                var model=response;
                if(Source.SelectedIndex==2){
                    model=current();model["probes"]=model.Items("probes").Take(1).ToArray();
                    model["unbalance"]=new[]{new Json{{"g_mm",0},{"phase_deg",0}}};
                }
                if(lines.Length==0)throw new ArgumentException("Enter at least one speed with phase-referenced readings.");
                var obs=lines.Select(line=>{
                    var a=line.Split(',');
                    return new Json{{"rpm",Data.Parse(a[0])},{"readings",a.Skip(1).Select(v=>v.Trim()=="-"?null:Pair(v,false)).ToArray()}};
                }).ToArray();
                var q=new Json{{"kind","modeled"},{"response",model},{"observations",obs},{"change",delta}};
                if(Support.SelectedIndex>0){
                    int i=Support.SelectedIndex-1;
                    var k=((Json)model.Obj("machine").Items("bearings")[i]).Number("stiffness_n_mm");
                    q["support_fit"]=new Json{{"index",i},{"lower_n_mm",k*0.5},{"upper_n_mm",k*2}};
                }
                return q;
            }
            void Error(Exception e){
                Clear();output.Children.Clear();output.Children.Add(T(e.Message,14,"#983619",true));
            }
            internal void Analyze(){
                try{
                    Clear();host.engine.Begin();
                    string file=host.engine.Input(Data.Stringify(Request()),".json");
                    try{Report=host.engine.Run("spindle","--balance",file);}finally{File.Delete(file);}
                    Display(Report.Obj("fit"));save.IsEnabled=true;
                }catch(Exception e){Error(e);}
            }
            static string Number(double n){return n.ToString("G4",System.Globalization.CultureInfo.InvariantCulture);}
            void Warning(string text){
                var t=T(text,12,"#8A421D",true);t.Margin=new Thickness(0,6,0,5);output.Children.Add(t);
            }
            void Display(Json f){
                output.Children.Clear();
                var planes=f.Items("planes").Cast<Json>().ToArray();
                var rows=f.Items("channels").Cast<Json>().ToArray();
                string unit=f.Text("unit")=="g_mm"?"g·mm":"g at fixed radius";
                Header(output,"Equivalent imbalance    /    "+unit);
                var table=new UniformGrid{Columns=4};
                foreach(string name in new[]{"Plane","Amount","Phase","Separation"})table.Children.Add(T(name,12,Gray,true));
                for(int j=0;j<planes.Length;j++){
                    var e=planes[j].Obj("equivalent");
                    foreach(string v in new[]{(j+1).ToString(),Number(e.Number("magnitude")),e.Number("magnitude")==0?"—":F(e.Number("phase_deg"))+"°",
                        F(100*planes[j].Number("independent_fraction"))+"%"})
                        table.Children.Add(T(v,15,"#173F5B",true));
                }
                output.Children.Add(table);
                Warning("Estimates only. These vectors are not instructions for adding weights.");
                var support=f.Obj("support");
                if(support!=null){
                    output.Children.Add(T((support.Number("index")==0?"Left":"Right")+" stiffness   "+Number(support.Number("rate_n_mm"))+
                        " N/mm    ·    initial RMS "+Number(support.Number("initial_rms_um"))+" µm",13,Green,true));
                    if(support.Text("at_limit")=="True")Warning("Support estimate reached a search limit.");
                }
                if(f.Text("weak_separation")=="True")Warning("Measurements poorly constrain at least one estimate. Small errors can change the result.");
                if(f.Text("outside_linear_range")=="True")Warning("Large motion at measurement speeds. Linear predictions may be unreliable.");
                bool after=rows[0].Obj("after_change")!=null;
                var sel=after?"after_change":"fitted";
                Header(output,after?"Known change    /    predicted motion":"Fit to readings    /    synchronous motion");
                var key=new UniformGrid{Rows=1};
                key.Children.Add(T("━  Observed µm",13,Blue,true));
                key.Children.Add(T(after?"━  After change µm":"━  Fitted µm",13,Green,true));
                output.Children.Add(key);
                var max=rows.Max(t=>Math.Max(t.Obj(sel).Number("peak_to_peak_um"),t.Obj("observed").Number("peak_to_peak_um")));
                double scale=240/Math.Max(max,1e-16);
                var canvas=new Canvas{Width=530,Height=rows.Length*42+6};
                for(int j=0;j<rows.Length;j++){
                    var r=rows[j];double y=42*j;
                    var p=r.Obj(sel);var b=r.Obj("observed");
                    double v=p.Number("peak_to_peak_um"),w=b.Number("peak_to_peak_um");
                    Label(canvas,"P"+F(1+r.Number("probe"))+"   "+F(r.Number("rpm"))+" rpm",0,y+10);
                    Segment(canvas,102,y+12,102+w*scale,y+12,Blue,6);
                    Segment(canvas,102,y+24,102+v*scale,y+24,Green,6);
                    Label(canvas,Number(w)+"  →  "+Number(v)+" µm",355,y);
                    Label(canvas,p.Text("phase_deg")==""?"No phase":"Phase  "+F(p.Number("phase_deg"))+"°",355,y+16);
                }
                output.Children.Add(new Viewbox{Child=canvas,Stretch=Stretch.Uniform});
                Header(output,"Fit quality    /    reference readings");
                output.Children.Add(T(rows.Length+" complex readings    ·    RMS residual "+Number(f.Number("rms_error_um"))+" µm",14,"#173F5B",true));
                if(f.Number("extra_readings")==0)Warning("Exactly determined. Independent readings are needed to check this fit.");
                if(f.Obj("calibration")!=null&&f.Obj("calibration").Number("extra_trials")==0)
                    output.Children.Add(T("No extra trial to assess calibration error. Check a separate run after the change.",12,Gray));
                if(after)output.Children.Add(T("The prediction keeps the unexplained part of each reference reading. Use the same probe order and phase convention in every run.",12,Gray));
            }
            void Save(){
                if(Report==null)return;
                var d=new SaveFileDialog{Title="Save phase balance",Filter="JSON report|*.json",FileName="phase-balance-report.json"};
                if(d.ShowDialog(Window)!=true)return;
                try{Data.Save(d.FileName,Data.Stringify(Report),false);}
                catch(Exception e){MessageBox.Show(Window,e.Message,"Choose a new filename");}
            }
        }
    }
}
}
