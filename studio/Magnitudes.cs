using System;
using System.Linq;
using System.Windows.Controls;
using System.Windows.Controls.Primitives;
using Json=System.Collections.Generic.Dictionary<string,object>;

namespace AxiomStudio {
partial class Studio {
    sealed partial class SpindleInspector {
        internal sealed partial class BalanceInspector {
            internal sealed partial class MeasurementInspector {
                bool Magnitude{get{return Source.SelectedIndex>=3;}}
                readonly StackPanel magnitudeHead=new StackPanel(),magnitudeTail=new StackPanel();
                readonly ComboBox movement=new ComboBox(),weightUnits=new ComboBox();
                readonly TextBox magnitudeSpeed=new TextBox(),targetWeight=new TextBox();
                internal readonly TextBox ReadingError=new TextBox(),Later=new TextBox();
                readonly string[] movementKeys={"displacement_mm","peak_to_peak_um","velocity_mm_s"};
                readonly string[] symbols={"mm","µm peak-to-peak","mm/s"};

                void MagnitudeFields(Panel parent){
                    Header(magnitudeHead,"One plane    /    one setting per line");
                    magnitudeHead.Children.Add(T("Enter amount@degrees, then a positive or zero amplitude for each probe. Use the same angular reference and probe order throughout.",12,Gray));
                    parent.Children.Add(magnitudeTail);
                    var cells=new UniformGrid{Columns=2};
                    magnitudeTail.Children.Add(cells);
                    var first=new StackPanel();var second=new StackPanel();
                    cells.Children.Add(first);cells.Children.Add(second);
                    Header(first,"Reading units");movement.ItemsSource=symbols;
                    movement.SelectionChanged+=(s,e)=>Clear();first.Children.Add(movement);
                    Header(second,"Weight units");weightUnits.ItemsSource=new[]{"g at fixed radius","g·mm"};
                    weightUnits.SelectionChanged+=(s,e)=>Clear();second.Children.Add(weightUnits);
                    Field(first,"Speed    /    rpm",magnitudeSpeed,34);
                    Field(second,"Error per reading    /    ±",ReadingError,34);
                    Field(magnitudeTail,"Setting to predict    /    amount @ degrees",targetWeight,34);
                    magnitudeTail.Children.Add(T("A known setting to evaluate. Weight and angle are assumed exact. Enter the full added weight relative to the same starting state as the trial rows.",12,Gray));
                    Field(magnitudeTail,"Later readings    /    optional comparison",Later,34);
                    magnitudeTail.Children.Add(T("One amplitude per probe, separated by commas. Only used after prediction. The same error limit applies.",12,Gray));
                }
                static string Weight(Json z){return z.Text("magnitude")+"@"+z.Text("phase_deg");}
                void LoadMagnitude(){
                    bool roll=Source.SelectedIndex==3;
                    var q=Data.Read(Data.Load(Data.Local(roll?"Examples/roll.json":"Examples/magnitudes.json")));
                    hint.Text=roll?"Manchester rig at 18 Hz. Two plotted displacements at bearing B1, measured at a 60 mm weight radius. The default error is one plot pixel.":
                        "Motor case at 1,425 rpm. Four readings from Ali, Table 1. The default error is illustrative. The later table uses inconsistent units.";
                    Runs.Text=String.Join("\n",q.Items("runs").Cast<Json>().Select(r=>Weight(r.Obj("weight"))+", "+Csv(r,"readings")));
                    magnitudeSpeed.Text=q.Text("rpm");ReadingError.Text=q.Text("absolute_error");
                    targetWeight.Text=Weight(q.Obj("target"));
                    Later.Text=roll?Data.F(205.0/238):"";
                    movement.SelectedIndex=Array.IndexOf(movementKeys,q.Text("reading_unit"));
                    weightUnits.SelectedIndex=q.Text("unit")=="g_mm"?1:0;
                }
                Json MagnitudeRequest(){
                    var rows=Lines(Runs).Select(line=>{
                        var f=line.Split(',');
                        if(f.Length<2)throw new ArgumentException("Add at least one amplitude after the weight on each line.");
                        return new Json{{"weight",Pair(f[0],true)},{"readings",f.Skip(1).Select(Data.Parse).ToArray()}};
                    }).ToArray();
                    return new Json{{"rpm",Value(magnitudeSpeed)},{"absolute_error",Value(ReadingError)},
                        {"unit",weightUnits.SelectedIndex==0?"grams_at_fixed_radius":"g_mm"},
                        {"reading_unit",movementKeys[movement.SelectedIndex]},
                        {"runs",rows},{"target",Pair(targetWeight.Text,true)}};
                }
                void ShowMagnitude(Json result){
                    var rows=result.Items("forecasts").Cast<Json>().ToArray();
                    int conflicts=(int)result.Number("inconsistent_probes");
                    var spans=rows.Select(r=>r.Items("amplitude_range")).ToArray();
                    double max=spans.Where(v=>v.Length==2).Select(v=>Convert.ToDouble(v[1])).DefaultIfEmpty(0).Max();
                    string unit=symbols[movement.SelectedIndex];
                    double[] later=null;
                    var comparison=new System.Collections.Generic.List<Json>();
                    if(!String.IsNullOrWhiteSpace(Later.Text)){
                        later=Later.Text.Split(',').Select(Data.Parse).ToArray();
                        if(later.Length!=rows.Length||later.Any(x=>x<0||x>1e10))
                            throw new ArgumentException("Enter one nonnegative later reading per probe or leave the field empty.");
                    }
                    var target=Report.Obj("request").Obj("target");
                    Metric("Amplitude only    /    known setting",target.Text("magnitude")+(weightUnits.SelectedIndex==0?" g":" g·mm")+" at "+target.Text("phase_deg")+"°");
                    if(conflicts>0)Note(conflicts+" probe(s) contradict the model at the stated error. Check readings, speed and trial settings.",true);
                    if(max>0)Note("Possible amplitudes on a shared scale from 0 to "+Number(max)+" "+unit+".");
                    for(int i=0;i<rows.Length;i++){
                        var v=rows[i];
                        string count=v.Text("pairs_checked");
                        Header(output,"Probe "+(i+1)+"    /    "+count+(count=="1"?" anchor pair":" anchor pairs"));
                        if(spans[i].Length!=2){
                            if(later!=null)comparison.Add(new Json{{"observed",later[i]},{"overlap",null}});
                            Note("No consistent range",true);continue;
                        }
                        double lo=Convert.ToDouble(spans[i][0]),hi=Convert.ToDouble(spans[i][1]);
                        output.Children.Add(T(Number(lo)+" – "+Number(hi)+" "+unit,19,"#165A71",true));
                        Band(lo,(lo+hi)*0.5,hi,max,false);
                        if(later!=null){
                            double e=Report.Obj("request").Number("absolute_error");
                            double miss=Math.Max(0,Math.Max(lo-later[i]-e,later[i]-hi-e));
                            bool overlaps=miss<=1e-12*Math.Max(hi,later[i]);
                            comparison.Add(new Json{{"observed",later[i]},{"overlap",overlaps},{"gap",overlaps?0:miss}});
                            Note("Later reading   "+Number(later[i])+" "+unit+(overlaps?"    ·    Overlaps the range":"    ·    Outside by "+Number(miss)+" "+unit),!overlaps);
                        }
                        if(v["relative_phase_deg"]==null)Note("Phase relative to the first reading is unresolved.",true);
                        else Note("Relative phase    "+Number(v.Number("relative_phase_deg"))+"° ± "+Number(v.Number("half_width_deg"))+"°");
                    }
                    if(later!=null)Report["comparison"]=comparison.ToArray();
                    Header(output,"Interpreting the range");
                    Note("The first reading defines zero phase. The direction follows the weight angle convention. Absolute shaft phase is unknown.");
                    Note("Additional angles can narrow the range. With reading errors, the range can include values that no single response achieves.");
                    Note("Assumes a fixed linear response at this speed. No balancing action is authorized.",true);
                }
            }
        }
    }
}
}
