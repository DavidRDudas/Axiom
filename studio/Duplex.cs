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
        internal sealed class DuplexInspector {
            readonly Studio host;
            internal readonly Window Window;
            internal Json Report;
            readonly Json template=Data.Read(Data.Load(Data.Local("Examples/duplex.json")));
            readonly StackPanel form=new StackPanel(),output=new StackPanel(),known=new StackPanel(),measured=new StackPanel();
            readonly System.Collections.Generic.List<Action> edits=new System.Collections.Generic.List<Action>();
            readonly TextBox[] contacts=new TextBox[2];
            internal readonly TextBox Baseline=new TextBox(),RightAngle;
            internal readonly ComboBox Source=new ComboBox(),Channel=new ComboBox();
            readonly Button save;
            readonly TextBlock detail=T("",13,Gray);
            readonly CheckBox spinning=new CheckBox{Content="Include gyroscopic forces",IsChecked=true,Margin=new Thickness(0,6,0,6)};
            internal readonly Slider Turn=new Slider{Minimum=1,TickFrequency=1,IsSnapToTickEnabled=true};
            Line marker;
            Json[] rows;
            static readonly string[] channels={"probe_x_um","disks","disks","bearings","bearings"};
            static Json Get(Json o,string name,int i){return (Json)o.Items(name)[i];}
            static void Note(Panel p,string s,bool warn=false){
                var t=T(s,13,warn?"#913D1C":Gray,warn);t.Margin=new Thickness(0,5,0,5);p.Children.Add(t);
            }
            static Panel Row(Panel p,int count=3){
                var g=new UniformGrid{Columns=count};p.Children.Add(g);return g;
            }
            TextBox Field(Panel p,Json q,string key,string label,bool integer=false,bool needsKnown=false){
                var cell=new StackPanel{Margin=new Thickness(0,3,8,5)};cell.Children.Add(T(label,12,Gray,true));
                var box=new TextBox{Text=q.Text(key),Margin=new Thickness(0,3,0,0)};
                edits.Add(()=>{
                    if(needsKnown && Source.SelectedIndex==1)return;
                    double v=Value(box);
                    if(integer){
                        if(v<0||v>4096||Math.Floor(v)!=v)throw new ArgumentException("Enter 0 to 4096 whole units for "+label+".");
                        q[key]=(int)v;
                    }else q[key]=v;
                });
                box.TextChanged+=(s,e)=>Clear();cell.Children.Add(box);p.Children.Add(cell);return box;
            }
            internal DuplexInspector(Studio app, Window owner){
                host=app;
                var root=new DockPanel();
                Window=host.Dialog("Axiom Studio    /    Two disks",Math.Min(1160,SystemParameters.WorkArea.Width-36),
                    Math.Min(864,SystemParameters.WorkArea.Height-44),
                    new Border{Background=B("#FFFFFF"),Padding=new Thickness(22,14,22,16),Child=root});
                Window.Owner=owner;Window.MinWidth=930;Window.MinHeight=540;
                var heading=T("Two disks   /   coupled run-up",23,"#153A53",true);
                DockPanel.SetDock(heading,Dock.Top);heading.Margin=new Thickness(0,0,0,10);root.Children.Add(heading);
                var bar=new StackPanel{Orientation=Orientation.Horizontal,Margin=new Thickness(0,9,0,0)};
                DockPanel.SetDock(bar,Dock.Bottom);root.Children.Add(bar);
                var run=Btn("Calculate",Analyze);Accent(run);run.IsDefault=true;bar.Children.Add(run);
                save=Btn("Save report",Save);
                var close=Btn("Close",()=>Window.Close());close.IsCancel=true;
                var trials=Btn("Measured trials",()=>new SurveyInspector(host,Window).Window.ShowDialog());
                foreach(var b in new[]{trials,save,close}){Frame(b);b.Margin=new Thickness(8,0,0,0);bar.Children.Add(b);}
                var sc=Scroll(form);sc.Width=442;sc.Margin=new Thickness(0,0,15,0);root.Children.Add(sc);
                var pane=new DockPanel();root.Children.Add(new Border{Background=B("#F0F5F7"),CornerRadius=new CornerRadius(10),Padding=new Thickness(16,12,16,12),Child=pane});
                DockPanel.SetDock(Channel,Dock.Top);pane.Children.Add(Channel);pane.Children.Add(Scroll(output));
                Channel.ItemsSource=new[]{"Probe X   /   includes runout","Disk center X","Disk center Y","Bearing X","Bearing Y"};
                Channel.SelectedIndex=0;Channel.SelectionChanged+=(s,e)=>{if(Report!=null)Display();};
                Source.ItemsSource=new[]{"Known sources   /   editable example","Estimate from baseline readings   /   linear mounts"};
                form.Children.Add(Source);
                Note(form,"Independent example. Each weight acts at its own disk. All angles use one shaft reference.");
                var rootSources=template.Obj("sources");
                for(int i=0;i<2;i++){
                    var disk=Get(template,"disks",i);var weight=(Json)((System.Collections.IEnumerable)template.Items("weights")[i]).Cast<object>().First();
                    Header(form,"Disk "+(i+1)+"   /   trial weight");
                    var p=Row(form);
                    Field(p,weight,"mass_g","Mass · g");Field(p,weight,"radius_mm","Radius · mm");
                    var angle=Field(p,weight,"angle_deg","Angle · °");if(i==1)RightAngle=angle;
                    Header(known,"Disk "+(i+1)+"   /   sources");
                    foreach(string tag in new[]{"residual","bow","runout"}){
                        var v=Get(rootSources,tag,i);p=Row(known,2);
                        Field(p,v,tag=="residual"?"g_mm":"peak_um",tag=="residual"?"Residual · g·mm":tag=="bow"?"Shaft bow · µm":"Probe error · µm",false,true);
                        Field(p,v,"phase_deg","Phase · °",false,true);
                    }
                }
                Header(form,"Speed schedule");
                var sch=template.Obj("schedule");var g=Row(form);
                Field(g,sch,"start_rpm","Start rpm");Field(g,sch,"end_rpm","End rpm");Field(g,sch,"steps_per_turn","Steps / turn",true);
                g=Row(form);Field(g,sch,"lead_turns","Lead turns",true);Field(g,sch,"ramp_turns","Ramp turns",true);Field(g,sch,"hold_turns","Hold turns",true);
                form.Children.Add(known);form.Children.Add(measured);
                Header(measured,"Baseline observations   /   no trial weights");
                Note(measured,"Synthetic sample. Replace with 4–64 rows in increasing speed order. Enter rpm, X1 peak µm, phase °, X2 peak µm, phase °. This mode disables extra contact.");
                var example=Data.Read(Data.Load(Data.Local("Examples/duplex-fit.json")));
                Baseline.Text=String.Join(Environment.NewLine,example.Obj("sources").Items("observations").Cast<Json>().Select(o=>
                    o.Text("rpm")+", "+String.Join(", ",o.Items("probe_x").Cast<Json>().Select(h=>h.Text("peak_um")+", "+h.Text("phase_deg")))));
                Baseline.AcceptsReturn=true;Baseline.Height=138;Baseline.VerticalScrollBarVisibility=ScrollBarVisibility.Auto;
                Baseline.HorizontalScrollBarVisibility=ScrollBarVisibility.Auto;Baseline.TextChanged+=(s,e)=>Clear();measured.Children.Add(Baseline);
                Header(form,"Shaft and disk geometry");
                g=Row(form);Field(g,template,"span_mm","Span · mm");Field(g,template,"diameter_mm","Shaft Ø · mm");Field(g,template,"modulus_mpa","E · MPa");
                g=Row(form);Field(g,template,"density_kg_m3","Density · kg/m³");Field(g,template,"shaft_loss_s","Shaft loss · s");Field(g,template,"gravity_m_s2","Gravity · m/s²");
                form.Children.Add(spinning);spinning.Checked+=(s,e)=>Clear();spinning.Unchecked+=(s,e)=>Clear();
                for(int i=0;i<2;i++){
                    var d=Get(template,"disks",i);
                    g=Row(form,2);Field(g,d,"at_mm","Disk "+(i+1)+" position · mm");Field(g,d,"mass_kg","Disk mass · kg");
                    g=Row(form,2);Field(g,d,"outer_mm","Diameter · mm");Field(g,d,"thickness_mm","Thickness · mm");
                    var seat=Get(template,"bearings",i);var b=seat.Obj("radial");
                    Header(form,(i==0?"Left":"Right")+" bearing");
                    g=Row(form);Field(g,b,"mass_kg","Seat · kg");Field(g,b,"mount_n_mm","X · N/mm");Field(g,seat,"transverse_n_mm","Y · N/mm");
                    g=Row(form);Field(g,b,"damping_ns_m","Loss · N·s/m");Field(g,b,"gap_um","Gap · µm");
                    contacts[i]=Field(g,b,"hertz_n_mm15","N/mm¹·⁵",false,true);
                }
                Note(form,"Free tilt. The 2× probe errors are 2 µm at 20° and 1 µm at −10°. The saved report includes all inputs.");
                Turn.ValueChanged+=(s,e)=>ShowTurn();
                Source.SelectionChanged+=(s,e)=>{
                    bool fit=Source.SelectedIndex==1;
                    foreach(var box in contacts)box.IsEnabled=!fit;
                    known.Visibility=fit?Visibility.Collapsed:Visibility.Visible;
                    measured.Visibility=fit?Visibility.Visible:Visibility.Collapsed;
                    Clear();
                };
                Source.SelectedIndex=0;Analyze();
            }
            Json Request(){
                foreach(var edit in edits)edit();
                var q=Data.Read(Data.Stringify(template));q["spinning"]=spinning.IsChecked==true;
                if(Source.SelectedIndex==1){
                    foreach(var b in q.Items("bearings").Cast<Json>())b.Obj("radial")["hertz_n_mm15"]=0;
                    var values=Baseline.Text.Split(new[]{'\r','\n'},StringSplitOptions.RemoveEmptyEntries).Select(line=>{
                        var a=line.Split(',').Select(x=>Data.Parse(x.Trim())).ToArray();
                        if(a.Length!=5)throw new ArgumentException("Use five numbers in each baseline row.");
                        return new Json{{"rpm",a[0]},{"probe_x",new[]{1,3}.Select(i=>new Json{{"peak_um",a[i]},{"phase_deg",a[i+1]}}).ToArray()}};
                    }).ToArray();
                    q["sources"]=new Json{{"kind","identify"},{"observations",values}};
                }
                return q;
            }
            void Clear(){
                rows=null;Report=null;save.IsEnabled=false;output.Children.Clear();Note(output,"Calculate after editing to update the response.");
            }
            internal void Analyze(){
                try{
                    Clear();host.engine.Begin();var path=host.engine.Input(Data.Stringify(Request()),".json");
                    try{Report=host.engine.Run("spindle","--duplex",path);}finally{File.Delete(path);}
                    Display();save.IsEnabled=true;
                }catch(Exception e){Clear();output.Children.Clear();Note(output,e.Message,true);}
            }
            Json Read(Json row,int i){
                int j=Channel.SelectedIndex;
                var p=Get(row,channels[j],i);return j==0?p:p.Obj(j%2==1?"x_um":"y_um");
            }
            void ShowTurn(){
                int j=(int)Turn.Value-1;
                if(rows==null||j<0||j>=rows.Length)return;
                marker.X1=marker.X2=64+442.0*j/Math.Max(1,rows.Length-1);
                var t=rows[j];
                detail.Text="Turn "+(j+1)+"    /    "+F(t.Number("mean_rpm"))+" rpm    /    ends at "+F(t.Number("end_s"))+" s";
                for(int i=0;i<2;i++){
                    var h=Read(t,i);
                    detail.Text+="\n"+(i+1)+"      "+F(h.Number("peak"))+" µm      "+(h["phase_deg"]==null?"—":F(h.Number("phase_deg"))+"°");
                }
            }
            static void Place(Canvas c,string s,double x,double y){
                var label=T(s,11,Gray);Canvas.SetLeft(label,x);Canvas.SetTop(label,y);c.Children.Add(label);
            }
            void Display(){
                output.Children.Clear();var e=Report.Obj("estimate");rows=e.Items("turns").Cast<Json>().ToArray();
                var colors=new[]{Green,"#B9491E"};int pick=0;double top=0;
                var head=T("Peak response   /   1×",19,"#153A53",true);head.Margin=new Thickness(0,12,0,4);output.Children.Add(head);
                for(int i=0;i<2;i++){
                    int max=0;
                    for(int j=1;j<rows.Length;j++)if(Read(rows[j],i).Number("peak")>Read(rows[max],i).Number("peak"))max=j;
                    var r=rows[max];double peak=Read(r,i).Number("peak");
                    if(peak>top){top=peak;pick=max;}
                    var line=T((i==0?"1    ━━    ":"2    ┄┄    ")+F(peak)+" µm    /    "+F(r.Number("mean_rpm"))+" rpm    /    turn "+(max+1),14,colors[i],true);
                    line.Margin=new Thickness(0,1,0,4);output.Children.Add(line);
                }
                var c=new Canvas{Width=530,Height=174,Background=B("#FFFFFF")};top=Math.Max(top*1.09,1e-6);
                for(int i=0;i<5;i++){
                    double y=145-33*i;c.Children.Add(new Line{X1=64,X2=506,Y1=y,Y2=y,Stroke=B("#D5E4E9")});
                    Place(c,F(top*i/4),4,y-8);
                }
                Place(c,"1",63,150);Place(c,"Turn",274,150);Place(c,rows.Length.ToString(),478,150);
                marker=new Line{Y1=8,Y2=145,Stroke=B("#294E66"),StrokeThickness=1};c.Children.Add(marker);
                for(int i=0;i<2;i++){
                    var curve=new Polyline{Stroke=B(colors[i]),StrokeThickness=2.5};
                    if(i==1)curve.StrokeDashArray=new System.Windows.Media.DoubleCollection{3,2};
                    for(int j=0;j<rows.Length;j++)curve.Points.Add(new Point(64+442.0*j/Math.Max(1,rows.Length-1),145-132*Read(rows[j],i).Number("peak")/top));
                    if(rows.Length==1)curve.Points.Add(new Point(72,curve.Points[0].Y));c.Children.Add(curve);
                }
                output.Children.Add(new Viewbox{Child=c,MaxHeight=184});
                Turn.Maximum=rows.Length;Turn.Value=pick+1;output.Children.Add(Turn);output.Children.Add(detail);ShowTurn();
                var fit=e["calibration"] as Json;
                if(fit!=null){
                    Header(output,"Estimated sources   /   no trial weights");
                    for(int i=0;i<2;i++){
                        var residual=Get(fit,"residual",i);var bow=Get(fit,"bow",i);var probe=Get(fit,"runout",i);
                        Note(output,"Disk "+(i+1)+"    "+F(residual.Number("g_mm"))+" g·mm at "+F(residual.Number("phase_deg"))+"°     ·     bow "+F(bow.Number("peak_um"))+" µm at "+F(bow.Number("phase_deg"))+"°     ·     runout "+F(probe.Number("peak_um"))+" µm at "+F(probe.Number("phase_deg"))+"°");
                    }
                    Note(output,"RMS error   "+fit.Number("fit_rms_um").ToString("G3")+" µm. A combined 1 µm input error can shift one residual estimate by up to "+F(fit.Items("gain_per_um").Take(2).Max(x=>Convert.ToDouble(x)))+" g·mm for this model.",true);
                }else{
                    Header(output,"Motion across both disks and bearings");
                    Note(output,"Largest nodal displacement    "+F(e.Number("max_displacement_um"))+" µm\nLargest slope    "+F(1000*e.Number("max_slope_rad"))+" mrad\nSteps    "+e.Text("steps")+"    /    maximum iterations    "+e.Text("max_iterations"));
                }
                Note(output,"Experimental. The physical replay missed all four changes in peak direction. Do not use for balance or speed approval.",true);
            }
            void Save(){
                if(Report==null)return;
                var d=new SaveFileDialog{Title="Save coupled response",Filter="JSON report|*.json",FileName="duplex.json"};
                if(d.ShowDialog(Window)!=true)return;
                try{Data.Save(d.FileName,Data.Stringify(Report),false);}catch(Exception e){MessageBox.Show(Window,e.Message,"Choose a new filename");}
            }
        }
    }
}
}
