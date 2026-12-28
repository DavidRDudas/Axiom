using System;
using System.Linq;
using System.Text.RegularExpressions;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Media;
using System.Windows.Media.Media3D;
using System.Windows.Shapes;

namespace AxiomStudio {
partial class Studio {
    bool moving;
    static Vector3D Unit(int i){
        return new Vector3D(i==0?1:0,i==1?1:0,i==2?1:0);
    }
    bool Editable(string name){
        return name!=null&&SolidLine.Matches(source).Cast<Match>().Any(m=>m.Groups[1].Value==name);
    }
    void DrawHandles(){
        var canvas=N<Canvas>("Handles");
        if(moving)return;
        canvas.Children.Clear();
        if(mode!="Model"||clip!=null||Active==null||hidden.Contains(selected)||!Editable(selected)||scale<=0)return;
        var center=Active.Center;
        var point=Project(center,Stage.ActualWidth,Stage.ActualHeight);
        var diff=center-camera.Position;
        double z=Vector3D.DotProduct(diff,forward);
        if(z<radius*.01)return;
        for(int i=0;i<3;i++){
            var axis=Unit(i);
            string key=selected+"_"+"xyz"[i];
            if(!NumberLine.Matches(source).Cast<Match>().Any(m=>m.Groups[1].Value==key&&m.Groups[3].Value=="mm"))continue;
            double dz=Vector3D.DotProduct(axis,forward);
            var tangent=axis-diff*(dz/z);
            var direction=new Vector(Vector3D.DotProduct(tangent,right),-Vector3D.DotProduct(tangent,up));
            double rate=direction.Length*scale;
            if(rate<.07*scale)continue;
            direction.Normalize();
            var tip=point+direction*68;
            var color=B(new[]{"#D84A40","#148653","#296CCB"}[i]);
            foreach(var w in new[]{5,2}){
                canvas.Children.Add(new Line{X1=point.X,Y1=point.Y,X2=tip.X,Y2=tip.Y,
                    Stroke=w==5?Brushes.White:color,StrokeThickness=w,IsHitTestVisible=false});
            }
            var letter=T("XYZ"[i].ToString(),12,"White",true);letter.HorizontalAlignment=HorizontalAlignment.Center;
            var handle=new Border{Width=26,Height=26,CornerRadius=new CornerRadius(15),Background=color,
                Child=letter,BorderThickness=new Thickness(2),BorderBrush=Brushes.White,Cursor=Cursors.SizeAll,
                ToolTip="Drag to translate along "+"XYZ"[i]+"   ·   Shift for 5 mm steps"};
            Canvas.SetLeft(handle,tip.X-13);Canvas.SetTop(handle,tip.Y-13);
            canvas.Children.Add(handle);
            Point start=new Point();double delta=0;
            handle.MouseLeftButtonDown+=(s,e)=>{
                if(draft){Message("Apply property changes before dragging a part.",true);return;}
                if(!handle.CaptureMouse())return;
                start=e.GetPosition(Stage);moving=true;delta=0;e.Handled=true;
            };
            handle.MouseMove+=(s,e)=>{
                if(!handle.IsMouseCaptured)return;
                double px=Vector.Multiply(e.GetPosition(Stage)-start,direction);
                // Invert the perspective projection of the selected world axis at the pick depth.
                double mm=1000*px*z/Math.Max(.12*rate,rate-px*dz);
                delta=Keyboard.Modifiers.HasFlag(ModifierKeys.Shift)?Math.Round(mm/5)*5:Math.Round(mm,2);
                Active.Display.Transform=new TranslateTransform3D(axis*(delta*.001));
                canvas.RenderTransform=new TranslateTransform(direction.X*px,direction.Y*px);
                Message("Move "+selected+"    /    "+Data.F(delta)+" mm    ·    Release to apply   /   Esc to cancel");
            };
            handle.LostMouseCapture+=(s,e)=>{
                moving=false;canvas.RenderTransform=Transform.Identity;
                if(Active!=null)Active.Display.Transform=Transform3D.Identity;
            };
            handle.MouseLeftButtonUp+=async(s,e)=>{
                if(!handle.IsMouseCaptured)return;
                e.Handled=true;handle.ReleaseMouseCapture();
                if(delta!=0)await Translate(key,delta);
            };
        }
    }
    async Task Translate(string field,double mm){
        string updated=NumberLine.Replace(source,m=>{
            if(m.Groups[1].Value!=field||m.Groups[3].Value!="mm")return m.Value;
            Group num=m.Groups[2];
            return m.Value.Remove(num.Index-m.Index,num.Length).Insert(num.Index-m.Index,Data.F(Data.Parse(num.Value)+mm));
        });
        var center=focus;double frame=radius;
        if(await Change(updated,plan,"Moved "+selected,selected)){
            focus=center;radius=frame;Position();
        }
    }
}
}
