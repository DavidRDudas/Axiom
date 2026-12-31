use axiom_geometry::Point;
use axiom_language::{Session, evaluate};

const BRACKET:&str="param level=16mm
param foot=4mm
body=box(94mm,30mm,64mm)|translate(0mm,15mm,0mm)
base=box(114mm,9mm,84mm)|translate(0mm,4mm,0mm)
slot=box(20mm,6mm,80mm)|translate(0mm,16mm,0mm)
recess=box(30mm,9mm,27mm)|translate(45mm,level,29mm)
blank=difference(union(body,base),recess,slot)
part=blend_rim(blank,4,3mm,6mm,3mm,10mm,foot,-47mm,30mm,32mm,47mm,30mm,32mm,47mm,30mm,-32mm,-47mm,30mm,-32mm)";
const RAIL:&str="param middle=7mm
blank = sweep(4, -13mm,-16mm,13mm,-16mm,13mm,16mm,-13mm,16mm,-80mm,20mm,0mm,-66mm,20mm,0mm,-52mm,20mm,0mm,-38mm,22mm,-1mm,-24mm,26mm,-4mm,-10mm,31mm,-8mm,4mm,35mm,-11mm,18mm,37mm,-12mm,32mm,37mm,-10mm,46mm,35mm,-6mm,60mm,33mm,0mm,74mm,33mm,6mm,88mm,34mm,11mm)
part = blend_path(blank,2mm,middle,3mm,-80mm,33mm,16mm,-66mm,33mm,16mm)";

fn verify_change(source: &str, edit: (&str, &str), invalid: &[(&str, &str)]) {
    let mut model = Session::new(source).unwrap();
    let original = model.current().parts[0].mesh.clone();
    let updated = model.edit(&[edit]).unwrap().parts[0].mesh.clone();
    let fresh = Session::with_settings(source, &[edit]).unwrap();
    let expected = &fresh.current().parts[0].mesh;
    assert_ne!(original.positions(), updated.positions());
    assert_eq!(updated.positions(), expected.positions());
    assert_eq!(updated.triangles(), expected.triangles());
    assert_eq!(model.edit(invalid).unwrap_err().code, "OPERATION");
    assert!(updated.shares_geometry(&model.current().parts[0].mesh));
    assert!(model.undo());
    assert!(original.shares_geometry(&model.current().parts[0].mesh));
    assert!(model.redo());
    assert!(updated.shares_geometry(&model.current().parts[0].mesh));
}

#[test]
fn spiral_edits_match_fresh_evaluation_and_reject_runout() {
    let src = include_str!("../../../examples/spiral-fin.ax");
    let model = format!(
        "param middle=6mm\n{}",
        src.split_once("# geometry\n")
            .unwrap()
            .1
            .replace("2mm, 6mm, 3mm", "2mm, middle, 3mm")
    );
    verify_change(&model, ("middle", "4mm"), &[("middle", "10mm")]);
}

#[test]
fn multi_row_edit_tracks_the_support_and_restores_history() {
    let src = include_str!("../../../examples/contour-wheel.ax");
    let model = format!(
        "param middle=6mm\n{}",
        src.split_once("# geometry\n")
            .unwrap()
            .1
            .replace("2mm, 6mm, 2mm", "2mm, middle, 2mm")
    );
    verify_change(&model, ("middle", "4mm"), &[("middle", "10mm")]);
}

#[test]
fn local_foot_depth_stops_at_the_first_opening() {
    let m = evaluate(BRACKET).unwrap().remove(0).mesh;
    assert_eq!(m.inspect().genus, Some(1));
    let has = |x: f64, h: f64, z: f64| {
        m.positions()
            .iter()
            .any(|&v| v.distance(Point::new(x, h, z) * 0.001) < 1e-10)
    };
    assert!(has(43., 20.5, 32.) && has(47., 20.5, 28.));
    assert!(has(47., 11.5, 32.)); // Original sharp edge resumes below the cut.
    assert!(has(-43., 8.5, 32.) && has(43., 8.5, -32.));
    assert!(has(10., 19., 32.) && has(-10., 13., -32.));
    assert!(!has(43., 8.5, 32.));
    m.check_intersections().unwrap();
    verify_change(
        BRACKET,
        ("level", "17mm"),
        &[("foot", "5mm"), ("level", "22mm")],
    );
}

#[test]
fn side_openings_keep_their_boundaries_and_reject_collisions() {
    let text = BRACKET.replace("union(body,base),recess,slot", "body,slot") + "\nemit(part)";
    assert_eq!(evaluate(&text).unwrap()[0].mesh.inspect().genus, Some(1));
    assert!(evaluate(&text.replace("0mm,16mm,0mm", "0mm,25mm,0mm")).is_err());
    // The 4 mm foot fits 4.5 mm of support. Moving the recess outward
    // by 1 mm leaves only 3.5 mm and must refuse the operation.
    let narrow = BRACKET.replace("30mm,9mm,27mm", "5mm,9mm,9mm");
    assert!(evaluate(&narrow).is_ok());
    assert!(evaluate(&narrow.replace("45mm,level", "46mm,level")).is_err());
}

#[test]
fn swept_spatial_edge_resolves_from_either_end_and_rolls_back() {
    verify_change(RAIL, ("middle", "5mm"), &[("middle", "48mm")]);
    let rail = evaluate(RAIL).unwrap().remove(0).mesh;
    assert_eq!(rail.inspect().genus, Some(0));
    let expected = Point::new(-80., 31. + 2. * 0.5f64.sqrt(), 14. + 2. * 0.5f64.sqrt()) * 0.001;
    assert!(
        rail.positions()
            .iter()
            .any(|p| p.distance(expected) < 1e-10)
    );
    let rev = RAIL
        .replace(
            "-80mm,33mm,16mm,-66mm,33mm,16mm",
            "-66mm,33mm,16mm,-80mm,33mm,16mm",
        )
        .replace("2mm,middle,3mm", "3mm,middle,2mm");
    let backwards = evaluate(&rev).unwrap().remove(0).mesh;
    assert!((backwards.inspect().signed_volume - rail.inspect().signed_volume).abs() < 1e-10);
}

#[test]
fn circular_crease_refuses_mismatched_seam_or_unknown_seed() {
    let src = "part=blend_path(cylinder(30mm,36mm,64),2mm,5mm,2mm,30mm,18mm,0mm,29.8555418mm,18mm,-2.94051421mm)";
    assert!(evaluate(src).unwrap()[0].mesh.inspect().watertight);
    for bad in [
        src.replace("5mm,2mm", "5mm,3mm"),
        src.replace("29.8555418mm", "28mm"),
        src.replace("2mm,5mm", "2mm,-5mm"),
    ] {
        assert_eq!(evaluate(&bad).unwrap_err().code, "OPERATION");
    }
}
