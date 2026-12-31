using System;
using System.IO;
using System.Linq;
using System.Collections.Generic;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Media;
using System.Windows.Markup;
using System.Windows.Threading;
using System.Threading.Tasks;
using System.Globalization;
using System.Reflection;
using Microsoft.Win32;
using Json=System.Collections.Generic.Dictionary<string,object>;

namespace AxiomStudio {
partial class Studio {
    readonly Window window;
    readonly Engine engine=new Engine();
    Scene scene=new Scene();
    string source="",filePath,original="",title="Untitled",mode="Model",plan;
    string diskSource;
    List<string> undo=new List<string>(),redo=new List<string>();
    bool busy,testing=false,draft;
    void Pending(){
        draft=true;
        QueuePreview();
    }
    bool LeaveFields(){
        if(!draft)return true;
        if(!testing&&MessageBox.Show(window,"Discard the unapplied property edits? To keep them, cancel and choose Apply changes.",
            "Axiom Studio",MessageBoxButton.OKCancel,MessageBoxImage.Question)!=MessageBoxResult.OK)return false;
        RevertDraft();return true;
    }
    string lastError;
    Button back,next,addMenu,combine,saveButton,exportButton,libraryButton;
    readonly Dictionary<string,Button> modes=new Dictionary<string,Button>();
    public static Color C(string s){return (Color)ColorConverter.ConvertFromString(s);}
    public static SolidColorBrush B(string s){return new SolidColorBrush(C(s));}
    T N<T>(string id) where T:class{return (T)window.FindName(id);}
    StackPanel Stack(string id){return N<StackPanel>(id);}
    StackPanel Fields {get{return Stack("Fields");}}
    StackPanel Actions {get{return Stack("Actions");}}
    StackPanel Head {get{return Stack("PanelHead");}}
    static readonly Dictionary<string,string> icons=new Dictionary<string,string>{
        {"new","M4,2H13L20,9V22H4Z M13,2V9H20 M12,12V19 M8.5,15.5H15.5"},
        {"open","M2,18V5H9L12,8H20V11 M2,20L5,11H23L20,20Z"},
        {"save","M3,3H17L21,7V21H3Z M7,3V10H16V3 M7,21V14H17V21"},
        {"undo","M9,5L2,11L9,17 M2,11H13Q22,11 22,20"},
        {"redo","M15,5L22,11L15,17 M22,11H11Q2,11 2,20"},
        {"box","M12,2L22,7.5V17L12,22L2,17V7.5Z M2,7.5L12,13L22,7.5 M12,13V22"},
        {"cylinder","M4,6A8,4 0 1 0 20,6A8,4 0 1 0 4,6 M4,6V18A8,4 0 0 0 20,18V6"},
        {"sphere","M2,12A10,10 0 1 0 22,12A10,10 0 1 0 2,12 M12,2C5,6 5,18 12,22 M2,12Q12,19 22,12"},
        {"plus","M12,3V21 M3,12H21"},
        {"travel","M2,4V20 M22,4V20 M5,12H19 M9,8L5,12L9,16 M15,8L19,12L15,16"},
        {"combine","M3,3H15V15H3Z M9,15V21H21V9H15"},
        {"source","M7,6L1,12L7,18 M17,6L23,12L17,18 M14,3L10,21"},
        {"inspect","M2,10A8.5,8.5 0 1 0 19,10A8.5,8.5 0 1 0 2,10 M17,16L23,22 M7,10H14 M10.5,6.5V13.5"},
        {"play","M6,3L21,12L6,21Z"},
        {"pause","M7,4V20 M17,4V20"},
        {"rewind","M4,4V20 M20,4L7,12L20,20Z"},
        {"render","M12,1V5 M12,19V23 M1,12H5 M19,12H23 M4,4L6.5,6.5 M17.5,17.5L20,20 M4,20L6.5,17.5 M17.5,6.5L20,4 M7,12A5,5 0 1 0 17,12A5,5 0 1 0 7,12"},
        {"export","M12,16V2 M6,8L12,2L18,8 M3,14V21H21V14"},
        {"camera","M2,7H8L10,4H15L17,7H22V20H2Z M8,13A4,4 0 1 0 16,13A4,4 0 1 0 8,13"},
        {"fit","M3,9V3H9 M15,3H21V9 M21,15V21H15 M9,21H3V15 M8,12A4,4 0 1 0 16,12A4,4 0 1 0 8,12"},
        {"home","M2,12L12,2L22,12 M5,9V21H19V9"},
        {"grid","M3,3H21V21H3Z M9,3V21 M15,3V21 M3,9H21 M3,15H21"},
        {"expand","M3,10V3H10 M14,21H21V14 M3,3L10,10 M14,14L21,21"},
        {"eye","M1,12Q12,-2 23,12Q12,26 1,12Z M9,12A3,3 0 1 0 15,12A3,3 0 1 0 9,12"},
        {"hidden","M2,2L22,22 M3,9L1,12Q6,19 13,19 M9,6Q17,4 23,12L20,15"},
        {"check","M3,13L9,19L21,5"},
        {"layers","M1,7L12,2L23,7L12,12Z M1,12L12,17L23,12 M1,17L12,22L23,17"},
        {"folder","M3,3H10V10H3Z M14,3H21V10H14Z M3,14H10V21H3Z M14,14H21V21H14Z"},
        {"help","M2,12A10,10 0 1 0 22,12A10,10 0 1 0 2,12 M9,9C9,4 16,5 15,10Q15,11 12,13V14 M12,17V18"}
    };
    static FrameworkElement Glyph(string name,Brush color,double size=17) {
        var canvas=new Canvas{Width=24,Height=24};
        canvas.Children.Add(new System.Windows.Shapes.Path{Data=Geometry.Parse(icons[name]),Stroke=color,
            StrokeThickness=name=="pause"?4:1.8,StrokeLineJoin=PenLineJoin.Round,
            StrokeStartLineCap=PenLineCap.Round,StrokeEndLineCap=PenLineCap.Round});
        return new Viewbox{Width=size,Height=size,Child=canvas,VerticalAlignment=VerticalAlignment.Center};
    }
    static TextBlock T(string text,double size=13,string color="#283B52",bool bold=false) {
        return new TextBlock{Text=text,Foreground=B(color),FontSize=size,FontWeight=bold?FontWeights.SemiBold:FontWeights.Normal,
            VerticalAlignment=VerticalAlignment.Center,TextWrapping=TextWrapping.Wrap};
    }
    static void StyleButton(Button b,string bg,string fg,string border="Transparent") {
        b.Foreground=B(fg);b.Background=B(bg);b.BorderBrush=B(border);
        var sp=b.Content as StackPanel;
        if(sp==null)return;
        foreach(var child in sp.Children){
            var v=child as Viewbox;
            if(v!=null)((System.Windows.Shapes.Path)((Canvas)v.Child).Children[0]).Stroke=b.Foreground;
        }
    }
    static Button Btn(string text,Action click,string icon=null) {
        var b=new Button{HorizontalContentAlignment=HorizontalAlignment.Center,VerticalContentAlignment=VerticalAlignment.Center};
        var s=new StackPanel{Orientation=Orientation.Horizontal};
        if(icon!=null)s.Children.Add(Glyph(icon,B("#304054")));
        if(text!=""){
            s.Children.Add(new TextBlock{Text=text,Margin=new Thickness(icon==null?0:7,0,0,0),VerticalAlignment=VerticalAlignment.Center});
            System.Windows.Automation.AutomationProperties.SetName(b,text);
        }
        b.Content=s;b.Click+=(o,e)=>click();return b;
    }
    static void Frame(Button b){StyleButton(b,"#F8FFFFFF","#364D68","#CFD9E5");}
    static void Accent(Button b){StyleButton(b,"#087F75","#FFFFFF");b.MinHeight=38;}
    void Menu(Button b,string[] options,Action<int> clicked){
        var menu=new ContextMenu{PlacementTarget=b,Placement=System.Windows.Controls.Primitives.PlacementMode.Bottom,MinWidth=172};
        for(int i=0;i<options.Length;i++){
            int k=i;if(options[i]=="-"){menu.Items.Add(new Separator());continue;}
            var item=new MenuItem{Header=options[i],Padding=new Thickness(9,6,12,6)};
            item.Click+=(s,e)=>clicked(k);menu.Items.Add(item);
        }
        menu.IsOpen=true;
    }
    void Message(string t,bool error=false){
        var bar=N<TextBlock>("Status");bar.Text=t;bar.ToolTip=t;
        N<System.Windows.Shapes.Ellipse>("Dot").Fill=B(error?"#E05742":"#0AB58A");
    }
    void Error(string t){
        lastError=t;Message(t,true);
        if(!testing)MessageBox.Show(window,t,"Axiom Studio",MessageBoxButton.OK,MessageBoxImage.Warning);
    }
    void Busy(bool state,string label=""){
        busy=state;
        if(state){engine.Begin();Stop();lastError=null;N<TextBlock>("Job").Text=label;}
        N<Border>("Busy").Visibility=state?Visibility.Visible:Visibility.Collapsed;
        foreach(string name in new[]{"Header","Tools","Utilities","Explorer","Right","Center"})N<UIElement>(name).IsEnabled=!state;
    }
    async Task<bool> Job<TValue>(string label,Func<TValue> work,Action<TValue> done)  {
        if(busy)return false;
        Busy(true,label);
        StopPreview();
        try {await previewWork;var value=await Task.Run(work);done(value);return true;}
        catch(OperationCanceledException){Message("Cancelled. The last model is unchanged.");return false;}
        catch(Exception e){Error(e.Message);return false;}
        finally{Busy(false);}
    }
    void RefreshTitle(){
        string name=filePath==null?title:Path.GetFileName(filePath);
        N<TextBlock>("Doc").Text=name+(Dirty?"   •":"");
        window.Title=(Dirty?"* ":"")+name+"   –   Axiom Studio";
        back.IsEnabled=undo.Count>0;next.IsEnabled=redo.Count>0;
        combine.IsEnabled=scene.Parts.Count>=2;
        N<TextBlock>("Stats").Text=String.Format("{0:N0} "+(scene.Parts.Count==1?"part":"parts")+"     /     {1:N0} triangles     /     Y up",scene.Parts.Count,scene.Triangles);
        N<TextBlock>("PartCount").Text=scene.Parts.Count.ToString();
    }
    void ChangeMode(string name){
        if(busy)return;
        if(!LeaveFields())return;
        if(mode!=name)ClearSurface();
        mode=name;DrawHandles();
        foreach(var p in modes)StyleButton(p.Value,p.Key==name?"#30475D":"Transparent",p.Key==name?"#82F0DB":"#D2DDEA");
        StyleButton(renderButton,name=="Render"?"#A4FAE7":"#59D9C1","#102B36");
        ClosePicture();Panel();
    }
    Button renderButton;
    void Layout(){
        var tools=Stack("Tools");var primary=Stack("Primary");
        foreach(string m in new[]{"Model","Inspect","Simulate"}){
            var b=Btn(m,()=>ChangeMode(m),m=="Model"?"box":m=="Inspect"?"inspect":"play");
            b.Padding=new Thickness(11,9,11,9);b.Margin=new Thickness(2,0,2,0);
            modes.Add(m,b);Stack("Modes").Children.Add(b);
        }
        exportButton=Btn("Export",ShowExport,"export");
        StyleButton(exportButton,"#22364D","White","#465870");
        primary.Children.Add(exportButton);
        renderButton=Btn("Render",()=>ChangeMode("Render"),"render");
        renderButton.Margin=new Thickness(9,0,0,0);renderButton.Padding=new Thickness(16,8,16,8);
        primary.Children.Add(renderButton);
        Action sep=()=>tools.Children.Add(new Border{Width=1,Height=22,Margin=new Thickness(6,0,6,0),Background=B("#D8E0E8")});
        tools.Children.Add(Btn("New",()=>NewModel(),"new"));
        tools.Children.Add(Btn("Open",Open,"open"));
        saveButton=Btn("Save  ▾",()=>Menu(saveButton,new[]{"Save     Ctrl+S","Save as…"},k=>Save(k==1)),"save");
        tools.Children.Add(saveButton);sep();
        back=Btn("",async()=>await History(true),"undo");back.ToolTip="Undo   Ctrl+Z";tools.Children.Add(back);
        next=Btn("",async()=>await History(false),"redo");next.ToolTip="Redo   Ctrl+Y";tools.Children.Add(next);sep();
        var sketchButton=Btn("Sketch",()=>{
            if(CanPick())EditSketch(sketch==null?1:sketch.Items.Count,true);
            else if(sketch!=null&&sketch.Seed!=null){
                FaceMode(true);Message("Select a face on the source solid to sketch a feature.");
            }else EditSketch(0);
        },"layers");
        StyleButton(sketchButton,"#D1F6EB","#00685F","#A3DFD3");
        tools.Children.Add(sketchButton);
        foreach(var s in new[]{"Box","Cylinder"})tools.Children.Add(Btn(s,async()=>await AddShape(s),s.ToLowerInvariant()));
        addMenu=Btn("More  ▾",()=>Menu(addMenu,new[]{"Sphere","Beveled box","Cone","Torus"},async k=>await AddShape(new[]{"Sphere","Bevel","Cone","Torus"}[k])),"plus");
        tools.Children.Add(addMenu);sep();
        combine=Btn("Combine",Combine,"combine");tools.Children.Add(combine);
        var redesign=Btn("Redesign",Redesign,"travel");
        redesign.ToolTip="Set travel and reposition a physical stop";
        StyleButton(redesign,"#E1F4F0","#006D66","#A1D6CF");tools.Children.Add(redesign);
        Stack("Utilities").Children.Add(Btn("Source",()=>Editor(source,null),"source"));
        var help=Btn("",Help,"help");help.ToolTip="Controls and shortcuts   F1";Stack("Utilities").Children.Add(help);
        var start=Btn("First project",async()=>{if(Confirm())await StartGuide();},"play");
        Accent(start);start.Margin=new Thickness(0,0,0,6);Stack("Library").Children.Add(start);
        libraryButton=Btn("Example library   ▾",Library,"folder");Frame(libraryButton);Stack("Library").Children.Add(libraryButton);
        Button labMenu=null;
        var labs=new[]{"Shaft loads","Axial tests","Manufacturing","Removal tests","Metal design","Assembly design","Rotor design"};
        labMenu=Btn("Engineering   ▾",()=>Menu(labMenu,labs,OpenLab),"layers");
        Frame(labMenu);labMenu.Margin=new Thickness(0,6,0,0);Stack("Library").Children.Add(labMenu);
        foreach(var tool in tools.Children.OfType<Button>())tool.Padding=new Thickness(7,7,7,7);
        var empty=Stack("Empty");
        empty.Children.Add(T("Start a model",23,"#FFFFFF",true));
        empty.Children.Add(T("Add a solid above or pick an example.",14,"#D7E8F5"));
        var box=Btn("Start a sketch",()=>EditSketch(0),"layers");Accent(box);box.Margin=new Thickness(0,18,0,6);empty.Children.Add(box);
        var example=Btn("Example library",Library,"folder");Frame(example);empty.Children.Add(example);
        N<TextBox>("Search").TextChanged+=(s,e)=>Tree();
        N<Button>("Cancel").Click+=(s,e)=>engine.Cancel();
        SetupViewport();SetupMotion();SetupRender();SetupPreview();
        ChangeMode("Model");RefreshTitle();
    }
    async void OpenLab(int index){
        if(busy||!LeaveFields())return;
        Stop();
        string proposal=null,titleText=null;
        switch(index){
            case 0:new ShaftLoads(this).Window.ShowDialog();break;
            case 1:new AxialTests(this).Window.ShowDialog();break;
            case 2:new Manufacturing(this).Window.ShowDialog();break;
            case 3:new RemovalTests(this).Window.ShowDialog();break;
            case 4:
                var metal=new MetalPlanner(this);metal.Window.ShowDialog();
                proposal=metal.Proposed;titleText="Press fit";break;
            case 5:
                var resonator=new ResonatorPlanner(this);resonator.Window.ShowDialog();
                proposal=resonator.Proposed;titleText="Tuned flexure";break;
            case 6:
                var rotor=new RotorPlanner(this,7);rotor.Window.ShowDialog();
                proposal=rotor.Proposed;titleText="Rotor";break;
        }
        if(proposal!=null&&Confirm())await LoadModel(proposal,titleText,null);
    }
    void Help(){
        MessageBox.Show(window,"First project opens a guided bearing mount. Drag a parameter label or use the arrow keys in its field. Shift steps faster, Ctrl gives finer control. Escape discards a draft. Ctrl+D duplicates a generated solid, Delete removes it.\n\nSketch draws a profile in millimetres. Pick Faces to inspect a surface. Use the feature history to revise the profile or its cuts.\n\nNew starts an empty model. Choose a solid, edit its fields, then press Enter or Apply. Select two parts in Combine to cut, unite or intersect them.\n\nDrag to orbit   ·   Right drag to pan   ·   Wheel to zoom\nF fits the model   ·   R resets   ·   G toggles grid\nSpace plays or pauses a simulation. Esc clears selection.\n\nCtrl+N new   ·   Ctrl+O open   ·   Ctrl+S save   ·   Ctrl+Shift+S save as\nCtrl+Z undo   ·   Ctrl+Y redo   ·   F1 help\n\nThe working view uses flat shading and each part’s main material. Eye icons only affect this view. Render and Export use the full model at the displayed time. Inspect reports the rest model.\n\nOn Linear carriage, choose Redesign to set a travel goal, compare stops and play the result. Ctrl+Z restores the original.\n\nUse Source for Axiom expressions. Simulation plans are saved in a comment in the .ax file. Re-run after edits.","Axiom Studio   /   Quick guide");
    }

    const string Meta="# @studio-physics ";
    string Packed { get {return Pack(source,plan);} }
    bool Dirty { get{return Packed!=original;} }
    static string Pack(string text,string settings){return settings==null?text:Meta+settings+"\n"+text;}
    static void Unpack(string text,out string body,out string settings){
        body=text;settings=null;
        if(!text.StartsWith(Meta,StringComparison.Ordinal))return;
        int i=text.IndexOf('\n');if(i<0)return;
        var value=text.Substring(Meta.Length,i-Meta.Length).Trim();
        var obj=Data.Read(value);
        var bodies=obj.Items("bodies");
        if(bodies.Length==0||!obj.ContainsKey("hz")||!obj.ContainsKey("steps")||obj.Number("hz")<=0)
            throw new InvalidDataException("Missing simulation settings in Studio header.");
        foreach(Json b in bodies){
            if(b==null||b.Items("axis").Length!=3||b.Items("members").Length==0||
                b.Items("members").Any(x=>!(x is string))||b.Items("axis").Any(x=>Math.Abs(Convert.ToDouble(x))>double.MaxValue))
                throw new InvalidDataException("Invalid physics body in Studio header.");
        }
        settings=value;body=text.Substring(i+1);
    }
    static void Push(List<string> stack,string state){
        stack.Add(state);if(stack.Count>50)stack.RemoveAt(0);
    }
    async Task<bool> Change(string body,string physics,string label,string pick=null,bool reset=false,Action commit=null){
        if(Data.Utf8.GetByteCount(Pack(body,physics))>1048576){Error("Model exceeds 1 MiB.");return false;}
        return await Job("Building geometry…",()=>engine.Evaluate(body),value=>Install(value,body,physics,label,pick,reset,commit));
    }
    void Install(Scene value,string body,string physics,string label,string pick,bool reset,Action commit){
        string before=Packed,after=Pack(body,physics);
        if(commit!=null)commit();
        else if(before!=after){Push(undo,before);redo.Clear();}
        draft=false;source=body;plan=physics;scene=value;selected=pick;
        bool wasSketch=sketch!=null;
        sketch=physics==null?SketchPlan.Read(body):null;
        if(reset||wasSketch!=(sketch!=null))FaceMode(sketch!=null);
        contacts=null;InvalidateMotion();ClosePicture();
        if(reset){hidden.Clear();N<TextBox>("Search").Text="";}
        Mount(reset);Tree();RefreshTitle();Panel();
        Message(label+"     ·     "+(scene.Parts.Count>0?"Drag to orbit   /   Right drag to pan   /   Scroll to zoom":"Choose a solid to begin"));
    }
    async Task History(bool backwards){
        var from=backwards?undo:redo;var to=backwards?redo:undo;
        if(from.Count==0||busy||!LeaveFields())return;
        string text,setting;Unpack(from.Last(),out text,out setting);
        await Change(text,setting,backwards?"Undo":"Redo",selected,false,()=>{Push(to,Packed);from.RemoveAt(from.Count-1);});
    }
    bool Confirm(){
        if(!LeaveFields())return false;
        if(!Dirty)return true;
        var q=MessageBox.Show(window,"Save changes to "+title+" before continuing?","Axiom Studio",MessageBoxButton.YesNoCancel,MessageBoxImage.Question);
        return q==MessageBoxResult.No||q==MessageBoxResult.Yes&&Save(false);
    }
    bool Save(bool saveAs){
        if(draft){Error("Apply your property changes before saving.");return false;}
        string path=filePath;bool replace=false;
        try{
            if(path==null||saveAs){
                var dialog=new SaveFileDialog{Title="Save model",Filter="Axiom model (*.ax)|*.ax",FileName=title+".ax",DefaultExt=".ax",OverwritePrompt=true};
                if(dialog.ShowDialog(window)!=true)return false;
                path=dialog.FileName;replace=File.Exists(path);
            }else{
                if(!File.Exists(path)||Data.Load(path)!=diskSource){
                    Error("The file changed on disk. Choose a new name to keep both versions.");return Save(true);
                }
                replace=true;
            }
            Data.Save(path,Packed,replace);
            original=diskSource=Packed;filePath=path;title=Path.GetFileNameWithoutExtension(path);
            RefreshTitle();Message("Saved   "+path);return true;
        }catch(Exception e){Error(e.Message);return false;}
    }
    async Task<bool> LoadModel(string content,string name,string path){
        string text,physics;Unpack(content,out text,out physics);
        bool ok=await Change(text,physics,"Ready",null,true,()=>{
            guided=false;undo.Clear();redo.Clear();filePath=path;title=name;diskSource=content;
            original=Pack(text,physics);
        });
        if(ok)ChangeMode("Model");
        return ok;
    }
    async void NewModel(){if(Confirm())await LoadModel("","Untitled",null);}
    async void Open(){
        if(!Confirm())return;
        var d=new OpenFileDialog{Title="Open Axiom model",Filter="Axiom model (*.ax)|*.ax"};
        if(d.ShowDialog(window)==true)await OpenFile(d.FileName);
    }
    async Task OpenFile(string path){
        try{
            var body=Data.Load(path);
            if(!await LoadModel(body,Path.GetFileNameWithoutExtension(path),path)&&lastError!=null&&!testing)
                Editor(body,path);
        }catch(Exception e){Error(e.Message);}
    }
    static readonly string[] examples={"Carriage","swept-rail","contour-wheel","spiral-fin","window-housing","curved-flange","elbow-plate","branch-plate","flow-plate","variable-fillet","angled-bracket","mounting-block","plate-sketch","Shuttle","Meridian","Rocker","Press","Atelier","Mug","Table","Chair","Tide","HiddenPin","Crossfeed","HiddenBore","IndexConflict","RackDrive","TwinIndex","PilotDrive"};
    static string Sample(string name,string ext){return Data.Local(Path.Combine("Examples",name+ext));}
    async Task Example(string name){
        try{
            string json=Sample(name,".physics.json");
            string settings=File.Exists(json)?Data.Stringify(Data.Read(Data.Load(json))):null;
            await LoadModel(Pack(Data.Load(Sample(name,".ax")),settings),name,null);
        }catch(Exception e){Error(e.Message);}
    }
    void Library(){
        Menu(libraryButton,new[]{"Linear carriage","Swept rail   ·   follow a 3D curve","Contour wheel   ·   curved supports","Spiral fin   ·   twisted loft","Window housing   ·   branch stops","Curved flange   ·   closed curve","Elbow plate   ·   inside turn","Branch plate   ·   three-way blend","Flow plate   ·   curves and blends","Variable fillet   ·   radius stations","Angled bracket   ·   face sketches","Mounting block   ·   side features","Mounting plate   ·   editable sketch","Rebound shuttle","Pendulum clock","Four-bar rocker","Mechanical press",
            "Atelier lamps","Ceramic mug","Table","Chair","Tide still life","Hidden pin   ·   tolerance test","Crossfeed   ·   three joints","Hidden bore   ·   edge test","Free indexer   ·   collision","Rack drive   ·   linked","Twin indexers   ·   phase","Pilot drive   ·   backlash & fit"},async k=>{if(Confirm())await Example(examples[k]);});
    }
    Window Dialog(string heading,double w,double h,UIElement content){
        return new Window{Owner=window,Title=heading,Width=w,Height=h,MinWidth=380,MinHeight=280,Content=content,
            WindowStartupLocation=WindowStartupLocation.CenterOwner,Background=Brushes.White,Resources=window.Resources,
            FontFamily=window.FontFamily,FontSize=13,ShowInTaskbar=false};
    }
    void Editor(string text,string recovery){
        if(!LeaveFields())return;
        Stop();
        var root=new DockPanel{Margin=new Thickness(16)};
        var bar=new DockPanel{Margin=new Thickness(0,12,0,0)};DockPanel.SetDock(bar,Dock.Bottom);
        root.Children.Add(bar);
        var msg=T("Edit the model, then apply to rebuild. Lengths accept mm, cm and m.",12,"#50657D");
        var box=new TextBox{Text=text,AcceptsReturn=true,AcceptsTab=true,VerticalContentAlignment=VerticalAlignment.Top,
            FontFamily=new FontFamily("Consolas"),FontSize=14,Padding=new Thickness(14),
            VerticalScrollBarVisibility=ScrollBarVisibility.Auto,HorizontalScrollBarVisibility=ScrollBarVisibility.Auto};
        var dialog=Dialog("Axiom source    /    "+title,Math.Min(910,window.ActualWidth-80),Math.Min(700,window.ActualHeight-60),root);
        bool checking=false;
        dialog.Closing+=(s,e)=>{if(checking)e.Cancel=true;};
        Button apply=null;
        apply=Btn("Apply source",async()=>{
            checking=true;apply.IsEnabled=box.IsEnabled=false;
            try{
                string nextText=box.Text;
                var value=await Task.Run(()=>{engine.Begin();return engine.Evaluate(nextText);});
                if(value==null)throw new InvalidDataException("No evaluation result.");
                checking=false;dialog.DialogResult=true;
            }catch(Exception e){msg.Text=e.Message;msg.Foreground=B("#BF402A");}
            finally {checking=false;apply.IsEnabled=box.IsEnabled=true;}
        },"check");
        Accent(apply);DockPanel.SetDock(apply,Dock.Right);bar.Children.Add(apply);bar.Children.Add(msg);
        root.Children.Add(box);
        if(dialog.ShowDialog()==true)ApplySource(box.Text,recovery);
    }
    async void ApplySource(string text,string recovery){
        if(recovery==null)await Change(text,plan,"Source updated",selected);
        else if(await LoadModel(text,Path.GetFileNameWithoutExtension(recovery),null)){
            original=Data.Load(recovery); RefreshTitle();
        }
    }
    void Keys(object sender,KeyEventArgs e){
        if(busy)return;
        if(draft&&e.Key==Key.Escape){RevertDraft();e.Handled=true;return;}
        if(moving){if(e.Key==Key.Escape){Mouse.Capture(null);Message("Move cancelled.");}e.Handled=true;return;}
        bool ctrl=Keyboard.Modifiers.HasFlag(ModifierKeys.Control);
        bool typing=Keyboard.FocusedElement is TextBox;
        if(ctrl&&e.Key==Key.S)Save(Keyboard.Modifiers.HasFlag(ModifierKeys.Shift));
        else if(ctrl&&e.Key==Key.N)NewModel();
        else if(ctrl&&e.Key==Key.O)Open();
        else if(e.Key==Key.F1)Help();
        else if(typing)return;
        else if(ctrl&&(e.Key==Key.Z||e.Key==Key.Y))GoHistory(e.Key==Key.Z);
        else if(mode=="Model"&&Active!=null&&Editable(selected)&&(ctrl&&e.Key==Key.D||e.Key==Key.Delete))EditSelected(e.Key==Key.Delete);
        else if(e.Key==Key.Escape){ClosePicture();Select(null);}
        else if(e.Key==Key.F)Fit();
        else if(e.Key==Key.R)Home();
        else if(e.Key==Key.G){showGrid=!showGrid;Position();}
        else if(e.Key==Key.Space&&clip!=null)TogglePlay();
        else return;
        e.Handled=true;
    }
    async void GoHistory(bool prev){await History(prev);}
    Studio(){
        using(var stream=Assembly.GetExecutingAssembly().GetManifestResourceStream("Studio.xaml"))
            window=(Window)XamlReader.Load(stream);
        window.PreviewKeyDown+=Keys;
        window.Closing+=(s,e)=>{
            if(testing)return;
            if(busy){engine.Cancel();e.Cancel=true;return;}
            if(!Confirm())e.Cancel=true;
        };
        window.Closed+=(s,e)=>{Stop();StopPreview();engine.Dispose();};
        Layout();
    }
    [STAThread]
    public static int Main(string[] args){
        CultureInfo.DefaultThreadCurrentCulture=CultureInfo.InvariantCulture;
        var app=new Application();
        try{
            var studio=new Studio();
#if TEST
            return studio.Test(app,args);
#else
            app.DispatcherUnhandledException+=(s,e)=>{e.Handled=true;studio.Error(e.Exception.Message);};
            studio.window.WindowState=WindowState.Maximized;
            studio.window.Loaded+=async(s,e)=>{
                if(args.Length==1)await studio.OpenFile(Path.GetFullPath(args[0]));
                else await studio.StartGuide();
            };
            return app.Run(studio.window);
#endif
        }catch(Exception e){
#if TEST
            Console.Error.WriteLine(e);
#else
            MessageBox.Show(e.Message,"Axiom Studio");
#endif
            return 1;
        }
    }
}
}
