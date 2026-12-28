using System;
using System.IO;
using System.Linq;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Controls.Primitives;
using Microsoft.Win32;
using Json=System.Collections.Generic.Dictionary<string,object>;

namespace AxiomStudio {
partial class Studio {
    sealed partial class SpindleInspector {
        internal sealed class SurveyInspector {
            readonly Studio host;
            internal readonly Window Window;
            internal Json Report;
            readonly StackPanel form=new StackPanel(),output=new StackPanel(),comparison=new StackPanel();
            internal readonly ComboBox Example=new ComboBox(),Retain=new ComboBox();
            readonly ComboBox units=new ComboBox(),sense=new ComboBox(),input=new ComboBox();
            internal readonly TextBox Baseline=new TextBox(),Left=new TextBox(),Observed=new TextBox();
            readonly TextBox rpm=new TextBox(),bound=new TextBox(),right=new TextBox();
            readonly TextBox[] trials={new TextBox(),new TextBox()};
            readonly Button save;
            readonly string[] signals={"mm_per_s","peak_to_peak_um","peak_um","mv_rms","proportional_voltage"};
            readonly string[] label={"mm/s","µm p-p","µm peak","mV RMS","voltage units"};
            readonly string[] weights={"grams_at_fixed_radius","g_mm"};
            static void Note(Panel part,string s,bool warning=false){
                var t=T(s,13,warning?"#913D1C":Gray);t.Margin=new Thickness(0,3,0,5);part.Children.Add(t);
            }
            static Panel Row(Panel p){
                var row=new UniformGrid{Columns=2};p.Children.Add(row);return row;
            }
            void Field(Panel part,string title,Control box){
                var cell=new StackPanel{Margin=new Thickness(0,2,10,4)};
                cell.Children.Add(T(title,12,Gray,true));box.Margin=new Thickness(0,3,0,0);
                cell.Children.Add(box);part.Children.Add(cell);
                if(box==Observed||box==Example)return;
                var text=box as TextBox;
                if(text!=null)text.TextChanged+=(s,e)=>Clear();
                else ((ComboBox)box).SelectionChanged+=(s,e)=>Clear();
            }
            internal SurveyInspector(Studio app,Window owner){
                host=app;
                var root=new DockPanel();
                Window=host.Dialog("Axiom Studio    /    Measured trials",Math.Min(1130,SystemParameters.WorkArea.Width-36),
                    Math.Min(847,SystemParameters.WorkArea.Height-44),
                    new Border{Background=B("#FFFFFF"),Padding=new Thickness(22,14,22,16),Child=root});
                Window.Owner=owner;Window.MinWidth=930;Window.MinHeight=540;
                var h=T("Measured trials   /   two-plane calibration",23,"#153A53",true);
                DockPanel.SetDock(h,Dock.Top);h.Margin=new Thickness(0,0,0,10);root.Children.Add(h);
                var bar=new StackPanel{Orientation=Orientation.Horizontal,Margin=new Thickness(0,10,0,0)};
                DockPanel.SetDock(bar,Dock.Bottom);root.Children.Add(bar);
                var run=Btn("Predict",Analyze);Accent(run);bar.Children.Add(run);
                save=Btn("Save report",Save);
                var close=Btn("Close",()=>Window.Close());close.IsCancel=true;
                var sweep=Btn("Bearing conditions",()=>new SweepInspector(host,Window).Window.ShowDialog());
                foreach(var b in new[]{sweep,save,close}){Frame(b);b.Margin=new Thickness(8,0,0,0);bar.Children.Add(b);}
                var sc=Scroll(form);sc.Width=461;sc.Margin=new Thickness(0,0,14,0);root.Children.Add(sc);
                var pane=new StackPanel();
                root.Children.Add(new Border{Background=B("#F0F5F7"),CornerRadius=new CornerRadius(10),Padding=new Thickness(17,8,17,12),Child=Scroll(pane)});
                pane.Children.Add(output);
                Header(pane,"Compare a later run");
                Note(pane,"Enter both measured amplitudes and phases after prediction. The comparison stays outside the calibration.");
                Field(pane,"A, phase °, B, phase °",Observed);
                pane.Children.Add(comparison);Observed.TextChanged+=(s,e)=>Compare();
                Example.ItemsSource=new[]{"UiTM   /   split correction at 50 mm","Proving rotor   /   repeat at 85 mm"};
                Field(form,"Load example   ·   replaces current entries",Example);
                units.ItemsSource=label;input.ItemsSource=new[]{"g at fixed radius","g·mm"};
                Retain.ItemsSource=new[]{"Removed","Retained"};sense.ItemsSource=new[]{"Same direction","Opposite directions"};
                var g=Row(form);Field(g,"Speed · rpm",rpm);Field(g,"Vibration unit",units);
                g=Row(form);Field(g,"Weight unit",input);Field(g,"Weight angle to phase",sense);
                g=Row(form);Field(g,"Disk 1 weight in second trial",Retain);Field(g,"Vector error limit · optional",bound);
                Header(form,"Calibration   /   one speed and phase reference");
                Note(form,"Use the same two probes in every run. Enter comma-separated values in the order shown.");
                Field(form,"Baseline   ·   A, phase °, B, phase °",Baseline);
                for(int i=0;i<2;i++)Field(form,"Trial "+(i+1)+"   ·   disk "+(i+1)+" weight, angle °, A, phase °, B, phase °",trials[i]);
                Header(form,"Forecast   /   total changes from baseline");
                Note(form,"Include any trial weights still present. Enter weight, angle ° pairs separated by commas. Leave empty for none.");
                Field(form,"Disk 1",Left);Field(form,"Disk 2",right);
                Example.SelectionChanged+=(s,e)=>LoadExample();
                Example.SelectedIndex=0;
            }
            static string Pair(Json z){return z.Text("magnitude")+", "+z.Text("phase_deg");}
            void LoadExample(){
                var q=Data.Read(Data.Load(Data.Local(Example.SelectedIndex==0?"Examples/survey.json":"Examples/survey-rigid.json")));
                var c=q.Obj("calibration");rpm.Text=c.Text("rpm");bound.Clear();
                input.SelectedIndex=0;units.SelectedIndex=Array.IndexOf(signals,c.Text("output_unit"));Retain.SelectedIndex=0;sense.SelectedIndex=0;
                Baseline.Text=String.Join(", ",c.Items("baseline").Cast<Json>().Select(Pair));
                for(int i=0;i<2;i++){
                    var t=(Json)c.Items("trials")[i];
                    trials[i].Text=Pair(t.Obj("weight"))+", "+String.Join(", ",t.Items("readings").Cast<Json>().Select(Pair));
                }
                var disks=((Json)q.Items("targets")[Example.SelectedIndex]).Items("disks");
                var values=disks.Select(x=>String.Join(", ",((System.Collections.IEnumerable)x).Cast<Json>().Select(Pair))).ToArray();
                Left.Text=values[0];right.Text=values[1];Analyze();
            }
            static Json[] Pairs(TextBox box,int count){
                if(count==0&&String.IsNullOrWhiteSpace(box.Text))return new Json[0];
                var a=box.Text.Split(',').Select(s=>Data.Parse(s.Trim())).ToArray();
                if(a.Length%2!=0||(count>0&&a.Length!=count*2))throw new ArgumentException("Check the number of comma-separated pairs.");
                return Enumerable.Range(0,a.Length/2).Select(i=>new Json{{"magnitude",a[2*i]},{"phase_deg",a[2*i+1]}}).ToArray();
            }
            Json Request(){
                var c=new Json{{"rpm",Value(rpm)},{"input_unit",weights[input.SelectedIndex]},{"output_unit",signals[units.SelectedIndex]},
                    {"angle_to_phase",sense.SelectedIndex==0?"same":"opposite"},{"first_trial",Retain.SelectedIndex==0?"removed":"retained"},
                    {"reading_error",String.IsNullOrWhiteSpace(bound.Text)?null:(object)Value(bound)},{"baseline",Pairs(Baseline,2)},
                    {"trials",trials.Select(t=>{var row=Pairs(t,3);return new Json{{"weight",row[0]},{"readings",row.Skip(1).ToArray()}};}).ToArray()}};
                var target=new Json{{"id","Forecast"},{"disks",new[]{Pairs(Left,0),Pairs(right,0)}}};
                return new Json{{"calibration",c},{"targets",new[]{target}}};
            }
            void Clear(){
                Report=null;save.IsEnabled=false;output.Children.Clear();Observed.Clear();Observed.IsEnabled=false;
                comparison.Children.Clear();Note(output,"Predict after editing the measurements or weights.");
            }
            static string Angle(Json z){return z["phase_deg"]==null?"phase unresolved":F(z.Number("phase_deg"))+"°";}
            Json Forecast(){return (Json)Report.Obj("estimate").Items("forecasts")[0];}
            internal void Analyze(){
                try{
                    Clear();host.engine.Begin();var path=host.engine.Input(Data.Stringify(Request()),".json");
                    try{Report=host.engine.Run("spindle","--survey",path);}finally{File.Delete(path);}
                    var e=Report.Obj("estimate");var f=Forecast();output.Children.Clear();
                    Header(output,"Predicted vibration   /   "+rpm.Text+" rpm");
                    for(int i=0;i<2;i++){
                        var row=(Json)f.Items("channels")[i];var z=row.Obj("predicted");
                        output.Children.Add(T((i==0?"A":"B")+"     "+F(z.Number("magnitude"))+" "+label[units.SelectedIndex]+"    ∠    "+Angle(z),18,"#153A53",true));
                        Note(output,"Amplitude change   "+F(row.Number("amplitude_change"))+" "+label[units.SelectedIndex]);
                        if(row["phase_half_width_deg"]!=null){
                            var width=row.Number("phase_half_width_deg");
                            Note(output,"Assumed limits   ±"+F(f.Number("error_radius"))+" in amplitude, ±"+F(width)+"° in phase",width>=90);
                        }
                        if(z.Number("magnitude")<0.01*Math.Abs(row.Number("amplitude_change")))Note(output,"Near cancellation. Small measurement errors can change the phase substantially.",true);
                    }
                    Header(output,"Response per unit weight   /   magnitude and phase");
                    for(int i=0;i<2;i++){
                        var a=((System.Collections.IEnumerable)e.Items("influence_by_probe")[i]).Cast<Json>();
                        Note(output,(i==0?"A":"B")+"     "+String.Join("      ",a.Select((z,j)=>"Disk "+(j+1)+"   "+F(z.Number("magnitude"))+" ∠ "+Angle(z))));
                    }
                    Note(output,"Reading error multiplier   "+F(f.Number("reading_error_gain"))+"×");
                    if(e["second_independent_fraction"]==null)Note(output,"The probes cannot distinguish both disks in an inverse fit.",true);
                    Note(output,"Experimental linear estimate. No balance or operating speed approval.",true);
                    save.IsEnabled=true;Observed.IsEnabled=true;
                }catch(Exception e){Clear();output.Children.Clear();Note(output,e.Message,true);}
            }
            void Compare(){
                comparison.Children.Clear();
                if(Report==null)return;
                Report.Remove("comparison");save.IsEnabled=true;
                if(String.IsNullOrWhiteSpace(Observed.Text))return;
                try{
                    var measured=Pairs(Observed,2);
                    var rows=measured.Select((z,i)=>{
                        double mag=z.Number("magnitude"),angle=z.Number("phase_deg");
                        if(mag<0||Math.Abs(angle)>360)throw new ArgumentException("Use nonnegative amplitudes and angles within ±360°.");
                        var p=((Json)Forecast().Items("channels")[i]).Obj("predicted");
                        object delta=mag==0||p["phase_deg"]==null?null:(object)Math.Abs(Math.IEEERemainder(angle-p.Number("phase_deg"),360));
                        return new Json{{"measured",z},{"amplitude_error",Math.Abs(mag-p.Number("magnitude"))},{"phase_error_deg",delta}};
                    }).ToArray();
                    Report["comparison"]=rows;
                    for(int i=0;i<2;i++){
                        var r=rows[i];
                        Note(comparison,(i==0?"A":"B")+"   Absolute error   "+F(r.Number("amplitude_error"))+" "+label[units.SelectedIndex]+
                            "   /   "+(r["phase_error_deg"]==null?"phase unavailable":F(r.Number("phase_error_deg"))+"°"));
                    }
                }catch(Exception e){save.IsEnabled=false;Note(comparison,e.Message,true);}
            }
            void Save(){
                if(Report==null)return;
                var d=new SaveFileDialog{Title="Save measurements and forecast",Filter="JSON report|*.json",FileName="measured-trials.json"};
                if(d.ShowDialog(Window)!=true)return;
                try{Data.Save(d.FileName,Data.Stringify(Report),false);}catch(Exception e){MessageBox.Show(Window,e.Message,"Choose a new filename");}
            }
        }
    }
}
}
