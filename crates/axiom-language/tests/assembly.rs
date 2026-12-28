use axiom_geometry::Point;
use axiom_language::{Session, parse};

#[test]
fn rotation_replay_follows_ancestor_edits_clearance_rollback_and_history() {
    let src = "param yaw=0deg
param gap=1m
assembly(module,turn,reach)
base=box(0.2)
orient(base,0,0,0)
pin(base,0,0,0)
arm=box(0.05,reach,0.05)
hinge(arm,bottom,base,top,z,turn)
end()
place(module,a,root,0,0,0,35deg,300mm)
place(module,b,root,3,0,0,30deg,300mm)
orient(a,0,yaw,0)
clearance(a__arm,b__arm,gap)";
    let mut s = Session::new(src).unwrap();
    let other_base = s.current().parts[2].mesh.clone();
    let other = s.current().parts[3].mesh.clone();
    s.save_checkpoint("start").unwrap();
    let changes = [
        ("a__reach", "480mm"),
        ("yaw", "20deg"),
        ("a__turn", "24deg"),
    ];
    for (i, change) in changes.iter().enumerate() {
        let edited = s.edit(&[*change]).unwrap();
        let fresh = Session::with_settings(src, &changes[..=i]).unwrap();
        let expected = fresh.current();
        assert_eq!(edited.profile.rotation_components, 2);
        assert_eq!(
            edited.profile.reused_rotation_components,
            if i == 0 { 2 } else { 1 }
        );
        assert_eq!(edited.profile.reused_placements, if i == 1 { 2 } else { 3 });
        assert!(edited.parts[2].mesh.shares_geometry(&other_base));
        assert!(edited.parts[3].mesh.shares_geometry(&other));
        assert_eq!(
            edited.scene.rotation.residuals_rad,
            expected.scene.rotation.residuals_rad
        );
        assert_eq!(edited.scene.solve.residuals, expected.scene.solve.residuals);
        assert!(edited.scene.rotation.max_error_rad < 1e-9);
        assert!(edited.scene.solve.max_hard_error_m < 1e-9);
        for (part, reference) in edited.parts.iter().zip(&expected.parts) {
            assert_eq!(part.mesh.positions(), reference.mesh.positions());
            assert_eq!(part.mesh.labels(), reference.mesh.labels());
        }
        let f64_gap = edited.scene.clearances[0].query.solid_distance_m;
        let rounded = edited.scene.check_f32_clearance(&edited.parts).unwrap();
        assert!(f64_gap >= 1. && rounded[0].query.solid_distance_m >= 1.);
        assert!((f64_gap - rounded[0].query.solid_distance_m).abs() < 1e-6);
    }
    let keep = s.current().parts[1].mesh.clone();
    assert_eq!(
        s.edit(&[("a__turn", "110deg"), ("gap", "6m")])
            .unwrap_err()
            .code,
        "CONFLICT"
    );
    assert_eq!(s.revision(), 3);
    assert!(s.current().parts[1].mesh.shares_geometry(&keep));
    assert!(s.undo() && s.redo());
    assert!(s.current().parts[1].mesh.shares_geometry(&keep));
    let edit = s.edit(&[("a__reach", "420mm")]).unwrap();
    assert_eq!(edit.profile.reused_rotation_components, 2);
    s.restore_checkpoint("start").unwrap();
    let reset = s.edit(&[("a__reach", "480mm")]).unwrap();
    assert_eq!(reset.profile.reused_rotation_components, 2);
    let expected = Session::with_settings(src, &changes[..1]).unwrap();
    assert_eq!(
        reset.parts[1].mesh.positions(),
        expected.current().parts[1].mesh.positions()
    );
}

#[test]
fn angular_conflict_does_not_change_previous_snapshot() {
    let mut session =
        Session::new("param turn=0deg\na=box(1)\norient(a,0,turn,0)\nparallel(a,x,root,x)")
            .unwrap();
    let e = session.edit(&[("turn", "30deg")]).unwrap_err();
    assert_eq!(e.code, "CONFLICT");
    assert!(!e.rotation.unwrap().converged);
    assert_eq!(session.revision(), 0);
    assert!(session.current().scene.rotation.converged);
}

#[test]
fn clearance_cache_respects_both_frame_and_threshold_changes() {
    let mut s=Session::new("param power=1\nparam min=10mm\nparam turn=0deg\nfinish(2,1,0.6,0.3,0.35,0,power)\na=box(1)\nb=box(1)|material(2)\npin(a,0,0,0)\npin(b,2,0,0)\norient(b,0,turn,0)\nclearance(a,b,min)").unwrap();
    let edited = s.edit(&[("power", "2")]).unwrap();
    assert!(edited.scene.clearances[0].reused);
    assert_eq!(edited.profile.generated_triangles, 0);
    assert_eq!(edited.finishes[&2].emission, 2.);
    let q = &s.edit(&[("turn", "45deg")]).unwrap().scene.clearances[0];
    assert!(!q.reused);
    assert!((q.query.solid_distance_m - 1.5 + 0.5f64.sqrt()).abs() < 1e-9);
    assert_eq!(s.edit(&[("min", "1m")]).unwrap_err().code, "CONFLICT");
    assert_eq!(s.revision(), 2);
}

const RACK: &str = "param span=0.5m
assembly(module,width)
panel=box(width,0.2,0.2)
part(panel,panel,root)
pin(panel,width,0,0)
tab=box(0.02)
mate(tab,center,panel,right)
end()
assembly(rack,size)
place(module,upper,root,0,1,0,size)
place(module,lower,root,0,0,0,size)
end()
place(rack,a,root,1,0,0,span)
place(rack,b,root,0,0,2,span)
orient(b,0,90deg,0)";

#[test]
fn nested_templates_inherit_override_and_reuse() {
    let mut s = Session::new(RACK).unwrap();
    let out = s.current();
    assert_eq!(out.parts.len(), 8);
    assert_eq!(
        out.scene.entities["a__upper"].prototype.as_deref(),
        Some("module")
    );
    assert_eq!(out.scene.entities["a__upper__tab"].parent, "a__upper");
    assert_eq!(out.scene.entities["b__upper__panel"].category, "panel");
    assert!(
        out.scene.entities["b__upper__tab"]
            .world
            .distance(Point::new(0., 1., 1.25))
            < 1e-9
    );
    let keep = out.parts[4].mesh.clone();
    let out = s.edit(&[("a__upper__width", "0.6m")]).unwrap();
    assert!(out.parts[4].mesh.shares_geometry(&keep));
    assert!(
        out.scene.entities["a__upper__panel"]
            .world
            .distance(Point::new(1.6, 1., 0.))
            < 1e-9
    );
    assert_eq!(out.profile.rebuilt, ["a__upper__width", "a__upper__panel"]);
    let out = s.edit(&[("span", "700mm")]).unwrap();
    assert_eq!(out.bindings["a__upper__width"].value, Some(0.6));
    assert_eq!(out.bindings["b__lower__width"].value, Some(0.7));
    assert!(s.edit(&[("a__size", "1deg")]).is_err());
    assert!(s.undo() && s.redo());
}
#[test]
fn reject_template_recursion_and_bad_arity() {
    for src in [
        "assembly(t,w)\nplace(t,x,root,0,0,0,w)\nend()",
        "assembly(t,w)\nx=box(w)\nend()\nplace(t,a,root,0,0,0)",
        "assembly(t,w)\nx=box(w)",
    ] {
        assert!(parse(src).is_err());
    }
}

#[test]
fn nearest_surfaces_overlap_containment_and_rollback() {
    for size in [1., 4.] {
        let src = format!("a=box({size})\nb=box(1)\npin(a,0,0,0)\nclearance(a,b,5mm)");
        let out = parse(&src).unwrap().evaluate_detailed().unwrap();
        let c = &out.scene.clearances[0];
        assert!((c.query.solid_distance_m - 0.005).abs() < 1e-9);
        assert!(c.iterations > 0);
    }
    let src = "param x=1.03m\na=box(1)\nb=box(1)\npin(a,0,0,0)\npin(b,x,0,0)\nclearance(a,b,2cm)";
    let mut session = Session::new(src).unwrap();
    let err = session.edit(&[("x", "1.01m")]).unwrap_err();
    assert_eq!(err.code, "CONFLICT");
    assert_eq!(session.revision(), 0);
    assert!(
        session
            .current()
            .scene
            .check_f32_clearance(&session.current().parts)
            .is_ok()
    );
}
#[test]
fn diagonal_and_cavity_clearance_are_surface_queries() {
    let src = "a=box(1)\nb=box(1)\npin(a,0,0,0)\nsoft(1) pin(b,1.1,0,1.1)\nclearance(a,b,0.2)";
    let out = parse(src).unwrap().evaluate_detailed().unwrap();
    let t = out.scene.entities["b"].world;
    assert!((t.x - 1. - 0.2 / 2f64.sqrt()).abs() < 1e-8 && (t.x - t.z).abs() < 1e-8);
    let src = "a=torus(2,0.3,24,12)\nb=box(1)\npin(a,0,0,0)\npin(b,0,0,0)\nclearance(a,b,0.5)";
    let out = parse(src).unwrap().evaluate_detailed().unwrap();
    assert!(out.scene.clearances[0].query.surface_distance_m > 0.9);
}
#[test]
fn rounded_clearance_loss_detected() {
    let src = "a=box(1)\nb=box(1)\npin(a,1000,0,0)\npin(b,1001.00002,0,0)\nclearance(a,b,0.00001)";
    let out = parse(src).unwrap().evaluate_detailed().unwrap();
    assert!(out.scene.check_f32_clearance(&out.parts).is_err());
}

#[test]
fn hinge_moves_anchor_and_rotated_ground() {
    let src = "param t=90deg
base=box(1)
arm=box(2,0.2,0.2)
anchor(arm,joint,-1,0,0)
orient(base,0,0,0)
pin(base,0,0,0)
hinge(arm,joint,base,top,z,t)";
    let mut s = Session::new(src).unwrap();
    let arm = &s.current().scene.entities["arm"];
    assert!((arm.world - Point::Y * 1.5).length() < 1e-9);
    assert!(arm.world_anchor("joint").unwrap().distance(Point::Y * 0.5) < 1e-9);
    let old = s.current().parts[1].mesh.clone();
    let new = s.edit(&[("t", "0deg")]).unwrap();
    assert!(!old.shares_geometry(&new.parts[1].mesh));
    assert!(
        new.scene.entities["arm"]
            .world
            .distance(Point::new(1., 0.5, 0.))
            < 1e-9
    );
    let p = parse("x=box(2,1,1)\norient(x,0,0,45deg)\nground(x)")
        .unwrap()
        .evaluate()
        .unwrap();
    assert!(p[0].mesh.bounds().unwrap().min.y.abs() < 1e-9);
}

#[test]
fn world_orientation_and_concentric_constraint() {
    let src = "a=cylinder(1,2)
b=cylinder(0.2,0.3)
orient(a,0,0,90deg)
pin(a,2,3,4)
concentric(b,y,a,y)
align(b,center,a,center,x,3)";
    let out = parse(src).unwrap().evaluate_detailed().unwrap();
    let b = &out.scene.entities["b"];
    assert!(b.world.distance(Point::new(5., 3., 4.)) < 1e-9);
    assert!((b.world_rotation * Point::Y + Point::X).length() < 1e-9);
    assert_eq!(out.scene.rotation.degrees_of_freedom, 1);
    assert!(
        parse(&format!("{src}\norient(b,0,0,0)"))
            .unwrap()
            .evaluate()
            .is_err()
    );
}
#[test]
fn axis_constraints_and_units() {
    for (rule, a) in [
        ("parallel(a,x,root,y)", 0_f64),
        ("perpendicular(a,y,root,y)", 90.),
        ("angle(a,y,root,y,25deg)", 25.),
    ] {
        let e = parse(&format!("a=box(1)\n{rule}"))
            .unwrap()
            .evaluate_detailed()
            .unwrap();
        let axis = if a == 0. { Point::X } else { Point::Y };
        assert!(
            ((e.scene.entities["a"].world_rotation * axis).dot(Point::Y) - a.to_radians().cos())
                .abs()
                < 1e-9
        );
    }
    assert!(
        parse("a=box(1)\norient(a,1m,0,0)")
            .unwrap()
            .evaluate()
            .is_err()
    );
}

#[test]
fn four_bar_checks_every_clearance_and_rejects_blocked_motion() {
    let src = include_str!("../../../examples/pivot.ax");
    let mut s = Session::new(src).unwrap();
    let base = s.current().parts[0].mesh.clone();
    s.save_checkpoint("rest").unwrap();
    for (angle, length) in [(30, 100), (90, 110), (150, 110)] {
        let turn = format!("{angle}deg");
        let pitch = format!("{length}mm");
        let settings = [("lift", turn.as_str()), ("reach", pitch.as_str())];
        let edit = s.edit(&settings).unwrap();
        let fresh = Session::with_settings(src, &settings).unwrap();
        let reference = fresh.current();
        let a = (angle as f64).to_radians();
        let center = Point::new(a.cos(), a.sin(), 0.) * (length as f64 / 1000.);
        assert!(edit.scene.entities["bridge"].world.distance(center) < 1e-12);
        assert_eq!(edit.scene.solve.residuals, reference.scene.solve.residuals);
        assert_eq!(
            edit.scene.rotation.residuals_rad,
            reference.scene.rotation.residuals_rad
        );
        assert!(
            edit.scene.rotation.max_error_rad < 1e-9 && edit.scene.solve.max_hard_error_m < 1e-9
        );
        assert_eq!(edit.parts.len(), 8);
        assert_eq!(edit.parts[0].mesh.positions(), base.positions());
        for (part, want) in edit.parts.iter().zip(&reference.parts) {
            assert_eq!(part.mesh.positions(), want.mesh.positions());
            assert_eq!(part.mesh.triangles(), want.mesh.triangles());
        }
        let rounded = edit.scene.check_f32_clearance(&edit.parts).unwrap();
        assert_eq!((edit.scene.clearances.len(), rounded.len()), (28, 28));
        for ((f, d), other) in edit
            .scene
            .clearances
            .iter()
            .zip(rounded)
            .zip(&reference.scene.clearances)
        {
            assert_eq!(f.query.solid_distance_m, other.query.solid_distance_m);
            assert!(
                f.query.solid_distance_m >= f.minimum_m && d.query.solid_distance_m >= f.minimum_m
            );
        }
    }
    let saved = s.current().parts[1].mesh.clone();
    for changes in [
        [("lift", "0deg"), ("reach", "100mm")],
        [("lift", "45deg"), ("bore", "4.25mm")],
    ] {
        assert_eq!(s.edit(&changes).unwrap_err().code, "CONFLICT");
        assert_eq!(s.revision(), 3);
        assert!(s.current().parts[1].mesh.shares_geometry(&saved));
    }
    assert!(s.undo() && s.redo());
    assert!(s.current().parts[1].mesh.shares_geometry(&saved));
    let restored = s.restore_checkpoint("rest").unwrap();
    assert_eq!(
        restored.parts[1].mesh.positions(),
        Session::new(src).unwrap().current().parts[1]
            .mesh
            .positions()
    );
}

#[test]
fn driven_crank_changes_branch_and_rejects_bad_closures_atomically() {
    let src = include_str!("../../../examples/rocker.ax");
    let mut s = Session::new(src).unwrap();
    let base = s.current().parts[0].mesh.clone();
    s.save_checkpoint("start").unwrap();
    for (angle, side, crank) in [(0, 1, 42), (180, -1, 46), (360, 1, 46)] {
        let drive = format!("{angle}deg");
        let branch = side.to_string();
        let pitch = format!("{crank}mm");
        let changes = [
            ("drive", drive.as_str()),
            ("branch", branch.as_str()),
            ("crank", pitch.as_str()),
        ];
        let edit = s.edit(&changes).unwrap();
        let fresh = Session::with_settings(src, &changes).unwrap();
        let expected = fresh.current();
        assert_eq!(edit.scene.solve.residuals, expected.scene.solve.residuals);
        assert_eq!(
            edit.scene.rotation.residuals_rad,
            expected.scene.rotation.residuals_rad
        );
        assert_eq!(edit.scene.solve.redundant_equalities, 3);
        assert!(
            edit.scene.rotation.max_error_rad < 1e-9 && edit.scene.solve.max_hard_error_m < 1e-9
        );
        assert_eq!(edit.parts[0].mesh.positions(), base.positions());
        for (p, q) in edit.parts.iter().zip(&expected.parts) {
            assert_eq!(p.mesh.positions(), q.mesh.positions());
            assert_eq!(p.mesh.triangles(), q.mesh.triangles());
        }
        let ne = edit.scene.entities["ne"].world;
        let nw = edit.scene.entities["nw"].world;
        assert!(ne.y * (side as f64) > 0.);
        assert!((ne.distance(nw) - 0.144).abs() < 1e-12);
        assert!((ne.distance(Point::new(0.08, 0., 0.018)) - 0.09).abs() < 1e-12);
        let rounded = edit.scene.check_f32_clearance(&edit.parts).unwrap();
        assert_eq!((edit.scene.clearances.len(), rounded.len()), (28, 28));
        for ((p, q), r) in edit
            .scene
            .clearances
            .iter()
            .zip(rounded)
            .zip(&expected.scene.clearances)
        {
            assert_eq!(p.query.solid_distance_m, r.query.solid_distance_m);
            assert!(
                p.query.solid_distance_m >= p.minimum_m && q.query.solid_distance_m >= p.minimum_m
            );
        }
    }
    let keep = s.current().parts[1].mesh.clone();
    for (name, value, code) in [
        ("barPitch", "116mm", "LINKAGE_SINGULAR"),
        ("barPitch", "40mm", "LINKAGE_UNREACHABLE"),
        ("arm", "-1mm", "LINKAGE_INVALID"),
        ("branch", "0", "LINKAGE_BRANCH"),
        ("bore", "4.25mm", "CONFLICT"),
    ] {
        let e = s.edit(&[("drive", "180deg"), (name, value)]).unwrap_err();
        assert_eq!(e.code, code);
        assert_eq!(s.revision(), 3);
        assert!(s.current().parts[1].mesh.shares_geometry(&keep));
    }
    assert!(s.undo() && s.redo());
    assert!(s.current().parts[1].mesh.shares_geometry(&keep));
    let restored = s.restore_checkpoint("start").unwrap();
    assert_eq!(restored.bindings["crank"].value, Some(0.042));
}

#[test]
fn fourbar_angles_work_in_directives_and_check_units() {
    let src = "a=box(1)\norient(a,0,0,fourbar_rocker(2,1,2,1,60,1))";
    let s = Session::new(src).unwrap();
    assert!((s.current().scene.entities["a"].world_rotation.z - 0.5).abs() < 1e-12);
    for args in [
        "2,1,2,1,60mm,1",
        "2deg,1,2,1,60,1",
        "2,1,2,1,60,1mm",
        "2,1,2,1,60",
    ] {
        let invalid = src.replace("2,1,2,1,60,1", args);
        assert_eq!(Session::new(&invalid).err().unwrap().code, "TYPE");
    }
}
