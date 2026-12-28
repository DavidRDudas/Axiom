using System;
using System.Linq;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Media;
using System.Windows.Media.Media3D;
using System.Windows.Shapes;
using System.Text.RegularExpressions;

namespace AxiomStudio {
partial class Studio {
    static string Drill(string text){return Regex.Replace(text,@"(?m)^#> ","");}
    bool guided;
    string guideBase;
    Button guideAction;

    async Task StartGuide(){
        try{
            string template=Data.Load(Sample("mount",".ax")).Replace("\r\n","\n").TrimEnd()+"\n";
            var names=NumberLine.Matches(template).Cast<Match>().Select(m=>m.Groups[1].Value);
            if(Drill(template)==template||new[]{"boltSpacing","boreRadius","thickness"}.Except(names).Any())
                throw new InvalidOperationException("Restore the supplied mount.ax example to use First project.");
            if(!await LoadModel(template,"Bearing mount",null))return;
            guideBase=template;
            guided=true;
            azimuth=27;elevation=34;Fit();
            ShowGuide();
        }catch(Exception e){Error(e.Message);}
    }
    // Ignore literal values and finish colors, never a changed expression or binding.
    static string GuideShape(string text){
        string normalized=NumberLine.Replace(text.Replace("\r\n","\n"),m=>"param "+m.Groups[1].Value+" = ?"+m.Groups[3].Value);
        return Regex.Replace(normalized,@"(?m)^finish\(([12]),[^()\r\n]+\)$","finish($1)");
    }
    static bool ClosedPart(Part p,string genus){
        return p!=null&&p.Stats.Text("watertight")=="True"&&p.Stats.Text("shell_count")=="1"&&
            p.Stats.Text("boundary_edges")=="0"&&p.Stats.Text("genus")==genus;
    }
    int ProjectStep(){
        if(!guided)return -1;
        string shape=GuideShape(source);
        bool bored=shape==GuideShape(Drill(guideBase));
        if(!bored&&shape!=GuideShape(guideBase))return -1;
        var space=NumberLine.Matches(source).Cast<Match>().Single(m=>m.Groups[1].Value=="boltSpacing");
        if(Data.Parse(space.Groups[2].Value)!=80)return 0;
        if(!bored)return 1;
        if(!ClosedPart(scene.Find("mount"),"3")||!ClosedPart(scene.Find("bushing"),"1"))return 4;
        var pairs=contacts.Obj("contacts");
        return pairs.Text("complete")=="True"&&pairs.Items("pairs").Length==1?3:2;
    }
    void ShowGuide(){
        int step=ProjectStep();
        DrawDimension();
        var box=N<Border>("Guide");
        if(step<0){
            box.Visibility=Visibility.Collapsed;
            return;
        }
        box.Visibility=Visibility.Visible;
        var marks=Stack("Milestones");marks.Children.Clear();
        for(int i=0;i<3;i++)marks.Children.Add(new Border{Width=20,Height=4,CornerRadius=new CornerRadius(2),
            Margin=new Thickness(0,0,3,0),Background=B(i<=step?"#098577":"#C3D8DE")});
        N<TextBlock>("StepIndex").Text="FIRST PROJECT    /    "+(step==3?"COMPLETE":step==4?"CHECK DIMENSIONS":(step+1)+" OF 3");
        string[] headings={"Move the mounting holes","Cut the central bore","Inspect both parts","Bearing mount complete","Check the cut"};
        string[] hints={
            "Set Bolt Spacing to 80 mm in Properties, then apply. Both holes move equally from the center.",
            "Use one cylinder to cut through the collar and the base. Bore radius controls the size.",
            "Check for closed meshes, three holes in the mount and one in the bushing. Run the contact check.",
            "Both meshes are closed. One pair checked. Save the editable .ax file or use Export for GLB or OBJ.",
            "The holes may overlap or open into an edge. Undo or adjust the dimensions to restore separate holes."};
        N<TextBlock>("StepTitle").Text=headings[step];N<TextBlock>("StepText").Text=hints[step];
        var panel=Stack("GuideButtons");panel.Children.Clear();
        guideAction=Btn(new[]{"Set to 80 mm","Cut bore","Check model","Save project","Edit dimensions"}[step],
            async()=>await AdvanceGuide(),new[]{"travel","combine","inspect","save","box"}[step]);
        Accent(guideAction);guideAction.MinWidth=132;guideAction.IsEnabled=!draft;
        panel.Children.Add(guideAction);
        var exit=Btn(step==3?"Finish":"Exit guide",()=>{guided=false;ShowGuide();});
        exit.Padding=new Thickness(5,4,5,3);exit.FontSize=12;panel.Children.Add(exit);
    }
    void DrawDimension(){
        var layer=N<Canvas>("DimensionsOverlay");
        layer.Children.Clear();
        if(!guided||mode!="Model"||clip!=null||elevation<8||scale<=0||hidden.Count!=0)return;
        int step=ProjectStep();
        if(step<0||step>2)return;
        bool spacing=step==0;
        var values=NumberLine.Matches(previewProgram??source).Cast<Match>().ToDictionary(
            m=>m.Groups[1].Value,m=>Data.Parse(m.Groups[2].Value));
        string key=spacing?"boltSpacing":"boreRadius";
        double dim=values[key],y=(values["thickness"]+(spacing?0:24))*.001;
        double w=Stage.ActualWidth,h=Stage.ActualHeight;
        var a=Project(new Point3D(spacing?-dim*.0005:0,y,0),w,h);
        var b=Project(new Point3D(dim*(spacing?.0005:.001),y,0),w,h);
        if(Math.Abs(a.X-b.X)<8||Math.Min(a.Y,b.Y)<95||
            !new Rect(0,0,w,h).Contains(a)||!new Rect(0,0,w,h).Contains(b))return;
        double lineY=Math.Max(63,Math.Min(a.Y,b.Y)-Math.Min(105,h*.20));
        var ink=B(darkStage?"#99F9E0":"#00625D");
        foreach(var v in new[]{a,b}){
            layer.Children.Add(new Line{X1=v.X,Y1=v.Y,X2=v.X,Y2=lineY-5,
                Stroke=ink,StrokeDashArray=new DoubleCollection{4,3},IsHitTestVisible=false});
            var dot=new Ellipse{Width=7,Height=7,Fill=ink,Stroke=B("#225B5A"),IsHitTestVisible=false};
            Canvas.SetLeft(dot,v.X-3.5);Canvas.SetTop(dot,v.Y-3.5);layer.Children.Add(dot);
        }
        layer.Children.Add(new Line{X1=a.X,Y1=lineY,X2=b.X,Y2=lineY,Stroke=ink,IsHitTestVisible=false});
        var tag=Btn(Friendly(key)+"   "+Data.F(dim)+" mm",()=>{
            var input=Fields.Children.OfType<Grid>().SelectMany(g=>g.Children.OfType<TextBox>())
                .FirstOrDefault(t=>t.Tag as string==key);
            if(input!=null){input.BringIntoView();input.Focus();input.SelectAll();}
        });
        tag.Padding=new Thickness(9,4,9,4);tag.FontSize=12;tag.ToolTip="Edit "+Friendly(key);
        StyleButton(tag,"#BBF8E7","#103F40");
        tag.Measure(new Size(double.PositiveInfinity,double.PositiveInfinity));
        Canvas.SetLeft(tag,Math.Max(6,Math.Min(w-tag.DesiredSize.Width-60,(a.X+b.X-tag.DesiredSize.Width)*.5)));
        Canvas.SetTop(tag,lineY-tag.DesiredSize.Height*.5);layer.Children.Add(tag);
    }
    async Task AdvanceGuide(){
        if(busy||draft)return;
        int step=ProjectStep();
        if(step<0)return;
        if(step==3){if(Save(false)){guided=false;ShowGuide();}return;}
        if(step==2){ChangeMode("Inspect");await Check();return;}
        ChangeMode("Model");
        if(step==4)return;
        string edited=step==0?NumberLine.Replace(source,m=>m.Groups[1].Value=="boltSpacing"?"param boltSpacing = 80mm":m.Value)
            :Drill(source);
        await Change(edited,plan,step==0?"Bolt spacing set to 80 mm":"Bore cut through both parts");
    }
}
}
