use axiom_field::Metric;
use axiom_language::Session;
const SOURCE: &str = "param r=24mm
param precision=3mm
param slot=2
param dx=12mm
ball=sdf_sphere(r)
blend=smooth_union(ball,translate(ball,dx,0,0),6mm)
value=field_value(ball,0,0,0)
solid=to_mesh(blend,precision)|material(slot)";
#[test]
fn cache_retains_reports_and_rejects_failed_edits() {
    let mut s = Session::new(SOURCE).unwrap();
    assert_eq!(
        s.current().bindings["ball"].field_metric,
        Some(Metric::SignedDistance)
    );
    assert_eq!(
        s.current().bindings["blend"].field_metric,
        Some(Metric::Implicit)
    );
    assert_eq!(s.current().bindings["value"].value, Some(-0.024));
    let old = s.current().parts[0].mesh.clone();
    let cached = s.edit(&[("slot", "3")]).unwrap();
    assert!(old.shares_geometry(&cached.parts[0].mesh));
    assert_eq!(cached.conversions["solid"].len(), 1);
    assert_eq!(cached.profile.generated_triangles, 0);
    assert!(s.edit(&[("precision", "0mm"), ("r", "30mm")]).is_err());
    assert_eq!(s.revision(), 1);
    s.save_checkpoint("before").unwrap();
    let new = s.edit(&[("dx", "20mm")]).unwrap();
    let fresh = Session::with_settings(SOURCE, &[("slot", "3"), ("dx", "20mm")]).unwrap();
    assert_eq!(
        new.parts[0].mesh.positions(),
        fresh.current().parts[0].mesh.positions()
    );
    assert_eq!(
        new.parts[0].mesh.triangles(),
        fresh.current().parts[0].mesh.triangles()
    );
    assert!(!old.shares_geometry(&new.parts[0].mesh));
    assert!(
        s.restore_checkpoint("before").unwrap().parts[0]
            .mesh
            .shares_geometry(&old)
    );
}
#[test]
fn type_errors_are_explicit() {
    for src in [
        "a=to_mesh(box(1),0.1)",
        "a=to_mesh(sdf_sphere(1),10deg)",
        "a=sdf_sphere(1)\nemit(a)",
        "param f=sdf_sphere(1)\na=box(1)",
        "a=union(sdf_sphere(1),box(1))",
        "a=to_mesh(sdf_plane(0,1,0,0),0.1)",
        "a=to_mesh(scale(sdf_sphere(1),1,2,3),0.1)",
        "a=to_mesh(sdf_sphere(1),1e-9)",
    ] {
        assert!(Session::new(src).is_err(), "{src}")
    }
}
#[test]
fn explicit_remesh_and_parametric_assembly() {
    let s = Session::new(
        "box1=box(50mm)
        field=to_field(box1)
        piece=to_mesh(field,4mm)
        slab=bezier_panel(1m,1m,5mm,1mm,1mm,1mm,1mm,1mm,1mm,1mm,1mm,1mm,1mm,1mm,1mm,1mm,1mm,1mm,1mm)
        vase=bezier_lathe(5mm,0,0,30mm,0,30mm,70mm,0,70mm)
        pin(slab,0,0,0)
        mate(piece,bottom,slab,top,0,2mm,0)
        pin(vase,20cm,0,0)
        emit(piece,slab,vase)",
    )
    .unwrap();
    let e = s.current();
    assert_eq!(e.conversions.len(), 4);
    assert_eq!(e.conversions["field"][0].method, "screened_mesh_distance");
    assert_eq!(e.parts.len(), 3);
    assert!(e.scene.solve.max_hard_error_m < 1e-9);
    assert!(e.parts.iter().all(|p| p.mesh.inspect().passes_basic_checks));
}
#[test]
fn spline_signatures_and_weight_rollback() {
    let mut session = Session::new(
        "param w=0.7071067811865476
    ball=nurbs_lathe(0.5mm,2,5, 0,-30mm,1,30mm,-30mm,w,30mm,0,1,30mm,30mm,w,0,30mm,1,
        0,0,0,0.5,0.5,1,1,1)
    cup=bspline_lathe(1mm,3,0,0,12mm,0,18mm,32mm,0,32mm)|translate(60mm,0,0)
    vase=catmull_lathe(1mm,0,0,14mm,2mm,11mm,32mm,0,37mm)|translate(-60mm,0,0)",
    )
    .unwrap();
    assert_eq!(session.current().conversions.len(), 3);
    assert!(session.edit(&[("w", "0")]).is_err());
    assert!(session.edit(&[("w", "2mm")]).is_err());
    assert_eq!(session.revision(), 0);
    assert!(session.edit(&[("w", "1")]).is_ok());
    for src in [
        "a=nurbs_lathe(1mm,2,4,1,2,3)",
        "a=bspline_lathe(1mm,2.5,0,0,1,0,1,1,0,1)",
    ] {
        assert!(Session::new(src).is_err());
    }
}
