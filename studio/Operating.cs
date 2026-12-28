using System;
using System.IO;
using System.Linq;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Controls.Primitives;
using System.Windows.Shapes;
using Microsoft.Win32;
using Json=System.Collections.Generic.Dictionary<string,object>;

namespace AxiomStudio {
partial class Studio {
    sealed partial class SpindleInspector {
        internal OperatingInspector InspectOperating(){return new OperatingInspector(host,Window);}
        internal sealed class OperatingInspector {
            internal FilmInspector InspectFilm(){return new FilmInspector(host,Window);}
            readonly Studio host;
            internal readonly Window Window;
            readonly StackPanel input=new StackPanel(),output=new StackPanel(),fields=new StackPanel();
            internal readonly ComboBox Source=new ComboBox();
            internal readonly TextBox Rows=new TextBox();
            readonly TextBox shaft=new TextBox(),length=new TextBox(),loadN=new TextBox(),
                unbalance=new TextBox(),first=new TextBox(),last=new TextBox(),count=new TextBox();
            readonly Button save;
            internal Json Report;
            Json example;
            bool Rotor{get{return Source.SelectedIndex==0;}}
            readonly string[] colors={Green,Blue,"#AA5027","#863F87","#227697","#806417"};
            internal OperatingInspector(Studio app,Window owner){
                host=app;
                var root=new DockPanel();
                Window=host.Dialog("Axiom Studio    /    Oil film",Math.Min(1110,SystemParameters.WorkArea.Width-36),
                    Math.Min(810,SystemParameters.WorkArea.Height-44),
                    new Border{Background=B("#FFFFFF"),Padding=new Thickness(22,14,22,16),Child=root});
                Window.Owner=owner;Window.MinWidth=890;Window.MinHeight=510;
                var title=T("Oil film and shaft response",23,"#153A53",true);
                DockPanel.SetDock(title,Dock.Top);title.Margin=new Thickness(0,0,0,10);root.Children.Add(title);
                var bar=new StackPanel{Orientation=Orientation.Horizontal,Margin=new Thickness(0,10,0,0)};
                DockPanel.SetDock(bar,Dock.Bottom);root.Children.Add(bar);
                var run=Btn("Calculate",Analyze);Accent(run);run.IsDefault=true;bar.Children.Add(run);
                save=Btn("Save report",Save);
                var close=Btn("Close",()=>Window.Close());close.IsCancel=true;
                var finite=Btn("Finite bearing",()=>{
                    try{InspectFilm().Window.ShowDialog();}
                    catch(Exception e){MessageBox.Show(Window,e.Message,"Finite bearing");}
                });
                foreach(var b in new[]{save,finite,close}){Frame(b);b.Margin=new Thickness(8,0,0,0);bar.Children.Add(b);}
                var scroll=Scroll(input);scroll.Width=407;scroll.Margin=new Thickness(0,0,16,0);root.Children.Add(scroll);
                root.Children.Add(new Border{Background=B("#F0F5F7"),CornerRadius=new CornerRadius(10),Padding=new Thickness(16,10,16,12),Child=Scroll(output)});
                Source.ItemsSource=new[]{"Rotor sweep   /   two journals","Single journal   /   individual loads"};
                input.Children.Add(Source);
                Note(input,"Switching examples resets these fields. The parent design stays unchanged.");
                var dims=new UniformGrid{Columns=2};input.Children.Add(dims);
                Field(dims,"Shaft diameter · mm",shaft);Field(dims,"Bearing length · mm",length);
                input.Children.Add(fields);
                var speeds=new UniformGrid{Columns=3};fields.Children.Add(speeds);
                Field(speeds,"Start · rpm",first);Field(speeds,"End · rpm",last);Field(speeds,"Samples",count);
                var disk=new UniformGrid{Columns=2};fields.Children.Add(disk);
                Field(disk,"Applied load · N",loadN);Field(disk,"Imbalance · g·mm",unbalance);
                Note(fields,"400 mm steel shaft with a 3 kg disk at 184 mm. The multiplier changes the applied disk load. Gravity stays fixed.");
                var labels=T("",13,Green,true);labels.Margin=new Thickness(0,10,0,6);input.Children.Add(labels);
                Rows.AcceptsReturn=true;Rows.Height=157;Rows.VerticalScrollBarVisibility=ScrollBarVisibility.Auto;
                Rows.HorizontalScrollBarVisibility=ScrollBarVisibility.Auto;
                Rows.FontFamily=new System.Windows.Media.FontFamily("Consolas");
                Rows.TextChanged+=(s,e)=>Clear();input.Children.Add(Rows);
                Note(input,"Use radial clearance in µm and dynamic viscosity in mPa·s at operating temperature. Bearing length must be 5–50% of shaft diameter.");
                Note(input,"Assumes a flooded oil film. Feed pressure, startup, contact and stability are outside this model.");
                Source.SelectionChanged+=(s,e)=>{
                    labels.Text=Rotor?"One case per row\nLoad factor, left gap, left viscosity, right gap, right viscosity":"One point per row\nSpeed in rpm, bearing load in N, gap, viscosity";
                    LoadSet();
                };
                Source.SelectedIndex=0;
            }
            static void Note(Panel p,string text,bool warn=false){
                var t=T(text,13,warn?"#913D21":Gray,warn);t.Margin=new Thickness(0,5,0,5);p.Children.Add(t);
            }
            void Field(Panel row,string name,TextBox box){
                var cell=new StackPanel{Margin=new Thickness(0,7,8,0)};
                cell.Children.Add(T(name,12,Gray,true));box.Margin=new Thickness(0,3,0,0);
                box.TextChanged+=(s,e)=>Clear();cell.Children.Add(box);row.Children.Add(cell);
            }
            void Clear(){
                Report=null;save.IsEnabled=false;output.Children.Clear();
                Note(output,"Calculate to update the estimates.");
            }
            static string OilLine(Json j){return j.Text("radial_clearance_um")+", "+j.Text("viscosity_mpa_s");}
            void LoadSet(){
                Clear();
                fields.Visibility=Rotor?Visibility.Visible:Visibility.Collapsed;
                example=Data.Read(Data.Load(Data.Local(Rotor?"Examples/operating-rotor.json":"Examples/operating.json")));
                if(Rotor){
                    var q=example.Obj("response");var m=q.Obj("machine");var sweep=q.Obj("sweep");
                    shaft.Text=m.Text("diameter_mm");loadN.Text=((Json)m.Items("disks")[0]).Text("radial_n");
                    unbalance.Text=((Json)q.Items("unbalance")[0]).Text("g_mm");
                    first.Text=sweep.Text("from_rpm");last.Text=sweep.Text("to_rpm");count.Text=sweep.Text("samples");
                    var cases=example.Items("cases").Cast<Json>().ToArray();
                    length.Text=((Json)cases[0].Items("journals")[0]).Text("length_mm");
                    Rows.Text=String.Join("\n",cases.Select(c=>c.Text("load_factor")+", "+String.Join(", ",c.Items("journals").Cast<Json>().Select(OilLine))));
                }else{
                    shaft.Text=example.Text("diameter_mm");
                    var points=example.Items("points").Cast<Json>().ToArray();
                    length.Text=points[0].Obj("journal").Text("length_mm");
                    Rows.Text=String.Join("\n",points.Select(p=>p.Text("rpm")+", "+p.Text("load_n")+", "+OilLine(p.Obj("journal"))));
                }
                Analyze();
            }
            Json Oil(double gap,double mu){return new Json{{"length_mm",Value(length)},{"radial_clearance_um",gap},{"viscosity_mpa_s",mu}};}
            Json Request(){
                var rows=Rows.Text.Split(new[]{'\n','\r'},StringSplitOptions.RemoveEmptyEntries)
                    .Select(line=>line.Split(',').Select(Data.Parse).ToArray()).ToArray();
                if(rows.Length==0||rows.Any(a=>a.Length!=(Rotor?5:4)))throw new ArgumentException("Check the number of entries on each row.");
                if(!Rotor)return new Json{{"kind","journal"},{"diameter_mm",Value(shaft)},
                    {"points",rows.Select(a=>new Json{{"rpm",a[0]},{"load_n",a[1]},{"journal",Oil(a[2],a[3])}}).ToArray()}};
                var q=Data.Read(Data.Stringify(example.Obj("response")));var m=q.Obj("machine");
                m["diameter_mm"]=Value(shaft);
                ((Json)m.Items("disks")[0])["radial_n"]=Value(loadN);
                ((Json)q.Items("unbalance")[0])["g_mm"]=Value(unbalance);
                var n=Value(count);
                if(n<3||n>801||n!=Math.Floor(n))throw new ArgumentException("Enter a whole sample count from 3 to 801.");
                q["sweep"]=new Json{{"from_rpm",Value(first)},{"to_rpm",Value(last)},{"samples",(int)n}};
                return new Json{{"kind","rotor"},{"response",q},{"cases",rows.Select(a=>new Json{
                    {"load_factor",a[0]},{"journals",new[]{Oil(a[1],a[2]),Oil(a[3],a[4])}}}).ToArray()}};
            }
            internal void Analyze(){
                try{
                    Clear();host.engine.Begin();string file=host.engine.Input(Data.Stringify(Request()),".json");
                    try{Report=host.engine.Run("spindle","--operating",file);}finally{File.Delete(file);}
                    output.Children.Clear();Show(Report.Obj("estimate"));save.IsEnabled=true;
                }catch(Exception e){Clear();output.Children.Clear();Note(output,e.Message,true);}
            }
            static string Num(double v){return v.ToString("G5",System.Globalization.CultureInfo.InvariantCulture);}
            static void Line(Panel p,string color,params string[] cells){
                var grid=new UniformGrid{Columns=cells.Length,Margin=new Thickness(0,4,0,4)};
                foreach(var c in cells)grid.Children.Add(T(c,13,color,true));p.Children.Add(grid);
            }
            static Json Bearing(Json r,int i){return (Json)r.Items("bearings")[i];}
            static double Amplitude(Json r,int i){return ((Json)r.Obj("frame").Items("readings")[i]).Number("peak_to_peak_um");}
            void Show(Json e){
                if(!Rotor){
                    output.Children.Add(T("Journal centre and oil film",19,"#153A53",true));
                    Note(output,"Ratio is centre offset divided by radial clearance. Angle is measured from the applied load.");
                    Line(output,Gray,"rpm","Load N","Ratio","Angle °","Film µm");
                    foreach(Json p in e.Items("points"))Line(output,Green,F(p.Number("rpm")),F(p.Number("load_n")),
                        Num(p.Number("eccentricity_ratio")),F(p.Number("attitude_deg")),Num(p.Number("min_film_um")));
                    Note(output,"Save the report for both offset components and the full stiffness and damping matrices.");
                    return;
                }
                var groups=e.Items("cases").Select(z=>((System.Collections.IEnumerable)z).Cast<Json>().ToArray()).ToArray();
                output.Children.Add(T("Right bearing   /   minimum film",19,"#153A53",true));
                if(e.Text("outside_linear_range")=="True")Note(output,"Large motion detected. The linear response may be unreliable.",true);
                var rpm=groups[0].Select(r=>r.Obj("frame").Number("rpm")).ToArray();
                var values=groups.Select(g=>g.Select(r=>Bearing(r,1).Number("min_film_um")).ToArray()).ToArray();
                var top=values.Max(a=>a.Max())*1.08;
                var plot=new Canvas{Width=492,Height=170,Background=B("#FFFFFF")};
                for(int k=0;k<=4;k++){
                    double y=140-30*k;
                    plot.Children.Add(new System.Windows.Shapes.Line{X1=54,X2=475,Y1=y,Y2=y,Stroke=B("#D6E3E8")});
                    var tick=T(F(top*k/4),11,Gray);Canvas.SetLeft(tick,3);Canvas.SetTop(tick,y-7);plot.Children.Add(tick);
                }
                for(int k=0;k<3;k++){
                    var tick=T(F(rpm.First()+k*(rpm.Last()-rpm.First())/2),11,Gray);
                    Canvas.SetLeft(tick,39+k*205);Canvas.SetTop(tick,145);plot.Children.Add(tick);
                }
                for(int i=0;i<groups.Length;i++){
                    var curve=new Polyline{Stroke=B(colors[i%colors.Length]),StrokeThickness=2.4};
                    for(int j=0;j<rpm.Length;j++)curve.Points.Add(new System.Windows.Point(54+421.0*j/(rpm.Length-1),140-120*values[i][j]/top));
                    plot.Children.Add(curve);
                }
                Note(output,"Film in µm by shaft speed in rpm. Colours follow input rows.");
                output.Children.Add(new Viewbox{Child=plot,MaxHeight=210});
                Header(output,"Disk vibration   /   largest sampled radial response");
                Line(output,Gray,"Case","rpm","Radial µm","Cross µm","Film µm");
                for(int i=0;i<groups.Length;i++){
                    var r=groups[i].OrderByDescending(x=>Amplitude(x,0)).First();
                    Line(output,colors[i%colors.Length],"#"+(i+1),F(r.Obj("frame").Number("rpm")),
                        Num(Amplitude(r,0)),Num(Amplitude(r,1)),Num(Bearing(r,1).Number("min_film_um")));
                }
                Note(output,"Peak-to-peak motion and right film at the listed speed. Peaks can fall between samples. Vibration is unvalidated on hardware.",true);
                Header(output,"First case   /   sampled response");
                Line(output,Gray,"rpm","Left µm","Right µm","Radial µm","Cross µm");
                foreach(var r in groups[0].Take(16))Line(output,Green,F(r.Obj("frame").Number("rpm")),
                    Num(Bearing(r,0).Number("min_film_um")),Num(Bearing(r,1).Number("min_film_um")),Num(Amplitude(r,0)),Num(Amplitude(r,1)));
                Note(output,"Left and right columns show minimum film. Save the report for every sample, phase and support matrix.");
            }
            void Save(){
                if(Report==null)return;
                var d=new SaveFileDialog{Title="Save oil-film report",Filter="JSON report|*.json",FileName="operating.json"};
                if(d.ShowDialog(Window)!=true)return;
                try{Data.Save(d.FileName,Data.Stringify(Report),false);}
                catch(Exception e){MessageBox.Show(Window,e.Message,"Choose a new filename");}
            }
        }
    }
}
}
