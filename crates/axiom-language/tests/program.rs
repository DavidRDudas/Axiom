use axiom_language::*;

#[test]
fn centred_decimal_steps_share_planes_after_dimension_edits() {
    let source = "param rise=300mm
a=translate(box(3,rise,1),0,0.15,0)
b=box(2,rise,1) | material(4) | translate(0.5,45cm,0)
c=translate(box(1,rise,1),1,0.75,0)
steps=union(a,b,c)";
    let mut scene = Session::new(source).unwrap();
    let mesh = |s: &Session| s.current().parts[0].mesh.clone();
    let original = mesh(&scene);
    let report = original.inspect();
    assert_eq!((report.components, report.genus), (1, Some(0)));
    assert!((report.signed_volume - 1.8).abs() < 1e-12);
    assert!((report.area - 11.4).abs() < 1e-12);
    assert!(
        original
            .positions()
            .iter()
            .all(|v| [0., 0.3, 0.6, 0.9].contains(&v.y))
    );
    assert!(original.labels().unwrap().iter().any(|l| l.material == 4));
    let edit = [("rise", "250mm")];
    scene.edit(&edit).unwrap();
    let edited = mesh(&scene);
    assert_eq!(edited.inspect().components, 3);
    let fresh = mesh(&Session::with_settings(source, &edit).unwrap());
    assert_eq!(edited.positions(), fresh.positions());
    assert_eq!(edited.triangles(), fresh.triangles());
    let revision = scene.revision();
    assert!(scene.edit(&[("rise", "-1mm")]).is_err());
    assert_eq!(scene.revision(), revision);
    assert!(scene.undo());
    assert_eq!(mesh(&scene).positions(), original.positions());
    assert!(scene.redo());
    assert_eq!(mesh(&scene).positions(), edited.positions());
}

#[test]
fn placement_respects_real_gaps_and_negative_centres() {
    for axis in 0..3 {
        for sign in [-1., 1.] {
            let mut at = [0.; 3];
            at[axis] = sign * 0.45;
            let eval = |[x, y, z]: [f64; 3]| {
                evaluate(&format!("p=translate(box(0.3),{x},{y},{z})")).unwrap()[0]
                    .mesh
                    .clone()
            };
            let bounds = eval(at).bounds().unwrap();
            assert_eq!(bounds.min[axis], if sign > 0. { 0.3 } else { -0.6 });
            assert_eq!(bounds.max[axis], if sign > 0. { 0.6 } else { -0.3 });
            at[axis] = sign * 0.45000000000000007;
            assert!(eval(at).positions().iter().all(|v| v[axis].abs() > 0.3));
        }
    }
    let src = "p=translate(box(1,0.3,1),0,0.15,0) | union(translate(box(1,0.3,1),0,0.450000001,0))";
    assert_eq!(evaluate(src).unwrap()[0].mesh.inspect().components, 2);
}

#[test]
fn adjacent_boxes_share_decimal_planes() {
    let source = "a=box_bounds(-1.5,0,-0.5,1.5,0.3,0.5)
b=box_bounds(-0.5,0.3,-0.5,1.5,0.6,0.5)
c=box_bounds(0.5,0.6,-0.5,1.5,0.9,0.5)
steps=union(a,b,c)";
    let parts = evaluate(source).unwrap();
    let report = parts[0].mesh.inspect();
    assert_eq!((report.components, report.genus), (1, Some(0)));
    assert!((report.signed_volume - 1.8).abs() < 1e-12);
    assert!((report.area - 11.4).abs() < 1e-12);
    for bad in ["0,0,0,1,0,1", "1,0,0,0,1,1", "0,0,0,1,2deg,1"] {
        assert!(evaluate(&format!("p=box_bounds({bad})")).is_err());
    }
}

#[test]
fn parts_pipeline_and_units() {
    let src = "param h=5cm * (3-1)\na=box(h, 2*h, h) # part\n | rotate(0,0,90deg)\nb=a | translate(40cm,0,0)\nresult=compose(a,b)";
    let ir = parse(src).unwrap();
    let parts = ir.evaluate().unwrap();
    assert_eq!(parts.len(), 1);
    assert_eq!(parts[0].name, "result");
    let r = parts[0].mesh.inspect();
    assert_eq!(r, ir.evaluate().unwrap()[0].mesh.inspect());
    assert_eq!(r.components, 2);
    assert!((r.bounds.unwrap().size().x - 0.6).abs() < 1e-12);
    assert!((r.signed_volume - 0.004).abs() < 1e-12);
}
#[test]
fn diagnostics() {
    for src in [
        "",
        "a=box(1mm+2)",
        "a=box(0)",
        "a=cone(1,2,3.3)",
        "x=box(1)\nx=2",
        "param x=box(1)",
        "x=1/0",
        "x=☃",
        "emit(missing)",
        "x=box(1)\nemit(x,x)",
        "x=1e999",
        "a=box(1) | scale(0)",
        "x=sphere(1,3,4,5)",
        "a=box(1)\nb=box(a)",
        "x=box(1",
    ] {
        assert!(evaluate(src).is_err(), "{src}");
    }
    let e = evaluate("x=3\na = box(nope)").unwrap_err();
    assert_eq!((e.span.line, e.span.column, e.span.bytes), (2, 9, 4));
    assert_eq!(
        evaluate(&format!("x={}1", "-".repeat(60)))
            .unwrap_err()
            .code,
        "LIMIT"
    );
}
#[test]
fn explicit_outputs() {
    let p = evaluate("a=box(1)\nb=a | scale(2,1,1)\nemit(b,a)").unwrap();
    assert_eq!(p[0].mesh.inspect().signed_volume, 2.);
    assert_eq!(p[1].mesh.inspect().signed_volume, 1.);
}
