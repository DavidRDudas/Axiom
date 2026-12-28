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
        internal RunupInspector InspectRunup(){return new RunupInspector(host,Window);}
        internal sealed class RunupInspector {
            readonly Studio host;
            internal readonly Window Window;
            internal Json Report;
            readonly Json request;
            readonly StackPanel output=new StackPanel(), form=new StackPanel();
            readonly Button save;
            readonly System.Collections.Generic.List<Action> edits=new System.Collections.Generic.List<Action>();
            internal readonly TextBox Bow,Runout,Start,End;
            internal readonly Slider Turn=new Slider{Minimum=1,IsSnapToTickEnabled=true,TickFrequency=1,Margin=new Thickness(0,3,0,3)};
            readonly TextBlock details=T("",13,Gray);
            Json[] rows;
            Line marker;
            static void Explain(Panel p,string s,bool warn=false){
                var t=T(s,13,warn?"#913D1C":Gray,warn);t.Margin=new Thickness(0,4,0,4);p.Children.Add(t);
            }
            UniformGrid Row(int cols=3){
                var g=new UniformGrid{Columns=cols};form.Children.Add(g);return g;
            }
            TextBox Field(Panel p,Json obj,string key,string name,bool whole=false){
                var cell=new StackPanel{Margin=new Thickness(0,3,7,4)};
                cell.Children.Add(T(name,12,Gray,true));
                var box=new TextBox{Text=obj.Text(key),Margin=new Thickness(0,3,0,0)};
                edits.Add(()=>{
                    double x=Value(box);
                    if(whole){
                        if(x!=Math.Floor(x)||x<0||x>2048)throw new ArgumentException("Enter a nonnegative whole number up to 2048 for "+name+".");
                        obj[key]=(int)x;
                    }else obj[key]=x;
                });
                box.TextChanged+=(s,e)=>Clear();
                cell.Children.Add(box);p.Children.Add(cell);return box;
            }
            internal RunupInspector(Studio app,Window owner){
                host=app;
                var root=new DockPanel();
                Window=host.Dialog("Axiom Studio    /    Rotor transient",Math.Min(1140,SystemParameters.WorkArea.Width-36),
                    Math.Min(860,SystemParameters.WorkArea.Height-44),
                    new Border{Background=B("#FFFFFF"),Padding=new Thickness(22,14,22,16),Child=root});
                Window.Owner=owner;Window.MinWidth=900;Window.MinHeight=530;
                var heading=T("Rotor transient   /   run-up and coast-down",22,"#153A53",true);
                DockPanel.SetDock(heading,Dock.Top);heading.Margin=new Thickness(0,0,0,10);root.Children.Add(heading);
                var bar=new StackPanel{Orientation=Orientation.Horizontal,Margin=new Thickness(0,9,0,0)};
                DockPanel.SetDock(bar,Dock.Bottom);root.Children.Add(bar);
                var run=Btn("Calculate",Analyze);Accent(run);run.IsDefault=true;bar.Children.Add(run);
                var reverse=Btn("Swap speeds",()=>{string a=Start.Text;Start.Text=End.Text;End.Text=a;Analyze();});
                save=Btn("Save report",Save);
                var close=Btn("Close",()=>Window.Close());close.IsCancel=true;
                var pair=Btn("Two disks",()=>{
                    try{new DuplexInspector(host,Window).Window.ShowDialog();}
                    catch(Exception e){MessageBox.Show(Window,e.Message,"Two disks");}
                });
                foreach(var b in new[]{reverse,pair,save,close}){Frame(b);b.Margin=new Thickness(8,0,0,0);bar.Children.Add(b);}
                var input=Scroll(form);input.Width=436;input.Margin=new Thickness(0,0,12,0);root.Children.Add(input);
                root.Children.Add(new Border{Background=B("#F0F5F7"),CornerRadius=new CornerRadius(10),Padding=new Thickness(16,10,16,12),Child=Scroll(output)});
                request=Data.Read(Data.Load(Data.Local("Examples/runup.json")));
                Explain(form,"Independent example with one disk, two radial supports and one trial weight. All angles are in degrees.");
                Header(form,"Speed schedule");
                var p=Row();
                Start=Field(p,request,"start_rpm","Start rpm");
                End=Field(p,request,"end_rpm","End rpm");
                Field(p,request,"steps_per_turn","Steps / turn",true);
                p=Row();
                Field(p,request,"lead_turns","Lead turns",true);
                Field(p,request,"ramp_turns","Ramp turns",true);
                Field(p,request,"hold_turns","Hold turns",true);
                Header(form,"Added weight");
                var w=(Json)request.Items("weights")[0];p=Row();
                Field(p,w,"mass_g","Mass · g");Field(p,w,"radius_mm","Radius · mm");Field(p,w,"angle_deg","Angle · °");
                Header(form,"Shaft and probe   /   peak amplitudes");
                p=Row(2);var residual=request.Obj("residual");
                Field(p,residual,"g_mm","Residual · g·mm");Field(p,residual,"phase_deg","Residual phase · °");
                p=Row(2);Bow=Field(p,request.Obj("bow"),"peak_um","Bow · µm");Field(p,request.Obj("bow"),"phase_deg","Bow phase · °");
                for(int j=1;j<=2;j++){
                    var h=(Json)request.Items("runout")[j-1];p=Row(2);
                    var field=Field(p,h,"peak_um",j+"× runout · µm");if(j==1)Runout=field;
                    Field(p,h,"phase_deg",j+"× phase · °");
                }
                Explain(form,"Bow changes shaft loading. Runout affects only the X probe.");
                Header(form,"Disk and bending");
                p=Row();Field(p,request,"disk_kg","Mass · kg");Field(p,request,"span_fraction","Span fraction");Field(p,request,"gravity_m_s2","Load · m/s²");
                p=Row(2);Field(p,request,"bending_n_mm","Stiffness · N/mm");Field(p,request,"damping_ns_m","Loss · N·s/m");
                for(int j=0;j<2;j++){
                    var b=(Json)request.Items("bearings")[j];Header(form,(j==0?"Left":"Right")+" bearing");
                    p=Row();Field(p,b,"mass_kg","Mass · kg");Field(p,b,"mount_n_mm","Mount · N/mm");Field(p,b,"damping_ns_m","Loss · N·s/m");
                    p=Row(2);Field(p,b,"gap_um","Contact gap · µm");Field(p,b,"hertz_n_mm15","Contact · N/mm¹·⁵");
                }
                Explain(form,"Set the contact coefficient to zero for a linear support. Double the steps per turn to check peak sensitivity.");
                Turn.ValueChanged+=(s,e)=>Detail();
                Analyze();
            }
            void Clear(){
                rows=null;Report=null;save.IsEnabled=false;output.Children.Clear();Explain(output,"Calculate to update results.");
            }
            internal void Analyze(){
                try{
                    Clear();foreach(var edit in edits)edit();host.engine.Begin();
                    var file=host.engine.Input(Data.Stringify(request),".json");
                    try{Report=host.engine.Run("spindle","--runup",file);}finally{File.Delete(file);}
                    output.Children.Clear();Display(Report.Obj("estimate"));save.IsEnabled=true;
                }catch(Exception e){Clear();output.Children.Clear();Explain(output,e.Message,true);}
            }
            static string Phase(Json p){return p.Text("phase_deg")==""?"—":F(p.Number("phase_deg"))+"°";}
            void Detail(){
                if(rows==null)return;
                int i=(int)Turn.Value-1;
                if(i<0||i>=rows.Length)return;
                var r=rows[i];var d=r.Obj("disk_x_um");var p=r.Obj("probe_x_um");
                marker.X1=marker.X2=65+427.0*i/Math.Max(1,rows.Length-1);
                details.Text="Turn "+(i+1)+"   /   "+F(r.Number("mean_rpm"))+" rpm   /   ends at "+F(r.Number("end_s"))+" s\n"+
                    "Disk   "+F(d.Number("peak"))+" µm   "+Phase(d)+"      Probe   "+F(p.Number("peak"))+" µm   "+Phase(p)+"\n"+
                    "Bearing radius, max µm    "+String.Join("   /   ",r.Items("peak_bearing_radius_um").Select(a=>F(Convert.ToDouble(a))))+
                    "\nSteps in contact    "+String.Join("   /   ",r.Items("engaged_steps"))+"    of "+request.Text("steps_per_turn");
            }
            static void Place(Canvas c,string s,double x,double y){
                var label=T(s,11,Gray);Canvas.SetLeft(label,x);Canvas.SetTop(label,y);c.Children.Add(label);
            }
            void Display(Json result){
                rows=result.Items("turns").Cast<Json>().ToArray();
                int k=(int)result.Number("peak_disk_turn");
                var peak=rows[k-1];
                output.Children.Add(T("Peak disk motion   /   "+F(peak.Number("mean_rpm"))+" rpm",20,"#153A53",true));
                Explain(output,F(peak.Obj("disk_x_um").Number("peak"))+" µm at turn "+k+"    ·    "+rows.Length+" turns in "+F(rows.Last().Number("end_s"))+" s");
                Header(output,"X motion   /   1× peak in µm by turn");
                Explain(output,"Green solid   Disk center       Orange dashed   Probe");
                var c=new Canvas{Width=520,Height=181,Background=B("#FFFFFF")};
                double top=Math.Max(1e-6,rows.Max(r=>Math.Max(r.Obj("disk_x_um").Number("peak"),r.Obj("probe_x_um").Number("peak")))*1.06);
                for(int j=0;j<=4;j++){
                    double y=148-33*j;
                    c.Children.Add(new Line{X1=65,X2=492,Y1=y,Y2=y,Stroke=B("#D9E5EA")});
                    Place(c,F(top*j/4),4,y-8);
                }
                Place(c,"1",62,154);if(rows.Length>1)Place(c,rows.Length.ToString(),480,154);
                marker=new Line{Y1=10,Y2=148,Stroke=B("#3C6580"),StrokeThickness=1.4};
                c.Children.Add(marker);
                foreach(var key in new[]{"disk_x_um","probe_x_um"}){
                    var line=new Polyline{Stroke=B(key=="disk_x_um"?Green:"#CB5811"),StrokeThickness=2.6};
                    if(key=="probe_x_um")line.StrokeDashArray=new System.Windows.Media.DoubleCollection{3,3};
                    for(int j=0;j<rows.Length;j++)
                        line.Points.Add(new Point(65+427.0*j/Math.Max(1,rows.Length-1),148-132*rows[j].Obj(key).Number("peak")/top));
                    if(rows.Length==1)line.Points.Add(new Point(75,line.Points[0].Y));
                    c.Children.Add(line);
                }
                output.Children.Add(new Viewbox{Child=c,MaxHeight=207});
                Turn.Maximum=rows.Length;Turn.Value=k;
                output.Children.Add(Turn);output.Children.Add(details);Detail();
                Header(output,"Disk orbit at the peak turn   /   X right, Y up");
                var orbit=result.Items("peak_disk_orbit").Cast<Json>().Select(s=>s.Items("disk_um")).Select(a=>new Point(Convert.ToDouble(a[0]),Convert.ToDouble(a[1]))).ToArray();
                double radius=Math.Max(0.001,orbit.Max(a=>Math.Max(Math.Abs(a.X),Math.Abs(a.Y))));
                var plot=new Canvas{Width=520,Height=146,Background=B("#FFFFFF")};
                var bounds=new Rectangle{Width=128,Height=128,Stroke=B("#D9E5EA")};
                Canvas.SetLeft(bounds,25);Canvas.SetTop(bounds,9);plot.Children.Add(bounds);
                plot.Children.Add(new Line{X1=15,X2=163,Y1=73,Y2=73,Stroke=B("#CBD8E0")});
                plot.Children.Add(new Line{X1=89,X2=89,Y1=5,Y2=141,Stroke=B("#CBD8E0")});
                var path=new Polyline{Stroke=B(Green),StrokeThickness=2};
                foreach(var a in orbit)path.Points.Add(new Point(89+64*a.X/radius,73-64*a.Y/radius));
                plot.Children.Add(path);
                Place(plot,"Axis limits   ±"+F(radius)+" µm",180,24);
                Place(plot,"Contact changes   L / R    "+String.Join(" / ",result.Items("contact_changes")),180,50);
                Place(plot,"Total integration steps    "+result.Text("steps"),180,76);
                Place(plot,"Peak probe reading at turn    "+result.Text("peak_probe_turn"),180,102);
                output.Children.Add(new Viewbox{Child=plot,MaxHeight=158});
                Explain(output,"Experimental estimate. Contact counts depend on step size. Physical phase errors can be large. Unsuitable for speed or balance approval.",true);
            }
            void Save(){
                if(Report==null)return;
                var d=new SaveFileDialog{Title="Save run-up report",Filter="JSON report|*.json",FileName="runup.json"};
                if(d.ShowDialog(Window)!=true)return;
                try{Data.Save(d.FileName,Data.Stringify(Report),false);}
                catch(Exception e){MessageBox.Show(Window,e.Message,"Choose a new filename");}
            }
        }
    }
}
}
