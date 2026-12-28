using System;
using System.Linq;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Media.Media3D;
using System.Collections.Generic;
using Json=System.Collections.Generic.Dictionary<string,object>;

namespace AxiomStudio {
partial class Studio {
    sealed partial class TravelReview {
        readonly List<Action<double>> driven=new List<Action<double>>();
        void BindRack(Scene scene,Part part,GeometryModel3D mesh){
            int group=Result.Group(part.Name);
            if(group<=0)return;
            var body=Result.Bodies[group];
            if(!body.ContainsKey("rack_deg_per_mm"))return;
            var rotation=new AxisAngleRotation3D(body.Point("axis")-new Point3D(),0);
            mesh.Transform=new RotateTransform3D(rotation,scene.Find(body.Text("pivot_part")).Center);
            driven.Add(mm=>{
                double k=body.Number("rack_deg_per_mm");
                double end=1000*(proposed?Result.Goal:Result.Current);
                rotation.Angle=Get<CheckBox>("ReturnStroke").IsChecked==true?
                    Math.Sign(k)*Math.Min(Math.Abs(k)*end,Math.Abs(k)*mm+TravelStudy.Play(body)):mm*k;
            });
        }
        Json Witness {get{return Result.Evidence.Obj("continuous").Obj("joint_contact");}}
        static Vector3D Shift(Json pair,string field){
            var x=pair.Items(field);
            return new Vector3D(Convert.ToDouble(x[0])/1000,Convert.ToDouble(x[1])/1000,Convert.ToDouble(x[2])/1000);
        }
        bool CanIndex(Json pair){
            return pair.ContainsKey("other_angle_deg")&&Result.PhaseGroup(pair)>=0;
        }
        // When comparing the two designs, preserve the absolute carriage
        // coordinate wherever their travel intervals overlap.
        bool shafts;
        void ComparePose(bool after){
            double position=Result!=null&&Result.Indexed>=0&&progress.IsEnabled?
                (proposed?Result.Goal:Result.Current)*progress.Value:-1;
            Show(after);
            if(position>=0)progress.Value=Math.Min(1,position/(after?Result.Goal:Result.Current));
        }
        Json OriginalCrossing {get{return Result.Evidence.Obj("phase_repair").Obj("original_conflict").Obj("joint_contact");}}
        string ShaftNote(){
            if(Result.HasPlay)return "Switch between forward and return travel to inspect lost motion. The shafts are kinematic followers.";
            var rejected=Result.Evidence.Obj("phase_repair").Items("attempts").Cast<Json>()
                .FirstOrDefault(t=>t.Text("nominal_status")=="verified"&&t.Text("code")=="ANGULAR_CONFLICT"&&t.Obj("joint_contact").ContainsKey("other_zero_deg"));
            if(rejected==null)return "Switch Original and Proposed to compare the shafts at the same travel where possible.";
            var hit=rejected.Obj("joint_contact");
            return Num(rejected.Number("angle_deg"))+"° passed nominally. At "+Num(hit.Number("rack_mm"))+
                " mm it collided with shaft offsets of "+Num(hit.Number("zero_deg"))+"° and "+
                Num(hit.Number("other_zero_deg"))+
                "°. Playback uses zero offsets.";
        }
        bool OnShaft(Part p){
            var hit=OriginalCrossing;
            int group=Result.Group(p.Name);
            return group==(int)hit.Number("hinge_group")||group==(int)hit.Number("other_group");
        }
        void FrameShafts(){
            // Bound all rotations of both shafts, keeping the same camera for
            // the original geometry and the proposed indexed attachments.
            var bounds=Rect3D.Empty;
            foreach(var part in app.scene.Parts.Where(OnShaft)){
                var body=Result.Bodies[Result.Group(part.Name)];
                Point3D hub=app.scene.Find(body.Text("pivot_part")).Center;
                double radius=part.Mesh.Positions.Max(p=>new Vector(p.X-hub.X,p.Z-hub.Z).Length);
                bounds.Union(new Point3D(hub.X-radius,part.Lower.Y,hub.Z-radius));
                bounds.Union(new Point3D(hub.X+radius,part.Upper.Y,hub.Z+radius));
            }
            double width=1.14*Math.Max(bounds.SizeX,bounds.SizeZ*view.ActualWidth/view.ActualHeight);
            var center=bounds.Location+new Vector3D(bounds.SizeX,bounds.SizeY,bounds.SizeZ)*.5;
            double height=Math.Max(.01,width+bounds.SizeY);
            view.Camera=new OrthographicCamera(center+new Vector3D(0,height,0),new Vector3D(0,-1,0),
                new Vector3D(0,0,-1),width){NearPlaneDistance=.00001,FarPlaneDistance=2*height};
        }
        void ShowConflict(Json pair){
            Label("WitnessCaption").Text=pair.ContainsKey("edge_part")?
                "Edge of "+pair.Text("edge_part")+" crosses a face of "+pair.Text("face_part"):
                "Rotated vertex inside the gold part";
            Button("Proposed").Content="Collision pose";Button("Proposed").IsEnabled=true;
            Label("Measurements").Text=(pair.Text("stroke")=="return"?"Return   /   ":"")+pair.Text("hinge")+"   "+Num(pair.Number("angle_deg"))+"°"+
                (pair.ContainsKey("other_angle_deg")?"     /     "+pair.Text("other_hinge")+"   "+Num(pair.Number("other_angle_deg"))+"°":"")+
                (pair.ContainsKey("rack_mm")?"       /       Carriage   "+Num(pair.Number("rack_mm"))+" mm":"");
            Label("Ranges").Text="Red   "+pair.Items("parts")[0]+"       /       Gold   "+pair.Items("parts")[1]+
                "       /       "+(pair.Text("linked")=="True"?"Linked motion":"Independent joint positions");
            Label("Footnote").Text=CanIndex(pair)?
                "The ring marks an edge crossing. Allow a phase change to try a different arm orientation on its shaft.":
                Result.Evidence.Obj("continuous").Items("hinge_shifts_mm").Length>0?
                "To try a repair, allow a hinge shift, set its maximum distance and find a redesign again.":
                "The affected parts overlap at this position. The current project is unchanged.";
            Show(true);
        }
        void ConflictPose(Part part,GeometryModel3D mesh){
            var pair=Witness;var parts=pair.Items("parts");
            int group=Result.Group(part.Name),other=Result.Group(parts[1].ToString());
            if(group==Convert.ToInt32(pair["hinge_group"])){
                var body=Result.Bodies[group];
                mesh.Transform=new RotateTransform3D(new AxisAngleRotation3D(body.Point("axis")-new Point3D(),pair.Number("angle_deg")),
                    new Point3D()+Shift(pair,"pivot_mm"));
            }else if(group==other&&pair.ContainsKey("other_angle_deg")){
                var body=Result.Bodies[group];
                mesh.Transform=new RotateTransform3D(new AxisAngleRotation3D(body.Point("axis")-new Point3D(),pair.Number("other_angle_deg")),
                    new Point3D()+Shift(pair,"other_pivot_mm"));
            }else if(group==other&&group>=0)mesh.Transform=new TranslateTransform3D(Shift(pair,"second_translation_mm"));
            else if(group==0&&pair.ContainsKey("rack_mm"))mesh.Transform=new TranslateTransform3D(Result.Axis*(pair.Number("rack_mm")/1000));
            else if(part.Name==Result.Stop)mesh.Transform=new TranslateTransform3D(Shift(pair,"stop_offset_mm"));
            else if(group>0&&Result.Bodies[group].ContainsKey("rack_deg_per_mm")){
                var body=Result.Bodies[group];
                double angle=pair.ContainsKey("rack_mm")?pair.Number("rack_mm")*body.Number("rack_deg_per_mm"):0;
                mesh.Transform=new RotateTransform3D(new AxisAngleRotation3D(body.Point("axis")-new Point3D(),angle),
                    Result.ConflictScene.Find(body.Text("pivot_part")).Center);
            }
            mesh.Material=new DiffuseMaterial(B(part.Name==parts[0].ToString()?"#EC4829":"#AAFFC64A"));
        }
        void FocusConflict(){
            var pair=Witness;
            var hinge=Result.Bodies[Convert.ToInt32(pair["hinge_group"])];
            var center=new Point3D()+Shift(pair,"pivot_mm");
            var point=new Point3D()+Shift(pair,"contact_point_mm");
            var eye=hinge.Point("axis")-new Point3D();eye.Normalize();
            var up=eye.Y!=0?new Vector3D(0,0,-1):new Vector3D(0,1,0);
            double extent=Math.Max(1,app.scene.Box.SizeX+app.scene.Box.SizeY+app.scene.Box.SizeZ);
            double radius=Math.Max(.001,(point-center).Length);
            view.Camera=new OrthographicCamera(point+eye*extent,-eye,up,
                radius*Math.Max(1,view.ActualWidth/view.ActualHeight)){NearPlaneDistance=.00001,FarPlaneDistance=extent*2};
        }
    }
}
}
