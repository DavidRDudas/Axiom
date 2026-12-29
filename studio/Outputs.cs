using System;
using System.IO;
using System.Linq;
using System.Collections.Generic;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Media.Imaging;
using Microsoft.Win32;

namespace AxiomStudio {
partial class Studio {
    string renderedPath;
    int sizeIndex=1,quality=1,pass=0;
    bool denoise=true;
    static readonly string[] passes={"beauty","normals","albedo","depth","ao","position","silhouette","roughness","object","material"};
    string Destination(string name){
        var ext=Path.GetExtension(name);
        var d=new SaveFileDialog{Title="Choose a new file",FileName=name,DefaultExt=ext,
            Filter=ext.Substring(1).ToUpperInvariant()+" (*"+ext+")|*"+ext,OverwritePrompt=false};
        if(d.ShowDialog(window)!=true)return null;
        if(File.Exists(d.FileName)){Error("Choose an unused filename. Exports never overwrite existing files.");return null;}
        return d.FileName;
    }
    void SaveText(string text,string name){
        try{
            var dest=Destination(name);if(dest==null)return;
            Data.Save(dest,text,false);Message("Saved   "+dest);
        }catch(Exception e){Error(e.Message);}
    }
    void Gpu(string custom){
        if(scene.Parts.Count==0)return;
        Stop();
        try{
            var p=engine.Launch(engine.Input(source,".ax"),custom??(clip==null?null:clip.FileName));
            p.EnableRaisingEvents=true;
            p.Exited+=(s,e)=>{
                if(p.ExitCode!=0)window.Dispatcher.BeginInvoke((Action)(()=>Message("GPU viewer could not open. Check the clip and graphics adapter.",true)));
                p.Dispose();
            };
            Message("GPU viewer   ·   W for wireframe   /   Q for four views   /   Esc to close");
        }catch(Exception e){Error(e.Message);}
    }
    void ShowExport(){
        if(draft){Error("Apply your property changes before exporting.");return;}
        if(scene.Parts.Count==0){Message("Create a model before exporting.",true);return;}
        Menu(exportButton,new[]{"3D model   ·   GLB","Mesh   ·   OBJ","Render   ·   PNG","Model report   ·   JSON","3D print   ·   STL (mm, Z up)"},async k=>{
            Stop();
            if(k==2){ChangeMode("Render");return;}
            if(k==3){SaveText(Data.Stringify(scene.Report),title+"-rest.json");return;}
            var file=Destination(title+(k==0?".glb":k==4?".stl":".obj"));
            if(file!=null)await Export(file);
        });
    }
    string[] Command(string operation,string dest,params string[] more){
        var args=new List<string>{operation,engine.Input(source,".ax"),"--out",dest};
        if(clip!=null)args.AddRange(new[]{"--motion",clip.FileName,"--time",Data.F(position)});
        args.AddRange(more);return args.ToArray();
    }
    async Task<bool> Export(string path){
        Stop();
        return await Job("Exporting model…",()=>{
            string stage=engine.Fresh(Path.GetExtension(path));
            try{
                var result=engine.Run(Command("export",stage));
                Data.Copy(stage,path);return result;
            }finally{File.Delete(stage);}
        },r=>Message("Exported   "+path));
    }
    void SetupRender(){
        var tools=Stack("PhotoTools");
        var close=Btn("Back to model",ClosePicture,"undo");Frame(close);tools.Children.Add(close);
        var save=Btn("Save PNG",()=>{
            var dest=Destination(title+".png");if(dest==null)return;
            try{Data.Copy(renderedPath,dest);Message("Image saved   "+dest);}
            catch(Exception e){Error(e.Message);}
        },"save");Accent(save);save.Margin=new Thickness(10,0,0,0);tools.Children.Add(save);
    }
    void ClosePicture(){
        N<Border>("Picture").Visibility=Visibility.Collapsed;
        N<Image>("Rendered").Source=null;N<Slider>("Seek").IsEnabled=true;
    }
    void RenderPanel(){
        Stop();
        Section("Path tracer");
        var dimensions=Options(Fields,"Size",new[]{"640 × 480","960 × 720","1280 × 960","1920 × 1080","1024 × 1024"},sizeIndex);
        var samples=Options(Fields,"Samples",new[]{"1 · Draft","8 · Quick","32 · Fine","96 · Studio"},quality);
        var layer=Options(Fields,"Pass",passes.Select(x=>Friendly(x)).ToArray(),pass);
        var filter=new CheckBox{Content="Denoise beauty pass",IsChecked=denoise,Margin=new Thickness(0,14,0,4)};Fields.Children.Add(filter);
        Section("Perspective camera");
        var yaw=InputField(Fields,"Azimuth",Data.F(azimuth),"°");
        var pitch=InputField(Fields,"Elevation",Data.F(Math.Max(-89,Math.Min(89,elevation))),"°");
        var exposure=InputField(Fields,"Exposure","0","EV");
        var seed=InputField(Fields,"Seed","27");
        var match=Btn("Use viewport angles",()=>{yaw.Text=Data.F(azimuth);pitch.Text=Data.F(Math.Max(-89,Math.Min(89,elevation)));},"camera");
        Frame(match);match.Margin=new Thickness(0,10,0,0);Fields.Children.Add(match);
        Note("Axiom auto-fits the full scene. Viewport pan, zoom, hidden parts and selection tint do not change the final image.");
        if(clip!=null)Note("The time slider selects the pose to render.");
        ActionButton("Render image",async()=>{
            try{
                sizeIndex=dimensions.SelectedIndex;quality=samples.SelectedIndex;pass=layer.SelectedIndex;denoise=filter.IsChecked==true;
                int w=new[]{640,960,1280,1920,1024}[sizeIndex],h=new[]{480,720,960,1080,1024}[sizeIndex];
                await Render(w,h,new[]{1,8,32,96}[quality],Data.Parse(yaw.Text),Data.Parse(pitch.Text),Data.Parse(exposure.Text),UInt32.Parse(seed.Text));
            }catch(Exception ex){Error(ex.Message);}
        },"render");
        ActionButton("GPU preview",()=>Gpu(null),"expand",false);
    }
    async Task<bool> Render(int width,int height,int samples,double yaw,double pitch,double exposure,uint seed){
        Stop();var path=engine.Fresh(".png");
        var opt=new List<string>{"--width",width.ToString(),"--height",height.ToString(),"--samples",samples.ToString(),
            "--seed",seed.ToString(),"--pass",passes[pass],"--azimuth",Data.F(yaw),"--elevation",Data.F(pitch),"--exposure",Data.F(exposure)};
        if(denoise&&samples>=4&&pass==0)opt.Add("--denoise");
        return await Job("Rendering "+width+" × "+height+"…",()=>engine.Run(Command("render",path,opt.ToArray())),r=>{
            var image=new BitmapImage();image.BeginInit();image.CacheOption=BitmapCacheOption.OnLoad;
            image.UriSource=new Uri(path);image.EndInit();image.Freeze();
            renderedPath=path;N<Image>("Rendered").Source=image;
            N<Border>("Picture").Visibility=Visibility.Visible;
            N<Slider>("Seek").IsEnabled=false;
            Message("Rendered   "+width+" × "+height+"   /   "+samples+" samples   /   "+passes[pass]+"   ·   Save PNG to keep this image");
        });
    }
}
}
