use axiom_geometry::Point;
use axiom_language::Session;
#[test]
fn procedural_slots_are_metric_and_reversible() {
    for kind in ["wood", "marble", "stone", "checker"] {
        let src = format!(
            "param period=10mm\nfinish(2,0,0,0,0.6,0)\n{kind}(2,period,1,1,1)\npart1=box(10mm)|material(2)"
        );
        let mut s = Session::new(&src).unwrap();
        let probe = Point::new(-0.013, 0.007, 0.003);
        let before = s.current().finishes[&2].at(probe).color;
        if kind == "checker" {
            assert_eq!(before, Point::ZERO)
        }
        let e = s.edit(&[("period", "20mm")]).unwrap();
        let fresh = Session::with_settings(&src, &[("period", "20mm")]).unwrap();
        assert_eq!(
            e.finishes[&2].at(probe).color,
            fresh.current().finishes[&2].at(probe).color
        );
        assert_ne!(e.finishes[&2].at(probe).color, before);
        assert_eq!(e.profile.generated_triangles, 0);
        assert!(s.edit(&[("period", "0mm")]).is_err());
        assert_eq!(s.revision(), 1);
        assert!(s.undo());
        assert_eq!(s.current().finishes[&2].at(probe).color, before);
    }
}
#[test]
fn reject_invalid_glass_and_mixed_finishes() {
    for decl in [
        "glass(1,0.7)",
        "glass(1,1.5,1,0,1,1cm)",
        "glass(1,1.4)\nwood(1,1cm,0,1,0)",
        "stone(1,2mm,1,1,1)",
        "glass(1,1.5,1,1,1,3deg)",
    ] {
        assert!(Session::new(&format!("{decl}\na=box(1)")).is_err());
    }
    let glass = Session::new("glass(1,1.5)\na=box(1)|material(1)").unwrap();
    assert_eq!(glass.current().finishes[&1].glass.unwrap().tint, Point::ONE);
}
