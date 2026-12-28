//! Deterministic, bounded design search with a create-only output bundle.
use super::*;
use axiom_motion::drive::{Drive, Outcome, Requirements};
mod assembly;
mod brief;
mod choice;
mod compare;

pub(super) const SPEC:&str="axiom design BRIEF.txt|REQUEST.json --out NEW_DIRECTORY [--budget N] [--json]
Design a slider-crank with 80 mm stroke, 12 mm offset, 180 rpm, 100 N resistance, 2 kg moving mass and 6 Ns/m drag.
Limit torque to 4.7 Nm, side force to 32 N and rod length to 260 mm. Minimize rod length.
Use the three sentences above. Offset and drag default to zero. Or use a JSON object with
stroke_mm, offset_mm, speed_rpm, resistance_n, slider_kg, drag_ns_m, max_torque_nm, max_side_n, max_rod_mm.
For automatic choice between centred slider-crank and Scotch yoke, see examples/compact.txt.
Design a reciprocating drive with 80 mm stroke, 180 rpm, 100 N resistance, 2 kg moving mass, 6 Ns/m drag and 10% load variation.
Limit torque to 5.1 Nm, side force to 32 N, guide moment to 5.2 Nm, width to 390 mm and height to 150 mm. Minimize width.
For this form omit offset_mm and max_rod_mm. Add variation_pct, max_guide_moment_nm, max_width_mm, max_height_mm,
and objective (width or height). Mass and resistance vary independently by +/- variation_pct (0..50).
For manufacturing variation add a tolerances object with crank_mm, rod_mm, slot_width_mm, block_width_mm
and stroke_error_mm. Use symmetric half ranges 0..1 mm and a nonnegative stroke error. See examples/toleranced.txt.
Add optional guide_friction_n (e.g. 3 N guide friction) and tolerances.max_slot_play_mm (e.g. 3 mm maximum slot play).
axiom design --calibrate TRAINING.json --json fits bounded indicator alignment and effective play (4..256 readings).
axiom design --compare MEASUREMENTS.json --json evaluates outer-dead-centre readings independently of stock.
Supply family (slider_crank or scotch_yoke), crank_mm, rod_mm (slider only) and readings [[angle_deg,travel_mm],...].
Optional crank_tolerance_mm, rod_tolerance_mm, angle_error_deg and readout_error_mm default to zero.
For ordered, unwrapped angles add transmission with angle_zero_deg, guide_offset_mm, datum_mm,
play_mm, friction_n and stiffness_n_per_mm. See docs/algorithms/backlash.md.
Search whole-mm rods up to 500 mm. Stroke 48..150 mm, offset -60..60 mm, speed 1..1200 rpm.
Prescribed speed, lumped slider mass, ideal massless links, opposing load and viscous drag.
Writes editable source, motion and check plans, brief, nominal cycle and decision trace. Fixed-family requests also include a baseline.
No strength or safety rating. See docs/algorithms/drive.md and docs/algorithms/tolerance.md.";

const DEFAULT_BUDGET: usize = 2_000_000_000;
const MAX_BUILDS: usize = 8;

pub(super) fn run(args: &[String]) -> Result<(Value, String, bool), Value> {
    let usage = || error("USAGE", SPEC);
    if let [flag, file] = args
        && flag == "--calibrate"
    {
        return compare::fit(file);
    }
    if let [flag, file] = args
        && flag == "--compare"
    {
        return compare::run(file);
    }
    let [file, rest @ ..] = args else {
        return Err(usage());
    };
    let mut dest = None;
    let mut budget = None;
    for pair in rest.chunks(2) {
        match pair {
            [k, v] if k == "--out" && dest.is_none() => dest = Some(Path::new(v)),
            [k, v] if k == "--budget" && budget.is_none() => {
                budget = Some(v.parse::<usize>().map_err(|_| usage())?)
            }
            _ => return Err(usage()),
        }
    }
    let out = dest.ok_or_else(usage)?;
    if out.try_exists().map_err(io_error)? {
        return Err(error("IO", "choose an unused output directory"));
    }
    let text = read_limited(file, 8192)?;
    if choice::matches(&text) {
        return choice::search(&text, out, budget.unwrap_or(DEFAULT_BUDGET));
    }
    let req = brief::parse(&text).map_err(|e| error("DESIGN_BRIEF", e))?;
    search(req, &text, out, budget.unwrap_or(DEFAULT_BUDGET))
}

fn search(
    q: Requirements,
    brief: &str,
    out: &Path,
    budget: usize,
) -> Result<(Value, String, bool), Value> {
    let floor = q.torque_floor();
    let mut log = json!({"command":"design","requirements":q,"objective":"minimum whole-mm rod length within the stated family",
        "torque_floor_nm":floor,"work_budget":budget,"max_geometry_attempts":MAX_BUILDS,
        "assumptions":["positive constant crank speed","right-hand direct slider","mass concentrated in carriage",
        "massless links","resisting force on both strokes","linear viscous drag","ideal guide and pivots","no gravity, impact, deformation or strength check"]});
    if q.guide_friction_n > 0. {
        log["assumptions"][5] = json!("fixed guide friction and ideal pivots");
    }
    if floor > q.max_torque_nm {
        log["status"] = json!("infeasible_work");
        return Ok((
            log,
            format!(
                "Opposing load and guide friction require at least {floor:.6} N m peak torque."
            ),
            false,
        ));
    }
    let mut attempts = Vec::new();
    let mut remaining = budget;
    let mut builds = 0;
    let mut starter = None;
    let mut uncertain = false;
    let mut packaged_out = 0;
    for rod in 1..=q.max_rod_mm {
        let Some(d) = q.size(rod) else {
            packaged_out += 1;
            continue;
        };
        starter.get_or_insert(d);
        let trial = d.test(&mut remaining).map_err(|s| error("BUDGET", s))?;
        let mut entry = json!(trial);
        if trial.outcome != Outcome::WithinLimits {
            uncertain |= trial.outcome == Outcome::Unresolved;
            attempts.push(entry);
            continue;
        }
        let src = assembly::source(d);
        if builds == MAX_BUILDS {
            break;
        }
        builds += 1;
        let geometry = match assembly::verify(d, &src, &mut remaining) {
            Ok(report) => report,
            Err(problem) if problem.contains("budget") => return Err(error("BUDGET", problem)),
            Err(problem) => {
                entry["rejection"] = json!(problem);
                attempts.push(entry);
                uncertain = true;
                continue;
            }
        };
        log["work"] = balance(d, &mut remaining)?;
        entry["accepted"] = json!(true);
        attempts.push(entry);
        log["status"] = json!("verified");
        log["selected"] = json!(d);
        log["geometry"] = geometry;
        log["all_shorter_excluded"] = json!(!uncertain);
        log["envelope_exclusions"] = json!(packaged_out);
        log["geometry_attempts"] = json!(builds);
        log["work_used"] = json!(budget - remaining);
        log["attempts"] = json!(attempts);
        let start = starter.unwrap();
        log["baseline"] = json!(start);
        publish(
            out,
            brief,
            d,
            Bundle {
                model: src,
                extras: vec![("baseline.ax".into(), assembly::source(start))],
            },
            &log,
        )?;
        log["output"] = json!(out);
        return Ok((
            log,
            format!(
                "Verified {rod} mm rod, {:.6} mm crank. Torque bound {:.5} N m, side force bound {:.4} N. Written to {}",
                trial.crank_mm,
                trial.torque_upper_nm,
                trial.side_upper_n,
                out.display()
            ),
            true,
        ));
    }
    let status = if uncertain {
        "inconclusive"
    } else {
        "no_grid_match"
    };
    log["status"] = json!(status);
    log["attempts"] = json!(attempts);
    log["envelope_exclusions"] = json!(packaged_out);
    log["geometry_attempts"] = json!(builds);
    log["work_used"] = json!(budget - remaining);
    Ok((
        log,
        format!(
            "No verified design ({status}). Checked {} candidates after packaging constraints.",
            attempts.len()
        ),
        false,
    ))
}

fn balance(d: Drive, remaining: &mut usize) -> Result<Value, Value> {
    *remaining = remaining
        .checked_sub(2 * (4096 + 16384) + 721)
        .ok_or_else(|| error("BUDGET", "cycle verification budget exhausted"))?;
    let work = d.work(16384).map_err(|e| error("WORK", e))?;
    let tolerance =
        1e-6 * (1. + work.load_j + work.guide_friction_j + work.drag_j + work.max_kinetic_j);
    if work.max_partial_error_j > tolerance || work.cycle_error_j > tolerance {
        return Err(error("WORK", "work and kinetic energy do not balance"));
    }
    Ok(
        json!({"coarse":d.work(4096).map_err(|e|error("WORK",e))?,"fine":work,"tolerance_j":tolerance}),
    )
}

struct Bundle {
    model: String,
    extras: Vec<(String, String)>,
}
fn publish(out: &Path, brief: &str, d: Drive, bundle: Bundle, log: &Value) -> Result<(), Value> {
    let cycle: Vec<_> = (0..=720)
        .map(|i| {
            let u = f64::from(i) / 720.;
            let state = d.sample(115_f64.to_radians() + u * std::f64::consts::TAU);
            json!({"time_s":u*d.request.duration(),"state":state})
        })
        .collect();
    let pretty = |x: &Value| serde_json::to_string_pretty(x).map_err(|e| error("JSON", e));
    // Serialize first. The report is written last as the completion marker.
    let files = [
        ("brief.txt", brief.to_owned()),
        ("model.ax", bundle.model),
        ("motion.json", pretty(&assembly::motion(d))?),
        ("check.json", pretty(&assembly::plan(d))?),
        ("cycle.json", pretty(&json!(cycle))?),
        ("report.json", pretty(log)?),
    ];
    fs::create_dir(out).map_err(io_error)?;
    for (name, source) in bundle.extras {
        write_new(&out.join(name), source.as_bytes())?;
    }
    for (name, text) in files {
        write_new(&out.join(name), text.as_bytes())?
    }
    Ok(())
}
