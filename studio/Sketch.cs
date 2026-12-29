using System;
using System.Linq;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Media;

namespace AxiomStudio {
partial class Studio {
    SketchPlan sketch;

    void SketchHistory(StackPanel panel){
        if(sketch==null)return;
        panel.Children.Add(Divider());
        panel.Children.Add(Caption("FEATURE HISTORY"));
        for(int i=0;i<sketch.Items.Count;i++){
            int index=i;
            var f=sketch.Items[i];
            var b=Btn((i+1).ToString("00")+"   "+(i==0?"Extrude":f.Depth==0?"Through cut":"Pocket"),
                ()=>EditSketch(index),i==0?"layers":"combine");
            b.HorizontalContentAlignment=HorizontalAlignment.Left;
            b.Margin=new Thickness(0,5,0,0);
            b.ToolTip="Edit "+f.Shape.ToLowerInvariant()+"   /   "+f.Description(i);
            StyleButton(b,i==0?"#E4F6F1":"#F2F5F9",i==0?"#086C62":"#293F58");
            panel.Children.Add(b);
        }
    }
    void SketchProperties(){
        Section("Sketch model");
        Value("Profile",sketch.Stock.Shape);
        Value("Extrusion",Data.F(sketch.Stock.Depth)+" mm");
        Value("Edge margin",Data.F(sketch.Margin)+" mm");
        Note("Select a feature in the scene history to edit it. Click the top or underside to place a cut.");
        ActionButton(EndFace()?"Sketch cut on face":"Add top cut",()=>EditSketch(sketch.Items.Count),"combine");
        ActionButton("Edit base sketch",()=>EditSketch(0),"layers",false);
    }
    SketchPlan DraftSketch(int index){
        var model=sketch==null?SketchPlan.Blank():sketch.Copy();
        if(index==model.Items.Count){
            bool picked=EndFace();
            model.Items.Add(new SketchFeature{Shape="Circle",W=10,H=10,
                X=picked?Math.Round(surface.Point.X*1000,3):model.Stock.X,
                Y=picked?Math.Round(-surface.Point.Z*1000,3):model.Stock.Y,
                Bottom=picked&&surface.Normal.Y<0});
        }
        return model;
    }
    async void EditSketch(int index){
        if(busy||!LeaveFields())return;
        if(sketch==null&&source.Length>0){
            if(MessageBox.Show(window,"Start a separate sketch project? The current document will close after a successful extrusion.",
                "New sketch",MessageBoxButton.OKCancel,MessageBoxImage.Question)!=MessageBoxResult.OK||!Confirm())return;
        }
        if(index>SketchPlan.MaxCuts){Error("This sketch supports up to 32 cuts.");return;}
        Stop();
        var model=DraftSketch(index);
        while(true){
            var editor=new SketchEditor(window,model,index,sketch==null?0:sketch.Items.Count);
            if(editor.Dialog.ShowDialog()!=true)return;
            model=editor.Model;
            if(await ApplySketch(model))return;
            // A failed Boolean keeps the prior source and the proposed dimensions.
            if(index>=model.Items.Count)return;
        }
    }
    async Task<bool> ApplySketch(SketchPlan model){
        SketchFeature repair;
        string problem=model.Check(out repair);
        if(problem!=null){Error(problem);return false;}
        string body=model.Program();
        if(body==source)return true;
        bool fresh=sketch==null&&source.Length!=0;
        bool first=sketch==null;
        int holes=model.Items.Skip(1).Count(f=>f.Depth==0);
        bool ok=await Job("Rebuilding features…",()=>{
            var value=engine.Evaluate(body);
            if(value.Parts.Count!=1||!ClosedPart(value.Find("part"),holes.ToString()))
                throw new InvalidOperationException("Expected one closed part with "+holes+" through holes. Check cut sizes and positions.");
            return value;
        },value=>{
            if(fresh){
                filePath=null;title="Sketch";diskSource=null;original="";
                undo.Clear();redo.Clear();Push(undo,"");
            }
            Install(value,body,null,"Features rebuilt","part",first,fresh?(Action)(()=>{guided=false;}):null);
        });
        if(ok){
            ChangeMode("Model");
            if(first)Fit();
            Message("Sketch rebuilt   ·   "+model.Items.Count+" features   /   Select a face to inspect or cut");
        }
        return ok;
    }
}
}
