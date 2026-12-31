using System;
using System.IO;
using System.Linq;
using System.Collections.Generic;
using System.Text.RegularExpressions;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Media;
using System.Threading.Tasks;
using Json=System.Collections.Generic.Dictionary<string,object>;

namespace AxiomStudio {
partial class Studio {
    Json contacts;
    static readonly Regex NumberLine=new Regex(@"(?m)^[ \t]*param[ \t]+([A-Za-z_]\w*)[ \t]*=[ \t]*([-+]?(?:\d+(?:\.\d*)?|\.\d+)(?:[eE][-+]?\d+)?)(mm|cm|m|deg|rad)?[ \t]*(?=#|\r?$)");
    static readonly Regex SolidLine=new Regex(@"(?m)^# Studio solid (solid\d+) (Box|Cylinder|Sphere|Cone|Bevel|Torus) (\d+)\r?$");
    static readonly string[] swatches={"#2874D3","#F06D29","#138E88","#E6B23F","#24394F","#9AAFC7","#EDE9DD","#C84657"};
    static string Friendly(string name){
        var s=Regex.Replace(name.Replace("__","  /  ").Replace("_"," "),"([a-z])([A-Z])","$1 $2");
        return s.Length==0?s:Char.ToUpperInvariant(s[0])+s.Substring(1);
    }
    void Tree(){
        string query=N<TextBox>("Search").Text;
        N<TextBlock>("Hint").Visibility=query==""?Visibility.Visible:Visibility.Collapsed;
        var panel=Stack("Tree");panel.Children.Clear();
        var all=Btn("All parts",()=>{hidden.Clear();Select(null);},"layers");
        all.HorizontalContentAlignment=HorizontalAlignment.Left;all.Margin=new Thickness(0,0,0,4);
        all.ToolTip="Show all and select the complete model";
        if(selected==null)StyleButton(all,"#E1F4F0","#006D66");
        panel.Children.Add(all);
        foreach(var part in scene.Parts){
            if(part.Name.IndexOf(query,StringComparison.OrdinalIgnoreCase)<0)continue;
            bool isHidden=hidden.Contains(part.Name);
            var row=new DockPanel{Margin=new Thickness(0,1,0,1)};
            if(part.Name==selected)row.Background=B("#DEF3F0");
            var eye=Btn("",()=>{
                if(!hidden.Remove(part.Name))hidden.Add(part.Name);
                if(surface!=null){ClearSurface();Panel();}
                Highlight();Tree();DrawDimension();
                Message("Visibility applies only to this viewport. Outputs include all parts.");
            },isHidden?"hidden":"eye");
            eye.Padding=new Thickness(6,5,7,5);eye.Opacity=isHidden?.4:.68;
            eye.ToolTip=isHidden?"Show in working view":"Hide in working view";
            DockPanel.SetDock(eye,Dock.Right);row.Children.Add(eye);
            var name=new DockPanel();
            var glyph=Glyph("box",new SolidColorBrush(part.Color),16);
            glyph.Margin=new Thickness(1,0,8,0);name.Children.Add(glyph);
            var label=T(part.Name,12.5,"#34465B",part.Name==selected);
            label.TextTrimming=TextTrimming.CharacterEllipsis;label.TextWrapping=TextWrapping.NoWrap;
            name.Children.Add(label);
            var button=new Button{Content=name,Padding=new Thickness(9,6,0,6),HorizontalContentAlignment=HorizontalAlignment.Stretch,
                ToolTip=part.Name,Opacity=isHidden?.45:1};
            button.Click+=(s,e)=>Select(part.Name);
            row.Children.Add(button);panel.Children.Add(row);
            if(part.Name==selected)row.Loaded+=(s,e)=>row.BringIntoView();
        }
        SketchHistory(panel);
    }
    void Select(string name){
        if(!LeaveFields())return;
        ClearSurface();selected=name;Highlight();Tree();
        if(mode=="Render")ChangeMode("Model");else Panel();
    }
    static Border Divider(){return new Border{Height=1,Background=B("#E3E9F0"),Margin=new Thickness(0,13,0,12)};}
    static TextBlock Caption(string title) { return T(title,11,"#60768D",true); }
    void Section(string title){
        Fields.Children.Add(Divider());Fields.Children.Add(Caption(title.ToUpperInvariant()));
    }
    void Note(string text){
        var t=T(text,12,"#63758B");t.Margin=new Thickness(0,8,0,2);t.LineHeight=17;Fields.Children.Add(t);
    }
    void Value(string label,string data,string color="#223952"){
        var panel=new Grid{Margin=new Thickness(0,8,0,2)};
        panel.ColumnDefinitions.Add(new ColumnDefinition{Width=new GridLength(1,GridUnitType.Star)});
        panel.ColumnDefinitions.Add(new ColumnDefinition{Width=new GridLength(1.2,GridUnitType.Star)});
        var a=T(label,12,"#607187");var b=T(data,12,color,true);b.TextAlignment=TextAlignment.Right;
        Grid.SetColumn(b,1);panel.Children.Add(a);panel.Children.Add(b);Fields.Children.Add(panel);
    }
    static TextBox InputField(Panel into,string label,string val,string unit=""){
        var row=new Grid{Margin=new Thickness(0,8,0,0)};
        row.ColumnDefinitions.Add(new ColumnDefinition{Width=new GridLength(1,GridUnitType.Star)});
        row.ColumnDefinitions.Add(new ColumnDefinition{Width=new GridLength(1.08,GridUnitType.Star)});
        var text=T(label,12.5);text.Margin=new Thickness(0,0,5,0);row.Children.Add(text);
        var box=new TextBox{Text=val,Padding=new Thickness(8,6,unit==""?5:30,6),MinWidth=55,FontSize=13};
        Grid.SetColumn(box,1);row.Children.Add(box);
        if(unit!=""){
            var u=T(unit,11,"#667B92");u.HorizontalAlignment=HorizontalAlignment.Right;
            u.Margin=new Thickness(0,0,9,0);u.IsHitTestVisible=false;Grid.SetColumn(u,1);row.Children.Add(u);
        }
        box.GotKeyboardFocus+=(s,e)=>box.SelectAll();into.Children.Add(row);return box;
    }
    static ComboBox Options(Panel into,string label,string[] options,int index=0){
        var row=new DockPanel{Margin=new Thickness(0,8,0,0)};
        if(label!=""){var t=T(label,12.5);t.Width=88;row.Children.Add(t);}
        var c=new ComboBox{ItemsSource=options,SelectedIndex=index};
        row.Children.Add(c);into.Children.Add(row);return c;
    }
    Button ActionButton(string text,Action handler,string icon=null,bool primary=true){
        var b=Btn(text,handler,icon);
        if(primary)Accent(b);else Frame(b);b.Margin=new Thickness(0,6,0,0);
        Actions.Children.Add(b);return b;
    }
    void Panel(){
        StopPreview();draftText=null;discardButton=null;
        Head.Children.Clear();Fields.Children.Clear();Actions.Children.Clear();
        ShowGuide();
        N<ScrollViewer>("Scroller").ScrollToTop();
        Head.Children.Add(T(mode=="Model"?"Properties":mode=="Inspect"?"Inspection":mode=="Simulate"?"Simulation":"Render image",17,"#203248",true));
        if(scene.Parts.Count==0){Note("Choose a shape in the toolbar or open a model to start.");return;}
        if(mode=="Model")Properties();
        else if(mode=="Inspect")Inspect();
        else if(mode=="Simulate")Dynamics();
        else RenderPanel();
    }
    void Dimensions(){
        var p=Active;
        var dim=p==null?new System.Windows.Media.Media3D.Vector3D(scene.Box.SizeX,scene.Box.SizeY,scene.Box.SizeZ):
            new System.Windows.Media.Media3D.Vector3D(p.Upper.X-p.Lower.X,p.Upper.Y-p.Lower.Y,p.Upper.Z-p.Lower.Z);
        var name=T(p==null?title:p.Name,14,"#087D76",true);name.Margin=new Thickness(0,11,0,2);Fields.Children.Add(name);
        var units=T(String.Format("{0:0.##} × {1:0.##} × {2:0.##} mm",dim.X*1000,dim.Y*1000,dim.Z*1000),12,"#5B7086");
        units.ToolTip="World bounds   X × Y × Z   /   Rest pose";Fields.Children.Add(units);
    }
    void Properties(){
        Dimensions();SurfacePanel();
        if(sketch!=null){SketchProperties();return;}
        if(CanPick()){FaceActions();return;}
        var parameters=NumberLine.Matches(source).Cast<Match>().ToList();
        var ids=SolidLine.Matches(source).Cast<Match>().Select(m=>m.Groups[1].Value+"_").ToArray();
        var inputs=new Dictionary<string,TextBox>();
        var shown=parameters.Where(m=>!Editable(selected)||!ids.Any(id=>m.Groups[1].Value.StartsWith(id))||
            m.Groups[1].Value.StartsWith(selected+"_")).ToList();
        if(shown.Count>0){
            Section(Editable(selected)?"Dimensions and placement":"Parameters");
            if(Editable(selected))Note("Drag the X, Y or Z handle to move the solid. Hold Shift to snap to 5 mm.");
            else Note("Drag a label or use ↑ ↓ in a field to preview a change.");
            foreach(var m in shown){
                string key=m.Groups[1].Value;
                var t=InputField(Fields,Friendly(selected!=null&&key.StartsWith(selected+"_")?key.Substring(selected.Length+1):key),
                    m.Groups[2].Value,m.Groups[3].Value);
                t.Tag=key;t.ToolTip=key+"   ·   Enter to rebuild";
                System.Windows.Automation.AutomationProperties.SetAutomationId(t,"Parameter_"+key);
                EnableSteps(t,m.Groups[3].Value);
                t.TextChanged+=(s,e)=>Pending();
                inputs.Add(key,t);
            }
        }else Note("Select a generated solid to edit it, or open Source to edit expressions.");
        string color=null;
        if(Active!=null&&Regex.IsMatch(source,@"(?m)^finish\("+Active.Slot+@",[^\r\n]+\)")){
            Section("Finish   /   Slot "+Active.Slot);
            var palette=new StackPanel{Orientation=Orientation.Horizontal,Margin=new Thickness(0,8,0,0)};
            foreach(var hex in swatches){
                var b=Btn("",()=>{
                    color=hex;Pending();
                    foreach(Button c in palette.Children)c.BorderBrush=B(c.Tag.ToString()==hex?"#081F33":"#CED6E1");
                });
                b.Padding=new Thickness(0);b.Tag=hex;b.ToolTip=hex;b.Width=25;b.Height=25;
                b.BorderThickness=new Thickness(2);b.BorderBrush=B("#CED6E1");b.Background=B(hex);b.Margin=new Thickness(0,0,5,0);
                palette.Children.Add(b);
            }
            Fields.Children.Add(palette);
            Note("Edits affect every part sharing this material.");
        }
        if(inputs.Count>0||Active!=null){
            draftText=()=>{
                string body=WithFields(source,inputs);
                return color==null?body:Recolor(body,Active.Slot,C(color));
            };
            var apply=ActionButton("Apply changes",async()=>{
                try{
                    var text=draftText();
                    if(text!=source)await Change(text,plan,"Updated",selected);
                    else {RevertDraft();Message("No changes. Edit a value first.");}
                }catch(Exception ex){Error(ex.Message);}
            },"check");
            System.Windows.Automation.AutomationProperties.SetAutomationId(apply,"ApplyProperties");
            discardButton=ActionButton("Discard changes    Esc",RevertDraft,"undo",false);
            discardButton.Visibility=Visibility.Collapsed;
            foreach(var t in inputs.Values)t.KeyDown+=(s,e)=>{if(e.Key==Key.Enter){e.Handled=true;apply.RaiseEvent(new RoutedEventArgs(Button.ClickEvent));}};
        }
        if(Active!=null&&ids.Contains(selected+"_")){
            var block=SolidBlock(source,selected);
            if(block!=null){
                var line=new StackPanel{Orientation=Orientation.Horizontal,Margin=new Thickness(0,11,0,0)};
                var copy=Btn("Duplicate",()=>EditSelected(false),"plus");Frame(copy);line.Children.Add(copy);
                var drop=Btn("Delete",()=>EditSelected(true));
                StyleButton(drop,"White","#B93E38","#EEDAD6");drop.Margin=new Thickness(8,0,0,0);line.Children.Add(drop);Fields.Children.Add(line);
            }
        }else if(Active==null){
            Section("Geometry");
            Value("Solids",scene.Parts.Count.ToString());
            Value("Triangles",scene.Triangles.ToString("N0"));
            Value("Closed meshes",scene.Parts.Count(p=>p.Stats.Text("watertight")=="True")+" / "+scene.Parts.Count);
            if(plan!=null)ActionButton("Open simulation",()=>ChangeMode("Simulate"),"play",false);
        }
        if(Active!=null)ActionButton("Inspect part",()=>ChangeMode("Inspect"),"inspect",false);
    }
    static string WithFields(string text,Dictionary<string,TextBox> fields){
        return NumberLine.Replace(text,m=>{
            TextBox t;if(!fields.TryGetValue(m.Groups[1].Value,out t))return m.Value;
            var val=t.Text.Trim();var old=m.Groups[2];
            if(old.Value==val)return m.Value;
            if(!Regex.IsMatch(val,@"^[-+]?(?:\d+(?:\.\d*)?|\.\d+)(?:[eE][-+]?\d+)?$"))
                throw new ArgumentException("Enter a number for "+m.Groups[1].Value+". Keep the displayed unit.");
            Data.Parse(val);
            return m.Value.Remove(old.Index-m.Index,old.Length).Insert(old.Index-m.Index,val);
        });
    }
    static string RGB(Color c){return String.Join(",",new[]{Data.F(c.ScR),Data.F(c.ScG),Data.F(c.ScB)});}
    static string Recolor(string text,string slot,Color c){
        return Regex.Replace(text,@"(?m)^(finish\("+slot+@",)[^,()\n]+,[^,()\n]+,[^,()\n]+,",m=>m.Groups[1].Value+RGB(c)+",");
    }
    static Match SolidBlock(string text,string name){
        var m=Regex.Match(text,@"(?m)^# Studio solid "+name+@" \w+ \d+\r?\n(?:param "+name+@"_\w+ = [^\n]+\n)+finish\([^\n]+\r?\n"+name+@" = [^\n]+\r?\n# End "+name+@"\r?(?:\n|$)");
        return m.Success?m:null;
    }
    int Available(){
        int n=1;
        while(Regex.IsMatch(source,@"\bsolid"+n+@"(?:\b|_)")||Regex.IsMatch(source,@"\b(?:finish|material)\s*\(\s*"+(100+n)+@"\s*[,)]"))n++;
        return n;
    }
    static string Shape(string kind,int id,double size,double x){
        var key="solid"+id;var slot=100+id;
        var lines=new List<string>{"# Studio solid "+key+" "+kind+" "+slot};
        Func<string,double,string,string> param=(name,value,unit)=>{
            var label=key+"_"+name;
            lines.Add("param "+label+" = "+Data.F(value)+unit);return label;
        };
        string op;
        if(kind=="Box"||kind=="Bevel"){
            string dims=param("width",size,"mm")+","+param("height",size*.75,"mm")+","+param("depth",size,"mm");
            op=kind=="Box"?"box("+dims+")":"beveled_box("+dims+","+param("edge",size*.08,"mm")+")";
        }else{
            string r=param("radius",size*.5,"mm");
            op=kind=="Sphere"?"sphere("+r+",64,32)":kind=="Torus"?"torus("+r+","+param("tube",size*.14,"mm")+",64,24)":
                kind.ToLowerInvariant()+"("+r+","+param("height",size,"mm")+",64)";
        }
        var move=String.Join(",",new[]{"x","y","z"}.Select(a=>param(a,a=="x"?x:0,"mm")));
        var rotation=String.Join(",",new[]{"rotateX","rotateY","rotateZ"}.Select(a=>param(a,0,"deg")));
        lines.Add("finish("+slot+","+RGB(C(swatches[(id-1)%swatches.Length]))+",0.32,0.25)");
        lines.Add(key+" = "+op+" | rotate("+rotation+") | translate("+move+") | material("+slot+")");
        lines.Add("# End "+key);
        return String.Join("\n",lines)+"\n";
    }
    static void CheckOutputs(string s){
        if(Regex.IsMatch(s,@"(?m)^[ \t]*emit\s*\("))throw new ArgumentException("This source lists its outputs explicitly. Edit its emit(...) list in Source before using this tool.");
    }
    async Task AddShape(string kind){
        if(sketch!=null){Error("Use Add top cut to edit this sketch or New for a separate solids project.");return;}
        if(!LeaveFields())return;
        try{
            CheckOutputs(source);int n=Available();
            double size=scene.Parts.Count==0?60:Math.Max(.01,Math.Round(radius*600,3));
            double x=scene.Parts.Count==0?0:Math.Round((scene.Box.X+scene.Box.SizeX)*1000+size*.7,4);
            var text=source+(source.Length>0?"\n":"")+Shape(kind,n,size,x);
            if(await Change(text,plan,kind+" created","solid"+n,true))ChangeMode("Model");
        }catch(Exception ex){Error(ex.Message);}
    }
    async void EditSelected(bool remove){
        if(busy||Active==null||!Editable(selected))return;
        var block=SolidBlock(source,selected);
        if(block==null)return;
        if(!remove)await CopySolid(block);
        else if(LeaveFields())await Change(source.Remove(block.Index,block.Length),plan,"Part removed");
    }
    async Task CopySolid(Match block){
        if(!LeaveFields())return;
        int id=Available();var name="solid"+id;
        var line=SolidLine.Match(block.Value);
        var slot=line.Groups[3].Value;
        string text=Regex.Replace(block.Value,@"\b"+selected+@"(?=_|\b)",name);
        text=text.Replace(" "+slot+"\n"," "+(100+id)+"\n").Replace(" "+slot+"\r\n"," "+(100+id)+"\r\n").
            Replace("finish("+slot+",","finish("+(100+id)+",").Replace("material("+slot+")","material("+(100+id)+")");
        text=NumberLine.Replace(text,m=>m.Groups[1].Value!=name+"_x"?m.Value:
            "param "+name+"_x = "+Data.F(Data.Parse(m.Groups[2].Value)+(Active.Upper.X-Active.Lower.X)*1100)+"mm");
        await Change(source+"\n"+text,plan,"Part duplicated",name);
    }
    void Combine(){
        if(!LeaveFields())return;
        try{CheckOutputs(source);}catch(Exception e){Error(e.Message);return;}
        Stop();
        var layout=new StackPanel{Margin=new Thickness(22)};
        layout.Children.Add(T("Combine two solids",18,"#182E47",true));
        var names=scene.Parts.Select(x=>x.Name).ToArray();
        int a=Math.Max(0,Array.IndexOf(names,selected));
        var first=Options(layout,"Base part",names,a);
        var op=Options(layout,"Operation",new[]{"Subtract","Union","Intersect"});
        var second=Options(layout,"Tool part",names,a==0?1:0);
        layout.Children.Add(T("Move parts into contact first. Source keeps the inputs. Undo restores the previous scene.",12,"#577089"));
        var d=Dialog("Combine",440,330,layout);
        var b=Btn("Combine",()=>{if(first.SelectedIndex==second.SelectedIndex)MessageBox.Show(d,"Choose two different parts.");else d.DialogResult=true;},"combine");
        Accent(b);b.Margin=new Thickness(0,15,0,0);layout.Children.Add(b);
        if(d.ShowDialog()==true)ApplyCombine(names[first.SelectedIndex],names[second.SelectedIndex],op.SelectedIndex);
    }
    async void ApplyCombine(string a,string b,int op){
        int i=1;while(source.Contains("result"+i))i++;var name="result"+i;
        string fn=new[]{"difference","union","intersection"}[op];
        if(await Change(source+"\n"+name+" = "+fn+"("+a+","+b+")\n",plan,"Combined",name))ChangeMode("Model");
    }

    void Inspect(){
        Dimensions();
        var parts=Active==null?scene.Parts:new List<Part>{Active};
        Section("Rest geometry");
        Value("Triangles",parts.Sum(p=>p.Stats.Number("triangles")).ToString("N0"));
        Value("Vertices",parts.Sum(p=>p.Stats.Number("vertices")).ToString("N0"));
        Value("Area",String.Format("{0:N1} cm²",parts.Sum(p=>p.Stats.Number("area"))*1e4));
        Value("Net volume",String.Format("{0:N2} cm³",parts.Sum(p=>p.Stats.Number("signed_volume"))*1e6));
        if(Active==null&&parts.Count>1)Note("Part totals include overlaps.");
        Value("Watertight",parts.All(p=>p.Stats.Text("watertight")=="True")?"Yes":"No");
        Value("Open edges",parts.Sum(p=>p.Stats.Number("boundary_edges")).ToString());
        if(Active!=null){
            Value("Shell count",Active.Stats.Text("shell_count"));
            Value("Genus",Active.Stats.Text("genus","—"));
            Value("Material slots",String.Join(", ",Active.Stats.Obj("material_triangles").Keys));
        }
        Section("Assembly checks");
        if(contacts==null){
            Note("Check all pairs for contact and inspect translation and rotation residuals.");
        }else{
            var solver=contacts.Obj("solver");var angles=contacts.Obj("rotation");var result=contacts.Obj("contacts");
            if(solver!=null)Value("Position",solver.Number("max_hard_error_m").ToString("0.##E+0")+" m");
            if(angles!=null)Value("Rotation",angles.Number("max_error_rad").ToString("0.##E+0")+" rad");
            if(result!=null){
                var rows=result.Items("pairs").Cast<Json>().ToList();
                Value("Pairs checked",rows.Count.ToString());
                bool complete=result.Text("complete")=="True";
                Value("Coverage",complete?"Complete":"Partial",complete?"#087F75":"#AC501F");
                if(!complete)Note(result.Text("reason","Some pairs remain unresolved."));
                var distances=rows.Where(r=>r.Obj("query")!=null&&r.Obj("query").ContainsKey("solid_distance_m")&&
                    (Active==null||r.Text("a")==selected||r.Text("b")==selected)).OrderBy(r=>r.Obj("query").Number("solid_distance_m")).ToList();
                if(distances.Count>0){
                    Section("Nearest pairs  /  "+Math.Min(12,distances.Count)+" of "+distances.Count);
                    foreach(var r in distances.Take(12)){
                        double gap=r.Obj("query").Number("solid_distance_m")*1000;
                        Value(r.Text("a")+"  ·  "+r.Text("b"),gap==0?"Contact":gap.ToString("G5")+" mm");
                    }
                }
            }else Note("No contact query was returned.");
        }
        Note("Inspection uses the solved rest pose. It does not test wall thickness or certify manufacturing fitness.");
        ActionButton("Check contacts",async()=>await Check(),"inspect");
        if(contacts!=null)ActionButton("Save report",()=>SaveText(Data.Stringify(contacts),"inspection.json"),"save",false);
    }
    async Task<bool> Check(){
        return await Job("Checking contacts…",()=>engine.Run("solve",engine.Input(source,".ax"),"--contacts"),r=>{
            contacts=r;Panel();Message("Assembly check finished. See coverage for tested pairs.");
        });
    }
}
}
