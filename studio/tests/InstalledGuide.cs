// Black-box WPF integration test. Load the shipping entry point with its own
// application directory. No test flags or extra assemblies go into the package.
using System;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Collections.Generic;
using System.Reflection;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;
using System.Windows.Threading;

public sealed class InstalledGuide : MarshalByRefObject {
    [STAThread]
    public static int Main(string[] args){
        var file=Path.GetFullPath(args[0]);
        var settings=new AppDomainSetup {ApplicationBase=Path.GetDirectoryName(file)};
        var domain=AppDomain.CreateDomain("Installed Studio",null,settings);
        var driver=(InstalledGuide)domain.CreateInstanceFromAndUnwrap(
            Assembly.GetExecutingAssembly().Location,typeof(InstalledGuide).FullName);
        return driver.Launch(file);
    }
    public int Launch(string file){
        Dispatcher.CurrentDispatcher.BeginInvoke(DispatcherPriority.Loaded,new Action(Exercise));
        return AppDomain.CurrentDomain.ExecuteAssembly(file,new string[0]);
    }
    Window window;
    T Find<T>(string name) where T:class {return (T)window.FindName(name);}
    Button Step(){return Find<StackPanel>("GuideButtons").Children.OfType<Button>().FirstOrDefault();}
    async Task Wait(Func<bool> ready,string label){
        var time=Stopwatch.StartNew();
        while(!ready()){
            if(time.Elapsed.TotalSeconds>45)throw new Exception("Timed out waiting for "+label);
            await Task.Delay(50);
        }
        Console.WriteLine("ok   "+label);
    }
    async Task StepReady(int number){
        await Wait(()=>Step()!=null&&Step().IsEnabled&&AutomationProperties.GetAutomationId(Step())=="GuideStep"+number,
            "guide step "+number);
    }
    static void Click(Button button){
        if(!button.IsEnabled)throw new Exception("Button disabled");
        button.RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
    }
    static Button Named(StackPanel panel,string label){
        return panel.Children.OfType<Button>().Single(b=>AutomationProperties.GetName(b)==label);
    }
    static IEnumerable<DependencyObject> Controls(DependencyObject root){
        yield return root;
        foreach(var child in LogicalTreeHelper.GetChildren(root).OfType<DependencyObject>())
            foreach(var item in Controls(child))yield return item;
    }
    static T EditorControl<T>(Window dialog,string label) where T:DependencyObject {
        return Controls(dialog).OfType<T>().Single(c=>AutomationProperties.GetName(c)==label);
    }
    void SketchDialog(Button launch,string action,bool repair){
        Exception failure=null;
        bool done=false;
        window.Dispatcher.BeginInvoke(DispatcherPriority.ApplicationIdle,new Action(()=>{
            var dialog=window.OwnedWindows.Cast<Window>().Single();
            try{
                dialog.ShowInTaskbar=false;dialog.Left=-20000;dialog.Top=-20000;
                var controls=Controls(dialog).ToArray();
                if(repair){
                    controls.OfType<TextBox>().Single(t=>AutomationProperties.GetName(t)=="Center U mm").Text="45";
                    Click(controls.OfType<Button>().Single(b=>AutomationProperties.GetName(b)=="Apply repair"));
                }
                if(action=="Apply pad"){
                    EditorControl<ComboBox>(dialog,"Support").SelectedItem="Front  ·  Base";
                    EditorControl<ComboBox>(dialog,"Profile shape").SelectedItem="Rectangle";
                    EditorControl<TextBox>(dialog,"Width mm").Text="12";
                    EditorControl<TextBox>(dialog,"Length mm").Text="4";
                    EditorControl<TextBox>(dialog,"Min. margin mm").Text="1";
                    EditorControl<ComboBox>(dialog,"On support").SelectedItem="Center both";
                    EditorControl<ComboBox>(dialog,"Corners").SelectedItem="Fillet";
                    EditorControl<ComboBox>(dialog,"Outer rim").SelectedItem="Chamfer";
                    EditorControl<TextBox>(dialog,"Rim size mm").Text="0.5";
                }
                Click(controls.OfType<Button>().Single(b=>AutomationProperties.GetName(b)==action));
                done=true;
            }catch(Exception e){failure=e;dialog.Close();}
        }));
        Click(launch);
        if(failure!=null)throw failure;
        if(!done)throw new Exception("Missing sketch dialog");
    }
    async void Exercise(){
        try{
            await Wait(()=>Application.Current!=null&&Application.Current.MainWindow!=null,"shipping application startup");
            window=Application.Current.MainWindow;
            window.ShowInTaskbar=false;
            window.WindowState=WindowState.Normal;
            window.Left=-20000;window.Top=-20000;
            await StepReady(0);
            if(!window.Title.Contains("Bearing mount"))throw new Exception("Wrong initial project");
            var field=Find<StackPanel>("Fields").Children.OfType<Grid>()
                .SelectMany(g=>g.Children.OfType<TextBox>()).Single(t=>AutomationProperties.GetAutomationId(t)=="Parameter_boltSpacing");
            if(field.Text!="72")throw new Exception("Unexpected spacing");
            field.Text="80";
            await Wait(()=>Find<TextBlock>("PreviewLabel").Text.Contains("Not applied"),"live dimension preview");
            Click(Find<StackPanel>("Actions").Children.OfType<Button>().Single(b=>AutomationProperties.GetAutomationId(b)=="ApplyProperties"));
            await StepReady(1);
            Click(Step());await StepReady(2);
            Click(Step());await StepReady(3);
            if(Find<TextBlock>("StepTitle").Text!="Bearing mount complete")throw new Exception("Missing inspection result");
            var undo=Find<StackPanel>("Tools").Children.OfType<Button>().Single(b=>Convert.ToString(b.ToolTip).StartsWith("Undo"));
            Click(undo);await StepReady(1);
            Click(undo);await StepReady(0);
            if(window.Title.StartsWith("*")||undo.IsEnabled)throw new Exception("Undo did not restore the original document");
            Console.WriteLine("Installed Studio guide verified.");
            var tools=Find<StackPanel>("Tools");
            Click(Named(tools,"New"));
            await Wait(()=>tools.IsEnabled&&window.Title.Contains("Untitled"),"new document");
            SketchDialog(Named(tools,"Sketch"),"Extrude",false);
            await Wait(()=>tools.IsEnabled&&undo.IsEnabled,"extrusion");
            SketchDialog(Named(Find<StackPanel>("Actions"),"Add top cut"),"Apply cut",true);
            await Wait(()=>tools.IsEnabled&&Controls(Find<StackPanel>("Fields")).OfType<TextBlock>()
                .Any(t=>t.Text.Contains("106 × 8 × 56 mm")),"automatic stock repair and cut");
            Click(undo);
            await Wait(()=>tools.IsEnabled&&Controls(Find<StackPanel>("Fields")).OfType<TextBlock>()
                .Any(t=>t.Text.Contains("96 × 8 × 56 mm")),"single undo restored stock and removed cut");
            SketchDialog(Named(Find<StackPanel>("Actions"),"Add top extrusion"),"Apply pad",false);
            await Wait(()=>tools.IsEnabled&&Controls(Find<StackPanel>("Fields")).OfType<TextBlock>()
                .Any(t=>t.Text.Contains("96 × 8 × 62 mm")),"centered side pad with fillet and chamfer");
            Click(undo);
            await Wait(()=>tools.IsEnabled&&Controls(Find<StackPanel>("Fields")).OfType<TextBlock>()
                .Any(t=>t.Text.Contains("96 × 8 × 56 mm")),"undo side pad");
            Click(undo);
            await Wait(()=>tools.IsEnabled&&!undo.IsEnabled&&!window.Title.StartsWith("*"),"undo extrusion");
            Console.WriteLine("Installed sketch dialogs verified.");
            window.Close();
        }catch(Exception e){
            Console.Error.WriteLine(e);
            Environment.Exit(1);
        }
    }
}
