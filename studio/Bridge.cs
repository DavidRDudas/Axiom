using System;
using System.IO;
using System.Linq;
using System.Windows;
using System.Windows.Controls;
using Microsoft.Win32;
using Json=System.Collections.Generic.Dictionary<string,object>;

namespace AxiomStudio {
partial class Studio {
    sealed partial class SpindleInspector {
        internal sealed class BridgeInspector {
            readonly Studio host;
            internal readonly Window Window;
            internal Json Report;
            readonly Json split=Data.Read(Data.Load(Data.Local("Examples/split.json")));
            bool Interference {get{return rig.SelectedIndex==7;}}
            bool SplitRig {get{return rig.SelectedIndex==6||Interference;}}
            readonly Json loaded=Data.Read(Data.Load(Data.Local("Examples/load.json")));
            bool LoadedRig {get{return rig.SelectedIndex==5;}}
            readonly Json phase=Data.Read(Data.Load(Data.Local("Examples/phase.json")));
            bool Phase {get{return rig.SelectedIndex==4;}}
            readonly Json curves=Data.Read(Data.Load(Data.Local("Examples/curves.json")));
            readonly TextBlock[] units=new TextBlock[2];
            readonly TextBlock explanation=T("",13,Gray);
            readonly StackPanel extra=new StackPanel();
            internal readonly TextBox Speed=new TextBox();
            bool Independent {get{return rig.SelectedIndex==3;}}
            readonly Json shaft=Data.Read(Data.Load(Data.Local("Examples/bridge.json")));
            readonly Json anchor=Data.Read(Data.Load(Data.Local("Examples/bridge-anchored.json")));
            internal readonly ComboBox rig=new ComboBox();
            readonly TextBlock source=T("",13,"#913D1C");
            readonly StackPanel output=new StackPanel();
            readonly ComboBox station=new ComboBox();
            readonly Button save;
            internal readonly TextBox Mass=new TextBox(),Angle=new TextBox();
            readonly TextBox firstAngle=new TextBox(),secondMass=new TextBox();

            static void Note(Panel p,string text,bool alert=false){
                var t=T(text,13,alert?"#913D1C":Gray);t.Margin=new Thickness(0,4,0,8);p.Children.Add(t);
            }
            void Plane(Panel p,string name,TextBox moment,TextBox angle,int i){
                Header(p,name);
                var row=new StackPanel{Orientation=Orientation.Horizontal};
                var a=(Json)((Json)shaft.Items("targets")[0]).Items("weights")[i];
                foreach(var box in new[]{moment,angle}){
                    var cell=new StackPanel{Width=145,Margin=new Thickness(0,0,8,7)};
                    if(box==moment){units[i]=T("",12,Gray,true);cell.Children.Add(units[i]);}
                    else cell.Children.Add(T("Angle  /  degrees",12,Gray,true));
                    box.Margin=new Thickness(0,4,0,2);
                    box.Text=F(a.Number(box==moment?"magnitude":"phase_deg"));
                    box.TextChanged+=(s,e)=>Clear();
                    cell.Children.Add(box);row.Children.Add(cell);
                }
                p.Children.Add(row);
            }
            internal BridgeInspector(Studio app,Window owner){
                host=app;var root=new DockPanel();
                Window=host.Dialog("Axiom Studio    /    Across speeds",Math.Min(1010,SystemParameters.WorkArea.Width-36),
                    Math.Min(722,SystemParameters.WorkArea.Height-44),new Border{Background=B("#FFFFFF"),Padding=new Thickness(22,14,22,16),Child=root});
                Window.Owner=owner;Window.MinWidth=923;Window.MinHeight=520;
                var head=T("Two disks   /   vibration across speeds",22,"#153A53",true);
                DockPanel.SetDock(head,Dock.Top);head.Margin=new Thickness(0,0,0,10);root.Children.Add(head);
                var bar=new StackPanel{Orientation=Orientation.Horizontal,Margin=new Thickness(0,10,0,0)};
                DockPanel.SetDock(bar,Dock.Bottom);root.Children.Add(bar);
                var run=Btn("Predict",Analyze);Accent(run);bar.Children.Add(run);
                save=Btn("Save report",Save);var close=Btn("Close",()=>Window.Close());close.IsCancel=true;
                foreach(var b in new[]{save,close}){Frame(b);b.Margin=new Thickness(8,0,0,0);bar.Children.Add(b);}
                var form=new StackPanel();var sc=Scroll(form);sc.Width=351;sc.Margin=new Thickness(0,0,14,0);root.Children.Add(sc);
                root.Children.Add(new Border{Background=B("#F0F5F7"),CornerRadius=new CornerRadius(10),Padding=new Thickness(16,10,16,12),Child=Scroll(output)});
                Header(form,"Test machine and weight settings");
                rig.ItemsSource=new[]{"MTI   /   initial rotor","Asymmetric rig   /   pair A","Asymmetric rig   /   pair B","GE   /   independent responses","TAMU   /   shaft phase and resonance","RK-4   /   paired disk loads","TAMU   /   split resonances","TAMU   /   resonance interference"};
                rig.Margin=new Thickness(0,4,24,8);form.Children.Add(rig);
                explanation.TextWrapping=TextWrapping.Wrap;explanation.Margin=new Thickness(0,4,20,6);form.Children.Add(explanation);
                Plane(form,"First disk",Mass,firstAngle,0);
                Plane(form,"Second disk",secondMass,Angle,1);
                extra.Children.Add(T("Additional speed in rpm (optional)",12,Gray,true));
                Speed.Margin=new Thickness(0,4,24,6);Speed.TextChanged+=(s,e)=>Clear();extra.Children.Add(Speed);form.Children.Add(extra);
                Header(form,"Probe");
                rig.SelectedIndex=6;station.Margin=new Thickness(0,4,24,10);form.Children.Add(station);
                station.SelectionChanged+=(s,e)=>{if(Report!=null&&station.SelectedIndex>=0)ShowResults();};
                source.TextWrapping=TextWrapping.Wrap;source.Margin=new Thickness(0,4,16,8);form.Children.Add(source);
                Mass.TextChanged+=(s,e)=>{if(SplitRig)secondMass.Text=Mass.Text;};
                rig.SelectionChanged+=(s,e)=>LoadRig();LoadRig();
            }
            void LoadRig(){
                Clear();bool m=rig.SelectedIndex==0;
                firstAngle.IsEnabled=Angle.IsEnabled=secondMass.IsEnabled=!SplitRig;
                explanation.Text=LoadedRig?"Enter positive masses in grams at 30 mm. Both angles use the same shaft mark. The rig has holes every 22.5 degrees.":Phase?"Enter grams at 70 mm. First disk is drive end, second is free end. Trials at 0° support only 0° and 180° for active weights.":Independent?"Enter grams at the original mounting holes and angles in degrees of lag. Both trial planes use the same shaft mark.":
                    "Multiply grams by radius in millimetres. Both angles use the same shaft mark.";
                for(int i=0;i<2;i++)units[i].Text=LoadedRig?"Mass   /   grams":Phase?(i==0?"Drive   /   grams":"Free   /   grams"):Independent?(i==0?"T1  /  grams":"T3  /  grams"):"Moment  /  g·mm";
                extra.Visibility=LoadedRig||Independent||Phase?Visibility.Visible:Visibility.Collapsed;Speed.Clear();
                station.ItemsSource=LoadedRig?new[]{"Plane 1    X","Plane 1    Y","Plane 2    X","Plane 2    Y"}:Phase?new[]{"CX    Midspan","CY    Midspan"}:Independent?new[]{"P1    Shaft","Bearing housing 1","P2    Plane T1","P3    Center","P4    Plane T3","P5    Shaft","Bearing housing 2"}:m?new[]{"1    Aluminum end","2    Center disk","3    Shaft near bearing","4    Drive end"}:
                    new[]{"4 Y","4 Z","6 Y","6 Z"};
                station.SelectedIndex=m?3:0;
                source.Text=LoadedRig?"Single-disk trials at 1005 rpm. One bending mode at 1648 rpm with 4% damping. Data by M. Nouioua, CC BY 4.0. See README for source.":Phase?"Both disks use the same calibration speeds from 1700 to 4900 rpm. Add a speed halfway between trials, such as 3800 rpm.":Independent?"Only 2400 and 2800 rpm were used for calibration. Additional speeds must be at least 200 rpm from each and within 400 rpm of the range.":m?"Center and drive-end disks. NASA CR-121107 with estimated support rates and damping.":
                    "Left and right disks. One 900 rpm calibration with approximate phase. Large errors are possible.";
                if(SplitRig){
                    explanation.Text="Equal weights on opposite rotor ends, 180° apart. Edit the first mass to change both. Try 0.032 g or 0.040 g per end.";
                    station.ItemsSource=new[]{"Left bearing    Vertical"};station.SelectedIndex=0;
                    units[0].Text=units[1].Text="Mass   /   grams";
                    Mass.Text="0.04";secondMass.Text=Mass.Text;firstAngle.Text="0";Angle.Text="180";
                    source.Text="Gas bearing coast-down at 5.08 bar. San Andrés and Ryu, Texas A&M, 2006. Calibrated from two measured curves at 0.030 and 0.034 g per end.";
                    Analyze();return;
                }
                var first=(LoadedRig?loaded:Phase?phase:Independent?curves:m?shaft:anchor).Items("targets").Cast<Json>().First(t=>LoadedRig||Phase||Independent||m||t.Text("id").StartsWith(rig.SelectedIndex==1?"a-":"b-"));
                var loads=first.Items(LoadedRig?"masses_g":"weights").Cast<Json>().ToArray();
                Mass.Text=F(loads[0].Number("magnitude")/(Phase?70:1));firstAngle.Text=F(loads[0].Number("phase_deg"));
                secondMass.Text=F(loads[1].Number("magnitude")/(Phase?70:1));Angle.Text=F(loads[1].Number("phase_deg"));
                Analyze();
            }
            void Clear(){
                Report=null;save.IsEnabled=false;output.Children.Clear();Note(output,"Predict again to apply both disk settings.");
            }
            internal void Analyze(){
                try{
                    Clear();
                    if(SplitRig){
                        var study=Data.Read(Data.Stringify(split));
                        var loadCase=(Json)study.Items("targets")[0];
                        loadCase["grams"]=Value(Mass);loadCase["id"]="studio";
                        host.engine.Begin();var path=host.engine.Input(Data.Stringify(study),".json");
                        try{Report=host.engine.Run("spindle",Interference?"--interference":"--split",path);}finally{File.Delete(path);}
                        ShowResults();save.IsEnabled=true;return;
                    }
                    var q=Data.Read(Data.Stringify(LoadedRig?loaded:Phase?phase:Independent?curves:rig.SelectedIndex==0?shaft:anchor));
                    if((LoadedRig||Independent||Phase)&&!String.IsNullOrWhiteSpace(Speed.Text)){
                        var t=Data.Read(Data.Stringify(q.Items("targets")[0]));
                        t["id"]="added";t["rpm"]=Value(Speed);
                        if(LoadedRig&&q.Items("targets").Cast<Json>().Any(row=>row.Number("rpm")==t.Number("rpm")))
                            throw new Exception("Choose a speed outside the two displayed settings.");
                        q["targets"]=q.Items("targets").Cast<Json>().Concat(new[]{t}).OrderBy(row=>row.Number("rpm")).ToArray();
                    }
                    if(!LoadedRig&&!Phase&&!Independent&&rig.SelectedIndex!=0)q["targets"]=q.Items("targets").Cast<Json>().Where(t=>t.Text("id").StartsWith(rig.SelectedIndex==1?"a-":"b-")).ToArray();
                    foreach(Json t in q.Items("targets")){
                        var w=t.Items(LoadedRig?"masses_g":"weights").Cast<Json>().ToArray();
                        if(LoadedRig||Phase)t["id"]="rpm-"+F(t.Number("rpm"));
                        w[0]["magnitude"]=Value(Mass)*(Phase?70:1);w[0]["phase_deg"]=Value(firstAngle);
                        w[1]["magnitude"]=Value(secondMass)*(Phase?70:1);w[1]["phase_deg"]=Value(Angle);
                    }
                    host.engine.Begin();var f=host.engine.Input(Data.Stringify(q),".json");
                    try{Report=host.engine.Run("spindle",LoadedRig?"--probe":Phase?"--phase":Independent?"--curves":"--bridge",f);}finally{File.Delete(f);}
                    ShowResults();save.IsEnabled=true;
                }catch(Exception e){Clear();output.Children.Clear();Note(output,e.Message,true);}
            }
            void ShowSweep(Json forecast){
                var response=forecast.Items("amplitude").Select(v=>Convert.ToDouble(v)).ToArray();
                var sweep=(Json)Report.Obj("request").Items("targets")[0];
                var grid=sweep.Items("rpm").Select(v=>Convert.ToDouble(v)).ToArray();
                Header(output,"Left bearing   /   vertical displacement");
                Note(output,"Predicted peak µm at shaft frequency after baseline subtraction");
                var chart=new Canvas{Width=426,Height=186,HorizontalAlignment=HorizontalAlignment.Left,Background=B("#FFFFFF"),Margin=new Thickness(0,4,0,8)};
                output.Children.Add(chart);
                Action<double,double,string> label=(x,y,text)=>{
                    var item=T(text,11,Gray);Canvas.SetLeft(item,x);Canvas.SetTop(item,y);chart.Children.Add(item);
                };
                double cap=Math.Max(1,Math.Ceiling(response.Max()*1.05));
                Func<double,double> X=n=>37+365*(n-grid.First())/(grid.Last()-grid.First());
                Func<double,double> Y=a=>153-135*a/cap;
                for(int i=0;i<=4;i++){
                    var y=Y(i*cap/4);
                    chart.Children.Add(new System.Windows.Shapes.Line{X1=37,X2=402,Y1=y,Y2=y,Stroke=B("#DFE9ED")});
                    label(4,y-7,F(i*cap/4));
                }
                for(int k=10000;k<=40000;k+=10000)label(X(k)-16,158,F(k));
                label(394,158,"rpm");
                if(Interference){
                    foreach(Json region in forecast.Items("regions")){
                        foreach(var item in region.Items("spans_rpm")){
                            var span=((System.Collections.IEnumerable)item).Cast<object>().ToArray();
                            double left=X(Convert.ToDouble(span[0])),right=X(Convert.ToDouble(span[1]));
                            var band=new System.Windows.Shapes.Rectangle{Fill=B("#E6B263"),Opacity=0.34,Width=Math.Max(1,right-left),Height=135};
                            Canvas.SetLeft(band,left);Canvas.SetTop(band,18);chart.Children.Add(band);
                        }
                    }
                }
                var curve=new System.Windows.Shapes.Polyline{Stroke=B("#087C77"),StrokeThickness=2.5};
                for(int k=0;k<response.Length;k++)curve.Points.Add(new Point(X(grid[k]),Y(response[k])));
                chart.Children.Add(curve);
                int j=0;
                foreach(Json peak in forecast.Items("peaks")){
                    j++;
                    if(Interference){
                        var region=(Json)forecast.Items("regions")[j-1];
                        if(region["center_rpm"]!=null){
                            var pair=((System.Collections.IEnumerable)region.Items("spans_rpm")[0]).Cast<object>().ToArray();
                            string interval=String.Format("{0:0}–{1:0}",pair[0],pair[1]);
                            Header(output,"Peak "+j+"     "+interval+" rpm      "+F(peak.Number("amplitude"))+" µm");
                        }
                    }
                    if(peak==null){Note(output,"Peak "+j+" is unresolved in this band.",true);continue;}
                    double n=peak.Number("rpm"),a=peak.Number("amplitude");
                    var marker=new System.Windows.Shapes.Ellipse{Width=9,Height=9,Fill=B("#AF4E17")};
                    Canvas.SetLeft(marker,X(n)-4.5);Canvas.SetTop(marker,Y(a)-4.5);chart.Children.Add(marker);
                    if(!Interference)Header(output,"Peak "+j+"     "+F(Math.Round(n))+" rpm      "+F(a)+" µm");
                }
                if(Interference)Note(output,"Gold bands show speeds within 1% of each maximum. The model combines both modes before estimating amplitude.");
                if(Convert.ToBoolean(forecast["extrapolated_load"]))Note(output,"This mass is outside the measured calibration range.",true);
                Note(output,"The curve estimates amplitude only. Broad peaks and the spacing of published measurements limit speed accuracy. Experimental use only.",true);
            }
            void ShowResults(){
                output.Children.Clear();
                var rows=Report.Obj("estimate").Items("forecasts").Cast<Json>().ToArray();
                if(SplitRig){ShowSweep(rows[0]);return;}
                int i=station.SelectedIndex;
                var probes=rows.Select(r=>(Json)r.Items("probes")[i]).ToArray();
                double max=probes.Max(z=>z.Number("magnitude"));
                Header(output,station.SelectedItem.ToString()+"   /   synchronous displacement");
                Note(output,LoadedRig?"Peak displacement after slow-roll correction. Phase is relative to the falling shaft pulse. Bars use the largest value shown.":Phase?"Change from the balanced rotor in µm. Signed phase uses the shaft reference.":Independent?"Total vibration in mils (0.001 inch) and phase lag in degrees.":rig.SelectedIndex==0?"Peak-to-peak amplitude and phase lead relative to the shaft mark.":"Amplitude and signed phase in the published probe convention.");
                for(int j=-1;j<rows.Length;j++){
                    var line=new StackPanel{Orientation=Orientation.Horizontal,Margin=new Thickness(0,6,0,6)};
                    var z=j<0?null:probes[j];
                    var labels=j<0?new[]{"rpm",Independent?"mils":"µm","Phase"}:new[]{F(rows[j].Number("rpm")),F(z.Number("magnitude")),z["phase_deg"]==null?"—":F(z.Number("phase_deg"))+"°"};
                    for(int k=0;k<3;k++){
                        var cell=T(labels[k],13,j<0?Gray:"#153A53",k==0||j<0);
                        cell.Width=k==0?76:92;line.Children.Add(cell);
                    }
                    if(j>=0)line.Children.Add(new Border{Width=max>0?156*z.Number("magnitude")/max:0,Height=10,CornerRadius=new CornerRadius(4),Background=B("#13867F")});
                    output.Children.Add(line);
                }
                if(LoadedRig){
                    var fit=Report.Obj("estimate");
                    Header(output,"Load and resonance");
                    Note(output,"Resultant    "+F(rows[0].Number("resultant_g_mm"))+" g·mm     /     Added mass    "+F(rows[0].Number("mass_ratio")*1600)+" g");
                    foreach(var row in rows)Note(output,F(row.Number("rpm"))+" rpm     /     Effective mode    "+F(row.Number("effective_mode_rpm"))+" rpm");
                    var adjustment=(Json)fit.Items("probe_fits")[i];
                    Header(output,adjustment["width_g"]==null?"Probe correction skipped":"Probe correction selected");
                    Note(output,"Held mass levels     "+F(adjustment.Number("unadjusted_cv_mae_um"))+" → "+F(adjustment.Number("cv_mae_um"))+" µm mean vector error");
                    bool outside=rows.Any(r=>Convert.ToBoolean(r["outside_trial_resultant"]));
                    Note(output,(outside?"Resultant exceeds the isolated trials. ":"")+"Only 1005 and 1206 rpm have paired measurements. The effective mode is an estimate. No loaded peak was measured.",true);
                }else if(Phase){
                    var fit=Report.Obj("estimate");
                    Header(output,"Phase direction   /   "+fit.Text("phase"));
                    Note(output,"Relative error on calibration folds     Lead  "+F(100*fit.Number("lead_cv_relative_rms"))+"%     Lag  "+F(100*fit.Number("lag_cv_relative_rms"))+"%");
                    foreach(Json disk in fit.Items("calibration")){
                        var c=(Json)disk.Items("channels")[i];var pole=c.Obj("pole");
                        Note(output,disk.Text("label")+"     "+F(pole.Number("rpm"))+" rpm     damping "+F(pole.Number("damping_ratio"))+
                            (Convert.ToBoolean(c["bracketed"])?"":"     outside or at edge of speed range"));
                    }
                    bool outside=rows.Any(r=>r.Items("outside_weight_range").Any(Convert.ToBoolean));
                    Note(output,(outside?"Mass exceeds the 3.88 g trials. ":"")+"The two disks were tested separately. Joint response assumes linear addition.",true);
                }else if(Independent){
                    Header(output,"Contributions at each speed");
                    Note(output,"Each entry shows amplitude and lag. The total includes cancellation between components.");
                    for(int j=-1;j<rows.Length;j++){
                        var line=new StackPanel{Orientation=Orientation.Horizontal,Margin=new Thickness(0,4,0,5)};
                        var labels=new[]{"rpm","Rotor","T1","T3"};
                        if(j>=0){
                            labels[0]=F(rows[j].Number("rpm"));int k=1;
                            foreach(var v in new[]{probes[j].Obj("rotor")}.Concat(probes[j].Items("increments").Cast<Json>()))
                                labels[k++]=F(v.Number("magnitude"))+"  ∠ "+F(v.Number("phase_deg"))+"°";
                        }
                        for(int k=0;k<4;k++){
                            var cell=T(labels[k],12,j<0?Gray:"#153A53",k==0||j<0);cell.Width=k==0?63:134;line.Children.Add(cell);
                        }
                        output.Children.Add(line);
                    }
                    bool outside=rows.Any(r=>r.Items("outside_weight_range").Any(Convert.ToBoolean));
                    Note(output,"Speeds extend beyond calibration."+(outside?" Added mass exceeds a trial level.":"")+" The saved report contains all seven probes.",true);
                }else Note(output,"Bars scale to the largest amplitude shown. The saved report includes all four probes and the complete model.");
                Note(output,"Experimental forecast. Do not use to set operating limits or select balance corrections.",true);
            }
            void Save(){
                if(Report==null)return;
                var d=new SaveFileDialog{Title="Save all probes",Filter="JSON report|*.json",FileName="two-disks.json"};
                if(d.ShowDialog(Window)!=true)return;
                try{Data.Save(d.FileName,Data.Stringify(Report),false);}catch(Exception e){MessageBox.Show(Window,e.Message,"Choose a new filename");}
            }
        }
    }
}
}
