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
            internal MeasurementInspector InspectMeasurements(){return new MeasurementInspector(host,Window);}
            internal sealed partial class MeasurementInspector {
                readonly Studio host;
                internal readonly Window Window;
                internal readonly ComboBox Source=new ComboBox();
                internal readonly TextBox Runs=new TextBox(),Observed=new TextBox();
                readonly ComboBox units=new ComboBox();
                readonly TextBox rpm=new TextBox(),weights=new TextBox(),change=new TextBox(),resolution=new TextBox();
                readonly TextBox[] limits={new TextBox(),new TextBox(),new TextBox(),new TextBox()};
                readonly StackPanel repeat=new StackPanel(),modal=new StackPanel(),output=new StackPanel();
                readonly TextBlock hint;
                readonly Button save;
                internal Json Report;
                bool Modal{get{return Source.SelectedIndex==1;}}

                void Clear(){
                    Report=null;save.IsEnabled=false;output.Children.Clear();
                    output.Children.Add(T("Choose Analyze to refresh these results.",14,Gray));
                }
                void Field(Panel parent,string title,TextBox box,int h){
                    if(title!="")Header(parent,title);
                    box.FontFamily=new FontFamily("Consolas");box.FontSize=13;box.Height=h;
                    box.Margin=new Thickness(0,4,6,3);box.AcceptsReturn=h>40;
                    box.HorizontalScrollBarVisibility=ScrollBarVisibility.Auto;
                    box.VerticalScrollBarVisibility=ScrollBarVisibility.Auto;
                    box.TextChanged+=(s,e)=>Clear();parent.Children.Add(box);
                }
                internal MeasurementInspector(Studio app,Window owner){
                    host=app;
                    var root=new DockPanel();
                    Window=host.Dialog("Axiom Studio    /    Measurement checks",Math.Min(1150,SystemParameters.WorkArea.Width-36),
                        Math.Min(858,SystemParameters.WorkArea.Height-44),
                        new Border{Background=B("#FFFFFF"),Padding=new Thickness(22,14,22,16),Child=root});
                    Window.Owner=owner;Window.MinWidth=860;Window.MinHeight=500;
                    var heading=T("Measurement checks",23,"#153A53",true);
                    heading.Margin=new Thickness(0,0,0,12);DockPanel.SetDock(heading,Dock.Top);root.Children.Add(heading);
                    var bar=new StackPanel{Orientation=Orientation.Horizontal,Margin=new Thickness(0,12,0,0)};
                    DockPanel.SetDock(bar,Dock.Bottom);root.Children.Add(bar);
                    var run=Btn("Analyze",Analyze);Accent(run);run.IsDefault=true;bar.Children.Add(run);
                    save=Btn("Save report",Save);
                    var close=Btn("Close",()=>Window.Close());close.IsCancel=true;
                    foreach(var b in new[]{save,close}){Frame(b);b.Margin=new Thickness(8,0,0,0);bar.Children.Add(b);}
                    var input=new StackPanel();
                    var scroll=Scroll(input);scroll.Width=480;scroll.Margin=new Thickness(0,0,14,0);root.Children.Add(scroll);
                    root.Children.Add(new Border{Background=B("#F0F5F7"),CornerRadius=new CornerRadius(10),Padding=new Thickness(16,9,16,12),Child=Scroll(output)});
                    Source.ItemsSource=new[]{"Repeated readings · simulated","Support stiffness · paper roll","Single readings · field compressor","Amplitude only · Manchester rig","Amplitude only · motor case"};
                    input.Children.Add(Source);hint=T("",13,Gray);hint.Margin=new Thickness(0,8,6,0);input.Children.Add(hint);
                    input.Children.Add(repeat);input.Children.Add(modal);input.Children.Add(magnitudeHead);
                    Header(repeat,"Shaft readings    /    peak-to-peak µm @ degrees");
                    repeat.Children.Add(T("Group, datum °, probe 1, probe 2, …   Use 0 for the reference, 1 for trial one, 2 for trial two, and so on.",12,Gray));
                    Header(modal,"Calibration    /    same machine");
                    modal.Children.Add(T("One row per setting in ascending order. Enter N/mm, then the frequencies in Hz for each matching mode.",12,Gray));
                    Field(input,"",Runs,127);
                    input.Children.Add(repeatTail);input.Children.Add(modalTail);
                    var grid=new UniformGrid{Columns=2};repeatTail.Children.Add(grid);
                    var speed=new StackPanel();var unit=new StackPanel();grid.Children.Add(speed);grid.Children.Add(unit);
                    Field(speed,"Speed    /    rpm",rpm,34);
                    Header(unit,"Plane units");units.ItemsSource=new[]{"g at fixed radii","g·mm"};
                    units.SelectionChanged+=(s,e)=>Clear();unit.Children.Add(units);
                    Field(repeatTail,"Trial additions    /    one row per trial",weights,59);
                    Field(repeatTail,"Known change    /    net amount @ angle per plane",change,34);
                    Header(repeatTail,"Error limits    /    readings and net weights");
                    var cells=new UniformGrid{Columns=4};repeatTail.Children.Add(cells);
                    var labels=new[]{"µm","Phase °","Amount","Angle °"};
                    for(int j=0;j<4;j++){
                        var cell=new StackPanel();cells.Children.Add(cell);cell.Children.Add(T(labels[j],12,Gray));Field(cell,"",limits[j],34);
                    }
                    Field(modalTail,"Observed modes    /    Hz",Observed,34);
                    Field(modalTail,"Frequency error    /    ± Hz",resolution,34);
                    MagnitudeFields(input);
                    Source.SelectionChanged+=(s,e)=>LoadSet();Source.SelectedIndex=0;
                }
                readonly StackPanel repeatTail=new StackPanel(),modalTail=new StackPanel();
                static string Csv(Json q,string key){
                    return String.Join(", ",q.Items(key).Select(x=>Data.F(Convert.ToDouble(x))));
                }
                void LoadSet(){
                    Clear();
                    magnitudeHead.Visibility=magnitudeTail.Visibility=Magnitude?Visibility.Visible:Visibility.Collapsed;
                    repeat.Visibility=repeatTail.Visibility=Modal||Magnitude?Visibility.Collapsed:Visibility.Visible;
                    modal.Visibility=modalTail.Visibility=Modal?Visibility.Visible:Visibility.Collapsed;
                    bool field=Source.SelectedIndex==2;
                    try{
                        if(Magnitude){LoadMagnitude();Analyze();return;}
                        var q=Data.Read(Data.Load(Data.Local("Examples/"+(Modal?"stiffness":field?"trials":"repeats")+".json")));
                        if(Modal){
                            hint.Text="Viitala & Viitala, Table 6. One shared horizontal support stiffness. Keep mode labels consistent across settings.";
                            Runs.Text=String.Join("\n",q.Items("calibration").Cast<Json>().Select(v=>v.Text("rate_n_mm")+", "+Csv(v,"modes_hz")));
                            Observed.Text=Csv(q,"observed_hz");resolution.Text=q.Text("frequency_error_hz");
                        }else{
                            hint.Text=field?"Compressor at 8,610 rpm. A single record per setting. The limits below are illustrative.":"The shaft datum rotates between records. Every probe in a record shares that offset.";
                            var trials=q.Items("trials").Cast<Json>().ToArray();
                            var rows=new System.Collections.Generic.List<string>();
                            for(int j=0;j<=trials.Length;j++){
                                var group=j==0?q:trials[j-1];
                                if(field)rows.Add(j+", 0, "+Row(group,j==0?"reference":"readings","peak_to_peak_um"));
                                else foreach(Json r in group.Items(j==0?"reference":"records"))
                                    rows.Add(j+", "+r.Text("datum_deg")+", "+Row(r,"readings","peak_to_peak_um"));
                            }
                            Runs.Text=String.Join("\n",rows);rpm.Text=q.Text("rpm");units.SelectedIndex=q.Text("unit")=="g_mm"?1:0;
                            weights.Text=String.Join("\n",trials.Select(t=>Row(t,"additions","magnitude")));
                            change.Text=Row(q,"change","magnitude");
                            var keys=new[]{"reading_um","phase_deg","amount","angle_deg"};
                            for(int j=0;j<4;j++)limits[j].Text=field?new[]{"0.127","0.5","0.05","0.5"}[j]:q.Obj("limits").Text(keys[j]);
                        }
                        Analyze();
                    }catch(Exception e){Error(e);}
                }
                Json Request(){
                    if(Magnitude)return MagnitudeRequest();
                    if(Modal){
                        var standards=Lines(Runs).Select(line=>{
                            var a=line.Split(',').Select(Data.Parse).ToArray();
                            return new Json{{"rate_n_mm",a[0]},{"modes_hz",a.Skip(1).ToArray()}};
                        }).ToArray();
                        return new Json{{"calibration",standards},{"observed_hz",Observed.Text.Split(',').Select(Data.Parse).ToArray()},
                            {"frequency_error_hz",Value(resolution)}};
                    }
                    var added=Lines(weights);
                    var records=Lines(Runs).Select(line=>{
                        var a=line.Split(',');int j;
                        if(a.Length<3||!int.TryParse(a[0],out j)||j<0||j>added.Length)
                            throw new ArgumentException("Enter a valid group, shaft datum and probe readings on every line.");
                        return new {Group=j,Record=new Json{{"datum_deg",Data.Parse(a[1])},{"readings",a.Skip(2).Select(x=>Pair(x,false)).ToArray()}}};
                    }).ToLookup(v=>v.Group,v=>v.Record);
                    return new Json{{"rpm",Value(rpm)},{"unit",units.SelectedIndex==0?"grams_at_fixed_radius":"g_mm"},
                        {"reference",records[0].ToArray()},{"change",Pairs(change.Text,true)},
                        {"limits",new Json{{"reading_um",Value(limits[0])},{"phase_deg",Value(limits[1])},{"amount",Value(limits[2])},{"angle_deg",Value(limits[3])}}},
                        {"trials",added.Select((a,i)=>new Json{{"additions",Pairs(a,true)},{"records",records[i+1].ToArray()}}).ToArray()}};
                }
                void Error(Exception e){
                    Clear();output.Children.Clear();output.Children.Add(T(e.Message,14,"#983619",true));
                }
                internal void Analyze(){
                    try{
                        Clear();host.engine.Begin();var q=Request();
                        string file=host.engine.Input(Data.Stringify(q),".json");
                        try{Report=host.engine.Run("spindle",Magnitude?"--magnitudes":Modal?"--stiffness":"--repeat",file);}finally{File.Delete(file);}
                        output.Children.Clear();var estimate=Report.Obj("estimate");
                        if(Magnitude)ShowMagnitude(estimate);else if(Modal)ShowRate(estimate);else ShowForecast(estimate);
                        save.IsEnabled=true;
                    }catch(Exception e){Error(e);}
                }
                void Note(string line,bool warning=false){
                    var t=T(line,13,warning?"#8A421D":Gray,warning);t.Margin=new Thickness(0,7,0,3);output.Children.Add(t);
                }
                void Metric(string title,string value){
                    Header(output,title);output.Children.Add(T(value,21,"#165A71",true));
                }
                // Use the same linear scale for related intervals. The dark tick marks the estimate.
                void Band(double lo,double mid,double hi,double scale,bool withEstimate=true){
                    if(scale<=0)return;
                    var track=new Grid{Height=16,Margin=new Thickness(0,5,0,2)};
                    foreach(var width in new[]{lo,Math.Max(0,mid-lo),Math.Max(0,hi-mid),Math.Max(0,scale-hi)})
                        track.ColumnDefinitions.Add(new ColumnDefinition{Width=new GridLength(width/scale,GridUnitType.Star)});
                    var line=new Border{Height=4,Background=B("#D2E2E8")};
                    Grid.SetColumnSpan(line,4);track.Children.Add(line);
                    var segment=new Border{Height=8,Background=B("#3CA59B"),CornerRadius=new CornerRadius(3)};
                    Grid.SetColumn(segment,1);Grid.SetColumnSpan(segment,2);track.Children.Add(segment);
                    if(!withEstimate){output.Children.Add(track);return;}
                    var tick=new Border{Width=3,Background=B("#133F57"),HorizontalAlignment=HorizontalAlignment.Right,Margin=new Thickness(0,0,-1,0)};
                    Grid.SetColumnSpan(tick,2);track.Children.Add(tick);
                    output.Children.Add(track);
                }
                static string Rate(double x){
                    return x<1||x>1e8?Number(x):x.ToString("#,0.##",System.Globalization.CultureInfo.InvariantCulture);
                }
                static string Range(Json v,string key){
                    return Rate(v.Number(key+"_lower_n_mm"))+" – "+
                        (v[key+"_upper_n_mm"]==null?"unbounded":Rate(v.Number(key+"_upper_n_mm")))+" N/mm";
                }
                void ShowRate(Json v){
                    Metric("Shared support stiffness",Rate(v.Number("rate_n_mm"))+" N/mm");
                    if(v.Text("extrapolated")=="True")Note("Outside the calibration span. Check against another support setting.",true);
                    if(v.Text("discordant_modes")=="True")Note("Modes disagree. Check mode labels and the calibration fit.",true);
                    double k=v.Number("rate_n_mm");
                    bool finite=v["deleted_upper_n_mm"]!=null;
                    double scale=finite?v.Number("deleted_upper_n_mm")*1.05:0;
                    Metric("Range from calibration residuals",Range(v,"scenario"));
                    if(finite)Band(v.Number("scenario_lower_n_mm"),k,v.Number("scenario_upper_n_mm"),scale);
                    Metric("Range from leaving each standard out",Range(v,"deleted"));
                    if(finite){
                        Band(v.Number("deleted_lower_n_mm"),k,v.Number("deleted_upper_n_mm"),scale);
                        Note("Both scales run from 0 to "+Rate(scale)+" N/mm. The dark marks show the estimate.");
                    }
                    Note("Both ranges include the frequency error. The second uses the largest miss when estimating one standard from the others.");
                    Header(output,"Individual estimates");
                    int i=0;
                    foreach(Json m in v.Items("modes")){
                        string value=m["rate_n_mm"]==null?"No positive solution":Rate(m.Number("rate_n_mm"))+" N/mm";
                        bool outside=m.Text("outside_calibration")=="True";
                        Note("Mode "+(++i)+"     "+value+(outside?"    ·    outside calibration":""),outside);
                    }
                    Note("These ranges describe sensitivity on one machine. They have no assigned confidence level.",true);
                }
                void ShowForecast(Json v){
                    var rows=v.Items("forecasts").Cast<Json>().ToArray();
                    int unresolved=(int)v.Number("unresolved_phases");
                    Metric("After the known change",(rows.Length-unresolved)+" of "+rows.Length+" phases bounded by input limits");
                    if(v.Text("all_settings_repeated")!="True")Note("At least one setting has only one record. Repeatability is unknown there.",true);
                    if(v.Number("rank_perturbation")>=1)Note("Trial errors may prevent a unique fit. The ranges are unavailable.",true);
                    if(v.Obj("nominal").Text("weak_separation")=="True")Note("Measurements poorly separate the planes.",true);
                    double scale=rows.Select(p=>p.Items("amplitude_range_um")).Where(a=>a.Length==2)
                        .Select(a=>Convert.ToDouble(a[1])).DefaultIfEmpty(0).Max();
                    if(scale>0)Note("Amplitude ranges share a scale from 0 to "+Number(scale)+" µm. The dark marks show the estimates.");
                    int i=0;
                    foreach(var p in rows){
                        var a=p.Items("amplitude_range_um");
                        string range=a.Length==2?Number(Convert.ToDouble(a[0]))+" – "+Number(Convert.ToDouble(a[1]))+" µm":"unbounded";
                        Header(output,"Probe "+(++i)+"    /    "+Number(p.Number("peak_to_peak_um"))+" µm peak-to-peak");
                        bool unknown=p["phase_deg"]==null;
                        Note(range+"     ·     "+(unknown?"Phase unresolved":Number(p.Number("phase_deg"))+"° ± "+Number(p.Number("half_width_deg"))+"°"),unknown);
                        if(a.Length==2)Band(Convert.ToDouble(a[0]),p.Number("peak_to_peak_um"),Convert.ToDouble(a[1]),scale);
                        Note("Reading contribution   "+Number(p.Number("reading_bound_um"))+" µm     ·     Weights   "+
                            (p["weight_bound_um"]==null?"unbounded":Number(p.Number("weight_bound_um"))+" µm"));
                    }
                    Header(output,"Scatter after datum correction    /    maximum per probe");
                    i=0;
                    foreach(Json r in v.Items("settings")){
                        string scatter=r.Number("count")==1?"unknown":String.Join(", ",r.Items("max_scatter_um").Select(x=>Number(Convert.ToDouble(x))))+" µm";
                        Note((i==0?"Reference":"Trial "+i)+"    ·    "+r.Text("count")+" records    ·    "+scatter);i++;
                    }
                    Note("Phase is unresolved if the range reaches zero. Model errors can exceed these limits. Do not use this estimate to authorize weight changes.",true);
                }
                void Save(){
                    if(Report==null)return;
                    var d=new SaveFileDialog{Title="Save measurement report",Filter="JSON report|*.json",FileName=Magnitude?"amplitude-report.json":Modal?"stiffness-report.json":"repeat-report.json"};
                    if(d.ShowDialog(Window)!=true)return;
                    try{Data.Save(d.FileName,Data.Stringify(Report),false);}
                    catch(Exception e){MessageBox.Show(Window,e.Message,"Choose a new filename");}
                }
            }
        }
    }
}
}
