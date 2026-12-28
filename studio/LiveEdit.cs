using System;
using System.Linq;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Input;
using System.Windows.Media;
using System.Windows.Media.Media3D;
using System.Windows.Controls;
using System.Windows.Threading;

namespace AxiomStudio {
partial class Studio {
    readonly DispatcherTimer previewDelay=new DispatcherTimer{Interval=TimeSpan.FromMilliseconds(220)};
    readonly ModelVisual3D displayRoot=new ModelVisual3D();
    Engine previewEngine;
    Func<string> draftText;
    Button discardButton;
    string previewProgram;
    Task previewWork=Task.FromResult(0);
    long editNumber;

    void SetupPreview(){
        previewDelay.Tick+=async(s,e)=>await PreviewNow();
    }
    void StopPreview(){
        previewDelay.Stop();editNumber++;
        if(previewEngine!=null)previewEngine.Cancel();
        displayRoot.Content=world;
        previewProgram=null;
        N<Border>("PreviewBadge").Visibility=Visibility.Collapsed;
        N<Canvas>("Handles").Visibility=Visibility.Visible;
        DrawDimension();
    }
    void RevertDraft(){
        draft=false;
        Panel();
        Message("Draft discarded. The last applied model is visible.");
    }
    void Badge(string text){
        N<TextBlock>("PreviewLabel").Text=text;
        N<Border>("PreviewBadge").Visibility=Visibility.Visible;
    }
    void QueuePreview(){
        StopPreview();
        if(discardButton!=null)discardButton.Visibility=Visibility.Visible;
        if(guideAction!=null)guideAction.IsEnabled=false;
        N<Canvas>("Handles").Visibility=Visibility.Collapsed;
        Message("Draft   ·   Enter to apply   /   Esc to discard");
        if(clip!=null){Badge("Apply to rebuild the rest pose");return;}
        Badge("Editing dimensions");
        previewDelay.Start();
    }
    async Task PreviewNow(){
        previewDelay.Stop();
        long revision=editNumber;
        await previewWork;
        if(revision!=editNumber||!draft||busy||draftText==null||clip!=null)return;
        try{
            string program=draftText();
            if(program==source){Badge("No changes");return;}
            Badge("Updating preview…");
            // One private engine per preview. Only the visual group is swapped.
            using(var local=new Engine()){
                previewEngine=local;
                var job=Task.Run(()=>local.Evaluate(program));
                // Waiters need completion only. This method owns the actual failure.
                previewWork=Task.WhenAny(job);
                Scene value;
                try{value=await job;}
                finally{
                    if(previewEngine==local){previewWork=Task.FromResult(0);previewEngine=null;}
                }
                if(revision!=editNumber||!draft)return;
                var group=new Model3DGroup();
                Populate(group,value);
                foreach(var p in value.Parts){
                    if(hidden.Contains(p.Name))p.Display.Material=null;
                    else if(p.Name==selected)p.Display.Material=Paint(p.Color,.3,true);
                }
                displayRoot.Content=group;
                previewProgram=program;DrawDimension();
                Badge("Preview   ·   Not applied");
                Message("Preview   ·   "+value.Triangles.ToString("N0")+" triangles   /   Enter to apply   /   Esc to discard");
            }
        }catch(Exception e){
            if(revision!=editNumber||!draft)return;
            Badge("Invalid draft   ·   Showing applied model");
            Message(e.Message,true);
        }
    }
    static double Increment(string unit,ModifierKeys modifiers){
        double step=unit=="m"?.001:unit=="cm"?.1:unit=="rad"?.01:1;
        if((modifiers&ModifierKeys.Shift)!=0)step*=10;
        if((modifiers&ModifierKeys.Control)!=0)step*=.1;
        return step;
    }
    static void Nudge(TextBox field,string unit,int ticks,ModifierKeys modifiers){
        try{
            double amount=Data.Parse(field.Text)+ticks*Increment(unit,modifiers);
            if(!Double.IsInfinity(amount))field.Text=Data.F(amount);
        }catch(ArgumentException){return;}
    }
    void EnableSteps(TextBox field,string unit){
        var label=((Grid)field.Parent).Children.OfType<TextBlock>().First();
        label.Cursor=Cursors.SizeWE;
        label.ToolTip="Drag left or right   ·   Shift ×10   /   Ctrl ×0.1";
        System.Windows.Automation.AutomationProperties.SetName(field,label.Text+" "+unit);
        field.PreviewKeyDown+=(s,e)=>{
            if(e.Key!=Key.Up&&e.Key!=Key.Down)return;
            e.Handled=true;Nudge(field,unit,e.Key==Key.Up?1:-1,Keyboard.Modifiers);field.SelectAll();
        };
        double start=0;string initial="";
        label.MouseLeftButtonDown+=(s,e)=>{
            if(!label.CaptureMouse())return;
            e.Handled=true;field.Focus();start=e.GetPosition(window).X;initial=field.Text;
        };
        label.MouseMove+=(s,e)=>{
            if(!label.IsMouseCaptured)return;
            double ticks=Math.Truncate((e.GetPosition(window).X-start)/5);
            try{
                double value=Data.Parse(initial)+ticks*Increment(unit,Keyboard.Modifiers);
                if(!Double.IsInfinity(value))field.Text=ticks==0?initial:Data.F(value);
            }catch(ArgumentException){label.ReleaseMouseCapture();}
        };
        label.MouseLeftButtonUp+=(s,e)=>{if(label.IsMouseCaptured)label.ReleaseMouseCapture();};
    }
}
}
