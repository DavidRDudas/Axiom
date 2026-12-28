use super::{error, read_limited};
use axiom_motion::resonator::{Brief, Design};
use serde_json::{Value, json};

pub const SPEC: &str = "axiom resonator REQUEST.json [--json]
Redesign a clamped flexure, tuning disks, spacer, fasteners and stop rail.
See examples/resonator.json. Units mm, g, N, MPa and Hz. Optional bare_hz sets
effective stiffness from the bare reference blade. Provide increasing catalogs,
the initial design, limits, grams_per_hz and an evaluation budget (1..2048).
The objective is mass_g + grams_per_hz * absolute frequency error in Hz.
Only complete, feasible and geometry-checked searches produce source. Experimental.";

fn drawing(q: &Brief, d: Design) -> String {
    let b = q.blade;
    let disk = q.disk;
    let mut text = format!(
        r#"# Axiom / tunable flexure. Static parts at rest. Rerun resonator after edits.
param span = {}mm
param station = {}mm
param spacerHeight = {}mm
param gauge = {}mm
param width = {}mm
param diskRadius = {}mm
param diskHeight = {}mm
finish(1,0.028,0.084,0.139,0.32,0.55)
finish(2,0.035,0.41,0.40,0.27,0.37)
finish(3,0.42,0.57,0.66,0.24,0.77)
finish(4,0.88,0.28,0.04,0.26,0.51)
finish(5,0.14,0.23,0.32,0.24,0.56)
drill = cylinder(1.75mm,100mm,32)
front = translate(drill,-10mm,0,7.5mm)
rear = translate(drill,-10mm,0,-7.5mm)
upper = spacerHeight+gauge
railStock = box(span+24mm,4mm,24mm) | translate(span/2-8mm,-2mm,0)
rail = difference(railStock,front,rear) | material(1)
shimStock = box(20mm,spacerHeight,24mm) | translate(-10mm,spacerHeight/2,0)
riser = difference(shimStock,front,rear) | material(2)
jawStock = box(20mm,5mm,24mm) | translate(-10mm,upper+2.5mm,0)
jaw = difference(jawStock,front,rear) | material(5)
blade = box(span+20mm,gauge,width) | translate(span/2-10mm,spacerHeight+gauge/2,0) | material(3)
pin = revolve(32,0,-5.5mm,3mm,-5.5mm,3mm,-4mm,1.5mm,-4mm,1.5mm,upper+5mm,3mm,upper+5mm,3mm,upper+6.5mm,0,upper+6.5mm)
pinFront = translate(pin,-10mm,0,7.5mm) | material(4)
pinRear = translate(pin,-10mm,0,-7.5mm) | material(4)
disk = cylinder(diskRadius,diskHeight,48) | material(4)
"#,
        d.span_mm,
        d.station_mm,
        d.spacer_mm,
        b.thickness_mm,
        b.width_mm,
        disk.diameter_mm / 2.,
        disk.thickness_mm
    );
    let mut names = "rail,riser,jaw,blade,pinFront,pinRear".to_string();
    for i in 0..d.pairs {
        text.push_str(&format!("top{i} = translate(disk,station,upper+diskHeight*{i}.5,0)\nbottom{i} = translate(disk,station,spacerHeight-diskHeight*{i}.5,0)\n"));
        names.push_str(&format!(",top{i},bottom{i}"));
    }
    let last = d.pairs - 1;
    text.push_str(&format!("emit({names})\nclearance(rail,blade,0.005mm)\nclearance(rail,bottom{last},0.005mm)\nclearance(jaw,top0,0.1mm)\nclearance(riser,bottom0,0.1mm)\nclearance(blade,pinFront,0.1mm)\nclearance(blade,pinRear,0.1mm)\n"));
    text
}

fn verify(src: &str, d: Design, q: &Brief) -> Result<Value, String> {
    let e = axiom_language::parse(src)
        .and_then(|p| p.evaluate_with(&[]))
        .map_err(|e| format!("{} {}", e.code, e.message))?;
    let rounded = e.scene.check_f32_clearance(&e.parts)?;
    if e.parts.len() != 6 + 2 * d.pairs as usize
        || e.scene.clearances.len() != 6
        || rounded.len() != 6
        || e.scene.solve.max_hard_error_m > 1e-9
        || e.scene.rotation.max_error_rad > 1e-9
    {
        return Err("assembly check incomplete".into());
    }
    let mut bom = vec![];
    for p in &e.parts {
        let m = p.mesh.inspect();
        if !m.passes_basic_checks {
            return Err(format!("bad solid {}", p.name));
        }
        let b = p.mesh.bounds().ok_or("empty part")?;
        let center = (b.min + b.max) * 500.;
        let size = (b.max - b.min) * 1000.;
        if (p.name == "blade"
            && ((size.x - d.span_mm - 20.).abs() > 1e-7
                || (size.y - q.blade.thickness_mm).abs() > 1e-7))
            || (p.name.starts_with("top") || p.name.starts_with("bottom"))
                && (center.x - d.station_mm).abs() > 1e-7
        {
            return Err("assembly dimension discrepancy".into());
        }
        bom.push(json!({"part":p.name,"size_mm":size.to_array(),"center_mm":center.to_array(),"triangles":m.triangles}));
    }
    Ok(
        json!({"parts":bom,"clearances":e.scene.clearances.len(),"rounded_clearances":rounded.len()}),
    )
}
pub fn run(args: &[String]) -> Result<(Value, String, bool), Value> {
    let [file] = args else {
        return Err(error("ARGUMENT", SPEC));
    };
    let request: Brief = serde_json::from_str(&read_limited(file, 65536)?)
        .map_err(|e| error("RESONATOR_INPUT", e))?;
    let report = request.search().map_err(|e| error("RESONATOR", e))?;
    let (status, source, geometry) = if !report.complete {
        ("budget", None, None)
    } else if let Some(v) = &report.selected {
        let src = drawing(&request, v.design);
        let check = verify(&src, v.design, &request).map_err(|e| error("RESONATOR_GEOMETRY", e))?;
        ("candidate", Some(src), Some(check))
    } else {
        ("infeasible", None, None)
    };
    let value = json!({"status":status,"approval":false,"request":request,"prediction":report,"geometry":geometry,"source":source});
    let text = value.to_string();
    Ok((value, text, true))
}
