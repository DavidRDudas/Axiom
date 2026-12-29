//! Stream the common successful single-solid response without building
//! a scene graph, shell face list or dynamic JSON tree. Detailed diagnostics,
//! explicit budgets, animation and assembly requests use the scene path.
use crate::common::{error, parse, read_source, write_new};
use axiom_geometry::{DEFAULT_SCAN_BUDGET, IntersectionScan, Report};
use axiom_language::Program;
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::Path;

#[derive(Serialize)]
struct Solid<'a> {
    #[serde(flatten)]
    report: Report,
    intersection_screen: IntersectionScan,
    material_triangles: BTreeMap<u32, usize>,
    misoriented_shells: usize,
    name: &'a str,
    shell_count: usize,
}

#[derive(Serialize)]
struct FileInfo<'a> {
    bytes: usize,
    max_position_error_m: f64,
    path: &'a Path,
}

#[derive(Serialize)]
struct Response<'a, B> {
    axis_up: &'static str,
    booleans: B,
    command: &'a str,
    finishes: BTreeMap<u32, ()>,
    #[serde(skip_serializing_if = "Option::is_none")]
    output: Option<FileInfo<'a>>,
    overrides: BTreeMap<&'a str, ()>,
    parts: [Solid<'a>; 1],
    #[serde(skip_serializing_if = "Option::is_none")]
    rounded_clearances: Option<[(); 0]>,
    status: &'static str,
    triangles: usize,
    unchecked: [&'static str; 2],
    units: &'static str,
}

pub(super) fn evaluate(
    program: &Program,
    command: &str,
    dest: Option<&Path>,
    structured: bool,
) -> Result<Option<String>, Value> {
    let Some(model) = program.standalone().map_err(|e| json!(e))? else {
        return Ok(None);
    };
    let mesh = &model.part.mesh;
    let report = mesh.inspect();
    if !report.passes_basic_checks || report.components != 1 {
        return Ok(None);
    }
    let intersection_screen = mesh.intersection_scan(DEFAULT_SCAN_BUDGET);
    if !intersection_screen.complete
        || intersection_screen.suspect_pairs != 0
        || mesh.check_shells(DEFAULT_SCAN_BUDGET).is_err()
    {
        return Ok(None);
    }
    let mut counts = BTreeMap::new();
    for label in mesh.labels().expect("a binding supplies face labels") {
        *counts.entry(label.material).or_default() += 1;
    }
    let mut rounded_clearances = None;
    let mut output = None;
    if let Some(path) = dest {
        let parts = std::slice::from_ref(&model.part);
        let encoded = match path.extension().and_then(|s| s.to_str()) {
            Some("glb") => {
                // No directives means no pairwise clearance rules.
                rounded_clearances = Some([]);
                axiom_export::glb(parts)
            }
            Some("obj") => axiom_export::obj(parts),
            _ => return Err(error("FORMAT", "use .glb, .obj or .stl")),
        }
        .map_err(|e| error("EXPORT", e))?;
        write_new(path, &encoded.bytes)?;
        output = Some(FileInfo {
            bytes: encoded.bytes.len(),
            max_position_error_m: encoded.max_position_error_m,
            path,
        });
    }
    if !structured {
        let mut text = format!(
            "{}  {} triangles  1 shells  genus {}  area {:.8} m²  signed volume {:.9} m³  pass\n",
            model.part.name,
            report.triangles,
            report.genus.unwrap(),
            report.area,
            report.signed_volume
        );
        if !model.booleans.is_empty() {
            text += &format!(
                "CSG operations: {} (see --json for methods and tolerances)\n",
                model.booleans.len()
            );
        }
        if let Some(file) = output {
            text += &format!(
                "Wrote {} ({} bytes)\nMaximum position error {:.3e} m\n",
                file.path.display(),
                file.bytes,
                file.max_position_error_m
            );
        }
        text += "Per-mesh checks passed for nonempty outputs. Wall thickness unchecked.";
        return Ok(Some(text));
    }
    let result = Response {
        axis_up: "Y",
        command,
        booleans: &model.booleans,
        finishes: BTreeMap::new(),
        overrides: BTreeMap::new(),
        output,
        triangles: report.triangles,
        parts: [Solid {
            report,
            intersection_screen,
            material_triangles: counts,
            misoriented_shells: 0,
            name: &model.part.name,
            shell_count: 1,
        }],
        rounded_clearances,
        status: "passed_screen",
        unchecked: ["part_collisions", "wall_thickness"],
        units: "m",
    };
    serde_json::to_string(&result)
        .map(Some)
        .map_err(|e| error("JSON", e))
}

// Only the launcher delegates. The desktop command can retain a parsed
// program for scene evaluation without reading the file a second time.
type Pending = (String, Option<Program>);

fn multiple_bindings(text: &str) -> bool {
    text.lines()
        .map(|line| line.split_once('#').map_or(line, |(code, _)| code))
        .filter(|code| code.contains('='))
        .nth(1)
        .is_some()
}

pub(super) fn request(
    args: &[String],
    structured: bool,
    delegate: bool,
    pending: &mut Option<Pending>,
) -> Result<Option<String>, Value> {
    let (cmd, file, out) = match args {
        [cmd, f] if matches!(cmd.as_str(), "eval" | "validate") => (cmd, f, None),
        [cmd, f, flag, dest] if cmd == "export" && flag == "--out" && !dest.starts_with("--") => {
            (cmd, f, Some(Path::new(dest)))
        }
        _ => return Ok(None),
    };
    // STL uses the shared scene export path and reports printer units and axes.
    if out
        .and_then(Path::extension)
        .is_some_and(|ext| ext == "stl")
    {
        return Ok(None);
    }
    if file.starts_with("--") && file != "--stdin" {
        return Ok(None);
    }
    let text = read_source(file)?;
    if delegate && multiple_bindings(&text) {
        *pending = Some((text, None));
        return Ok(None);
    }
    let program = parse(&text)?;
    let result = evaluate(&program, cmd, out, structured)?;
    if result.is_none() {
        *pending = Some((text, Some(program)));
    }
    Ok(result)
}
