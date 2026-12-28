using System;
using System.Linq;
using System.IO;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Controls.Primitives;
using System.Windows.Shapes;
using Microsoft.Win32;
using Json=System.Collections.Generic.Dictionary<string,object>;

namespace AxiomStudio {
partial class Studio {
    sealed partial class SpindleInspector {
        internal sealed class FilmInspector {
            readonly Studio host;
            internal readonly Window Window;
            internal Json Report;
            internal readonly TextBox Pressure=new TextBox(),Flow=new TextBox();
            internal readonly CheckBox Heating=new CheckBox(),Groove=new CheckBox();
            internal readonly ComboBox Mode=new ComboBox();
            readonly ComboBox mesh=new ComboBox();
            readonly TextBox diameter=new TextBox(),width=new TextBox(),gap=new TextBox(),viscosity=new TextBox(),
                angle=new TextBox(),inlet=new TextBox(),decay=new TextBox(),expansion=new TextBox(),
                removal=new TextBox(),capacity=new TextBox(),load=new TextBox(),imbalance=new TextBox(),
                start=new TextBox(),end=new TextBox(),samples=new TextBox();
            readonly StackPanel output=new StackPanel();
            readonly Button save;
            bool Rotor{get{return Mode.SelectedIndex==0;}}
            static string N(double v){return v.ToString("G5",System.Globalization.CultureInfo.InvariantCulture);}
            static void Label(Panel p,string text,bool warn=false){
                var t=T(text,13,warn?"#943D21":Gray,warn);t.Margin=new Thickness(0,4,0,5);p.Children.Add(t);
            }
            static Panel GridRow(Panel p,int columns){
                var grid=new UniformGrid{Columns=columns};p.Children.Add(grid);return grid;
            }
            void Field(Panel row,string label,TextBox box,double value){
                var cell=new StackPanel{Margin=new Thickness(0,5,8,4)};
                cell.Children.Add(T(label,12,Gray,true));box.Margin=new Thickness(0,3,0,0);
                box.Text=Data.F(value);box.TextChanged+=(s,e)=>Clear();
                cell.Children.Add(box);row.Children.Add(cell);
            }
            void Toggle(Panel p,string label,CheckBox box,Panel fields){
                box.Content=label;box.IsChecked=true;box.Foreground=B(Green);box.FontWeight=FontWeights.SemiBold;
                box.Margin=new Thickness(0,10,0,3);p.Children.Add(box);p.Children.Add(fields);
                box.Checked+=(s,e)=>{fields.IsEnabled=true;Clear();};
                box.Unchecked+=(s,e)=>{fields.IsEnabled=false;Clear();};
            }
            internal FilmInspector(Studio app,Window owner){
                host=app;var root=new DockPanel();
                Window=host.Dialog("Axiom Studio    /    Finite bearing",Math.Min(1140,SystemParameters.WorkArea.Width-36),
                    Math.Min(860,SystemParameters.WorkArea.Height-44),
                    new Border{Background=B("#FFFFFF"),Padding=new Thickness(22,14,22,16),Child=root});
                Window.Owner=owner;Window.MinWidth=940;Window.MinHeight=530;
                var heading=T("Finite bearing   /   pressure and heat",23,"#153A53",true);
                DockPanel.SetDock(heading,Dock.Top);heading.Margin=new Thickness(0,0,0,10);root.Children.Add(heading);
                var bar=new StackPanel{Orientation=Orientation.Horizontal,Margin=new Thickness(0,9,0,0)};
                DockPanel.SetDock(bar,Dock.Bottom);root.Children.Add(bar);
                var run=Btn("Calculate",Analyze);Accent(run);run.IsDefault=true;bar.Children.Add(run);
                save=Btn("Save report",Save);
                var close=Btn("Close",()=>Window.Close());close.IsCancel=true;
                foreach(var b in new[]{save,close}){Frame(b);b.Margin=new Thickness(8,0,0,0);bar.Children.Add(b);}
                var input=new StackPanel();var scroll=Scroll(input);scroll.Width=448;
                scroll.Margin=new Thickness(0,0,12,0);root.Children.Add(scroll);
                root.Children.Add(new Border{Background=B("#F0F5F7"),CornerRadius=new CornerRadius(10),Padding=new Thickness(16,10,16,12),Child=Scroll(output)});
                Mode.ItemsSource=new[]{"Rotor sweep   /   two plain bearings","Single journal   /   steady load"};input.Children.Add(Mode);
                var intro=T("",13,Gray);intro.Margin=new Thickness(0,6,5,4);input.Children.Add(intro);
                var row=GridRow(input,3);
                Field(row,"Diameter · mm",diameter,25);Field(row,"Length · mm",width,18);Field(row,"Radial gap · µm",gap,25);
                row=GridRow(input,3);
                Field(row,"Applied load · N",load,350);Field(row,"Speed · rpm",start,1500);Field(row,"Oil · mPa·s",viscosity,32);
                var sweep=GridRow(input,3);Field(sweep,"End · rpm",end,4500);Field(sweep,"Samples",samples,7);
                Field(sweep,"Imbalance · g·mm",imbalance,1);
                var feed=new UniformGrid{Columns=2};Toggle(input,"Pressurized axial groove",Groove,feed);
                Field(feed,"Gauge pressure · kPa",Pressure,150);Field(feed,"Angle from load · °",angle,180);
                var heat=new UniformGrid{Columns=3};Toggle(input,"Steady heating",Heating,heat);
                Field(heat,"Supply · °C",inlet,40);Field(heat,"Viscosity · 1/K",decay,0.032);Field(heat,"Gap · µm/K",expansion,-0.04);
                Field(heat,"Housing · W/K",removal,1.5);Field(heat,"Flow · L/min",Flow,0.12);Field(heat,"Oil · J/(L·K)",capacity,1700);
                Label(input,"Enter oil viscosity and clearance at supply temperature. Flow is a separate cooling input per bearing.");
                Header(input,"Pressure grid   /   around × along");
                mesh.ItemsSource=new[]{"32 × 8","64 × 16","128 × 32"};mesh.SelectedIndex=0;
                mesh.SelectionChanged+=(s,e)=>Clear();input.Children.Add(mesh);
                Label(input,"Use a finer grid to check sensitivity. Large sweeps can reach the calculation limit.");
                Mode.SelectionChanged+=(s,e)=>{
                    sweep.Visibility=Rotor?Visibility.Visible:Visibility.Collapsed;
                    intro.Text=Rotor?"400 mm steel shaft, 3 kg disk at 184 mm. Both bearings share inputs. Load adds to gravity at the disk.":"Enter the load carried by one bearing. Speed and load reset when switching examples.";
                    load.Text=Rotor?"350":"200";start.Text=Rotor?"1500":"4500";Clear();Analyze();
                };
                Mode.SelectedIndex=0;
            }
            void Clear(){
                Report=null;save.IsEnabled=false;output.Children.Clear();Label(output,"Calculate to update the results.");
            }
            Json Request(){
                var b=new Json{{"length_mm",Value(width)},{"radial_clearance_um",Value(gap)},{"viscosity_mpa_s",Value(viscosity)}};
                if(Groove.IsChecked==true)b["feed"]=new Json{{"pressure_kpa",Value(Pressure)},{"angle_deg",Value(angle)}};
                if(Heating.IsChecked==true)b["thermal"]=new Json{{"supply_c",Value(inlet)},{"viscosity_decay_per_k",Value(decay)},
                    {"clearance_change_um_k",Value(expansion)},{"housing_w_k",Value(removal)},{"flow_l_min",Value(Flow)},
                    {"heat_capacity_j_l_k",Value(capacity)}};
                int cells=32<<mesh.SelectedIndex;
                if(!Rotor)return new Json{{"kind","journal"},{"diameter_mm",Value(diameter)},{"load_n",Value(load)},{"rpm",Value(start)},{"bearing",b},{"cells",cells}};
                var q=Data.Read(Data.Load(Data.Local("Examples/film-rotor.json"))).Obj("response");
                q.Obj("machine")["diameter_mm"]=Value(diameter);
                ((Json)q.Obj("machine").Items("disks")[0])["radial_n"]=Value(load);
                ((Json)q.Items("unbalance")[0])["g_mm"]=Value(imbalance);
                var n=Value(samples);
                if(n!=Math.Floor(n)||n<3||n>41)throw new ArgumentException("Enter a whole sample count from 3 to 41.");
                q["sweep"]=new Json{{"from_rpm",Value(start)},{"to_rpm",Value(end)},{"samples",(int)n}};
                return new Json{{"kind","rotor"},{"response",q},{"bearings",new[]{b,b}},{"cells",cells}};
            }
            internal void Analyze(){
                try{
                    Clear();host.engine.Begin();var file=host.engine.Input(Data.Stringify(Request()),".json");
                    try{Report=host.engine.Run("spindle","--film",file);}finally{File.Delete(file);}
                    output.Children.Clear();Show(Report.Obj("estimate"));save.IsEnabled=true;
                }catch(Exception e){Clear();output.Children.Clear();Label(output,e.Message,true);}
            }
            void Row(string color,params string[] parts){
                var line=GridRow(output,parts.Length);
                line.Margin=new Thickness(0,4,0,4);
                foreach(var part in parts)line.Children.Add(T(part,13,color,true));
            }
            static string Cell(Json v,string key){return v[key]==null?"—":N(v.Number(key));}
            void Summary(Json b){
                var p=b.Obj("equilibrium");
                Row(Gray,"Film · µm","Peak · kPa","Bulk · °C","Oil · mPa·s");
                Row(Green,Cell(p,"min_film_um"),Cell(b,"peak_pressure_kpa"),Cell(b,"bulk_c"),Cell(b,"viscosity_mpa_s"));
                Row(Gray,"Gap · µm","Ratio","Attitude · °","Load · N");
                Row(Green,Cell(b,"clearance_um"),Cell(p,"eccentricity_ratio"),Cell(p,"attitude_deg"),Cell(p,"load_n"));
                Header(output,"Power dissipated in the film");
                Row(Gray,"Shear · W","Pressure flow · W","Heat residual · W");
                Row(Green,Cell(b,"shear_w"),Cell(b,"pressure_loss_w"),Cell(b,"heat_residual_w"));
                Label(output,"Bulk temperature and heat residual are blank for fixed oil properties. Save the report for force balance and support matrices.");
            }
            static Json Read(Json s){return (Json)s.Obj("frame").Items("readings")[0];}
            static Json Right(Json s){return (Json)s.Items("bearings")[1];}
            void Show(Json e){
                if(!Rotor){
                    output.Children.Add(T("Single journal",19,"#153A53",true));Summary(e.Obj("state"));
                }else{
                    var list=e.Items("samples").Cast<Json>().ToArray();
                    output.Children.Add(T("Disk vibration   /   radial 1×",19,"#153A53",true));
                    if(e.Text("outside_linear_range")=="True")Label(output,"Large orbit detected. The linear response may be unreliable.",true);
                    Label(output,"Peak-to-peak displacement in µm versus shaft speed in rpm");
                    var plot=new Canvas{Width=500,Height=142,Background=B("#FFFFFF")};
                    double top=Math.Max(1e-12,list.Max(s=>Read(s).Number("peak_to_peak_um"))*1.1);
                    for(int k=0;k<3;k++){
                        double y=112-48*k;
                        plot.Children.Add(new Line{X1=77,X2=468,Y1=y,Y2=y,Stroke=B("#D5E4E9")});
                        var label=T(N(top*k/2),11,Gray);Canvas.SetLeft(label,3);Canvas.SetTop(label,y-7);plot.Children.Add(label);
                    }
                    var graph=new Polyline{Stroke=B(Green),StrokeThickness=2.5};
                    for(int i=0;i<list.Length;i++){
                        var x=77+391.0*i/(list.Length-1);
                        graph.Points.Add(new Point(x,112-96*Read(list[i]).Number("peak_to_peak_um")/top));
                        if(i==0||i==list.Length-1){
                            var t=T(F(list[i].Obj("frame").Number("rpm")),11,Gray);
                            Canvas.SetLeft(t,x-19);Canvas.SetTop(t,119);plot.Children.Add(t);
                        }
                    }
                    plot.Children.Add(graph);output.Children.Add(new Viewbox{Child=plot,MaxHeight=165});
                    Row(Gray,"rpm","Motion µm","Phase °","Film µm","Bulk °C");
                    foreach(var s in list)Row(s.Obj("frame").Text("outside_linear_range")=="True"?"#963E20":Green,
                        Cell(s.Obj("frame"),"rpm"),Cell(Read(s),"peak_to_peak_um"),Cell(Read(s),"phase_deg"),
                        Cell(Right(s).Obj("equilibrium"),"min_film_um"),Cell(Right(s),"bulk_c"));
                    Label(output,"Phase uses the rotating imbalance reference. Film and temperature refer to the right bearing.");
                    var peak=list.OrderByDescending(s=>Read(s).Number("peak_to_peak_um")).First();
                    Header(output,"Right bearing at the largest sample   /   "+Cell(peak.Obj("frame"),"rpm")+" rpm");
                    Summary(Right(peak));
                }
                Label(output,"Experimental estimate. Physical tests showed large vibration errors. No startup, contact or stability analysis.",true);
            }
            void Save(){
                if(Report==null)return;
                var d=new SaveFileDialog{Title="Save finite-bearing report",Filter="JSON report|*.json",FileName="film.json"};
                if(d.ShowDialog(Window)!=true)return;
                try{Data.Save(d.FileName,Data.Stringify(Report),false);}
                catch(Exception e){MessageBox.Show(Window,e.Message,"Choose a new filename");}
            }
        }
    }
}
}
