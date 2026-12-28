use super::{error, read_limited};
use axiom_motion::rotor::{Brief, Design, Experiment, Layout};
use serde_json::{Value, json};

use axiom_motion::rotor::lifecycle;
pub const LIFE_SPEC: &str =
    "axiom lifecycle REQUEST.json [--json] | axiom lifecycle --test EXPERIMENT.json [--json]
See examples/lifecycle.json. Include rotor and service. Checks ordered service blocks,
projected sleeve wear and an unloaded run-up from rest after service. Relative
half-widths are percentages. The sequence bound uses independent stress intervals.
The transient checks ten scenarios at 48 steps per fastest period. These are
screens, not reliability probabilities. 30 million total steps, 2 million per path.
Optional service.bedding has initial_multiple and decay_m. See examples/bedding.json.
Tests include sequence, wear, passage, beam_mode (pinned uniform shaft and point disk),
probe_passage (linear projection, stations in mm from left bearing) and bearing_history
(blocks of [load N, travel m], prior_m, area_mm2, rate_mm3_nm and bedding).";
pub const SPINDLE: &str =
    "axiom spindle REQUEST.json [--json] | axiom spindle --bearing CURVE.json [--json]
axiom spindle --response RESPONSE.json [--json] | axiom spindle --identify FIT.json [--json]
axiom spindle --balance BALANCE.json [--json]
axiom spindle --interference REQUEST.json [--json]
Use examples/split.json or provide phase_deg per sweep for coherent two-mode fits.
axiom spindle --split REQUEST.json [--json]
See examples/split.json for a load-dependent amplitude envelope with one or
two resonances. Use positive grams per installed weight and sorted rpm samples.
axiom spindle --probe REQUEST.json [--json]
Use the --load schema with isolated-trial cross-validation for probe bias.
axiom spindle --load REQUEST.json [--json]
See examples/load.json for simultaneous masses in grams at a common radius,
single-speed trial calibration and runout-corrected peak displacement in um.
axiom spindle --phase REQUEST.json [--json]
See examples/phase.json for compensated two-disk response and phase selection.
axiom spindle --curves REQUEST.json [--json]
See examples/curves.json for independent speed responses from isolated trials.
axiom spindle --bridge REQUEST.json [--json]
See examples/bridge.json for two-plane response at new speeds on one machine.
axiom spindle --sweep REQUEST.json [--json]
See examples/sweep.json for nonlinear measured response across speeds and bearing states.
axiom spindle --survey REQUEST.json [--json]
See examples/survey.json for measured baseline and separate disk trials.
axiom spindle --duplex REQUEST.json [--json]
See examples/duplex.json for two rotating disks on a shared flexible shaft.
axiom spindle --runup REQUEST.json [--json]
See examples/runup.json for shaft bow, trial weights, probe runout and radial contact.
axiom spindle --film REQUEST.json [--json]
See examples/film.json and examples/film-rotor.json for finite-length journals,
a pressure-fed axial groove and optional steady bulk heating.
axiom spindle --operating MAP.json [--json]
See examples/operating.json for journal loads and examples/operating-rotor.json
for synchronous shaft sweeps with two short oil-film bearings.
axiom spindle --transfer RUNS.json [--json]
See examples/transfer.json for single-speed checks on installed weights and probe responses.
axiom spindle --magnitudes READINGS.json [--json]
See examples/magnitudes.json for one-plane amplitude ranges without measured phases.
axiom spindle --repeat REPEATS.json [--json] | axiom spindle --stiffness MODES.json [--json]
See examples/repeats.json for phase-referenced repeat records and error limits.
See examples/stiffness.json for same-machine calibration from measured modes.
See examples/balance.json and examples/trials.json for phase-referenced imbalance
estimates from modeled or measured influence coefficients.
See examples/response.json for steady 1x response and examples/identify.json
for bounded estimation from positive peak-to-peak amplitudes in micrometres.
See examples/bearing-curve.json for 1..128 increasing radial loads in N at fixed
installation conditions. Zero transverse stiffness precludes a shaft analysis.
See examples/spindle.json. Uniform shaft with two independent supports and up to eight
annular disks. Use mm, kg, MPa, N and rpm. Include pedestal stiffness N/mm and tilt
stiffness N m/rad. Optional drive_n_mm restrains station zero. Sleeve or balls
contact requires free tilt, no drive restraint and a radial gap.
Optional housing_kg adds a translating support mass. See examples/installed.json
for a compliant race, radial interference, temperature and supplied film.
Inertia settings point, rotary or spinning. Use 4..80 elements plus station splits,
up to 24 sorted nonnegative spin speeds. Null means above the requested ceiling.
Outputs small-deflection statics and undamped frequencies, not permissible speeds.";
pub fn run_spindle(args: &[String]) -> Result<(Value, String, bool), Value> {
    if let [flag, file] = args
        && matches!(
            flag.as_str(),
            "--response"
                | "--identify"
                | "--balance"
                | "--stiffness"
                | "--repeat"
                | "--magnitudes"
                | "--transfer"
                | "--operating"
                | "--film"
                | "--interference"
                | "--split"
                | "--probe"
                | "--load"
                | "--phase"
                | "--curves"
                | "--bridge"
                | "--sweep"
                | "--survey"
                | "--duplex"
                | "--runup"
        )
    {
        use axiom_motion::spindle::response::{Identification, Response};
        let data = read_limited(file, 65536)?;
        let v = if flag == "--response" {
            let q: Response = serde_json::from_str(&data).map_err(|e| error("SPINDLE_INPUT", e))?;
            let trace = q.analyze().map_err(|e| error("SPINDLE", e))?;
            json!({"status":"estimate","approval":false,"request":q,"trace":trace})
        } else if flag == "--interference" {
            let q: axiom_motion::spindle::response::balance::interference::Request =
                serde_json::from_str(&data).map_err(|e| error("SPINDLE_INPUT", e))?;
            let estimate = q.analyze().map_err(|e| error("SPINDLE", e))?;
            json!({"status":"estimate","approval":false,"request":q,"estimate":estimate})
        } else if flag == "--split" {
            let q: axiom_motion::spindle::response::balance::split::Request =
                serde_json::from_str(&data).map_err(|e| error("SPINDLE_INPUT", e))?;
            let estimate = q.analyze().map_err(|e| error("SPINDLE", e))?;
            json!({"status":"estimate","approval":false,"request":q,"estimate":estimate})
        } else if flag == "--probe" {
            let q: axiom_motion::spindle::response::balance::load::Request =
                serde_json::from_str(&data).map_err(|e| error("SPINDLE_INPUT", e))?;
            let estimate = q.analyze_probes().map_err(|e| error("SPINDLE", e))?;
            json!({"status":"estimate","approval":false,"request":q,"estimate":estimate})
        } else if flag == "--load" {
            let q: axiom_motion::spindle::response::balance::load::Request =
                serde_json::from_str(&data).map_err(|e| error("SPINDLE_INPUT", e))?;
            let estimate = q.analyze().map_err(|e| error("SPINDLE", e))?;
            json!({"status":"estimate","approval":false,"request":q,"estimate":estimate})
        } else if flag == "--phase" {
            let q: axiom_motion::spindle::response::balance::phase::Request =
                serde_json::from_str(&data).map_err(|e| error("SPINDLE_INPUT", e))?;
            let estimate = q.analyze().map_err(|e| error("SPINDLE", e))?;
            json!({"status":"estimate","approval":false,"request":q,"estimate":estimate})
        } else if flag == "--curves" {
            let q: axiom_motion::spindle::response::balance::curves::Curves =
                serde_json::from_str(&data).map_err(|e| error("SPINDLE_INPUT", e))?;
            let estimate = q.analyze().map_err(|e| error("SPINDLE", e))?;
            json!({"status":"estimate","approval":false,"request":q,"estimate":estimate})
        } else if flag == "--bridge" {
            let q: axiom_motion::spindle::response::balance::bridge::Bridge =
                serde_json::from_str(&data).map_err(|e| error("SPINDLE_INPUT", e))?;
            let estimate = q.analyze().map_err(|e| error("SPINDLE", e))?;
            json!({"status":"estimate","approval":false,"request":q,"estimate":estimate})
        } else if flag == "--sweep" {
            let q: axiom_motion::spindle::response::balance::sweep::Sweep =
                serde_json::from_str(&data).map_err(|e| error("SPINDLE_INPUT", e))?;
            let estimate = q.analyze().map_err(|e| error("SPINDLE", e))?;
            json!({"status":"estimate","approval":false,"request":q,"estimate":estimate})
        } else if flag == "--survey" {
            let q: axiom_motion::spindle::response::balance::survey::Survey =
                serde_json::from_str(&data).map_err(|e| error("SPINDLE_INPUT", e))?;
            let estimate = q.analyze().map_err(|e| error("SPINDLE", e))?;
            json!({"status":"estimate","approval":false,"request":q,"estimate":estimate})
        } else if flag == "--duplex" {
            let q: axiom_motion::spindle::response::duplex::Duplex =
                serde_json::from_str(&data).map_err(|e| error("SPINDLE_INPUT", e))?;
            let estimate = q.analyze().map_err(|e| error("SPINDLE", e))?;
            json!({"status":"estimate","approval":false,"request":q,"estimate":estimate})
        } else if flag == "--runup" {
            let q: axiom_motion::spindle::response::runup::Runup =
                serde_json::from_str(&data).map_err(|e| error("SPINDLE_INPUT", e))?;
            let estimate = q.analyze().map_err(|e| error("SPINDLE", e))?;
            json!({"status":"estimate","approval":false,"request":q,"estimate":estimate})
        } else if flag == "--film" {
            let q: axiom_motion::spindle::response::film::FilmTest =
                serde_json::from_str(&data).map_err(|e| error("SPINDLE_INPUT", e))?;
            let estimate = q.analyze().map_err(|e| error("SPINDLE", e))?;
            json!({"status":"estimate","approval":false,"request":q,"estimate":estimate})
        } else if flag == "--operating" {
            let q: axiom_motion::spindle::response::operating::Operating =
                serde_json::from_str(&data).map_err(|e| error("SPINDLE_INPUT", e))?;
            let estimate = q.analyze().map_err(|e| error("SPINDLE", e))?;
            json!({"status":"estimate","approval":false,"request":q,"estimate":estimate})
        } else if flag == "--transfer" {
            let q: axiom_motion::spindle::response::balance::transfer::Transfer =
                serde_json::from_str(&data).map_err(|e| error("SPINDLE_INPUT", e))?;
            let estimate = q.analyze().map_err(|e| error("SPINDLE", e))?;
            json!({"status":"estimate","approval":false,"request":q,"estimate":estimate})
        } else if flag == "--magnitudes" {
            let q: axiom_motion::spindle::response::balance::magnitude::Magnitudes =
                serde_json::from_str(&data).map_err(|e| error("SPINDLE_INPUT", e))?;
            let estimate = q.estimate().map_err(|e| error("SPINDLE", e))?;
            json!({"status":"estimate","approval":false,"request":q,"estimate":estimate})
        } else if flag == "--stiffness" {
            let q: axiom_motion::spindle::modal::ModalTest =
                serde_json::from_str(&data).map_err(|e| error("SPINDLE_INPUT", e))?;
            let estimate = q.estimate().map_err(|e| error("SPINDLE", e))?;
            json!({"status":"estimate","approval":false,"request":q,"estimate":estimate})
        } else if flag == "--repeat" {
            let q: axiom_motion::spindle::response::balance::repeat::RepeatTest =
                serde_json::from_str(&data).map_err(|e| error("SPINDLE_INPUT", e))?;
            let estimate = q.estimate().map_err(|e| error("SPINDLE", e))?;
            json!({"status":"estimate","approval":false,"request":q,"estimate":estimate})
        } else if flag == "--balance" {
            let q: axiom_motion::spindle::response::balance::Balance =
                serde_json::from_str(&data).map_err(|e| error("SPINDLE_INPUT", e))?;
            let fit = q.fit().map_err(|e| error("SPINDLE", e))?;
            json!({"status":"estimate","approval":false,"request":q,"fit":fit})
        } else {
            let q: Identification =
                serde_json::from_str(&data).map_err(|e| error("SPINDLE_INPUT", e))?;
            let fit = q.fit().map_err(|e| error("SPINDLE", e))?;
            json!({"status":"estimate","approval":false,"request":q,"fit":fit})
        };
        let t = v.to_string();
        return Ok((v, t, true));
    }
    if let [flag, file] = args
        && flag == "--bearing"
    {
        let q: axiom_motion::spindle::BearingTest =
            serde_json::from_str(&read_limited(file, 65536)?)
                .map_err(|e| error("SPINDLE_INPUT", e))?;
        let curve = q.curve().map_err(|e| error("SPINDLE", e))?;
        let v = json!({"status":"estimate","approval":false,"request":q,"curve":curve});
        let t = v.to_string();
        return Ok((v, t, true));
    }
    let [file] = args else {
        return Err(error("ARGUMENT", SPINDLE));
    };
    let q: axiom_motion::spindle::Machine =
        serde_json::from_str(&read_limited(file, 65536)?).map_err(|e| error("SPINDLE_INPUT", e))?;
    let p = q.analyze().map_err(|e| error("SPINDLE", e))?;
    let v = json!({"status":"estimate","approval":false,"request":q,"prediction":p});
    let t = v.to_string();
    Ok((v, t, true))
}
pub const SPEC: &str =
    "axiom rotor REQUEST.json [--json] | axiom rotor --test EXPERIMENT.json [--json]
Bounded single-disk shaft and guard redesign. Between-bearing or overhung layout.
See examples/rotor.json. Units mm, N, MPa, rpm and g mm. Supply sorted catalogs,
combined manufacturing half-widths, Basquin parameters, damping, load blocks and
limits. Up to 4096 trials. Objective is rotating grams + gap_cost_g_per_mm * gap.
--test supports critical, life, sweep and balance component comparisons. Experimental only.";

fn drawing(q: &Brief, d: Design) -> String {
    let (place, length, kind) = match d.layout {
        Layout::Between => ("span/2", "span+24mm", "between"),
        Layout::Overhung => ("span+extension", "span+extension+24mm", "overhung"),
    };
    format!(
        r#"# Axiom rotor / {kind}. Nominal stationary geometry. Rerun rotor after edits.
param span = {}mm
param extension = {}mm
param journal = {}mm
param radialGap = {}mm
station = {place}
overall = {length}
r = journal/2
finish(1,0.025,0.068,0.124,0.33,0.52)
finish(2,0.071,0.359,0.355,0.31,0.35)
finish(3,0.65,0.73,0.81,0.17,0.84)
finish(4,0.96,0.32,0.044,0.24,0.60)
finish(5,0.13,0.22,0.34,0.26,0.59)
stand = translate(box(86mm,14mm,44mm),23mm,0,0)
seat = difference(stand,cylinder(r+0.05mm,22mm,96)) | rotate(0,0,-90deg) | material(2)
left = translate(seat,0,0,0)
right = translate(seat,span,0,0)
base = box(overall+10mm,7mm,136mm) | translate(overall/2-12mm,-69.5mm,0) | material(1)
shaft = cylinder(r,overall,96) | rotate(0,0,-90deg) | translate(overall/2-12mm,0,0) | material(3)
disk = revolve(96,r,-9mm,50mm,-9mm,50mm,9mm,r,9mm) | rotate(0,0,-90deg) | translate(station,0,0) | material(4)
guard = difference(box(132mm,24mm,132mm),cylinder(50mm+radialGap,30mm,96)) | rotate(0,0,-90deg) | translate(station,0,0) | material(5)
emit(base,left,right,shaft,disk,guard)
clearance(guard,disk,{}mm)
clearance(shaft,left,0.02mm)
clearance(shaft,right,0.02mm)
clearance(guard,left,1mm)
clearance(guard,right,1mm)
"#,
        d.span_mm, q.overhang_mm, d.diameter_mm, d.gap_mm, q.min_gap_mm
    )
}

fn check(src: &str, d: Design, q: &Brief) -> Result<Value, String> {
    let e = axiom_language::parse(src)
        .and_then(|p| p.evaluate_with(&[]))
        .map_err(|e| format!("{} {}", e.code, e.message))?;
    let rounded = e.scene.check_f32_clearance(&e.parts)?;
    if e.parts.len() != 6
        || e.scene.clearances.len() != 5
        || rounded.len() != 5
        || e.scene.solve.max_hard_error_m > 1e-9
        || e.scene.rotation.max_error_rad > 1e-9
    {
        return Err("incomplete rotor verification".into());
    }
    let target = if d.layout == Layout::Between {
        d.span_mm / 2.
    } else {
        d.span_mm + q.overhang_mm
    };
    let mut parts = vec![];
    for part in &e.parts {
        let mesh = part.mesh.inspect();
        let b = part.mesh.bounds().ok_or("missing rotor bounds")?;
        let center = (b.min + b.max) * 500.;
        let size = (b.max - b.min) * 1000.;
        if !mesh.passes_basic_checks
            || matches!(part.name.as_str(), "disk" | "guard") && (center.x - target).abs() > 1e-7
            || part.name == "shaft" && (size.y - d.diameter_mm).abs() > 1e-7
        {
            return Err(format!("invalid rotor part {}", part.name));
        }
        parts.push(json!({"part":part.name,"center_mm":center.to_array(),"size_mm":size.to_array(),"triangles":mesh.triangles}));
    }
    Ok(json!({"parts":parts,"clearances":5,"rounded_clearances":rounded.len()}))
}
pub fn run(args: &[String]) -> Result<(Value, String, bool), Value> {
    if let [arg, file] = args
        && arg == "--test"
    {
        let q: Experiment = serde_json::from_str(&read_limited(file, 65536)?)
            .map_err(|e| error("ROTOR_INPUT", e))?;
        let p = q.predict().map_err(|e| error("ROTOR_TEST", e))?;
        let v = json!({"status":"estimate","approval":false,"prediction":p});
        let t = v.to_string();
        return Ok((v, t, true));
    }
    let [file] = args else {
        return Err(error("ARGUMENT", SPEC));
    };
    let request: Brief =
        serde_json::from_str(&read_limited(file, 65536)?).map_err(|e| error("ROTOR_INPUT", e))?;
    let prediction = request.search().map_err(|e| error("ROTOR", e))?;
    finish(&request, &prediction, &request)
}
pub fn run_lifecycle(args: &[String]) -> Result<(Value, String, bool), Value> {
    if let [arg, file] = args
        && arg == "--test"
    {
        let q: lifecycle::Experiment = serde_json::from_str(&read_limited(file, 65536)?)
            .map_err(|e| error("LIFECYCLE_INPUT", e))?;
        let p = q.predict().map_err(|e| error("LIFECYCLE_TEST", e))?;
        let v = json!({"status":"estimate","approval":false,"prediction":p});
        let t = v.to_string();
        return Ok((v, t, true));
    }
    let [file] = args else {
        return Err(error("ARGUMENT", LIFE_SPEC));
    };
    let q: lifecycle::Request = serde_json::from_str(&read_limited(file, 65536)?)
        .map_err(|e| error("LIFECYCLE_INPUT", e))?;
    let p = q.search().map_err(|e| error("LIFECYCLE", e))?;
    finish(&q.rotor, &p, &q)
}
fn finish(
    request: &Brief,
    prediction: &axiom_motion::rotor::Report,
    original: &impl serde::Serialize,
) -> Result<(Value, String, bool), Value> {
    let (status, source, geometry) = if !prediction.complete {
        ("budget", None, None)
    } else if let Some(v) = &prediction.selected {
        let src = drawing(request, v.design);
        let checked = check(&src, v.design, request).map_err(|e| error("ROTOR_GEOMETRY", e))?;
        ("candidate", Some(src), Some(checked))
    } else {
        ("infeasible", None, None)
    };
    let value = json!({"status":status,"approval":false,"request":original,"prediction":prediction,"geometry":geometry,"source":source});
    let text = value.to_string();
    Ok((value, text, true))
}
