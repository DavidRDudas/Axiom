using System;
using System.Linq;
using System.Collections.Generic;
using System.Windows;
using System.Windows.Input;
using System.Windows.Controls;
using System.Windows.Media;
using System.Windows.Media.Media3D;
using System.Windows.Shapes;
using Json=System.Collections.Generic.Dictionary<string,object>;

namespace AxiomStudio {
partial class Studio {
    readonly PerspectiveCamera camera=new PerspectiveCamera();
    readonly Model3DGroup world=new Model3DGroup();
    readonly HashSet<string> hidden=new HashSet<string>();
    Point3D focus;
    double radius=1, azimuth=32, elevation=26, zoom=1;
    double panX,panY;
    bool showGrid=true,darkStage=true;
    string selected;
    Part Active {get{return scene.Find(selected);}}
    Grid Stage{get{return N<Grid>("Stage");}}
    Vector3D forward,right,up;
    double distance,scale;
    Button viewButton;
    public static Color Linear(Json finish){
        if(finish==null)return C("#6594CA");
        var rgb=finish.Items("color");
        var bytes=rgb.Select(n=>{
            double x=Math.Max(0,Math.Min(1,Convert.ToDouble(n)));
            return (byte)Math.Round(255*(x<=.0031308?12.92*x:1.055*Math.Pow(x,1.0/2.4)-.055));
        }).ToArray();
        return Color.FromRgb(bytes[0],bytes[1],bytes[2]);
    }
    Material Paint(Color color,double metal,bool hot){
        var g=new MaterialGroup();
        g.Children.Add(new DiffuseMaterial(new SolidColorBrush(color)));
        g.Children.Add(new SpecularMaterial(new SolidColorBrush(Color.FromScRgb(1f,(float)(.09+.28*metal),(float)(.10+.29*metal),(float)(.12+.3*metal))),32));
        if(hot)g.Children.Add(new EmissiveMaterial(new SolidColorBrush(C("#042738"))));
        g.Freeze();return g;
    }
    static void Light(Model3DGroup world){
        world.Children.Add(new AmbientLight(C("#424C60")));
        world.Children.Add(new DirectionalLight(C("#FFF4E0"),new Vector3D(.50,-1,-.35)));
        world.Children.Add(new DirectionalLight(C("#9EBCEB"),new Vector3D(-.8,-.2,.9)));
        world.Children.Add(new DirectionalLight(C("#586377"),new Vector3D(-.1,.25,-1)));
    }
    void Populate(Model3DGroup group,Scene model){
        group.Children.Clear();Light(group);
        foreach(var p in model.Parts){
            var finish=model.Report.Obj("finishes").Obj(p.Slot);
            p.Color=Linear(finish);
            p.Paint=Paint(p.Color,finish==null?0:finish.Number("metallic"),false);
            p.Display=new GeometryModel3D(p.Mesh,p.Paint);
            group.Children.Add(p.Display);
        }
    }
    void Mount(bool reset){
        ClearSurface();Populate(world,scene);
        hidden.RemoveWhere(k=>scene.Find(k)==null);
        if(Active==null)selected=null;
        Rect3D b=scene.Box;
        if(!b.IsEmpty){
            focus=b.Location+new Vector3D(b.SizeX,b.SizeY,b.SizeZ)*.5;
            radius=Math.Max(1e-8,(focus-b.Location).Length);
        }else{focus=new Point3D();radius=.12;}
        N<StackPanel>("Empty").Visibility=b.IsEmpty?Visibility.Visible:Visibility.Collapsed;
        if(reset)Home();else Position();
        Highlight();
    }
    void Highlight(){
        DrawHandles();
        foreach(var p in scene.Parts){
            p.Display.Material=hidden.Contains(p.Name)?null:p.Name==selected&&sketch==null?Paint(p.Color,.3,true):p.Paint;
        }
    }
    void Home(){ azimuth=32;elevation=26;Fit(); }
    void Fit(){zoom=1;panX=panY=0;Position();}
    void Position(){
        double w=Stage.ActualWidth,h=Stage.ActualHeight;
        if(w<1||h<1||viewButton==null)return;
        double a=azimuth*Math.PI/180,e=elevation*Math.PI/180;
        forward=new Vector3D(-Math.Sin(a)*Math.Cos(e),-Math.Sin(e),-Math.Cos(a)*Math.Cos(e));
        right=new Vector3D(Math.Cos(a),0,-Math.Sin(a));
        up=Vector3D.CrossProduct(right,forward);
        scale=Math.Max(w,h)*1.28;
        // Wide assemblies can use more of a landscape viewport than a ball.
        double fit=Math.Min(w,h);
        if(h>=450&&!scene.Box.IsEmpty&&scene.Box.SizeX>1.7*Math.Max(scene.Box.SizeY,scene.Box.SizeZ))
            fit=Math.Min(w,h*1.20);
        distance=radius*Math.Sqrt(1+Math.Pow(scale/(.435*fit),2))/zoom;
        camera.Position=focus-forward*distance+right*panX+up*panY;
        camera.LookDirection=forward;camera.UpDirection=up;
        camera.FieldOfView=2*Math.Atan(w*.5/scale)*180/Math.PI;
        camera.NearPlaneDistance=radius*.002;
        camera.FarPlaneDistance=distance+radius*120;
        Ground(w,h);DrawHandles();DrawDimension();
    }
    Point Project(Point3D p,double w,double h){
        var d=p-camera.Position;
        var z=Vector3D.DotProduct(d,forward);
        var f=scale/Math.Max(z,.00005*radius);
        return new Point(w*.5+f*Vector3D.DotProduct(d,right),h*.5-f*Vector3D.DotProduct(d,up));
    }
    void Ground(double w,double h) {
        var ground=N<Canvas>("Ground");ground.Children.Clear();
        var compass=N<Canvas>("Compass");compass.Children.Clear();
        double floor=scene.Box.IsEmpty?-.03:scene.Box.Y;
        var origin=new Point3D(focus.X,floor,focus.Z);
        double grid=Math.Pow(10,Math.Floor(Math.Log10(38*distance/scale)));
        if(grid*scale/distance<15)grid*=5;
        else if(grid*scale/distance<27)grid*=2;
        if(showGrid&&elevation>1){
            var minor=new StreamGeometry();var major=new StreamGeometry();
            using(var pen=minor.Open())using(var pen2=major.Open()){
                for(int i=-45;i<=45;i++){
                    var ctx=i%5==0?pen2:pen;
                    for(int j=0;j<2;j++){
                        var x=j==0?new Vector3D(grid,0,0):new Vector3D(0,0,grid);
                        var z=j==0?new Vector3D(0,0,grid):new Vector3D(grid,0,0);
                        var p=origin+x*i-z*45;var q=origin+x*i+z*45;
                        double dp=Vector3D.DotProduct(p-camera.Position,forward);
                        double dq=Vector3D.DotProduct(q-camera.Position,forward);
                        var clip=.18*distance;
                        if(Math.Max(dp,dq)<=clip)continue;
                        if(dp<clip)p+=(q-p)*((clip-dp)/(dq-dp));
                        else if(dq<clip)q+=(p-q)*((clip-dq)/(dp-dq));
                        ctx.BeginFigure(Project(p,w,h),false,false);ctx.LineTo(Project(q,w,h),true,false);
                    }
                }
            }
            ground.Children.Add(new Path{Data=minor,Stroke=B(darkStage?"#303E7791":"#3391A5BE"),StrokeThickness=.7});
            ground.Children.Add(new Path{Data=major,Stroke=B(darkStage?"#5C588199":"#59869AB1"),StrokeThickness=.9});
        }
        // Soft ground cue only. The engine calculates the lighting for exported images.
        if(!scene.Box.IsEmpty&&elevation>0){
            var pt=Project(origin,w,h);
            double span=radius*scale/distance;
            var shadow=new Ellipse{Width=span*2.3,Height=span*(.36+Math.Sin(elevation*Math.PI/180)*1.1),
                Fill=new RadialGradientBrush(C(darkStage?"#B805101D":"#4825364D"),C("#0025364D"))};
            Canvas.SetLeft(shadow,pt.X-shadow.Width/2);Canvas.SetTop(shadow,pt.Y-shadow.Height/2);
            ground.Children.Add(shadow);
        }
        N<TextBlock>("Scale").Text=showGrid&&elevation>1?"Grid   "+Data.F(grid*1000)+" mm":"";
        for(int i=0;i<3;i++){
            var v=new[]{new Vector3D(1,0,0),new Vector3D(0,1,0),new Vector3D(0,0,1)}[i];
            var brush=B(new[]{"#C24948","#108867","#3474CF"}[i]);
            double x=42+29*Vector3D.DotProduct(v,right),y=42-29*Vector3D.DotProduct(v,up);
            compass.Children.Add(new Line{X1=42,Y1=42,X2=x,Y2=y,Stroke=brush,StrokeThickness=2});
            var label=new Border{CornerRadius=new CornerRadius(10),Background=brush,Width=18,Height=18,
                Child=new TextBlock{Text="XYZ"[i].ToString(),Foreground=Brushes.White,FontWeight=FontWeights.Bold,
                FontSize=10,HorizontalAlignment=HorizontalAlignment.Center,VerticalAlignment=VerticalAlignment.Center}};
            Canvas.SetLeft(label,x-9);Canvas.SetTop(label,y-9);compass.Children.Add(label);
        }
    }
    void Pick(Point pt){
        ClearSurface();
        int vertex=-1;var at=new Point3D();
        var view=N<Viewport3D>("Viewport");Part hit=null;
        VisualTreeHelper.HitTest(view,null,r=>{
            var ray=r as RayMeshGeometry3DHitTestResult;
            if(ray==null)return HitTestResultBehavior.Continue;
            var p=scene.Parts.FirstOrDefault(x=>x.Display==ray.ModelHit&&!hidden.Contains(x.Name));
            if(p==null)return HitTestResultBehavior.Continue;
            hit=p;vertex=ray.VertexIndex1;at=ray.PointHit;return HitTestResultBehavior.Stop;
        },new PointHitTestParameters(pt));
        if(hit!=null&&pickFaces&&clip==null&&mode=="Model")SelectSurface(hit,vertex,at);
        else Select(hit==null?null:hit.Name);
    }
    void SetupViewport(){
        var vp=N<Viewport3D>("Viewport");
        vp.Camera=camera;displayRoot.Content=world;vp.Children.Add(displayRoot);
        var mouse=N<Border>("Input");Point last=new Point(),start=last;
        bool pan=false,drag=false;
        mouse.MouseDown+=(s,e)=>{
            last=start=e.GetPosition(mouse);pan=e.ChangedButton!=MouseButton.Left||Keyboard.Modifiers==ModifierKeys.Shift;
            drag=false;mouse.Focusable=true;mouse.Focus();mouse.CaptureMouse();
        };
        mouse.MouseMove+=(s,e)=>{
            if(!mouse.IsMouseCaptured)return;
            var pt=e.GetPosition(mouse);
            if(!drag&&(pt-start).Length<3)return;
            drag=true;var v=pt-last;last=pt;
            if(pan){panX-=v.X*distance/scale;panY+=v.Y*distance/scale;}
            else{
                azimuth=Math.IEEERemainder(azimuth-v.X*.42,360);
                elevation=Math.Max(-89.9,Math.Min(89.9,elevation+v.Y*.42));
            }
            Position();
        };
        mouse.MouseUp+=(s,e)=>{
            if(!mouse.IsMouseCaptured)return;mouse.ReleaseMouseCapture();
            if(!drag&&!pan&&!draft)Pick(e.GetPosition(mouse));
        };
        mouse.MouseWheel+=(s,e)=>ZoomAt(e.GetPosition(mouse),e.Delta/120.0);
        Stage.SizeChanged+=(s,e)=>Position();
        var views=N<StackPanel>("Views");
        viewButton=Btn("Perspective  ▾",()=>Menu(viewButton,new[]{"Isometric","Front","Right","Left","Top","Back"},x=>{
            azimuth=x==0?32:x==2?90:x==3?-90:x==5?180:0;elevation=x==0?26:x==4?89.9:0;Fit();
        }),"camera");
        Frame(viewButton);views.Children.Add(viewButton);
        faceToggle=Btn("Faces",()=>{
            if(clip!=null){Message("Return to the rest pose to pick a face.",true);return;}
            if(!LeaveFields())return;
            if(mode!="Model")ChangeMode("Model");
            ClearSurface();FaceMode(!pickFaces);Panel();
            Message(pickFaces?"Click a flat face to highlight and measure it.":"Part selection active.");
        });
        faceToggle.ToolTip="Switch between part and planar face selection";
        faceToggle.Margin=new Thickness(6,0,0,0);faceToggle.Padding=new Thickness(9,5,9,5);
        FaceMode(false);views.Children.Add(faceToggle);
        var gizmos=N<StackPanel>("Gizmos");
        Action<string,string,Action> tool=(i,h,f)=>{
            var b=Btn("",f,i);b.ToolTip=h;Frame(b);b.Margin=new Thickness(0,0,0,6);gizmos.Children.Add(b);
        };
        tool("fit","Fit model   F",Fit);
        tool("home","Reset view   R",Home);
        tool("grid","Toggle grid   G",()=>{showGrid=!showGrid;Position();});
        tool("render","Switch light or dark background",ToggleStage);
        tool("expand","Open the full GPU viewer",()=>Gpu(null));
        StageTools();
    }
    void StageTools(){
        foreach(var b in Stack("Views").Children.OfType<Button>().Concat(Stack("Gizmos").Children.OfType<Button>())){
            if(darkStage)StyleButton(b,"#D51A2D42","#E0EFFC","#45617A");else Frame(b);
        }
    }
    void ZoomAt(Point cursor,double steps){
        if(scale<=0)return;
        // Hold the world point on the focus plane under the cursor.
        double nextZoom=Math.Max(.14,Math.Min(9,zoom*Math.Pow(1.14,steps)));
        double offset=distance*(1-zoom/nextZoom)/scale;
        panX+=(cursor.X-Stage.ActualWidth*.5)*offset;
        panY-=(cursor.Y-Stage.ActualHeight*.5)*offset;
        zoom=nextZoom;Position();
    }
    void ToggleStage(){
        darkStage=!darkStage;
        StageTools();
        Stage.Background=new LinearGradientBrush(C(darkStage?"#22354B":"#F4F7FB"),C(darkStage?"#101D2E":"#DCE4EE"),90);
        N<TextBlock>("Scale").Foreground=B(darkStage?"#ADC5DC":"#586D84");
        foreach(var t in Stack("Empty").Children.OfType<TextBlock>())t.Foreground=B(darkStage?"#F1F8FF":"#293D56");
        Position();
    }
}
}
