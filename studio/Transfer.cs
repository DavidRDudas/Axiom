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
        internal sealed partial class BalanceInspector {
            internal TransferInspector InspectTransfer(){return new TransferInspector(host,Window);}
            internal sealed class TransferInspector {
                readonly Studio host;
                internal readonly Window Window;
                internal readonly ComboBox Source=new ComboBox();
                readonly ComboBox signal=new ComboBox(),unit=new ComboBox();
                readonly TextBox rpm=new TextBox(),weights=new TextBox(),target=new TextBox();
                internal readonly TextBox Readings=new TextBox(),Later=new TextBox(),Allowance=new TextBox();
                readonly TextBox phase=new TextBox(),mass=new TextBox(),angle=new TextBox();
                readonly StackPanel input=new StackPanel(),output=new StackPanel();
                readonly TextBlock hint;
                readonly Button save;
                internal Json Report;
                string Units{get{return signal.SelectedIndex==0?"mV RMS":"µm p-p";}}
                void Clear(){
                    Report=null;save.IsEnabled=false;output.Children.Clear();
                    output.Children.Add(T("Choose Analyze to update the checks.",14,Gray));
                }
                void Field(Panel parent,string title,TextBox box,int h){
                    if(title!="")Header(parent,title);
                    box.FontFamily=new FontFamily("Consolas");box.FontSize=13;box.Height=h;
                    box.Margin=new Thickness(0,4,6,3);box.AcceptsReturn=h>40;
                    box.HorizontalScrollBarVisibility=ScrollBarVisibility.Auto;
                    box.VerticalScrollBarVisibility=ScrollBarVisibility.Auto;
                    box.TextChanged+=(s,e)=>Clear();parent.Children.Add(box);
                }
                internal TransferInspector(Studio app,Window owner){
                    host=app;var root=new DockPanel();
                    Window=host.Dialog("Axiom Studio    /    Trial consistency",Math.Min(1180,SystemParameters.WorkArea.Width-36),
                        Math.Min(860,SystemParameters.WorkArea.Height-44),
                        new Border{Background=B("#FFFFFF"),Padding=new Thickness(22,14,22,16),Child=root});
                    Window.Owner=owner;Window.MinWidth=900;Window.MinHeight=500;
                    var head=T("Trial consistency",23,"#153A53",true);
                    head.Margin=new Thickness(0,0,0,10);DockPanel.SetDock(head,Dock.Top);root.Children.Add(head);
                    var bar=new StackPanel{Orientation=Orientation.Horizontal,Margin=new Thickness(0,9,0,0)};
                    DockPanel.SetDock(bar,Dock.Bottom);root.Children.Add(bar);
                    var run=Btn("Analyze",Analyze);Accent(run);run.IsDefault=true;bar.Children.Add(run);
                    save=Btn("Save report",Save);
                    var close=Btn("Close",()=>Window.Close());close.IsCancel=true;
                    foreach(var b in new[]{save,close}){Frame(b);b.Margin=new Thickness(8,0,0,0);bar.Children.Add(b);}
                    var scroll=Scroll(input);scroll.Width=472;scroll.Margin=new Thickness(0,0,14,0);root.Children.Add(scroll);
                    root.Children.Add(new Border{Background=B("#F0F5F7"),CornerRadius=new CornerRadius(10),Padding=new Thickness(16,9,16,12),Child=Scroll(output)});
                    Source.ItemsSource=new[]{"NASA · plane 3 conflict","NASA · predict plane 4","Turbine · paired weights"};
                    input.Children.Add(Source);hint=T("",13,Gray);hint.Margin=new Thickness(0,6,6,0);input.Children.Add(hint);
                    var cells=new UniformGrid{Columns=3};input.Children.Add(cells);
                    var a=new StackPanel();var bCol=new StackPanel();var c=new StackPanel();
                    cells.Children.Add(a);cells.Children.Add(bCol);cells.Children.Add(c);
                    Field(a,"Speed    /    rpm",rpm,33);
                    Header(bCol,"Readings");signal.ItemsSource=new[]{"mV RMS","µm peak-to-peak"};
                    Header(c,"Weight units");unit.ItemsSource=new[]{"g·mm","g fixed radius"};
                    signal.SelectionChanged+=(s,e)=>Clear();unit.SelectionChanged+=(s,e)=>Clear();
                    bCol.Children.Add(signal);c.Children.Add(unit);
                    Header(input,"Installed weights    /    amount @ angle in degrees");
                    input.Children.Add(T("One line per run, one value per plane. Keep the same reference.",12,Gray));
                    Field(input,"",weights,98);
                    Field(input,"Readings    /    amplitude @ phase per probe, same run order",Readings,98);
                    Header(input,"Absolute errors    /    per reading and per installed weight");
                    var row=new UniformGrid{Columns=4};input.Children.Add(row);
                    var names=new[]{"Amplitude","Phase °","Amount","Angle °"};
                    var boxes=new[]{Allowance,phase,mass,angle};
                    for(int i=0;i<boxes.Length;i++){
                        var cell=new StackPanel();cell.Children.Add(T(names[i],12,Gray));
                        Field(cell,"",boxes[i],32);row.Children.Add(cell);
                    }
                    Field(input,"Weight setting to predict    /    optional",target,33);
                    Field(input,"Later readings    /    optional, scored after prediction",Later,33);
                    Source.SelectionChanged+=(s,e)=>LoadSet();Source.SelectedIndex=0;
                }
                static string Format(object obj){return Data.F(Convert.ToDouble(obj));}
                static string WeightLine(object[] w){
                    return String.Join(", ",w.Cast<Json>().Select(z=>Format(z["magnitude"])+"@"+Format(z["phase_deg"])));
                }
                static string ReadLine(Json run){
                    return String.Join(", ",run.Items("readings").Select(o=>{
                        var t=((System.Collections.IEnumerable)o).Cast<object>().ToArray();
                        return Format(t[0])+"@"+Format(t[1]);
                    }));
                }
                void LoadSet(){
                    try{
                        Clear();
                        int i=Source.SelectedIndex;
                        string file=new[]{"transfer-probe","transfer","transfer-paired"}[i];
                        var q=Data.Read(Data.Load(Data.Local("Examples/"+file+".json")));
                        hint.Text=new[]{
                            "Four stations on a flexible rotor. One plane is tested at opposite angles. The default limits represent table rounding.",
                            "Predict the opposite weight on plane 4. The last reading stays outside the calibration and the consistency checks.",
                            "Two ends receive identical weights. This treats the pair as one input. Independent placement errors need more trials."
                        }[i];
                        rpm.Text=q.Text("rpm");signal.SelectedIndex=q.Text("signal")=="millivolts_rms"?0:1;
                        unit.SelectedIndex=q.Text("unit")=="g_mm"?0:1;
                        var runs=q.Items("runs").Cast<Json>().ToArray();
                        weights.Text=String.Join("\n",runs.Select(r=>WeightLine(r.Items("weights"))));
                        Readings.Text=String.Join("\n",runs.Select(ReadLine));
                        Allowance.Text=q.Obj("errors").Text("amplitude");phase.Text=q.Obj("errors").Text("phase_deg");
                        mass.Text=q.Text("weight_error");angle.Text=q.Text("angle_error_deg");
                        target.Text=WeightLine(q.Items("target"));
                        Later.Text=i==1?"83@111, 80@-72, 55@-79, 86@118":"";
                        Analyze();
                    }catch(Exception e){Error(e);}
                }
                static double[][] Signals(string text){
                    return Pairs(text,false).Select(p=>new[]{p.Number("peak_to_peak_um"),p.Number("phase_deg")}).ToArray();
                }
                Json Request(){
                    var w=Lines(weights);var y=Lines(Readings);
                    if(w.Length!=y.Length)throw new ArgumentException("Match each weight line to a reading line.");
                    return new Json{{"rpm",Value(rpm)},{"signal",signal.SelectedIndex==0?"millivolts_rms":"peak_to_peak_um"},
                        {"unit",unit.SelectedIndex==0?"g_mm":"grams_at_fixed_radius"},
                        {"weight_error",Value(mass)},{"angle_error_deg",Value(angle)},
                        {"errors",new Json{{"amplitude",Value(Allowance)},{"phase_deg",Value(phase)}}},
                        {"target",String.IsNullOrWhiteSpace(target.Text)?null:Pairs(target.Text,true)},
                        {"runs",w.Select((line,i)=>new Json{{"weights",Pairs(line,true)},{"readings",Signals(y[i])}}).ToArray()}};
                }
                void Error(Exception e){
                    Clear();output.Children.Clear();output.Children.Add(T(e.Message,14,"#983619",true));
                }
                internal void Analyze(){
                    try{
                        Clear();host.engine.Begin();var q=Request();
                        string file=host.engine.Input(Data.Stringify(q),".json");
                        try{Report=host.engine.Run("spindle","--transfer",file);}finally{File.Delete(file);}
                        Show(Report.Obj("estimate"));save.IsEnabled=true;
                    }catch(Exception e){Error(e);}
                }
                void Note(string line,bool warn=false){
                    var t=T(line,13,warn?"#8A421D":Gray,warn);
                    t.Margin=new Thickness(0,5,0,4);output.Children.Add(t);
                }
                static bool Conflict(Json test){return test.Text("excluded")=="True";}
                static bool Enough(Json test){return test.Text("informative")=="True";}
                void Show(Json r){
                    output.Children.Clear();
                    output.Children.Add(T(r.Text("settings")+" runs    /    "+r.Text("probes")+" probes    /    "+r.Text("planes")+
                        (r.Number("planes")==1?" plane":" planes"),19,"#165A71",true));
                    Note("Each check compares a lower bound on the discrepancy with the allowance from the entered errors.");
                    var keys=new[]{"installed_limits","arbitrary_weights","arbitrary_weights_and_datums"};
                    var names=new[]{"Stated weight limits","Allow any weight errors","Allow any weights and shaft offsets"};
                    string strongest=null;
                    for(int i=0;i<3;i++){
                        var test=r.Obj(keys[i]);bool blocked=Conflict(test);
                        if(blocked)strongest=keys[i];
                        Header(output,names[i]);
                        if(!Enough(test)){Note("Too few runs or probes to distinguish this case.");continue;}
                        Note((blocked?"Conflict":"Inconclusive")+"    ·    "+Number(test.Number("lower_bound"))+" minimum    /    "+
                            Number(test.Number("error_budget"))+" allowed    "+Units,blocked);
                    }
                    if(strongest!=null){
                        Header(output,"Probe checks    /    one omitted at a time");
                        var restored=r.Items("probe_omissions").Cast<Json>().Where(o=>Enough(o.Obj(strongest))&&!Conflict(o.Obj(strongest)))
                            .Select(o=>(o.Number("probe")+1).ToString()).ToArray();
                        Note(restored.Length==0?"No single omission leaves an informative check without the last conflict.":
                            "The last conflict clears when leaving out probe "+String.Join(" or ",restored)+". Check the original readings and setup.",true);
                        Note("An omission can hide a discrepancy. It cannot establish sensor failure. The original fit keeps every probe.");
                    }
                    if(r.Obj("prediction")!=null)ShowForecast(r.Obj("prediction"));
                    else if(!String.IsNullOrWhiteSpace(Later.Text))throw new ArgumentException("Enter a weight setting before comparing later readings.");
                    Note("An inconclusive result does not establish consistency. Assumes a fixed linear response at one speed. No machine approval.");
                }
                void ShowForecast(Json f){
                    Header(output,"Known setting    /    "+Units);
                    var channels=f.Items("channels").Cast<Json>().ToArray();
                    var observed=String.IsNullOrWhiteSpace(Later.Text)?null:Signals(Later.Text);
                    if(observed!=null&&(observed.Length!=channels.Length||observed.Any(x=>x[0]<0||x[0]>1e10||Math.Abs(x[1])>360)))
                        throw new ArgumentException("Enter one valid later amplitude@phase per probe.");
                    var results=new System.Collections.Generic.List<Json>();
                    var grid=new UniformGrid{Columns=4};output.Children.Add(grid);
                    foreach(string label in new[]{"Probe","Amplitude","Phase","Error / limit"})grid.Children.Add(T(label,12,Gray,true));
                    for(int i=0;i<channels.Length;i++){
                        var c=channels[i];double a=c.Number("amplitude"),deg=c.Number("nominal_phase_deg");
                        string phaseLabel=c["phase_half_width_deg"]==null?"Unresolved":Number(deg)+"°";
                        bool miss=false;string summary="—";
                        if(observed!=null){
                            double b=observed[i][0],d=(observed[i][1]-deg)*Math.PI/180;
                            double x=a-b*Math.Cos(d),y=b*Math.Sin(d),gap=Math.Sqrt(x*x+y*y);
                            double? limit=c["input_radius"]==null?(double?)null:c.Number("input_radius")+Value(Allowance)+2*b*Math.Sin(Value(phase)*Math.PI/360);
                            miss=limit.HasValue&&gap>limit.Value;
                            summary=Number(gap)+" / "+(limit.HasValue?Number(limit.Value):"—");
                            results.Add(new Json{{"observed",observed[i]},{"complex_error",gap},{"combined_limit",limit}});
                        }
                        foreach(string cell in new[]{(i+1).ToString(),Number(a),phaseLabel,summary})
                            grid.Children.Add(T(cell,13,miss?"#8A421D":"#165A71",true));
                    }
                    if(observed!=null){
                        Report["comparison"]=results.ToArray();
                        Note("Error includes amplitude and phase. The limit combines forecast and later reading errors. It excludes model error.");
                    }
                    if(f.Number("rank_perturbation")>=1)Note("Weight uncertainty prevents bounding this forecast.",true);
                }
                void Save(){
                    if(Report==null)return;
                    var d=new SaveFileDialog{Title="Save trial consistency report",Filter="JSON report|*.json",FileName="trial-consistency.json"};
                    if(d.ShowDialog(Window)!=true)return;
                    try{Data.Save(d.FileName,Data.Stringify(Report),false);}
                    catch(Exception e){MessageBox.Show(Window,e.Message,"Choose a new filename");}
                }
            }
        }
    }
}
}
