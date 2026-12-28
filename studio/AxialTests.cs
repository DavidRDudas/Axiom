using System;
using System.IO;
using System.Linq;
using System.Collections.Generic;
using System.Globalization;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Controls.Primitives;
using System.Windows.Shapes;
using System.Windows.Input;
using Microsoft.Win32;
using Json=System.Collections.Generic.Dictionary<string,object>;

namespace AxiomStudio {
partial class Studio {
    sealed class AxialTests {
        readonly Studio host;
        internal readonly Window Window;
        readonly StackPanel form=new StackPanel(),summary=new StackPanel(),comparison=new StackPanel();
        internal readonly Dictionary<string,TextBox> Fields=new Dictionary<string,TextBox>();
        internal readonly ComboBox Load=new ComboBox(),Support=new ComboBox();
        internal readonly TextBox Measured=new TextBox();
        readonly Button save,compare;
        bool filling,study;
        internal Json Report;

        static TextBlock Caption(string text){
            var t=T(text,12,"#445F76",true);t.Margin=new Thickness(0,3,0,4);return t;
        }
        static void Heading(StackPanel panel,string text){
            var t=T(text,15,"#006D66",true);t.Margin=new Thickness(0,11,0,4);panel.Children.Add(t);
        }
        static UIElement Scroll(UIElement panel){
            return new ScrollViewer{Content=panel,VerticalScrollBarVisibility=ScrollBarVisibility.Auto,
                HorizontalScrollBarVisibility=ScrollBarVisibility.Disabled};
        }
        static string Format(double x){return x.ToString("#,0.###",CultureInfo.InvariantCulture);}
        void Row(params string[] names){
            var row=new UniformGrid{Rows=1,Columns=names.Length/2};form.Children.Add(row);
            for(int i=0;i<names.Length;i+=2){
                var cell=new StackPanel{Margin=new Thickness(0,0,10,3)};
                var input=new TextBox();Fields.Add(names[i],input);
                string key=names[i],prior="";
                input.TextChanged+=(s,e)=>{
                    if(!filling&&(key=="u"||key=="m")){
                        string suffix=key=="u"?"U":"M";
                        var low=Fields["min"+suffix];var high=Fields["max"+suffix];
                        if(low.Text==prior&&high.Text==prior)low.Text=high.Text=input.Text;
                    }
                    prior=input.Text;Clear();
                };
                cell.Children.Add(Caption(names[i+1]));cell.Children.Add(input);
                row.Children.Add(cell);
            }
        }
        internal AxialTests(Studio studio){
            host=studio;
            var root=new DockPanel();
            Window=studio.Dialog("Axiom Studio    /    Axial tests",Math.Min(998,SystemParameters.WorkArea.Width-32),
                Math.Min(808,SystemParameters.WorkArea.Height-36),new Border{Background=B("#FFFFFF"),Padding=new Thickness(22,14,22,16),Child=root});
            Window.MinWidth=760;Window.MinHeight=520;
            var header=new StackPanel{Margin=new Thickness(0,0,0,10)};
            DockPanel.SetDock(header,Dock.Top);root.Children.Add(header);
            header.Children.Add(T("Axial release force",23,"#1B334B",true));
            header.Children.Add(T("Estimate sliding along the full fit. Shaft and hub may use different materials. The open model stays unchanged.",13,"#496174"));
            var footer=new StackPanel{Orientation=Orientation.Horizontal,Margin=new Thickness(0,14,0,0)};
            DockPanel.SetDock(footer,Dock.Bottom);root.Children.Add(footer);
            var run=Btn("Predict",Predict);Accent(run);run.IsDefault=true;
            var experiment=Btn("Five shrink fits",Experiment);Frame(experiment);
            save=Btn("Save report",Save);Frame(save);
            var close=Btn("Close",()=>Window.Close());Frame(close);close.IsCancel=true;
            foreach(var b in new[]{run,experiment,save,close}){
                b.Margin=new Thickness(0,0,10,0);footer.Children.Add(b);
            }
            var columns=new Grid();root.Children.Add(columns);
            columns.ColumnDefinitions.Add(new ColumnDefinition{Width=new GridLength(1.08,GridUnitType.Star)});
            columns.ColumnDefinitions.Add(new ColumnDefinition());
            columns.Children.Add(Scroll(form));
            var right=new StackPanel();right.Children.Add(summary);
            var card=new Border{Background=B("#F1F6F8"),Padding=new Thickness(17,12,17,14),
                Margin=new Thickness(10,0,0,0),Child=Scroll(right),CornerRadius=new CornerRadius(10)};
            Grid.SetColumn(card,1);columns.Children.Add(card);

            Heading(form,"Test fixture");
            var fixture=new UniformGrid{Rows=1,Columns=2,Margin=new Thickness(0,4,0,5)};
            form.Children.Add(fixture);
            Load.ItemsSource=new[]{"Push shaft","Pull shaft"};
            Support.ItemsSource=new[]{"Opposite end","Same end"};
            foreach(var control in new[]{Load,Support}){
                var cell=new StackPanel{Margin=new Thickness(0,0,10,0)};
                cell.Children.Add(Caption(control==Load?"Applied load":"Hub support relative to load"));
                cell.Children.Add(control);fixture.Children.Add(cell);
                control.SelectionChanged+=(s,e)=>Clear();
            }
            Row("d","Shaft Ø  ·  mm","outer","Hub Ø  ·  mm","length","Engagement  ·  mm");
            Heading(form,"Diametral interference and friction");
            Row("minU","Min  ·  µm","u","Net overlap  ·  µm","maxU","Max  ·  µm");
            Row("minM","Min friction","m","Static friction","maxM","Max friction");
            form.Children.Add(T("Use net overlap after any smoothing. The ranges describe your assumptions and have no statistical confidence level.",12,"#496174"));
            foreach(var part in new[]{"Shaft","Hub"}){
                Heading(form,part+" material");
                Row(part+"E","E  ·  MPa",part+"V","Poisson ratio",part+"Y","Yield  ·  MPa");
            }
            form.Children.Add(T("Leave unknown yield strengths blank. Local yielding, wear, torque and end concentrations are outside this model.",12,"#496174"));

            Heading(right,"Compare after prediction");
            right.Children.Add(Caption("Measured forces in N   ·   separate with spaces"));
            var controls=new DockPanel();
            compare=Btn("Compare",Compare);Frame(compare);
            DockPanel.SetDock(compare,Dock.Right);controls.Children.Add(compare);
            Measured.Margin=new Thickness(0,0,8,0);
            Measured.TextChanged+=(s,e)=>ClearComparison();
            Measured.PreviewKeyDown+=(s,e)=>{if(e.Key==Key.Enter){e.Handled=true;Compare();}};
            controls.Children.Add(Measured);right.Children.Add(controls);
            right.Children.Add(comparison);
            Experiment();
        }
        void ClearComparison(){
            comparison.Children.Clear();
            if(Report!=null)Report.Remove("comparison");
        }
        void Clear(){
            if(filling)return;
            study=false;Report=null;
            Measured.Clear();Measured.IsEnabled=save.IsEnabled=compare.IsEnabled=false;
            summary.Children.Clear();ClearComparison();
            summary.Children.Add(T("Inputs changed. Choose Predict to update the pressure profile.",14));
        }
        internal void Experiment(){
            filling=true;
            try{
                var sample=Data.Read(Data.Load(Data.Local("Examples/breakaway.json")));
                Load.SelectedIndex=0;Support.SelectedIndex=0;
                Fields["d"].Text=sample.Text("diameter_mm");Fields["outer"].Text=sample.Text("outer_mm");
                Fields["length"].Text=sample.Text("length_mm");
                foreach(var k in new[]{"minU","u","maxU"})Fields[k].Text="30";
                Fields["minM"].Text="0.20";Fields["m"].Text="0.25";Fields["maxM"].Text="0.30";
                foreach(var part in new[]{"Shaft","Hub"}){
                    var data=sample.Obj(part.ToLowerInvariant());
                    Fields[part+"E"].Text=data.Text("modulus_mpa");
                    Fields[part+"V"].Text=data.Text("poisson");Fields[part+"Y"].Clear();
                }
            }finally{filling=false;}
            study=true;Predict();
        }
        double Read(string key){return Data.Parse(Fields[key].Text);}
        Json Material(string key){
            var data=new Json{{"modulus_mpa",Read(key+"E")},{"poisson",Read(key+"V")}};
            if(!String.IsNullOrWhiteSpace(Fields[key+"Y"].Text))data["yield_mpa"]=Read(key+"Y");
            return data;
        }
        internal void Predict(){
            bool showStudy=study;Clear();study=showStudy;
            summary.Children.Clear();
            try{
                var request=new Json{{"shaft",Material("Shaft")},{"hub",Material("Hub")},{"diameter_mm",Read("d")},
                    {"outer_mm",Read("outer")},{"length_mm",Read("length")},{"effective_um",Read("u")},{"friction",Read("m")},
                    {"loading",Load.SelectedIndex==0?"push":"pull"},{"support",Support.SelectedIndex==0?"opposite_end":"same_end"},
                    {"ranges",new Json{{"effective_um",new[]{Read("minU"),Read("maxU")}},{"friction",new[]{Read("minM"),Read("maxM")}}}}};
                var engine=host.engine;engine.Begin();
                string file=engine.Input(Data.Stringify(request),".json");
                Json output;
                try{output=engine.Run("breakaway",file);}finally{File.Delete(file);}
                ShowPrediction(output.Obj("prediction"));
                Report=output;Measured.IsEnabled=compare.IsEnabled=save.IsEnabled=true;
            }catch(Exception e){
                summary.Children.Clear();summary.Children.Add(T(e.Message,14,"#983619",true));return;
            }
            if(study){
                try{
                    // Table 11, rows 6–10. No observations go to the engine.
                    var measured=Data.Read(Data.Load(Data.Local("Examples/push-observed.json")));
                    Measured.Text=String.Join(" ",measured.Items("shrink").Skip(5).Take(5));
                    Compare();
                    if(Report.Obj("comparison")!=null){
                        Report.Obj("comparison")["source"]=measured.Text("source");
                        comparison.Children.Add(T("Paiardini   ·   Table 11, rows 6–10   ·   72 hours after assembly",12,"#496174"));
                    }
                }catch(Exception e){comparison.Children.Add(T(e.Message,12,"#983619"));}
            }
        }
        void ShowPrediction(Json p){
            summary.Children.Add(Caption("PREDICTED FULL SLIP   /   ADVISORY"));
            summary.Children.Add(T(Format(p.Number("force_n")/1000)+" kN",29,"#153953",true));
            var span=p.Items("force_range_n").Select(v=>Format(Convert.ToDouble(v)/1000));
            summary.Children.Add(T("Input range    "+String.Join(" – ",span)+" kN"));
            summary.Children.Add(T("Uniform pressure model    "+Format(p.Number("uniform_n")/1000)+" kN",13,"#496174"));
            Heading(summary,"Contact pressure   ·   MPa");
            var points=p.Items("profile").Cast<Json>().ToArray();
            var max=points.Max(v=>v.Number("pressure_mpa"));
            var plot=new Grid{Height=94,Margin=new Thickness(0,5,0,3)};
            for(int i=0;i<points.Length;i++){
                plot.ColumnDefinitions.Add(new ColumnDefinition());
                var row=points[i];
                var column=new Rectangle{Fill=B(i==8?"#074C53":"#1A9286"),RadiusX=2,RadiusY=2,
                    VerticalAlignment=VerticalAlignment.Bottom,Margin=new Thickness(2,0,2,0),
                    Height=max==0?0:90*row.Number("pressure_mpa")/max,
                    ToolTip=Format(row.Number("from_free_end_mm"))+" mm    "+Format(row.Number("pressure_mpa"))+" MPa"};
                Grid.SetColumn(column,i);plot.Children.Add(column);
            }
            summary.Children.Add(plot);
            var labels=new DockPanel();
            var end=Caption("Loaded   "+Format(points.Last().Number("pressure_mpa")));
            DockPanel.SetDock(end,Dock.Right);labels.Children.Add(end);
            labels.Children.Add(Caption("Free   "+Format(points.First().Number("pressure_mpa"))));summary.Children.Add(labels);
            Heading(summary,"Nominal von Mises stress");
            summary.Children.Add(T("Shaft   "+Format(p.Number("shaft_vm_mpa"))+" MPa      Hub   "+Format(p.Number("hub_vm_mpa"))+" MPa"));
            foreach(var flag in p.Items("flags")){
                string msg=flag.ToString().ToLowerInvariant().Replace('_',' ');
                summary.Children.Add(T(Char.ToUpperInvariant(msg[0])+msg.Substring(1),13,"#98411D",true));
            }
        }
        void ForcePlot(double[] forces,double lo,double hi,double predicted){
            var plot=new Canvas{Height=42,Margin=new Thickness(7,3,7,0)};
            plot.SizeChanged+=(s,e)=>{
                plot.Children.Clear();
                double scale=plot.ActualWidth/Math.Max(hi,forces.Max());
                Action<FrameworkElement,double,double> place=(item,x,y)=>{
                    Canvas.SetLeft(item,x);Canvas.SetTop(item,y);plot.Children.Add(item);
                };
                place(new Rectangle{Width=plot.ActualWidth,Height=2,Fill=B("#C5D5DB")},0,20);
                place(new Rectangle{Width=Math.Max(1,(hi-lo)*scale),Height=18,Fill=B("#B2E2DE"),RadiusX=3,RadiusY=3},lo*scale,12);
                place(new Rectangle{Width=3,Height=32,Fill=B("#006D66"),ToolTip="Prediction   "+Format(predicted)+" N"},predicted*scale-1.5,5);
                foreach(var value in forces)place(new Ellipse{Width=10,Height=10,Stroke=B("#FFFFFF"),StrokeThickness=1,
                    Fill=B("#A54519"),ToolTip="Measured   "+Format(value)+" N"},value*scale-5,16);
            };
            comparison.Children.Add(plot);
            comparison.Children.Add(T("Line   predicted     •     Band   input range     •     Dots   measured",11,"#496174"));
        }
        internal void Compare(){
            ClearComparison();if(Report==null)return;
            try{
                var values=Measured.Text.Split((char[])null,StringSplitOptions.RemoveEmptyEntries).Select(Data.Parse).ToArray();
                if(values.Length<1||values.Length>100||values.Any(x=>x<0.001||x>1e12))
                    throw new ArgumentException("Enter 1 to 100 forces from 0.001 to 10¹² N.");
                var p=Report.Obj("prediction");
                var range=p.Items("force_range_n");double lo=Convert.ToDouble(range[0]),hi=Convert.ToDouble(range[1]);
                var within=values.Count(x=>x>=lo&&x<=hi);
                double error=values.Average(x=>100*Math.Abs(p.Number("force_n")/x-1));
                Report.Add("comparison",new Json{{"observed_n",values},{"mape_pct",error},{"within_range",within}});
                comparison.Children.Add(T(Format(error)+"% mean absolute percentage error   ·   "+within+" of "+values.Length+" in range",14,"#153953",true));
                ForcePlot(values,lo,hi,p.Number("force_n"));
                comparison.Children.Add(T("Observed    "+Format(values.Min()/1000)+" – "+Format(values.Max()/1000)+" kN"));
            }catch(Exception e){comparison.Children.Add(T(e.Message,13,"#983619"));}
        }
        void Save(){
            if(Report==null)return;
            var d=new SaveFileDialog{Title="Save new axial test report",Filter="JSON report|*.json",FileName="axial-test.json"};
            if(d.ShowDialog(Window)!=true)return;
            try{Data.Save(d.FileName,Data.Stringify(Report),false);}
            catch(Exception e){MessageBox.Show(Window,e.Message,"Choose a new filename");}
        }
    }
}
}
