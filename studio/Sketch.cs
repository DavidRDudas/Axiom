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
            string operation=i==0?"Extrude":f.Add?"Pad":f.Depth==0?"Through":"Pocket";
            var b=Btn((i+1).ToString("00")+"   "+operation+(i==0?"":"  ·  "+f.Face),
                ()=>EditSketch(index),i==0||f.Add?"layers":"combine");
            b.HorizontalContentAlignment=HorizontalAlignment.Left;
            b.Margin=new Thickness(0,5,0,0);
            b.ToolTip="Edit "+f.Shape.ToLowerInvariant()+"   /   "+f.Description(i)+
                (f.Setback>0?"   /   "+f.Corner+" "+Data.F(f.Setback):"")+(f.Lip>0?"   /   "+f.Rim+" rim":"");
            StyleButton(b,i==0||f.Add?"#E4F6F1":"#F2F5F9",i==0||f.Add?"#086C62":"#293F58");
            panel.Children.Add(b);
        }
    }
    void SketchProperties(){
        Section("Sketch model");
        Value("Profile",sketch.Stock.Shape);
        Value("Base height",Data.F(sketch.Stock.Depth)+" mm");
        Value("Pads / cuts",sketch.Items.Count(f=>f.Add)+" / "+sketch.Items.Skip(1).Count(f=>!f.Add));
        if(sketch.Stock.Setback>0)Value("Corners",sketch.Stock.Corner+" "+Data.F(sketch.Stock.Setback)+" mm");
        Value("Edge margin",Data.F(sketch.Margin)+" mm");
        Note("Select a base face or pad end, then add a raised extrusion or cut. Edit an earlier feature in the scene history.");
        bool picked=EndFace();
        ActionButton(picked?"Extrude on face":"Add top extrusion",()=>EditSketch(sketch.Items.Count,true),"layers");
        ActionButton(picked?"Sketch cut on face":"Add top cut",()=>EditSketch(sketch.Items.Count),"combine",false);
        ActionButton("Edit base sketch",()=>EditSketch(0),"layers",false);
    }
    SketchPlan DraftSketch(int index,bool add=false){
        var model=sketch==null?SketchPlan.Blank():sketch.Copy();
        if(index==model.Items.Count){
            SketchFace side;int parent;
            bool picked=SketchPlane(out side,out parent);
            var f=new SketchFeature{Shape="Circle",Face=picked?side:SketchFace.Top,Parent=picked?parent:0,
                Add=add,Depth=add?6:0};
            var bounds=model.Support(f).Bounds();
            if(picked){
                var uv=SketchFeature.Local(side,surface.Point);
                f.X=Math.Round(uv.X*1000,3);f.Y=Math.Round(uv.Y*1000,3);
            }else{f.X=bounds.X;f.Y=bounds.Y;}
            f.W=f.H=Math.Round(Math.Max(.1,Math.Min(add?18:10,Math.Min(bounds.W,2*bounds.HalfV)-2*model.Margin)),3);
            model.Items.Add(f);
        }
        return model;
    }
    async void EditSketch(int index,bool add=false){
        if(busy||!LeaveFields())return;
        if(sketch==null&&source.Length>0){
            if(MessageBox.Show(window,"Start a separate sketch project? The current document will close after a successful extrusion.",
                "New sketch",MessageBoxButton.OKCancel,MessageBoxImage.Question)!=MessageBoxResult.OK||!Confirm())return;
        }
        if(index>SketchPlan.MaxCuts){Error("This sketch supports up to 32 features after the base.");return;}
        Stop();
        var model=DraftSketch(index,add);
        while(true){
            var editor=new SketchEditor(window,model,index,sketch==null?0:sketch.Items.Count);
            if(editor.Dialog.ShowDialog()!=true)return;
            model=editor.Model;
            if(await ApplySketch(model))return;
            // A failed Boolean keeps the prior source and the proposed dimensions.
            if(lastError==null||index>=model.Items.Count)return;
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
        int holes=model.Items.Skip(1).Count(f=>!f.Add&&f.Depth==0);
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
