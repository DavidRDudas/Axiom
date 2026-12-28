// All geometric evaluation, physical integration and final images come from the full CLI.
using System;
using System.IO;
using System.Text;
using System.Threading.Tasks;
using System.Diagnostics;
using System.Collections.Generic;
using System.Linq;
using System.Web.Script.Serialization;
using System.Globalization;
using System.Windows.Media.Media3D;
using Json = System.Collections.Generic.Dictionary<string, object>;

namespace AxiomStudio {
static class Data {
    public static JavaScriptSerializer Codec() {
        return new JavaScriptSerializer { MaxJsonLength=32*1024*1024, RecursionLimit=100 };
    }
    public static Json Read(string value) { return Codec().Deserialize<Json>(value); }
    public static string Stringify(object value) { return Codec().Serialize(value); }
    public static string Text(this Json o,string key,string fallback="") {
        object v;
        return o!=null && o.TryGetValue(key,out v) && v!=null ? Convert.ToString(v,CultureInfo.InvariantCulture) : fallback;
    }
    public static Json Obj(this Json o,string key) {
        object v;
        return o!=null && o.TryGetValue(key,out v) ? v as Json : null;
    }
    public static object[] Items(this Json o,string key) {
        object v;
        return o!=null && o.TryGetValue(key,out v) && v is System.Collections.IEnumerable ?
            ((System.Collections.IEnumerable)v).Cast<object>().ToArray() : new object[0];
    }
    public static double Number(this Json o,string key) { return Convert.ToDouble(o[key],CultureInfo.InvariantCulture); }
    public static double Parse(string s) {
        double v;
        if(!Double.TryParse(s,NumberStyles.Float,CultureInfo.InvariantCulture,out v)||Double.IsInfinity(v)||Double.IsNaN(v))
            throw new ArgumentException("Enter a finite number using a decimal point.");
        return v;
    }
    public static string F(double x) { return x.ToString("0.#########",CultureInfo.InvariantCulture); }
    public static Point3D Point(this Json o,string key) {
        var a=o.Items(key);
        return new Point3D(Convert.ToDouble(a[0]),Convert.ToDouble(a[1]),Convert.ToDouble(a[2]));
    }
    public static string Local(string path) { return Path.Combine(AppDomain.CurrentDomain.BaseDirectory,path); }
    public static readonly Encoding Utf8=new UTF8Encoding(false,true);
    public static string Load(string path,int limit=1048576) {
        if(new FileInfo(path).Length>limit) throw new IOException("File exceeds the "+limit+" byte input limit.");
        return File.ReadAllText(path,Utf8);
    }
    // Always publish complete bytes. A changed file on disk must be reviewed before saving.
    public static void Save(string file,string value,bool replace) {
        string stage=Path.Combine(Path.GetDirectoryName(Path.GetFullPath(file)),Guid.NewGuid().ToString("N")+".tmp");
        try {
            using(var f=new FileStream(stage,FileMode.CreateNew,FileAccess.Write,FileShare.None)){
                var bytes=Utf8.GetBytes(value); f.Write(bytes,0,bytes.Length); f.Flush(true);
            }
            if(replace) File.Replace(stage,file,null); else File.Move(stage,file);
        } finally { if(File.Exists(stage)) File.Delete(stage); }
    }
    public static void Copy(string from,string to) {
        using(var source=File.OpenRead(from))
        using(var dest=new FileStream(to,FileMode.CreateNew,FileAccess.Write,FileShare.None)){
            try {source.CopyTo(dest);dest.Flush(true);}
            catch {dest.Close();File.Delete(to);throw;}
        }
    }
}
sealed class Engine : IDisposable {
    public readonly string Root=Path.Combine(Path.GetTempPath(),"AxiomStudio",Guid.NewGuid().ToString("N"));
    public readonly string Exe=Data.Local("axiom.exe");
    readonly object gate=new object();
    Process current;
    bool stopped;
    public Engine() { Directory.CreateDirectory(Root); }
    public string Fresh(string ext) { return Path.Combine(Root,Guid.NewGuid().ToString("N")+ext); }
    public string Input(string text,string ext) {
        var path=Fresh(ext); File.WriteAllText(path,text,Data.Utf8);return path;
    }
    static string Quote(string s) {
        if(s.IndexOfAny(new[]{'"','\r','\n','\0'})>=0||s.EndsWith("\\")) throw new ArgumentException("Invalid argument.");
        return "\""+s+"\"";
    }
    ProcessStartInfo StartInfo(IEnumerable<string> args) {
        return new ProcessStartInfo(Exe,String.Join(" ",args.Select(Quote))) {
            WorkingDirectory=Root,UseShellExecute=false,CreateNoWindow=true
        };
    }
    public void Begin(){ lock(gate){stopped=false;} }
    public void CheckCancelled(){ lock(gate){if(stopped)throw new OperationCanceledException();} }
    public void Cancel(){
        lock(gate){
            stopped=true;
            if(current!=null)try {if(!current.HasExited) current.Kill();}catch(InvalidOperationException){}
        }
    }
    public Json Run(params string[] args) {
        var info=StartInfo(args.Concat(new[]{"--json"}));
        info.RedirectStandardOutput=info.RedirectStandardError=true;
        info.StandardOutputEncoding=info.StandardErrorEncoding=Encoding.UTF8;
        using(var p=new Process{StartInfo=info}){
            lock(gate){
                if(stopped)throw new OperationCanceledException();
                if(current!=null)throw new InvalidOperationException("An engine job is already running.");
                p.Start();current=p;
            }
            try {
                var output=p.StandardOutput.ReadToEndAsync(); var error=p.StandardError.ReadToEndAsync();
                if(!p.WaitForExit(args[0]=="render"?1800000:120000)) {
                    p.Kill();p.WaitForExit(); throw new TimeoutException("Axiom reached the time limit. Reduce the workload.");
                }
                Task.WaitAll(output,error);
                if(stopped)throw new OperationCanceledException();
                if(String.IsNullOrWhiteSpace(output.Result))throw new IOException("Engine did not return a report. "+error.Result);
                var doc=Data.Read(output.Result);
                if(p.ExitCode!=0 || doc.Text("status")=="error"){
                    var d=doc.Obj("diagnostic");var span=d.Obj("span");
                    throw new InvalidDataException((span==null?"":"Line "+span.Text("line")+", column "+span.Text("column")+"   ")+
                        d.Text("code","Axiom")+"   "+d.Text("message","The engine rejected this operation. "+error.Result));
                }
                return doc;
            } finally { lock(gate){current=null;} }
        }
    }
    public Scene Evaluate(string source) {
        if(Data.Utf8.GetByteCount(source)>1048576)throw new InvalidDataException("Model exceeds 1 MiB.");
        if(String.IsNullOrWhiteSpace(source))return new Scene();
        var file=Input(source,".ax");var obj=Fresh(".obj");
        try{
            var report=Run("export",file,"--out",obj);
            return Scene.Decode(report,obj);
        }finally { File.Delete(file);File.Delete(obj); }
    }
    public Process Launch(string file,string clip) {
        var args=new List<string>{"preview",file,"--width","1080","--height","720","--samples","4"};
        if(clip!=null)args.AddRange(new[]{"--motion",clip});
        return Process.Start(StartInfo(args));
    }
    public void Dispose(){
        Cancel();
        try{
            // Only the flat files of this private session, never project or output directories.
            foreach(var f in Directory.GetFiles(Root)) File.Delete(f);
            Directory.Delete(Root);
        }catch(IOException){}catch(UnauthorizedAccessException){}
    }
}

sealed class Part {
    public string Name,Slot;
    public Point3D Lower,Upper;
    public Point3D Center {get{return Lower+(Upper-Lower)*.5;}}
    public Json Stats;
    public MeshGeometry3D Mesh;
    public GeometryModel3D Display;
    public Material Paint;
    public System.Windows.Media.Color Color;
}

sealed class Scene {
    public List<Part> Parts=new List<Part>();
    public Rect3D Box=Rect3D.Empty;
    public Json Report=new Json();
    public int Triangles;
    public Part Find(string name){return Parts.FirstOrDefault(p=>p.Name==name);}
    // This is the private Axiom OBJ stream, with positive indices and world-space positions in metres.
    public static Scene Decode(Json report,string path){
        var scene=new Scene{Report=report,Triangles=Convert.ToInt32(report["triangles"])};
        var parts=report.Items("parts").Cast<Json>().ToDictionary(x=>x.Text("name"));
        if(scene.Triangles>350000||parts.Count>1500||new FileInfo(path).Length>128*1024*1024)
            throw new InvalidDataException("Studio viewport limit is 350,000 triangles and 1,500 parts. Simplify the model first.");
        var points=new List<Point3D>(); int faces=0,baseVertex=0;
        Part part=null;
        foreach(string line in File.ReadLines(path)){
            if(line.StartsWith("#")||line.Length==0)continue;
            var v=line.Split(' ');
            if(v[0]=="o"){
                Json stats=parts[v[1]],bounds=stats.Obj("bounds"),counts=stats.Obj("material_triangles");
                part=new Part{Name=v[1],Stats=stats,Mesh=new MeshGeometry3D(),Lower=bounds.Point("min"),Upper=bounds.Point("max"),
                    Slot=counts.OrderByDescending(kv=>Convert.ToInt32(kv.Value)).First().Key};
                scene.Box.Union(part.Lower);scene.Box.Union(part.Upper);
                scene.Parts.Add(part);baseVertex=points.Count;
            }else if(v[0]=="v"){
                points.Add(new Point3D(Data.Parse(v[1]),Data.Parse(v[2]),Data.Parse(v[3])));
            }else if(v[0]=="f"&&v.Length==4){
                int start=part.Mesh.Positions.Count;
                for(int i=1;i<=3;i++){
                    int idx=int.Parse(v[i])-1;
                    if(idx<baseVertex)throw new InvalidDataException("Cross-part index.");
                    part.Mesh.Positions.Add(points[idx]);part.Mesh.TriangleIndices.Add(start+i-1);
                }
                faces++;
            }else throw new InvalidDataException("Unsupported mesh record.");
        }
        if(faces!=scene.Triangles||parts.Count!=scene.Parts.Count)throw new InvalidDataException("Incomplete engine mesh.");
        foreach(var p in scene.Parts) {
            if(p.Mesh.Positions.Count!=p.Stats.Number("triangles")*3)throw new InvalidDataException("Unexpected face count.");
            p.Mesh.Freeze();
        }
        return scene;
    }
}
}
