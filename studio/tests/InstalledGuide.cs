// Black-box WPF integration test. Load the shipping entry point with its own
// application directory. No test flags or extra assemblies go into the package.
using System;
using System.Diagnostics;
using System.IO;
using System.Linq;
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
            window.Close();
        }catch(Exception e){
            Console.Error.WriteLine(e);
            Environment.Exit(1);
        }
    }
}
