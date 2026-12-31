use axiom_language::{Session, evaluate};

const SRC:&str="param rise=6mm
param base=4mm
stock=extrude(20mm,-56mm,-29mm,56mm,-29mm,56mm,29mm,-56mm,29mm)
part=blend_rim(stock,4,2mm,rise,2mm,10mm,base,-56mm,20mm,29mm,56mm,20mm,29mm,56mm,20mm,-29mm,-56mm,20mm,-29mm)";

#[test]
fn rim_edits_match_fresh_build_and_rollback() {
    let mut s = Session::new(SRC).unwrap();
    let edit = [("rise", "5mm"), ("base", "7mm")];
    let result = s.edit(&edit).unwrap().parts[0].mesh.clone();
    let fresh = Session::with_settings(SRC, &edit).unwrap();
    let baseline = &fresh.current().parts[0].mesh;
    assert_eq!(result.positions(), baseline.positions());
    assert_eq!(result.triangles(), baseline.triangles());
    assert!(s.edit(&[("rise", "4mm"), ("base", "31mm")]).is_err());
    assert_eq!(s.revision(), 1);
    assert!(result.shares_geometry(&s.current().parts[0].mesh));
    assert!(s.undo() && s.redo());
    assert!(result.shares_geometry(&s.current().parts[0].mesh));
}

#[test]
fn malformed_rim_inputs_report_the_operation() {
    for text in [
        SRC.replace("stock,4", "stock,2.5"),
        SRC.replace("rise,2mm", "rise,2deg"),
        SRC.replace(",20mm,-29mm)", ",-29mm)"),
        SRC.replace("rise,2mm", "rise,1mm"),
    ] {
        assert_eq!(evaluate(&text).unwrap_err().code, "OPERATION");
    }
}
