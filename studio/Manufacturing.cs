using System;
using System.IO;
using System.Linq;
using System.Collections.Generic;
using System.Globalization;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Controls.Primitives;
using System.Windows.Shapes;
using Microsoft.Win32;
using Json=System.Collections.Generic.Dictionary<string,object>;

namespace AxiomStudio {
partial class Studio {
    sealed class Manufacturing {
        readonly Studio host;
        internal readonly Window Window;
        internal readonly Dictionary<string,TextBox> Fields=new Dictionary<string,TextBox>();
        internal readonly ComboBox Samples=new ComboBox(),Method=new ComboBox();
        internal readonly TextBox Measured=new TextBox(),Pairs=new TextBox(),AgeData=new TextBox(),Residual=new TextBox();
        readonly Json[] curves;
        static readonly string[] deformationKeys={"seating_um","ovality_fraction","recoverable_fraction","recovery_time_hours","unloaded_hours"};
        internal Json Report;
        readonly StackPanel form=new StackPanel(),stats=new StackPanel(),comparison=new StackPanel(),history=new StackPanel();
        readonly Button save,compare;
        readonly Json[] samples;
        bool filling;
        Json selected;

        static string F(double x){return x.ToString("#,0.###",CultureInfo.InvariantCulture);}
        static string N(double x){return F(x/1000)+" kN";}
        static string Percent(double prediction,double observed){return F(100*Math.Abs(prediction/observed-1))+"% error";}
        static void Header(StackPanel panel,string text){
            var t=T(text,15,"#006D66",true);t.Margin=new Thickness(0,10,0,5);panel.Children.Add(t);
        }
        static UIElement Scroll(UIElement panel){
            return new ScrollViewer{Content=panel,VerticalScrollBarVisibility=ScrollBarVisibility.Auto,
                HorizontalScrollBarVisibility=ScrollBarVisibility.Disabled};
        }
        void Row(params string[] names){
            var row=new UniformGrid{Rows=1,Columns=names.Length/2};form.Children.Add(row);
            for(int i=0;i<names.Length;i+=2){
                string key=names[i];
                var cell=new StackPanel{Margin=new Thickness(0,0,9,5)};
                var input=new TextBox();Fields.Add(key,input);
                input.TextChanged+=(s,e)=>Invalidate(key);
                var t=T(names[i+1],12,"#445F76",true);t.Margin=new Thickness(0,0,0,3);
                cell.Children.Add(t);cell.Children.Add(input);row.Children.Add(cell);
            }
        }
        internal Manufacturing(Studio studio){
            host=studio;
            var root=new DockPanel();
            Window=studio.Dialog("Axiom Studio    /    Manufacturing",Math.Min(1080,SystemParameters.WorkArea.Width-32),
                Math.Min(855,SystemParameters.WorkArea.Height-36),new Border{Background=B("#FFFFFF"),Padding=new Thickness(21,15,21,15),Child=root});
            Window.MinWidth=800;Window.MinHeight=545;
            var top=new DockPanel{Margin=new Thickness(0,0,0,9)};DockPanel.SetDock(top,Dock.Top);root.Children.Add(top);
            var extra=Data.Read(Data.Load(Data.Local("Examples/lot-cases.json")));
            curves=extra.Items("curves").Cast<Json>().ToArray();
            samples=Data.Read(Data.Load(Data.Local("Examples/manufacture-cases.json"))).Items("cases").Cast<Json>()
                .Concat(extra.Items("cases").Cast<Json>()).ToArray();
            Samples.ItemsSource=samples.Select(x=>x.Text("label")).ToArray();Samples.MinWidth=250;
            Samples.VerticalAlignment=VerticalAlignment.Center;Samples.ToolTip="Load a published test and replace the fields below";
            DockPanel.SetDock(Samples,Dock.Right);top.Children.Add(Samples);
            var title=new StackPanel();
            title.Children.Add(T("Press fit and service life",23,"#1B334B",true));
            title.Children.Add(T("Each cycle installs, holds, then withdraws the shaft. Estimates only.",13,"#496174"));
            top.Children.Add(title);
            var footer=new StackPanel{Orientation=Orientation.Horizontal,Margin=new Thickness(0,12,0,0)};
            DockPanel.SetDock(footer,Dock.Bottom);root.Children.Add(footer);
            var run=Btn("Predict",Predict);Accent(run);run.IsDefault=true;
            var reset=Btn("Restore example",()=>Samples.SelectedIndex=6);Frame(reset);
            save=Btn("Save report",Save);Frame(save);
            var close=Btn("Close",()=>Window.Close());Frame(close);close.IsCancel=true;
            foreach(var b in new[]{run,reset,save,close}){b.Margin=new Thickness(0,0,9,0);footer.Children.Add(b);}
            var columns=new Grid();root.Children.Add(columns);
            columns.ColumnDefinitions.Add(new ColumnDefinition{Width=new GridLength(1,GridUnitType.Star)});
            columns.ColumnDefinitions.Add(new ColumnDefinition{Width=new GridLength(1.09,GridUnitType.Star)});
            columns.Children.Add(Scroll(form));
            var right=new StackPanel();right.Children.Add(stats);
            var card=new Border{Background=B("#F1F6F8"),Padding=new Thickness(16,9,16,14),
                Margin=new Thickness(9,0,0,0),Child=Scroll(right),CornerRadius=new CornerRadius(10)};
            Grid.SetColumn(card,1);columns.Children.Add(card);
            Header(form,"Installation");
            Method.ItemsSource=new[]{"Press in","Thermal shrink fit"};
            Method.Margin=new Thickness(0,0,9,6);form.Children.Add(Method);
            Method.SelectionChanged+=(s,e)=>Invalidate("method");
            Row("peak","Peak N  ·  optional","hours","Dwell  ·  h per cycle","count","Cycles  ·  1 to 16");
            Header(form,"Dimensions   /   mm");
            Row("diameter_mm","Shaft Ø","inner_mm","Shaft inside Ø","outer_mm","Hub outside Ø","length_mm","Length");
            Row("bore_min_mm","Small bore Ø","bore_max_mm","Large bore Ø","taper_um","Taper  ·  µm");
            form.Children.Add(T("Use the two mid-plane diameters. Positive taper opens toward the far end.",12,"#496174"));
            Header(form,"Contact surface");
            Row("initial_ra_um","Initial Ra  ·  µm","floor_ra_um","Ra floor  ·  µm","flatten_mm","Smoothing  ·  mm");
            Row("loss_factor","Relief per µm Ra","pressure_cap_mpa","Indentation cap  ·  MPa, optional");
            Row("friction_initial","Initial friction","friction_run_in","Run-in friction","run_in_mm","Run-in  ·  mm");
            Header(form,"Permanent set and recovery");
            Row("seating_um","Seating loss  ·  µm","ovality_fraction","Ovality fraction","recoverable_fraction","Recoverable fraction");
            Row("recovery_time_hours","Recovery time constant  ·  h","unloaded_hours","Rest after withdrawal  ·  h");
            form.Children.Add(T("Use fractions from 0 to 1. Set relief per µm Ra to zero for a fixed seating loss. Recovery needs a positive time constant.",12,"#496174"));
            Header(form,"Breakaway and aging");
            Row("breakaway_multiplier","Static factor","gain_per_log_hour","Friction gain","relaxation_per_log_hour","Relaxation","pressure_exponent","Exponent");
            form.Children.Add(T("Gain and relaxation scale with ln(1 + hours). The exponent acts on pressure divided by 100 MPa. Use zero rates to disable aging.",12,"#496174"));
            Header(form,"Optional aging measurements");
            Row("age_hours","Reference age in hours   ·   leave blank to disable");
            form.Children.Add(T("Use comparable parts tested at that age. Enter 3–128 pairs of net seated overlap in µm and release force in N. Sort by overlap and exclude the target.",12,"#496174"));
            AgeData.AcceptsReturn=true;AgeData.Height=85;AgeData.VerticalScrollBarVisibility=ScrollBarVisibility.Auto;
            AgeData.Margin=new Thickness(0,6,9,6);AgeData.TextChanged+=(s,e)=>Invalidate("age_data");form.Children.Add(AgeData);
            Header(form,"Elastic properties");
            foreach(var part in new[]{"shaft","hub"})
                Row(part+"E",part+" E  ·  MPa",part+"V","Poisson ratio",part+"Y","Yield  ·  MPa, optional");
            Header(form,"Optional reference insertions");
            form.Children.Add(T("Other first insertions on this setup. Enter 3–128 modeled and measured pairs in N, one pair per line. Exclude this part.",12,"#496174"));
            Pairs.AcceptsReturn=true;Pairs.Height=88;Pairs.VerticalScrollBarVisibility=ScrollBarVisibility.Auto;
            Pairs.Margin=new Thickness(0,6,9,6);Pairs.TextChanged+=(s,e)=>Invalidate("pairs");form.Children.Add(Pairs);
            Header(right,"Check the first removal");
            var dock=new DockPanel();compare=Btn("Compare",Compare);Frame(compare);
            DockPanel.SetDock(compare,Dock.Right);dock.Children.Add(compare);
            Measured.Margin=new Thickness(0,0,8,0);Measured.TextChanged+=(s,e)=>ClearComparison();
            Residual.Margin=new Thickness(0,0,8,0);Residual.TextChanged+=(s,e)=>ClearComparison();
            Residual.PreviewKeyDown+=(s,e)=>{if(e.Key==System.Windows.Input.Key.Enter){e.Handled=true;Compare();}};
            Measured.PreviewKeyDown+=(s,e)=>{if(e.Key==System.Windows.Input.Key.Enter){e.Handled=true;Compare();}};
            Measured.ToolTip="Measured removal peak in N. Used only for comparison after prediction.";
            var readings=new UniformGrid{Columns=2};
            foreach(var input in new[]{Measured,Residual}){
                var cell=new StackPanel();
                cell.Children.Add(T(input==Measured?"Removal force  ·  N":"Loss after rest  ·  µm",12,"#496174"));
                cell.Children.Add(input);readings.Children.Add(cell);
            }
            compare.VerticalAlignment=VerticalAlignment.Bottom;
            dock.Children.Add(readings);
            right.Children.Add(dock);right.Children.Add(comparison);right.Children.Add(history);
            Samples.SelectionChanged+=(s,e)=>{if(Samples.SelectedIndex>=0)LoadCase(samples[Samples.SelectedIndex]);};
            Samples.SelectedIndex=6;
        }
        void ClearComparison(){comparison.Children.Clear();if(Report!=null)Report.Remove("comparison");}
        void Clear(){
            Report=null;Measured.Clear();Residual.Clear();ClearComparison();stats.Children.Clear();history.Children.Clear();
            Residual.IsEnabled=Measured.IsEnabled=compare.IsEnabled=save.IsEnabled=false;
        }
        void Invalidate(string key){
            if(filling)return;
            filling=true;
            try{
                if(selected!=null){
                    if(key!="peak")Fields["peak"].Clear();
                    if(key!="pairs")Pairs.Clear();
                    if(key!="age_data"&&key!="age_hours"&&key!="hours"){
                        Fields["age_hours"].Clear();AgeData.Clear();
                    }
                    selected=null;Samples.SelectedIndex=-1;
                }
                bool press=Method.SelectedIndex==0;
                if(!press){Fields["peak"].Clear();Pairs.Clear();}
                Fields["peak"].IsEnabled=Pairs.IsEnabled=press;
                Clear();stats.Children.Add(T("Choose Predict to update the estimate. Check all material and aging parameters for this setup.",14));
            }finally{filling=false;}
        }
        void LoadCase(Json item){
            filling=true;
            try{
                selected=item;
                var req=item.Obj("request");var cycles=req.Items("cycles").Cast<Json>().ToArray();
                Method.SelectedIndex=req.Text("method")=="press"?0:1;
                foreach(var field in Fields)field.Value.Text=req.Text(field.Key);
                foreach(var part in new[]{"shaft","hub"}){
                    var m=req.Obj(part);
                    Fields[part+"E"].Text=m.Text("modulus_mpa");Fields[part+"V"].Text=m.Text("poisson");
                    Fields[part+"Y"].Text=m.Text("yield_mpa");
                }
                foreach(string key in deformationKeys)Fields[key].Text=req.Obj("deformation").Text(key,"0");
                AgeData.Clear();
                if(Samples.SelectedIndex>=12&&Samples.SelectedIndex<20){
                    var age=curves[Samples.SelectedIndex-12];
                    Fields["age_hours"].Text=age.Text("hours");
                    AgeData.Text=String.Join(Environment.NewLine,age.Items("points").Select(row=>
                        String.Join(" ",((System.Collections.IEnumerable)row).Cast<object>().Select(v=>Convert.ToString(v,CultureInfo.InvariantCulture)))));
                }
                Fields["peak"].Text=cycles[0].Text("measured_press_n");
                Fields["count"].Text=cycles.Length.ToString(CultureInfo.InvariantCulture);
                Fields["hours"].Text=cycles[0].Text("dwell_hours");
                Fields["peak"].IsEnabled=Pairs.IsEnabled=Method.SelectedIndex==0;
                Pairs.Text=String.Join(Environment.NewLine,req.Items("reference_peaks_n").Select(row=>
                    String.Join(" ",((System.Collections.IEnumerable)row).Cast<object>().Select(v=>Convert.ToString(v,CultureInfo.InvariantCulture)))));
            }finally{filling=false;}
            Predict();
        }
        double Read(string key){return Data.Parse(Fields[key].Text);}
        Json Request(){
            var request=new Json{{"method",Method.SelectedIndex==0?"press":"shrink"},{"slices",32},{"sectors",64}};
            foreach(var k in new[]{"diameter_mm","inner_mm","outer_mm","length_mm","bore_min_mm","bore_max_mm","taper_um",
                "initial_ra_um","floor_ra_um","flatten_mm","loss_factor","friction_initial","friction_run_in","run_in_mm",
                "breakaway_multiplier","gain_per_log_hour","relaxation_per_log_hour","pressure_exponent"})
                request[k]=Read(k);
            if(!String.IsNullOrWhiteSpace(Fields["pressure_cap_mpa"].Text))request["pressure_cap_mpa"]=Read("pressure_cap_mpa");
            foreach(var key in new[]{"shaft","hub"}){
                var m=new Json{{"modulus_mpa",Read(key+"E")},{"poisson",Read(key+"V")}};
                if(!String.IsNullOrWhiteSpace(Fields[key+"Y"].Text))m["yield_mpa"]=Read(key+"Y");
                request[key]=m;
            }
            var deformation=new Json();
            foreach(string key in deformationKeys)deformation[key]=Read(key);
            request["deformation"]=deformation;
            if(!String.IsNullOrWhiteSpace(Fields["age_hours"].Text)){
                var lines=AgeData.Text.Split(new[]{'\n','\r'},StringSplitOptions.RemoveEmptyEntries);
                if(lines.Length>128)throw new ArgumentException("Use at most 128 age references.");
                var points=lines.Select(s=>s.Split((char[])null,StringSplitOptions.RemoveEmptyEntries).Select(Data.Parse).ToArray()).ToArray();
                request["age_curve"]=new Json{{"hours",Read("age_hours")},{"points",points}};
            }
            int count;
            if(!Int32.TryParse(Fields["count"].Text,out count)||count<1||count>16)throw new ArgumentException("Use 1 to 16 cycles.");
            var cycles=Enumerable.Range(0,count).Select(i=>new Json{{"dwell_hours",Read("hours")}}).ToArray();
            if(!String.IsNullOrWhiteSpace(Fields["peak"].Text))cycles[0]["measured_press_n"]=Read("peak");
            request["cycles"]=cycles;
            if(!String.IsNullOrWhiteSpace(Pairs.Text)){
                var rows=Pairs.Text.Split(new[]{'\n','\r'},StringSplitOptions.RemoveEmptyEntries);
                if(rows.Length>128)throw new ArgumentException("Use at most 128 reference pairs.");
                request["reference_peaks_n"]=rows.Select(s=>s.Split((char[])null,StringSplitOptions.RemoveEmptyEntries).Select(Data.Parse).ToArray()).ToArray();
            }
            return request;
        }
        internal void Predict(){
            Clear();
            try{
                var engine=host.engine;engine.Begin();
                string file=engine.Input(Data.Stringify(Request()),".json");
                try{Report=engine.Run("manufacture",file);}finally{File.Delete(file);}
                Show(Report.Obj("prediction"));
                Residual.IsEnabled=Measured.IsEnabled=compare.IsEnabled=save.IsEnabled=true;
                if(selected!=null){Measured.Text=selected.Text("observed_n");Residual.Text=selected.Text("observed_loss_um");Compare();}
            }catch(Exception e){Clear();stats.Children.Add(T(e.Message,14,"#983619",true));}
        }
        void Metric(StackPanel target,string label,string value,string color="#183D55"){
            var row=new DockPanel{Margin=new Thickness(0,2,0,2)};
            var v=T(value,14,color,true);DockPanel.SetDock(v,Dock.Right);
            row.Children.Add(v);row.Children.Add(T(label,13,"#496174"));target.Children.Add(row);
        }
        void Curve(Json first){
            var xy=first.Items("press_curve").Select(a=>((System.Collections.IEnumerable)a).Cast<object>().Select(x=>Convert.ToDouble(x)).ToArray()).ToArray();
            if(xy.Length<2)return;
            var plot=new Canvas{Height=96,Margin=new Thickness(0,5,0,0),Background=B("#FFFFFF")};
            plot.SizeChanged+=(s,e)=>{
                plot.Children.Clear();
                double height=plot.Height-27,width=Math.Max(1,plot.ActualWidth-22);
                double last=xy.Last()[0],peak=first.Number("peak_press_n");
                var line=new Polyline{Stroke=B("#007E76"),StrokeThickness=2.5};
                foreach(var pt in xy)line.Points.Add(new Point(11+width*pt[0]/last,9+height*(1-(peak==0?0:pt[1]/peak))));
                plot.Children.Add(line);
                var origin=T("0 N",11,"#496174");
                var axis=T("Insertion depth    0 – "+F(last)+" mm",11,"#496174");
                Canvas.SetLeft(origin,9);Canvas.SetBottom(origin,1);Canvas.SetLeft(axis,Math.Max(50,width/2-62));Canvas.SetBottom(axis,1);
                plot.Children.Add(origin);plot.Children.Add(axis);
            };
            stats.Children.Add(plot);
        }
        void Show(Json p){
            var cycles=p.Items("cycles").Cast<Json>().ToArray();var c=cycles[0];
            var req=Report.Obj("request");var fit=p.Obj("installation_fit");
            var warnings=p.Items("warnings").Select(x=>x.ToString()).ToArray();
            if(c["peak_press_n"]!=null){
                Header(stats,"First insertion   /   sliding force");
                Metric(stats,"Model peak     ·     "+F(c.Number("sliding_work_j"))+" J",N(c.Number("peak_press_n")));
                if(fit!=null){
                    bool outside=Convert.ToBoolean(fit["extrapolated"]);
                    Metric(stats,outside?"Reference fit   ·   extrapolated":"Reference fit   ·   interpolated",
                        fit["estimated_peak_n"]==null?"Unavailable":N(fit.Number("estimated_peak_n")),outside?"#A54519":"#006D66");
                }
                var cycle=(Json)req.Items("cycles")[0];
                if(cycle["measured_press_n"]!=null)Metric(stats,"Measured peak",N(cycle.Number("measured_press_n")));
                Curve(c);
            }else{
                Header(stats,"Thermal installation");
                stats.Children.Add(T("No insertion sliding. The shaft slides during removal.",13));
            }
            Header(stats,"First release   /   "+F(((Json)req.Items("cycles")[0]).Number("dwell_hours"))+" h dwell");
            Metric(stats,"Model only",N(c.Number("release_n")));
            var age=c.Obj("age_estimate");
            if(age!=null)Metric(stats,"From aging measurements",N(age.Number("release_n")),"#006D66");
            Metric(stats,"Permanent set",F(c.Number("permanent_relief_um"))+" µm");
            if(c.Number("recoverable_um")>0||c.Number("recovered_this_cycle_um")>0)
                Metric(stats,"Loss remaining after rest",F(c.Number("residual_after_rest_um"))+" µm");
            if(c["conditioned_release_n"]!=null)Metric(stats,"Scaled by the measured press peak",N(c.Number("conditioned_release_n")));
            Metric(stats,"Contact   ·   "+F(c.Number("contact_fraction")*100)+"% of area",
                F(c.Number("seated_mean_mpa"))+" → "+F(c.Number("aged_mean_mpa"))+" MPa");
            if(c["mean_static_friction"]!=null)Metric(stats,"Effective static friction",F(c.Number("mean_static_friction")));
            foreach(string warning in warnings){
                string label;
                switch(warning){
                    case "AGE_REFERENCE_EXTRAPOLATION":label="Overlap outside measured range. Estimated by extrapolation.";break;
                    case "AGE_TIME_INTERPOLATION":label="Intermediate dwell uses an unverified time interpolation.";break;
                    case "AGE_REFERENCE_UNAVAILABLE":label="Aging estimate unavailable for this contact, overlap or age.";break;
                    case "PEAK_EXTRAPOLATION":label="The peak lies outside the reference range.";break;
                    case "PRESS_MISMATCH":label="Press measurement and model differ by more than 2×.";break;
                    case "ELASTIC_YIELD_SCREEN":label="Estimated elastic stress reaches yield. Force is uncertain.";break;
                    case "PERMANENT_INDENTATION":label="The empirical pressure cap limits contact.";break;
                    case "INCOMPLETE_CONTACT":label="Part of the bore has no modeled contact.";break;
                    case "NO_PRESS_SIGNAL":label="No press signal for a scaled estimate.";break;
                    default:label=warning.Replace('_',' ');break;
                }
                stats.Children.Add(T(label,12,"#983619",true));
            }
            Header(history,"Cycle history");
            var table=new UniformGrid{Columns=6};
            foreach(var name in new[]{"Cycle","Press kN","Out kN","Ra µm","Set µm","Left µm"})table.Children.Add(T(name,12,"#496174",true));
            int index=0;
            foreach(var row in cycles){
                table.Children.Add(T((++index).ToString(CultureInfo.InvariantCulture)));
                table.Children.Add(T(row["peak_press_n"]==null?"—":F(row.Number("peak_press_n")/1000)));
                table.Children.Add(T(F(row.Number("release_n")/1000)));
                table.Children.Add(T(F(row.Number("after_ra_um"))));
                table.Children.Add(T(F(row.Number("permanent_relief_um"))));
                table.Children.Add(T(F(row.Number("residual_after_rest_um"))));
            }
            history.Children.Add(table);
            Header(history,"First release pressure around the bore");
            var sector=c.Items("sector_mpa").Select(x=>Convert.ToDouble(x)).ToArray();
            var band=new UniformGrid{Columns=sector.Length,Height=40,Background=B("#DBE6EB")};
            double high=sector.Max();
            for(int i=0;i<sector.Length;i++){
                band.Children.Add(new Rectangle{VerticalAlignment=VerticalAlignment.Bottom,Fill=B("#157A77"),
                    Height=high==0?0:40*sector[i]/high,ToolTip=F((i+0.5)*360/sector.Length)+"°   ·   "+F(sector[i])+" MPa"});
            }
            history.Children.Add(band);
            Metric(history,"0° to 360°   ·   axial means",F(sector.Min())+" – "+F(high)+" MPa");
            history.Children.Add(T("Forces before correction. Set is permanent. Left includes recoverable deformation remaining after rest. Independent contact patches approximate ovality and taper.",12,"#496174"));
        }
        internal void Compare(){
            ClearComparison();if(Report==null)return;
            try{
                var c=(Json)Report.Obj("prediction").Items("cycles")[0];
                var result=new Json();
                if(!String.IsNullOrWhiteSpace(Residual.Text)){
                    double loss=Data.Parse(Residual.Text);
                    if(Math.Abs(loss)>1e7)throw new ArgumentException("Check the diameter change in µm.");
                    double error=Math.Abs(c.Number("residual_after_rest_um")-loss);
                    result["observed_loss_um"]=loss;result["loss_error_um"]=error;
                    Metric(comparison,"Error in loss after rest",F(error)+" µm");
                    if(String.IsNullOrWhiteSpace(Measured.Text)){Report["comparison"]=result;return;}
                }
                double actual=Data.Parse(Measured.Text);
                if(actual<0.001||actual>1e12)throw new ArgumentException("Enter a positive removal force in N, up to 10¹².");
                double original=c.Number("release_n");
                result["observed_n"]=actual;result["absolute_error_pct"]=100*Math.Abs(original/actual-1);
                var estimate=c.Obj("age_estimate");
                if(estimate!=null){
                    double value=estimate.Number("release_n");
                    result["age_error_pct"]=100*Math.Abs(value/actual-1);
                    Metric(comparison,"Aging estimate vs measured",Percent(value,actual),"#006D66");
                }
                Metric(comparison,"Model vs measured",Percent(original,actual));
                if(c["conditioned_release_n"]!=null){
                    double scaled=c.Number("conditioned_release_n");
                    Metric(comparison,"Scaled vs measured",Percent(scaled,actual));
                    result["scaled_error_pct"]=100*Math.Abs(scaled/actual-1);
                }
                if(selected!=null&&actual==selected.Number("observed_n")&&Residual.Text==selected.Text("observed_loss_um")){
                    result["source"]=selected.Text("source");result["case"]=selected.Text("label");
                    if(selected.ContainsKey("published_lot")){
                        if(selected["baseline_loss_um"]!=null){
                            double prev=selected.Number("baseline_loss_um");
                            result["baseline_loss_um"]=prev;
                            Metric(comparison,"Earlier loss model",F(prev)+" µm");
                        }
                        comparison.Children.Add(T("Published experiment. This comparison uses the first withdrawal only.",12,"#496174"));
                        comparison.Children.Add(T(selected.Text("source"),11,"#496174"));
                        Report["comparison"]=result;return;
                    }
                    result["baseline_n"]=selected.Number("baseline_n");
                    if(selected.ContainsKey("fit_n")){
                        double value=selected.Number("fit_n");
                        Metric(comparison,"Measured press alone",Percent(selected.Number("baseline_n"),actual));
                        Metric(comparison,"Press × median release ratio",N(value)+"   ·   "+Percent(value,actual),"#006D66");
                        result["ratio_estimate_n"]=value;result["ratio"]=selected.Number("paired_scale");
                        comparison.Children.Add(T("Both fits use nine other housings outside this tolerance class. The ratio needs a measured press peak.",12,"#496174"));
                    }else{
                        double median=selected.Number("baseline_n");
                        Metric(comparison,"Other seven aged tests   ·   median",N(median)+"   ·   "+Percent(median,actual));
                        comparison.Children.Add(T("Aging parameters use the other seven specimens. Only immediate and 18-year readings were available.",12,"#496174"));
                    }
                    comparison.Children.Add(T(selected.Text("source"),11,"#496174"));
                }
                Report["comparison"]=result;
            }catch(Exception e){ClearComparison();comparison.Children.Add(T(e.Message,13,"#983619"));}
        }
        void Save(){
            if(Report==null)return;
            var d=new SaveFileDialog{Title="Save manufacturing estimate",Filter="JSON report|*.json",FileName="manufacturing.json"};
            if(d.ShowDialog(Window)!=true)return;
            try{Data.Save(d.FileName,Data.Stringify(Report),false);}
            catch(Exception e){MessageBox.Show(Window,e.Message,"Choose a new filename");}
        }
    }
}
}
