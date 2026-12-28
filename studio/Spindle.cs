using System;
using System.IO;
using System.Linq;
using System.Globalization;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Controls.Primitives;
using System.Windows.Media;
using Microsoft.Win32;
using Json=System.Collections.Generic.Dictionary<string,object>;

namespace AxiomStudio {
partial class Studio {
    // The selected rotor supplies nominal dimensions. This inspector never
    // writes into the optimizer or uses its envelope as a contact clearance.
    sealed partial class SpindleInspector {
        readonly double imbalance;
        readonly Studio host;
        internal readonly Window Window;
        internal readonly ComboBox Contact=new ComboBox(), Inertia=new ComboBox();
        internal readonly TextBox LeftK=new TextBox(),RightK=new TextBox(),Gap=new TextBox();
        readonly TextBox leftTilt=new TextBox(),rightTilt=new TextBox(),drive=new TextBox(),
            load=new TextBox(),foundation=new TextBox(),coefficient=new TextBox(),limit=new TextBox();
        readonly StackPanel setup=new StackPanel();
        internal readonly TextBox LeftMass=new TextBox(),RightMass=new TextBox(),Fit=new TextBox(),Heat=new TextBox();
        readonly TextBox backing=new TextBox(),wall=new TextBox(),film=new TextBox(),area=new TextBox(),
            pitch=new TextBox(),race=new TextBox(),width=new TextBox(),bulk=new TextBox();
        readonly StackPanel result=new StackPanel(),form=new StackPanel();
        readonly Button save;
        readonly double diameter,span,overhang,modulus;
        readonly bool between;
        internal Json Report;

        static string F(double v){return v.ToString("#,0.###",CultureInfo.InvariantCulture);}
        static double Value(TextBox box){return Data.Parse(box.Text.Trim());}
        static ScrollViewer Scroll(UIElement child){
            return new ScrollViewer{Content=child,VerticalScrollBarVisibility=ScrollBarVisibility.Auto,HorizontalScrollBarVisibility=ScrollBarVisibility.Disabled};
        }
        static void Header(Panel panel,string title){
            var h=T(title,14,"#006B64",true);h.Margin=new Thickness(0,10,0,6);panel.Children.Add(h);
        }
        void Field(Panel parent,string label,TextBox input,double initial){
            var cell=new StackPanel{Margin=new Thickness(0,0,8,6)};
            cell.Children.Add(T(label,12,"#47627A",true));
            input.Margin=new Thickness(0,3,0,0);input.Text=Data.F(initial);
            input.TextChanged+=(s,e)=>Clear();cell.Children.Add(input);parent.Children.Add(cell);
        }
        Panel Row(){
            var line=new UniformGrid{Rows=1};form.Children.Add(line);return line;
        }
        void SetupRow(string a,TextBox field,double v,string b,TextBox other,double w){
            var row=new UniformGrid{Rows=1};setup.Children.Add(row);
            Field(row,a,field,v);Field(row,b,other,w);
        }
        internal SpindleInspector(Studio studio,Window owner,Json q,Json d){
            imbalance=q.Number("unbalance_gmm");host=studio;diameter=d.Number("diameter_mm");span=d.Number("span_mm");
            between=d.Text("layout")=="between";overhang=between?0:q.Number("overhang_mm");
            modulus=q.Obj("material").Number("modulus_mpa");
            var ratio=overhang/span;
            var share=between?0.5:ratio*ratio+(1+ratio)*(1+ratio);
            var k=q.Text("support_n_mm")==""?1e9:share*q.Number("support_n_mm");
            var root=new DockPanel();
            Window=host.Dialog("Axiom Studio    /    Whirl modes",Math.Min(1040,SystemParameters.WorkArea.Width-36),
                Math.Min(808,SystemParameters.WorkArea.Height-44),
                new Border{Background=B("#FFFFFF"),Padding=new Thickness(22,14,22,16),Child=root});
            Window.Owner=owner;Window.MinWidth=780;Window.MinHeight=480;
            var top=new StackPanel{Margin=new Thickness(0,0,0,12)};
            DockPanel.SetDock(top,Dock.Top);root.Children.Add(top);
            top.Children.Add(T("Whirl modes",23,"#153A53",true));
            top.Children.Add(T((between?"Between bearings":"Overhung by "+F(overhang)+" mm")+"     /     Ø "+F(diameter)+" mm shaft     /     "+F(span)+" mm span     /     Ø 100 × 18 mm steel disk",14,"#47627A"));
            var bottom=new DockPanel{Margin=new Thickness(0,12,0,0)};DockPanel.SetDock(bottom,Dock.Bottom);root.Children.Add(bottom);
            var run=Btn("Calculate",Analyze);Accent(run);run.IsDefault=true;
            save=Btn("Save report",Save);Frame(save);save.Margin=new Thickness(8,0,16,0);
            var close=Btn("Close",()=>Window.Close());Frame(close);close.IsCancel=true;
            bottom.Children.Add(run);bottom.Children.Add(save);DockPanel.SetDock(close,Dock.Right);bottom.Children.Add(close);
            var response=Btn("Forced response",()=>{
                try{InspectResponse().Window.ShowDialog();}
                catch(Exception e){MessageBox.Show(Window,e.Message,"Check spindle inputs");}
            });
            Frame(response);response.Margin=new Thickness(0,0,14,0);bottom.Children.Add(response);
            var operating=Btn("Oil film",()=>{
                try{InspectOperating().Window.ShowDialog();}
                catch(Exception e){MessageBox.Show(Window,e.Message,"Oil film");}
            });
            Frame(operating);operating.Margin=new Thickness(0,0,14,0);bottom.Children.Add(operating);
            var transient=Btn("Run-up",()=>{
                try{InspectRunup().Window.ShowDialog();}
                catch(Exception e){MessageBox.Show(Window,e.Message,"Rotor transient");}
            });
            Frame(transient);transient.Margin=new Thickness(0,0,12,0);bottom.Children.Add(transient);
            bottom.Children.Add(T("Estimates only.",12,"#8A421D",true));
            var left=Scroll(form);left.Width=337;left.Margin=new Thickness(0,0,14,0);root.Children.Add(left);
            root.Children.Add(new Border{Background=B("#F0F5F7"),CornerRadius=new CornerRadius(10),Padding=new Thickness(17,8,16,12),Child=Scroll(result)});
            Header(form,"Support stiffness   /   N/mm");
            var row=Row();Field(row,"Left pedestal",LeftK,k);Field(row,"Right pedestal",RightK,k);
            form.Children.Add(T(q.Text("support_n_mm")==""?"Rigid supports start at 10⁹ N/mm per seat.":"Equal initial rates reproduce the design’s support compliance at the disk.",12,"#536A80"));
            row=Row();Field(row,"Left housing kg",LeftMass,0);Field(row,"Right housing kg",RightMass,0);
            Header(form,"Bearing contact");
            Contact.ItemsSource=new[]{"Linear supports","Sleeve · 14 mm wide","9 balls · half pitch","9 balls · ball on load axis","Installed · flexible outer race"};
            Contact.SelectedIndex=0;form.Children.Add(Contact);
            row=Row();Field(row,"Left tilt N·m/rad",leftTilt,0);Field(row,"Right tilt N·m/rad",rightTilt,0);
            row=Row();Field(row,"Drive end N/mm",drive,0);Field(row,"Radial gap mm",Gap,0.05);
            row=Row();Field(row,"Liner N/mm³",foundation,500);Field(row,"Ball N/mm¹·⁵",coefficient,650000);
            form.Children.Add(T("Contact adds compliance in series and frees both tilts and the drive end. Replace illustrative rates with measured values.",12,"#536A80"));
            form.Children.Add(setup);
            Header(setup,"Installation   /   9 balls, half pitch");
            SetupRow("Radial fit µm",Fit,3,"Inner − outer K",Heat,10);
            SetupRow("Pitch Ø mm",pitch,29,"Race mean Ø mm",race,39);
            SetupRow("Race wall mm",wall,3,"Race width mm",width,13);
            SetupRow("Backing N/mm³",backing,200,"Film total µm",film,0.35);
            SetupRow("Film area mm²",area,0.4,"Bulk modulus MPa",bulk,1800);
            setup.Children.Add(T("Steel race · 210 GPa · 12 ppm/K. Enter radial fit closure and the total film for this condition. Zero film selects dry contact.",12,"#536A80"));
            Header(form,"Shaft and disk inertia");
            Inertia.ItemsSource=new[]{"Spinning · full gyroscopic terms","Rotary inertia only","Translation only"};
            Inertia.SelectedIndex=0;form.Children.Add(Inertia);
            row=Row();Field(row,"Downward load N",load,q.Items("duty").Cast<Json>().First().Number("radial_n"));
            Field(row,"Chart end rpm",limit,Math.Max(18000,2*q.Items("duty").Cast<Json>().Max(v=>v.Number("rpm"))));
            form.Children.Add(T("Starts with the first duty load. Gravity is added separately. The drive spring acts at the left shaft end.",12,"#536A80"));
            Contact.SelectionChanged+=(s,e)=>{SetContact();Clear();};
            Inertia.SelectionChanged+=(s,e)=>Clear();SetContact();Analyze();
        }
        void SetContact(){
            int c=Contact.SelectedIndex;
            leftTilt.IsEnabled=rightTilt.IsEnabled=drive.IsEnabled=c==0;
            Gap.IsEnabled=c!=0;foundation.IsEnabled=c==1;coefficient.IsEnabled=c>=2;
            setup.Visibility=c==4?Visibility.Visible:Visibility.Collapsed;
            Gap.Text=c==4?"0.0075":c>=2?"0.002":"0.05";
            if(c==4){
                coefficient.Text="340000";
                if(LeftMass.Text=="0"&&RightMass.Text=="0")LeftMass.Text=RightMass.Text="0.34";
            }else if(coefficient.Text=="340000")coefficient.Text="650000";
        }
        void Clear(){
            Report=null;save.IsEnabled=false;result.Children.Clear();
            result.Children.Add(T("Inputs changed. Choose Calculate to refresh the modes.",14));
        }
        Json Request(){
            int c=Contact.SelectedIndex;
            Json patch=null;
            if(c==1)patch=new Json{{"kind","sleeve"},{"gap_mm",Value(Gap)},{"width_mm",14},{"foundation_n_mm3",Value(foundation)}};
            if(c>=2)patch=new Json{{"kind","balls"},{"gap_mm",Value(Gap)},{"count",9},{"half_pitch",c==2},{"coefficient",Value(coefficient)}};
            if(c==4){
                patch["kind"]="installed";patch["half_pitch"]=true;
                patch["pitch_mm"]=Value(pitch);patch["interference_um"]=Value(Fit);
                patch["inner_minus_outer_k"]=Value(Heat);patch["expansion_per_k"]=0.000012;
                patch["race"]=new Json{{"mean_diameter_mm",Value(race)},{"width_mm",Value(width)},
                    {"thickness_mm",Value(wall)},{"modulus_mpa",210000},{"harmonics",12},{"backing_n_mm3",Value(backing)}};
                if(Value(film)!=0)patch["film"]=new Json{{"thickness_um",Value(film)},{"area_mm2",Value(area)},{"bulk_mpa",Value(bulk)}};
            }
            var stations=new[]{0,1}.Select(i=>new Json{
                {"at_mm",12+i*span},{"stiffness_n_mm",Value(i==0?LeftK:RightK)},
                {"tilt_nm_rad",c==0?Value(i==0?leftTilt:rightTilt):0},{"contact",patch}
            }).ToArray();
            for(int i=0;i<2;i++){
                double mass=Value(i==0?LeftMass:RightMass);
                if(mass!=0)stations[i]["housing_kg"]=mass;
            }
            var disk=new Json{{"at_mm",12+(between?span/2:span+overhang)},{"outer_mm",100},{"thickness_mm",18},
                {"mass_kg",Math.PI*0.25*(10000-diameter*diameter)*18*7.85e-6},{"radial_n",Value(load)}};
            var end=Value(limit);
            return new Json{{"length_mm",span+overhang+24},{"diameter_mm",diameter},{"modulus_mpa",modulus},
                {"density_kg_m3",7850},{"bearings",stations},{"disks",new[]{disk}},{"drive_n_mm",c==0?Value(drive):0},
                {"speeds_rpm",Enumerable.Range(0,21).Select(i=>i*end/20).ToArray()},{"ceiling_rpm",1000000},
                {"elements",32},{"inertia",new[]{"spinning","rotary","point"}[Inertia.SelectedIndex]}};
        }
        internal void Analyze(){
            Clear();result.Children.Clear();
            try{
                host.engine.Begin();string file=host.engine.Input(Data.Stringify(Request()),".json");
                try{Report=host.engine.Run("spindle",file);}finally{File.Delete(file);}
                ShowResults();save.IsEnabled=true;
            }catch(Exception e){
                Report=null;result.Children.Clear();result.Children.Add(T(e.Message,14,"#983619",true));
            }
        }
        const string Green="#00796F",Blue="#3855A3",Gray="#5B7485";
        void Metric(string label,string value,string color="#173F5B"){
            var row=new DockPanel{Margin=new Thickness(0,2,6,2)};
            var v=T(value,14,color,true);DockPanel.SetDock(v,Dock.Right);row.Children.Add(v);
            row.Children.Add(T(label,13,"#425D71"));result.Children.Add(row);
        }
        static string Rpm(object x){
            return x==null?"off scale":F(Math.Round(Convert.ToDouble(x)));
        }
        void ShowResults(){
            var p=Report.Obj("prediction");var s=p.Obj("critical");
            bool paired=s.Text("kind")=="coupled";
            string first=paired?"Lower":"Backward",second=paired?"Upper":"Forward";
            Header(result,"Synchronous crossings   /   rpm");
            if(paired){
                Metric("Lowest two crossings",String.Join("    /    ",s.Items("ordered_rpm").Select(Rpm)));
                result.Children.Add(T("Unequal contact stiffness couples both planes. Curves are ordered by frequency.",12,Gray));
            }else{
                Metric("Backward   ·   first / second",String.Join("    /    ",s.Items("backward_rpm").Select(Rpm)),Blue);
                Metric("Forward   ·   first / second",String.Join("    /    ",s.Items("forward_rpm").Select(Rpm)),Green);
            }
            Header(result,"Campbell diagram   /   whirl rpm vs. shaft rpm");
            var legend=new UniformGrid{Rows=1,Margin=new Thickness(0,0,0,5)};
            legend.Children.Add(T("━  "+first+(paired?"":" 1"),13,Blue,true));
            legend.Children.Add(T("━  "+second+(paired?"":" 1"),13,Green,true));
            legend.Children.Add(T("┄  1× shaft",13,Gray,true));result.Children.Add(legend);
            Chart(p.Items("campbell").Cast<Json>().ToArray(),paired);
            var disk=(Json)p.Items("disks")[0];
            Header(result,"Static deflection and inertia");
            Metric("Disk travel / slope",F(disk.Number("sag_mm"))+" mm   /   "+F(disk.Number("slope_rad")*1000)+" mrad");
            Metric("Polar / diametral inertia",F(disk.Number("polar_kg_m2")*1e6)+" / "+F(disk.Number("diametral_kg_m2")*1e6)+" kg·mm²");
            if(p.Number("drive_reaction_n")!=0)Metric("Drive reaction",F(p.Number("drive_reaction_n"))+" N");
            Header(result,"Supports   /   signed reaction and stiffness");
            int index=0;
            foreach(Json b in p.Items("bearings")){
                Metric((index++==0?"Left":"Right")+"    ·    "+F(b.Number("reaction_n"))+" N",
                    F(Math.Round(b.Number("radial_n_mm")))+" / "+F(Math.Round(b.Number("transverse_n_mm")))+" N/mm");
                var h=b.Obj("housing");
                if(h!=null){
                    var poles=h.Text("radial_pole_hz")==""?"":"    ·    series poles "+F(Math.Round(h.Number("radial_pole_hz")))+" / "+F(Math.Round(h.Number("transverse_pole_hz")))+" Hz";
                    result.Children.Add(T("Bare support "+F(Math.Round(h.Number("bare_hz")))+" Hz"+poles,12,Gray));
                }
                var a=b.Obj("contact");if(a==null)continue;
                string detail=a.Text("peak_mpa")==""?a.Text("loaded_balls")+" balls loaded    ·    "+F(a.Number("peak_ball_n"))+" N peak":
                    F(a.Number("arc_deg"))+"° arc    ·    "+F(a.Number("peak_mpa"))+" MPa peak";
                result.Children.Add(T(F(a.Number("offset_mm")*1000)+" µm offset    ·    "+detail,12,Green));
                var fit=a.Obj("installed");
                if(fit!=null){
                    var oil=fit.Text("min_film_um")==""?"dry":"min. film "+F(fit.Number("min_film_um"))+" µm";
                    result.Children.Add(T("Gap "+F(fit.Number("working_gap_um"))+" µm    ·    preload "+F(fit.Number("preload_per_ball_n"))+" N per ball    ·    "+oil,12,Gray));
                    result.Children.Add(T("Peak race travel at balls "+F(fit.Number("max_race_motion_um"))+" µm",12,Gray));
                }
            }
            result.Children.Add(T("Static tangent rates are radial / transverse. Crossings are solved separately from the 21 plotted speeds.",12,Gray));
        }
        static void Label(Canvas c,string label,double x,double y){
            var t=T(label,11,Gray);Canvas.SetLeft(t,x);Canvas.SetTop(t,y);c.Children.Add(t);
        }
        static void Segment(Canvas c,double x1,double y1,double x2,double y2,string color,double width,bool dashed=false){
            var line=new System.Windows.Shapes.Line{X1=x1,Y1=y1,X2=x2,Y2=y2,Stroke=B(color),StrokeThickness=width};
            if(dashed)line.StrokeDashArray=new DoubleCollection{5,4};
            c.Children.Add(line);
        }
        void Chart(Json[] samples,bool paired){
            var c=new Canvas{Width=544,Height=226};
            var end=samples.Last().Number("spin_rpm");
            var values=samples.Select(v=>v.Obj("whirl")).Select(mode=>paired?mode.Items("ordered_rpm"):
                new[]{mode.Items("backward_rpm")[0],mode.Items("forward_rpm")[0]}).ToArray();
            if(values.Any(a=>a.Any(x=>x==null))){
                result.Children.Add(T("Chart outside the one million rpm frequency ceiling.",13,Gray));return;
            }
            double max=Math.Ceiling(Math.Max(end,values.SelectMany(a=>a).Max(x=>Convert.ToDouble(x)))*1.04/400)*400;
            const double w=450,h=186,x0=62,y0=197;
            for(int i=0;i<=4;i++){
                double f=i/4.0,x=x0+f*w,y=y0-f*h;
                Segment(c,x0,y,x0+w,y,"#CDDBE3",1);
                Label(c,F(Math.Round(max*f)),2,y-8);
                Label(c,F(Math.Round(end*f)),x-12,y0+5);
            }
            Segment(c,x0,y0,x0+w,y0-h*end/max,Gray,1.6,true);
            for(int a=0;a<=1;a++){
                double last=x0,prev=y0;
                for(int j=0;j<samples.Length;j++){
                    double x=x0+w*samples[j].Number("spin_rpm")/end;
                    double y=y0-h*Convert.ToDouble(values[j][a])/max;
                    if(j>0)Segment(c,last,prev,x,y,a==0?Blue:Green,2.6);
                    prev=y;last=x;
                }
            }
            result.Children.Add(new Viewbox{Child=c,Stretch=Stretch.Uniform,MaxHeight=258});
        }
        void Save(){
            if(Report==null)return;
            var d=new SaveFileDialog{Title="Save whirl modes",Filter="JSON report|*.json",FileName="spindle-report.json"};
            if(d.ShowDialog(Window)!=true)return;
            try{Data.Save(d.FileName,Data.Stringify(Report),false);}
            catch(Exception e){MessageBox.Show(Window,e.Message,"Choose a new filename");}
        }
    }
}
}
