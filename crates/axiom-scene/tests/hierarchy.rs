use axiom_geometry::*;
use axiom_scene::*;
fn rule(op: &str, ids: &[&str], args: &[f64]) -> Directive {
    Directive {
        line: 1,
        op: op.into(),
        names: ids.iter().map(|s| s.to_string()).collect(),
        values: args.to_vec(),
        weight: None,
    }
}

#[test]
fn nesting_and_cycles() {
    let p = Part {
        name: "a".into(),
        mesh: cuboid(Point::ONE).unwrap(),
    };
    let mut rules = vec![
        rule("group", &["one", "root"], &[1., 0., 0.]),
        rule("group", &["two", "one"], &[0., 1., 0.]),
        rule("part", &["a", "leg", "two"], &[]),
        rule("tag", &["a", "wood"], &[]),
        rule("pin", &["a"], &[0., 0., 3.]),
    ];
    let out = Scene::build(vec![p.clone()], rules.clone()).unwrap();
    let a = out.scene.select("leg", Some("wood")).next().unwrap();
    assert_eq!(a.world, Point::new(1., 1., 3.));
    assert_eq!(a.world_anchor("top").unwrap(), Point::new(1., 1.5, 3.));
    assert_eq!(
        out.parts[0].mesh.bounds().unwrap().min,
        Point::new(0.5, 0.5, 2.5)
    );
    rules[0].names[1] = "two".into();
    assert!(Scene::build(vec![p], rules).is_err());
}

#[test]
fn placement_lookup_checks_order_and_geometry_before_reusing_bounds() {
    let mesh = cuboid(Point::new(1., 2., 3.)).unwrap();
    let a = Part {
        name: "a".into(),
        mesh: mesh.clone(),
    };
    let b = Part {
        name: "b".into(),
        mesh,
    };
    let rules = vec![
        rule("orient", &["a"], &[0., 0., 0.4]),
        rule("ground", &["a"], &[]),
        rule("pin", &["b"], &[10., 0., 0.]),
        rule("clearance", &["a", "b"], &[1.]),
    ];
    let original = Scene::build(vec![a.clone(), b.clone()], rules.clone()).unwrap();
    let same = Scene::build_cached(
        vec![a.clone(), b.clone()],
        rules.clone(),
        Some(&original.cache),
    )
    .unwrap();
    assert_eq!(same.reused_placements, 2);
    assert!(same.scene.clearances[0].reused);
    let reordered =
        Scene::build_cached(vec![b.clone(), a], rules.clone(), Some(&same.cache)).unwrap();
    assert_eq!(reordered.reused_placements, 0);
    assert!(!reordered.scene.clearances[0].reused);
    let larger = Part {
        name: "a".into(),
        mesh: cuboid(Point::splat(4.)).unwrap(),
    };
    let new_parts = vec![b, larger];
    let changed =
        Scene::build_cached(new_parts.clone(), rules.clone(), Some(&reordered.cache)).unwrap();
    let fresh = Scene::build(new_parts, rules).unwrap();
    assert_eq!(changed.reused_placements, 1);
    assert!(!changed.scene.clearances[0].reused);
    assert_eq!(
        changed.parts[1].mesh.positions(),
        fresh.parts[1].mesh.positions()
    );
    assert_eq!(
        changed.scene.clearances[0].query.solid_distance_m,
        fresh.scene.clearances[0].query.solid_distance_m
    );
}
