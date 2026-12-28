use axiom_language::{evaluate, parse};

#[test]
fn guided_bore_crosses_both_mount_parts() {
    let base = include_str!("../../../examples/mount.ax");
    let check = |program: &str, expected: [(&str, i64); 2]| {
        let parts = evaluate(program).unwrap();
        assert_eq!(parts.len(), 2);
        for (name, holes) in expected {
            let part = parts.iter().find(|part| part.name == name).unwrap();
            let stats = part.mesh.inspect();
            assert!(stats.passes_basic_checks);
            assert_eq!(stats.components, 1);
            assert_eq!(stats.genus, Some(holes));
            part.mesh.check_intersections().unwrap();
        }
        axiom_export::glb(&parts).unwrap();
        axiom_export::obj(&parts).unwrap();
    };
    check(base, [("foot", 2), ("collar", 0)]);
    let wider = base.replace("boltSpacing = 72mm", "boltSpacing = 80mm");
    assert_ne!(base, wider);
    check(&wider, [("foot", 2), ("collar", 0)]);
    let bored = wider.replace("\n#> ", "\n");
    check(&bored, [("mount", 3), ("bushing", 1)]);
    check(
        &bored.replace("boreRadius = 12mm", "boreRadius = 11mm"),
        [("mount", 3), ("bushing", 1)],
    );
}

#[test]
fn two_lamps_one_template() {
    let src = include_str!("../../../examples/atelier.ax");
    let e = parse(src).unwrap().evaluate_detailed().unwrap();
    assert_eq!(e.parts.len(), 44);
    assert_eq!(e.scene.rotation.degrees_of_freedom, 0);
    assert_eq!(e.scene.solve.degrees_of_freedom, 0);
    assert_eq!(e.scene.clearances.len(), 3);
    assert!(
        e.scene
            .clearances
            .iter()
            .all(|x| x.query.solid_distance_m > x.minimum_m)
    );
    assert_eq!(e.scene.check_f32_clearance(&e.parts).unwrap().len(), 3);
}

#[test]
fn mug_has_a_real_handle() {
    let ir = parse(include_str!("../../../examples/mug.ax")).unwrap();
    let scene = ir.evaluate_detailed().unwrap();
    assert_eq!(scene.booleans.len(), 1);
    assert_eq!(scene.parts.len(), 1);
    let mug = &scene.parts[0];
    assert_eq!(mug.name, "mug");
    let report = mug.mesh.inspect();
    assert!(report.passes_basic_checks);
    assert_eq!((report.genus, report.components), (Some(1), 1));
    assert!((report.signed_volume - 0.00012676769).abs() < 1e-9);
    mug.mesh.check_intersections().unwrap();
    let bytes = axiom_export::glb(&scene.parts).unwrap().bytes;
    assert_eq!(
        bytes,
        axiom_export::glb(&ir.evaluate().unwrap()).unwrap().bytes
    );
}
#[test]
fn corpus_and_language_operations() {
    for src in [
        include_str!("../../../benchmarks/cube.ax"),
        include_str!("../../../benchmarks/washer.ax"),
        include_str!("../../../benchmarks/scales.ax"),
        "plate=beveled_box(1,1,2,0.1)",
        "prism=extrude(1,0,0,1,0,0,1)",
        "cap=intersection(box(1),box(2))",
    ] {
        let scene = evaluate(src).unwrap();
        assert!(axiom_export::glb(&scene).is_ok(), "{src}");
    }
    let dense = evaluate(include_str!("../../../benchmarks/dense.ax")).unwrap();
    assert_eq!(dense[0].mesh.triangles().len(), 146688);
    let overlap = evaluate("two=compose(box(1),box(1) | translate(0.1,0.1,0.1))").unwrap();
    assert!(axiom_export::glb(&overlap).is_err());
    assert!(axiom_export::obj(&overlap).is_err());
}
