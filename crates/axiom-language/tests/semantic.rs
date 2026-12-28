use axiom_geometry::Point;
use axiom_language::*;

#[test]
fn edited_maps_preserve_metadata_output_order_and_transitive_updates() {
    let src = "param w=12mm
param half=w/2
param height=half+2mm
stock=box(w,height,half)
piece=instance(stock)|material(3)
spare=box(1mm)
pin(piece,w,height,half)
emit(spare)
emit(piece)";
    let mut s = Session::new(src).unwrap();
    let changes = [("w", "28mm"), ("half", "6mm"), ("w", "30mm")];
    let mut settings = std::collections::BTreeMap::new();
    for change in changes {
        settings.insert(change.0, change.1);
        let all: Vec<_> = settings.iter().map(|(&k, &v)| (k, v)).collect();
        let fresh = Session::with_settings(src, &all).unwrap();
        let result = s.edit(&[change]).unwrap();
        let baseline = fresh.current();
        assert_eq!(result.parts[0].name, "spare");
        assert_eq!(result.parts[1].name, "piece");
        assert_eq!(result.scene.solve.residuals, baseline.scene.solve.residuals);
        assert_eq!(
            result.parts[1].mesh.positions(),
            baseline.parts[1].mesh.positions()
        );
        for (id, item) in &result.bindings {
            let other = &baseline.bindings[id];
            assert_eq!(item.value, other.value);
            assert_eq!(item.unit, other.unit);
            assert_eq!(item.dependencies, other.dependencies);
            assert_eq!(item.operations, other.operations);
            assert_eq!(item.triangles, other.triangles);
        }
    }
    assert_eq!(s.current().bindings["half"].value, Some(0.006));
    let old = s.current().parts[1].mesh.clone();
    for invalid in ["piece", "unbound"] {
        assert_eq!(
            s.edit(&[("w", "62mm"), (invalid, "3mm")]).unwrap_err().code,
            "PARAMETER"
        );
        assert_eq!(s.revision(), 3);
        assert!(old.shares_geometry(&s.current().parts[1].mesh));
    }
    assert!(s.undo() && s.redo());
    assert!(old.shares_geometry(&s.current().parts[1].mesh));
}
#[test]
fn cut_edits_reuse_prefix_only_and_rollback() {
    let src = "param x=1m\nparam r=0.2m\ns=box(5,0.3,2) | difference(translate(cylinder(0.3,1,32),-1,0,0)) | difference(translate(cylinder(r,1,16),x,0,0))";
    let mut s = Session::new(src).unwrap();
    let original = s.current().parts[0].mesh.clone();
    let edits = [("x", "1.2m"), ("r", "0.25m")];
    let edited = s.edit(&edits).unwrap();
    assert!(edited.profile.reused_geometry_calls > 0);
    assert_eq!(edited.booleans.len(), 2);
    assert!(
        edited
            .booleans
            .iter()
            .all(|op| op.algorithm == "prism_through")
    );
    let expected = parse(src).unwrap().evaluate_with(&edits).unwrap();
    let check = |m: &axiom_geometry::Mesh, n: &axiom_geometry::Mesh| {
        assert_eq!(m.positions(), n.positions());
        assert_eq!(m.triangles(), n.triangles());
        assert_eq!(m.labels(), n.labels());
        assert_eq!(m.inspect(), n.inspect());
        let budget = axiom_geometry::DEFAULT_SCAN_BUDGET;
        let scan = m.intersection_scan(budget);
        assert_eq!(scan, n.intersection_scan(budget));
        let full = axiom_geometry::Bvh::new(m).scan_all(budget);
        assert!(scan.complete && full.complete && scan.suspect_pairs == full.suspect_pairs);
        assert!(scan.reused_faces > 0 && scan.tested_pairs < full.tested_pairs);
        assert!(scan.reused_edges > 0);
        assert_eq!(&m.inspect(), m.topology().report());
    };
    let target = &expected.parts[0].mesh;
    check(&edited.parts[0].mesh, target);
    assert!(s.edit(&[("x", "1.5m"), ("r", "-1mm")]).is_err());
    assert_eq!(s.revision(), 1);
    check(&s.current().parts[0].mesh, target);
    assert!(s.undo());
    check(&s.current().parts[0].mesh, &original);
    assert!(s.redo());
    check(&s.current().parts[0].mesh, target);
}
#[test]
fn chair_variants_and_material_cache() {
    let mut s = Session::new(include_str!("../../../examples/chair.ax")).unwrap();
    assert_eq!(s.current().parts.len(), 16);
    let stained = s.edit(&[("wood", "2")]).unwrap();
    assert_eq!(stained.profile.reused_placements, 16);
    assert_eq!(stained.profile.reused_validations, 16);
    assert_eq!(stained.profile.reused_solver_components, 3);
    assert_eq!(stained.profile.generated_triangles, 0);
    assert!(stained.profile.reused_geometry_calls > 0);
    assert_eq!(
        stained
            .parts
            .iter()
            .find(|p| p.name == "fl")
            .unwrap()
            .mesh
            .labels()
            .unwrap()[0]
            .material,
        2
    );
    let wide = s
        .edit(&[
            ("width", "560mm"),
            ("depth", "485mm"),
            ("back_height", "490mm"),
        ])
        .unwrap();
    assert!(wide.scene.solve.converged);
    assert_eq!(wide.scene.solve.degrees_of_freedom, 0);
    for leg in wide.scene.select("leg", None) {
        assert!(leg.world_anchor("bottom").unwrap().y.abs() < 1e-9)
    }
    let snapshot = wide.scene.entities["seat"].world;
    assert!(s.edit(&[("width", "40mm")]).is_err());
    assert_eq!(s.current().scene.entities["seat"].world, snapshot);
}
#[test]
fn bounds_and_zero_distance() {
    let src = "a=box(1)\nb=box(4)\npin(b,0,0,0)\nsoft(2) pin(a,3,0,0)\ninside(a,b,0.5)";
    let scene = parse(src).unwrap().evaluate_detailed().unwrap().scene;
    assert!((scene.entities["a"].world.x - 1.).abs() < 1e-9);
    let src = "a=box(1)\nb=box(1)\ndistance(a,center,b,center,0)";
    let scene = parse(src).unwrap().evaluate_detailed().unwrap().scene;
    assert_eq!(scene.solve.degrees_of_freedom, 3);
    assert!(evaluate("a=box(1)\nb=box(1)\ngap(a,b,x,1)\nmax_gap(a,b,x,0.5)").is_err());
    assert!(evaluate("x=y\ny=y\ny=1").is_err());
}
const TABLE: &str = include_str!("../../../examples/table.ax");

#[test]
fn table_edit_undo_and_rollback() {
    let mut s = Session::new(TABLE).unwrap();
    let initial = s.current().clone();
    let scene = &initial.scene;
    assert_eq!(scene.solve.degrees_of_freedom, 0);
    assert_eq!(scene.select("leg", Some("front")).count(), 2);
    assert!(scene.solve.max_hard_error_m < 1e-12);
    let before = scene.entities["fr"].world;
    let wide = s.edit(&[("width", "2m")]).unwrap();
    assert_eq!(wide.scene.solve.components, 3);
    assert_eq!(wide.profile.reused_solver_components, 2);
    assert_eq!(wide.profile.reused_validations, 4);
    let fresh = parse(TABLE)
        .unwrap()
        .evaluate_with(&[("width", "2m")])
        .unwrap();
    assert_eq!(
        wide.scene.solve.max_hard_error_m,
        fresh.scene.solve.max_hard_error_m
    );
    for (edited, full) in wide.parts.iter().zip(&fresh.parts) {
        assert_eq!(edited.name, full.name);
        assert_eq!(edited.mesh.positions(), full.mesh.positions());
        assert_eq!(edited.mesh.triangles(), full.mesh.triangles());
        assert_eq!(edited.mesh.labels(), full.mesh.labels());
    }
    assert_eq!(wide.profile.rebuilt, ["width", "x_offset", "top"]);
    assert!((wide.scene.entities["fr"].world - before - Point::X * 0.3).length() < 1e-12);
    for (leg, anchor) in [
        ("fl", "front_left"),
        ("fr", "front_right"),
        ("bl", "back_left"),
        ("br", "back_right"),
    ] {
        let n = &wide.scene.entities[leg];
        assert!(n.world_anchor("bottom").unwrap().y.abs() < 1e-12);
        assert!(
            n.world_anchor("top")
                .unwrap()
                .distance(wide.scene.entities["top"].world_anchor(anchor).unwrap())
                < 1e-12
        );
    }
    assert_eq!(s.revision(), 1);
    let err = s.edit(&[("width", "200mm"), ("shift", "1m")]).unwrap_err();
    assert_eq!(err.code, "CONFLICT");
    assert!(!err.solve.unwrap().converged);
    assert_eq!(s.revision(), 1);
    assert!(s.undo());
    assert_eq!(s.current().scene.entities["fr"].world, before);
    assert!(s.redo());
    let shifted = s.edit(&[("shift", "2m")]).unwrap();
    assert_eq!(shifted.profile.generated_triangles, 0);
    assert!((shifted.scene.entities["fr"].world.x - before.x - 2.3).abs() < 1e-12);
    assert!(s.edit(&[("width", "90deg")]).is_err());
    assert!(s.edit(&[("top", "3")]).is_err());
    assert!(s.edit(&[("bad", "3")]).is_err());
}

#[test]
fn independent_bindings_and_cycles() {
    let mut s = Session::new("param size=1m\na=box(size)\nb=sphere(1)").unwrap();
    let old = s.current().parts[1].mesh.clone();
    s.edit(&[("size", "3m")]).unwrap();
    assert!(s.current().parts[1].mesh.shares_geometry(&old));
    assert_eq!(evaluate("a=b\nb=a").unwrap_err().code, "DEPENDENCY_CYCLE");
    assert_eq!(evaluate("a=b\nb=box(1)").unwrap_err().code, "UNKNOWN_NAME");
}

#[test]
fn collapse_at_large_world_offset_is_rolled_back() {
    let mut s = Session::new("param x=0m\na=box(1)\npin(a,x,0,0)").unwrap();
    assert_eq!(
        s.edit(&[("x", "10000000000000000m")]).unwrap_err().code,
        "INVALID_SOLID"
    );
    assert_eq!(s.revision(), 0);
    assert_eq!(s.current().scene.entities["a"].world, Point::ZERO);
}
#[test]
fn weighted_and_distance_rules() {
    let src = "a=box(1)\nb=box(1)\nsoft(3) pin(a,0,0,0)\nsoft(1) pin(a,4,0,0)\ngap(a,b,x,2)\nalign(a,center,b,center,y)\nalign(a,center,b,center,z)";
    let out = parse(src).unwrap().evaluate_detailed().unwrap();
    assert!((out.scene.entities["a"].world.x - 1.).abs() < 1e-8);
    assert!((out.scene.entities["b"].world.x - 4.).abs() < 1e-8);
    assert_eq!(out.scene.solve.degrees_of_freedom, 3);
    let src = "a=box(1)\nb=box(1)\npin(a,0,0,0)\ndistance(a,center,b,center,3)";
    let out = parse(src).unwrap().evaluate_detailed().unwrap();
    assert!((out.scene.entities["b"].world.length() - 3.).abs() < 1e-9);
    let src = "a=box(1)\nb=box(1)\npin(a,0,0,0)\npin(b,0,0,0)\nmin_gap(a,b,x,1)";
    assert_eq!(evaluate(src).unwrap_err().code, "CONFLICT");
}
#[test]
fn modeling_extensions() {
    for src in [
        "a=loft(3,0,0,0,1,0,0,1, 1,0,0,2,0,0,2)",
        "a=sweep(3,0,0,1,0,0,1,0,0,0,0,2,0)",
        "a=bevel(2,0.1,0,0,1,0,0,1)",
        "a=union(box(1),box(1)|translate(2,0,0),box(1)|translate(4,0,0))",
    ] {
        assert!(evaluate(src).unwrap()[0].mesh.inspect().passes_basic_checks);
    }
}
