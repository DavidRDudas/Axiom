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
            string operation=f.Path3!=null?"Curve fillet":f.Coupled?(f.Variable?"Blend":"Fillet")+" × "+f.Chain.Count:f.Chain!=null?f.Corner+" × "+f.Chain.Count:f.Variable?"Variable fillet":f.Blend!=null?f.Corner.ToString():i==0?(sketch.Seed==null?"Extrude":"Source"):f.Add?"Pad":f.Depth==0?"Through":"Pocket";
            var b=Btn((i+1).ToString("00")+"   "+operation+(i==0?"":"  ·  "+(f.Path3!=null?(f.Path3.Closed?"Loop":"Path"):f.Coupled&&f.Chain.Junction>0?"Branch":f.Chain!=null?"Chain":f.Blend!=null?"Edge":f.SideName)),
                ()=>EditFeature(index),i==0||f.Add?"layers":"combine");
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
        if(sketch.Seed!=null){
            Value("Original part",sketch.SeedName);
            if(CanPick())FaceActions();else Note("Select a flat face to add another feature.");
            return;
        }
        Value("Profile",sketch.Stock.Shape);
        Value("Base height",Data.F(sketch.Stock.Depth)+" mm");
        Value("Pads / cuts",sketch.Items.Count(f=>f.Add&&f.Blend==null)+" / "+sketch.Items.Skip(1).Count(f=>!f.Add&&f.Blend==null));
        if(sketch.Stock.Setback>0)Value("Corners",sketch.Stock.Corner+" "+Data.F(sketch.Stock.Setback)+" mm");
        Value("Edge margin",Data.F(sketch.Margin)+" mm");
        if(CanPick()){FaceActions();return;}
        Note("Select a face to extrude, cut or finish one of its edges.");
        bool picked=EndFace();
        ActionButton(picked?"Extrude on face":"Add top extrusion",()=>EditSketch(sketch.Items.Count,true),"layers");
        ActionButton(picked?"Sketch cut on face":"Add top cut",()=>EditSketch(sketch.Items.Count),"combine",false);
        ActionButton("Edit base sketch",()=>EditSketch(0),"layers",false);
    }
    SketchPlan DraftSketch(int index,bool add=false){
        var model=sketch==null?(index>0&&CanPick()?SketchPlan.FromSource(source,surface.Owner):SketchPlan.Blank()):sketch.Copy();
        if(index==model.Items.Count){
            SketchFace side;int parent;
            bool picked=SketchPlane(out side,out parent);
            var f=new SketchFeature{Shape="Circle",Face=picked?side:SketchFace.Top,Parent=picked?parent:0,
                Add=add,Depth=add?6:0};
            if(!picked&&CanPick())f.Plane=surface.Patch.Plane;
            var bounds=model.Support(f).Bounds();
            if(picked){
                var uv=SketchFeature.Local(side,surface.Point);
                f.X=Math.Round(uv.X*1000,3);f.Y=Math.Round(uv.Y*1000,3);
            }else if(f.Plane!=null){
                var uv=f.Plane.Local((System.Windows.Media.Media3D.Vector3D)surface.Point*1000);
                f.X=Math.Round(uv.X,3);f.Y=Math.Round(uv.Y,3);
            }else{f.X=bounds.X;f.Y=bounds.Y;}
            f.W=f.H=Math.Round(Math.Max(.1,Math.Min(add?18:10,Math.Min(bounds.W,2*bounds.HalfV)-2*model.Margin)),3);
            model.Items.Add(f);
        }
        return model;
    }
    async void EditSketch(int index,bool add=false){
        if(busy||!LeaveFields())return;
        if(index==0&&sketch==null&&source.Length>0){
            if(MessageBox.Show(window,"Start a separate sketch project? The current document will close after a successful extrusion.",
                "New sketch",MessageBoxButton.OKCancel,MessageBoxImage.Question)!=MessageBoxResult.OK||!Confirm())return;
        }
        if(index>SketchPlan.MaxCuts){Error("This sketch supports up to 32 features after the base.");return;}
        Stop();
        SketchPlan model;
        try{model=DraftSketch(index,add);}catch(ArgumentException ex){Error(ex.Message);return;}
        while(true){
            var editor=new SketchEditor(window,model,index,sketch==null?0:sketch.Items.Count);
            if(editor.Dialog.ShowDialog()!=true)return;
            model=editor.Model;
            if(model.Seed!=null&&model.Items.Count==1){await Change(model.Seed,null,"Restored source",model.SeedName);return;}
            if(await ApplySketch(model))return;
            // A failed Boolean keeps the prior source and the proposed dimensions.
            if(lastError==null||index>=model.Items.Count)return;
        }
    }
    async Task<bool> ApplySketch(SketchPlan model){
        SketchFeature repair;
        string problem=model.Check(out repair);
        if(problem!=null){Error(problem);return false;}
        string body;
        try{body=model.Program();}
        catch(ArgumentException ex){Error(ex.Message);return false;}
        if(body==source)return true;
        bool fresh=sketch==null&&source.Length!=0&&model.Seed==null;
        bool first=sketch==null;
        int holes=model.Holes;
        bool ok=await Job("Rebuilding features…",()=>{
            VerifyAttachments(model);
            body=model.Program();
            if(model.Advanced&&SketchPlan.Read(body)==null)throw new InvalidOperationException("Feature history did not round trip.");
            var value=engine.Evaluate(body);
            if(value.Parts.Count!=1||!ClosedPart(value.Find(model.ResultName),holes.ToString()))
                throw new InvalidOperationException("Expected one closed part with "+holes+" through holes. Check cut sizes and positions.");
            return value;
        },value=>{
            if(fresh){
                filePath=null;title="Sketch";diskSource=null;original="";
                undo.Clear();redo.Clear();Push(undo,"");
            }
            Install(value,body,null,"Features rebuilt",model.ResultName,first,fresh?(Action)(()=>{guided=false;}):null);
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
