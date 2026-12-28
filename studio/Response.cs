using System;
using System.IO;
using System.Linq;
using System.Globalization;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Controls.Primitives;
using Microsoft.Win32;
using Json=System.Collections.Generic.Dictionary<string,object>;

namespace AxiomStudio {
partial class Studio {
    sealed partial class SpindleInspector {
        internal ResponseInspector InspectResponse(){
            return new ResponseInspector(host,Window,Request(),imbalance,Contact.SelectedIndex==0);
        }

        // Separate request snapshot. A fit never edits the nominal machine.
        internal sealed class ResponseInspector {
            readonly Studio host;
            readonly Json machine;
            internal readonly Window Window;
            internal Json Report;
            internal readonly TextBox Loss=new TextBox(),Readings=new TextBox(),Drive=new TextBox();
            internal readonly CheckBox Motor=new CheckBox{Content="Include moving motor"};
            readonly TextBox end=new TextBox(),weight=new TextBox(),beta=new TextBox(),rate=new TextBox(),
                time=new TextBox(),mass=new TextBox(),ground=new TextBox(),link=new TextBox(),baseLoss=new TextBox();
            readonly StackPanel form=new StackPanel(),results=new StackPanel();
            readonly ComboBox variable=new ComboBox();
            readonly Button save;
            static readonly string[] Names={"Disk","Left housing","Right housing","Motor"};
            static readonly string[] Colors={Green,Blue,"#BB5A18","#8651A1"};

            void Clear(){
                Report=null;save.IsEnabled=false;results.Children.Clear();
                results.Children.Add(T("Inputs changed. Run a sweep or fit the readings to refresh.",14,Gray));
            }
            void Input(Panel row,string label,TextBox box,double value){
                var p=new StackPanel{Margin=new Thickness(0,0,9,6)};
                p.Children.Add(T(label,12,"#47627A",true));
                box.Text=Data.F(value);box.Margin=new Thickness(0,3,0,0);
                box.TextChanged+=(s,e)=>Clear();p.Children.Add(box);row.Children.Add(p);
            }
            void Pair(string a,TextBox x,double v,string b,TextBox y,double w){
                var row=new UniformGrid{Rows=1};form.Children.Add(row);
                Input(row,a,x,v);Input(row,b,y,w);
            }
            void Enable(){
                foreach(var box in new[]{mass,ground,link,baseLoss})box.IsEnabled=Motor.IsChecked==true;
                Clear();
            }
            internal ResponseInspector(Studio app,Window owner,Json snapshot,double initial,bool linear){
                host=app;machine=snapshot;
                var root=new DockPanel();
                Window=host.Dialog("Axiom Studio    /    Forced response",Math.Min(1080,SystemParameters.WorkArea.Width-36),
                    Math.Min(820,SystemParameters.WorkArea.Height-44),
                    new Border{Background=B("#FFFFFF"),Padding=new Thickness(22,14,22,16),Child=root});
                Window.Owner=owner;Window.MinWidth=820;Window.MinHeight=500;
                var top=new StackPanel{Margin=new Thickness(0,0,0,12)};
                DockPanel.SetDock(top,Dock.Top);root.Children.Add(top);
                top.Children.Add(T("Forced response",23,"#153A53",true));
                top.Children.Add(T("Steady 1× vibration    /    Ø "+F(machine.Number("diameter_mm"))+" mm shaft    /    "+
                    F(machine.Number("length_mm"))+" mm long    /    "+machine.Text("inertia")+" inertia",14,Gray));
                var bar=new StackPanel{Orientation=Orientation.Horizontal,Margin=new Thickness(0,12,0,0)};
                DockPanel.SetDock(bar,Dock.Bottom);root.Children.Add(bar);
                var run=Btn("Run sweep",()=>Analyze(false));Accent(run);run.IsDefault=true;bar.Children.Add(run);
                var fit=Btn("Fit readings",()=>Analyze(true));save=Btn("Save report",Save);
                var close=Btn("Close",()=>Window.Close());close.IsCancel=true;
                var balance=Btn("Phase balance",()=>InspectBalance().Window.ShowDialog());
                foreach(var b in new[]{fit,balance,save,close}){Frame(b);b.Margin=new Thickness(9,0,0,0);bar.Children.Add(b);}
                var scroll=Scroll(form);scroll.Width=345;scroll.Margin=new Thickness(0,0,16,0);root.Children.Add(scroll);
                root.Children.Add(new Border{Background=B("#F0F5F7"),CornerRadius=new CornerRadius(10),Padding=new Thickness(17,8,16,12),Child=Scroll(results)});
                Header(form,"Excitation and damping");
                Pair("Disk g·mm",weight,initial,"End rpm",end,Convert.ToDouble(machine.Items("speeds_rpm").Last()));
                Pair("Each seat N·s/m",Loss,35,"Shaft loss µs",beta,1);
                Header(form,"Relaxation at both seats");
                Pair("Branch N/mm",rate,0,"Time ms",time,1);
                form.Children.Add(T("Zero rate disables the spring and dashpot branch.",12,Gray));
                Header(form,"Drive and motor");
                Pair("Drive link N/mm",Drive,machine.Number("drive_n_mm"),"Link N·s/m",link,6);
                Drive.IsEnabled=Motor.IsEnabled=linear;Motor.Margin=new Thickness(0,4,0,7);
                Motor.Checked+=(s,e)=>Enable();Motor.Unchecked+=(s,e)=>Enable();form.Children.Add(Motor);
                Pair("Motor kg",mass,0.7,"Mount N/mm",ground,1500);
                Input(form,"Motor mount N·s/m",baseLoss,32);
                form.Children.Add(T(linear?"A moving motor requires positive drive stiffness. Without it the drive spring is grounded.":"A contact model requires a free drive end.",12,Gray));
                Header(form,"Fit measured disk motion");
                form.Children.Add(T("One pair per line, rpm then radial µm peak to peak. Separate with a comma. Use 2–48 increasing speeds.",12,Gray));
                Readings.AcceptsReturn=true;Readings.Height=88;Readings.VerticalScrollBarVisibility=ScrollBarVisibility.Auto;
                Readings.TextChanged+=(s,e)=>Clear();form.Children.Add(Readings);
                variable.ItemsSource=new[]{"Seat damping","Imbalance","Seat damping and imbalance","Drive stiffness and damping at seats"};
                variable.SelectedIndex=0;variable.SelectionChanged+=(s,e)=>Clear();form.Children.Add(variable);
                form.Children.Add(T("Each fit scales the selected inputs between 0.2× and 5×. It leaves this form and the design unchanged.",12,Gray));
                Enable();Analyze(false);
            }
            static Json Sensor(string kind,string field,double v){
                var location=new Json{{"kind",kind}};
                if(kind=="shaft")location[field]=v;
                if(kind=="housing")location[field]=(int)v;
                return new Json{{"axis","radial"},{"location",location}};
            }
            Json Request(){
                var m=new Json(machine);
                m["speeds_rpm"]=new double[0];m["drive_n_mm"]=Value(Drive);
                var branch=Value(rate)==0?null:new Json{{"rate_n_mm",Value(rate)},{"time_s",Value(time)/1000}};
                var mount=new Json{{"viscous_ns_m",Value(Loss)},{"branch",branch}};
                var probes=new[]{Sensor("shaft","at_mm",((Json)m.Items("disks")[0]).Number("at_mm")),
                    Sensor("housing","index",0),Sensor("housing","index",1),Sensor("motor","",0)};
                var motor=Motor.IsChecked==true?new Json{{"mass_kg",Value(mass)},{"mount_n_mm",Value(ground)},
                    {"mount_ns_m",Value(baseLoss)},{"link_ns_m",Value(link)}}:null;
                return new Json{{"machine",m},{"motor",motor},{"mounts",new[]{mount,mount}},{"shaft_loss_s",Value(beta)/1e6},
                    {"probes",probes.Take(motor==null?3:4).ToArray()},
                    {"sweep",new Json{{"from_rpm",0},{"to_rpm",Value(end)},{"samples",201}}},
                    {"unbalance",new[]{new Json{{"g_mm",Value(weight)},{"phase_deg",0}}}}};
            }
            Json FitRequest(Json q){
                var names=new[]{"support_loss","unbalance","support_loss unbalance","drive_rate support_loss"}[variable.SelectedIndex];
                int n=q.Items("probes").Length;
                var rows=Readings.Text.Split(new[]{'\n','\r'},StringSplitOptions.RemoveEmptyEntries);
                if(rows.Length<2||rows.Length>48)throw new ArgumentException("Paste 2–48 readings in the Fit measured disk motion section.");
                var obs=rows.Select(line=>{
                    var fields=line.Split(',');
                    if(fields.Length!=2)throw new ArgumentException("Enter one speed, amplitude pair per line.");
                    var a=new object[n];a[0]=Data.Parse(fields[1]);
                    return new Json{{"rpm",Data.Parse(fields[0])},{"peak_to_peak_um",a}};
                }).ToArray();
                return new Json{{"response",q},{"observations",obs},{"budget",144},
                    {"variables",names.Split(' ').Select(p=>new Json{{"parameter",p},{"lower",0.2},{"upper",5.0}}).ToArray()}};
            }
            Json Run(string flag,Json q){
                string file=host.engine.Input(Data.Stringify(q),".json");
                try{return host.engine.Run("spindle",flag,file);}finally{File.Delete(file);}
            }
            internal BalanceInspector InspectBalance(){return new BalanceInspector(host,Window,Request);}
            internal void Analyze(bool fit){
                Clear();results.Children.Clear();
                try{
                    host.engine.Begin();
                    var q=Request();
                    Json estimate=null;
                    if(fit){
                        estimate=Run("--identify",FitRequest(q));
                        q=estimate.Obj("fit").Obj("fitted");
                    }
                    Report=Run("--response",q);
                    if(fit)Report["identification"]=estimate;
                    Display(Report.Obj("trace"),estimate.Obj("fit"));save.IsEnabled=true;
                }catch(Exception e){
                    Report=null;results.Children.Clear();results.Children.Add(T(e.Message,14,"#983619",true));
                }
            }
            static string G(double value){return value.ToString("G4",CultureInfo.InvariantCulture);}
            void Display(Json trace,Json fit){
                if(fit!=null){
                    Header(results,"Fit to "+F(fit.Number("readings"))+" readings    /    "+F(fit.Number("mean_absolute_percent"))+"% mean absolute error");
                    foreach(var e in fit.Items("estimates").Cast<Json>()){
                        results.Children.Add(T(e.Text("parameter").Replace('_',' ')+"    × "+G(e.Number("factor"))+
                            (e.Text("at_limit")=="True"?"    ·    hit bound":""),14,Blue,true));
                    }
                    if(fit.Text("weak_local_information")=="True")Warn("These readings cannot reliably separate the requested parameters.");
                    if(fit.Text("stopped_by_budget")=="True")Warn("Evaluation budget reached. This is the best trial so far.");
                    results.Children.Add(T("Training error only. Verify with separate readings before relying on a fit.",12,Gray));
                }
                if(trace.Text("outside_linear_range")=="True"||fit.Text("outside_linear_range")=="True")
                    Warn("Large motion at a sampled or refined speed. The linear estimate may be unreliable.");
                var samples=trace.Items("samples").Cast<Json>().ToArray();
                var peaks=trace.Items("peaks").Cast<Json>().ToArray();
                var count=samples[0].Items("readings").Length;
                Header(results,"Radial motion    /    µm peak to peak vs. rpm    /    log scale");
                var legend=new UniformGrid{Rows=1};
                for(int i=0;i<count;i++)legend.Children.Add(T("━  "+Names[i],12,Colors[i],true));
                results.Children.Add(legend);
                Chart(samples,peaks,count);
                var slider=new Slider{Minimum=0,Maximum=samples.Length-1,TickFrequency=1,IsSnapToTickEnabled=true,Margin=new Thickness(0,8,0,0)};
                var detail=T("",13,"#173F5B",true);
                slider.ValueChanged+=(s,e)=>{
                    var a=samples[(int)Math.Round(slider.Value)];
                    detail.Text=F(a.Number("rpm"))+" rpm     /     Radial µm and phase\n"+String.Join("     ",a.Items("readings").Cast<Json>().Select((p,i)=>
                        (i==2?"\n":"")+Names[i]+" "+G(p.Number("peak_to_peak_um"))+" µm"+(p.Text("phase_deg")==""?"":"  "+F(Math.Round(p.Number("phase_deg"),1))+"°")));
                };
                slider.Value=100;results.Children.Add(slider);results.Children.Add(detail);
                Header(results,"Largest refined interior peak per probe");
                for(int i=0;i<count;i++){
                    var p=peaks.Where(a=>a.Number("probe")==i).OrderByDescending(a=>a.Obj("reading").Number("peak_to_peak_um")).FirstOrDefault();
                    results.Children.Add(T(Names[i]+"     "+(p==null?"No peak bracketed":F(Math.Round(p.Number("rpm")))+" rpm     /     "+
                        G(p.Obj("reading").Number("peak_to_peak_um"))+" µm"),14,Colors[i],true));
                }
                results.Children.Add(T("201 speeds    ·    "+F(trace.Number("solves"))+" solves    ·    "+F(trace.Number("omitted_brackets"))+
                    " brackets skipped. Narrow peaks can fall between speeds.",12,Gray));
                Warn("Linear vibration estimates only. No safe speed or clearance is certified.");
            }
            void Warn(string text){results.Children.Add(T(text,12,"#8A421D",true));}
            void Chart(Json[] samples,Json[] peaks,int count){
                var c=new Canvas{Width=550,Height=234};
                const double left=60,bottom=199,w=456,h=178;
                var maxRpm=samples.Last().Number("rpm");
                var curves=Enumerable.Range(0,count).Select(i=>samples.Select(s=>new Point(s.Number("rpm"),
                    ((Json)s.Items("readings")[i]).Number("peak_to_peak_um")))
                    .Concat(peaks.Where(p=>p.Number("probe")==i).Select(p=>new Point(p.Number("rpm"),p.Obj("reading").Number("peak_to_peak_um"))))
                    .OrderBy(p=>p.X).ToArray()).ToArray();
                var top=Math.Ceiling(Math.Log10(Math.Max(1e-12,curves.SelectMany(a=>a).Max(p=>p.Y))));
                var low=Math.Min(top-3,Math.Floor(Math.Log10(curves.SelectMany(a=>a).Where(p=>p.Y>0).Select(p=>p.Y).DefaultIfEmpty(1e-12).Min())));
                for(int j=0;j<=4;j++){
                    double x=left+w*j/4;
                    Segment(c,x,bottom,x,bottom-h,"#D5E3EA",1);
                    Label(c,F(Math.Round(maxRpm*j/4)),x-(j==0?3:j==4?30:17),bottom+5);
                }
                for(double j=low;j<=top;j+=Math.Ceiling((top-low)/10)){
                    double y=bottom-h*(j-low)/(top-low);
                    Segment(c,left,y,left+w,y,"#D5E3EA",1);
                    Label(c,G(Math.Pow(10,j)),4,y-8);
                }
                for(int i=count-1;i>=0;i--){
                    var line=new System.Windows.Shapes.Polyline{Stroke=B(Colors[i]),StrokeThickness=i==0?2.6:1.7};
                    foreach(var p in curves[i]){
                        if(p.Y<=0){if(line.Points.Count>0){c.Children.Add(line);line=new System.Windows.Shapes.Polyline{Stroke=B(Colors[i]),StrokeThickness=i==0?2.6:1.7};}continue;}
                        line.Points.Add(new Point(left+w*p.X/maxRpm,bottom-h*(Math.Max(low,Math.Log10(p.Y))-low)/(top-low)));
                    }
                    c.Children.Add(line);
                }
                results.Children.Add(new Viewbox{Child=c,MaxHeight=249});
            }
            void Save(){
                if(Report==null)return;
                var d=new SaveFileDialog{Title="Save vibration report",Filter="JSON report|*.json",FileName="response-report.json"};
                if(d.ShowDialog(Window)!=true)return;
                try{Data.Save(d.FileName,Data.Stringify(Report),false);}
                catch(Exception e){MessageBox.Show(Window,e.Message,"Choose a new filename");}
            }
        }
    }
}
}
