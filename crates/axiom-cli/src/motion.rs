use super::*;
use axiom_motion::{Clip, Flight, Reach, Simulation};
pub(super) const SPEC: &str = "axiom simulate FILE.ax --plan JOINTS.json --out CLIP.json
axiom flight FILE.ax --plan SPHERES.json --out CLIP.json
axiom ik FILE.ax --plan REACH.json --out CLIP.json
axiom sweep FILE.ax --motion CLIP.json --pair A:B [--start S --end S]
axiom transmit FILE.ax --motion CLIP.json --plan LOADS.json
Loads use start_s, end_s, steps and loads [{joint, force_n or torque_nm}]. Positive demand is delivered
along the output axis. Ideal quasi-static linkage forces exclude inertia, friction and gravity.
All accept --set name=value and --json. Dynamics and sweeps accept --budget N.
Joint bodies use mass_kg, kind, name, axis, pivot_part, members, initial, velocity,
optional limits, spring, equilibrium, damping, drive, restitution and obstacles.
A passive hinge parallel to gravity can set rack_deg_per_mm for a signed ratio to the first
slider. Use zero initial settings on the hinge, no limits and a zero starting slider coordinate.
Set rack_backlash_deg for full flank travel on a kinematic follower without inertia feedback.
Optional shaft_fit screens a stepped pivot in a single through sleeve. See docs/algorithms/shaft.md.
Simulation uses name, hz, steps, gravity and bodies. Flight uses spheres and restitution.
IK uses rig (a clip), effector_part, targets [[seconds,[x,y,z]],...], iterations and tolerance_m.
Clip skins use part, axis and stops [[metres,bone],...]. A sweep requires slider-only paths.
Examples and numerical scope in docs/algorithms/dynamics.md.";

pub(super) fn compute(args: &[String]) -> Result<(Value, String, bool), Value> {
    let usage = || error("USAGE", SPEC);
    let [cmd, source, rest @ ..] = args else {
        return Err(usage());
    };
    let mut changes = vec![];
    let mut opts = std::collections::BTreeMap::new();
    let mut iter = rest.iter().map(String::as_str);
    while let Some(flag) = iter.next() {
        let value = iter.next().ok_or_else(usage)?;
        if flag == "--set" {
            changes.push(value.split_once('=').ok_or_else(usage)?)
        } else if opts.insert(flag, value).is_some() {
            return Err(usage());
        }
    }
    let budget = if cmd == "ik" {
        0
    } else {
        opts.remove("--budget")
            .map(str::parse)
            .transpose()
            .map_err(|_| usage())?
            .unwrap_or(axiom_geometry::DEFAULT_SCAN_BUDGET)
    };
    let input = read_limited(source, MAX_BYTES)?;
    let scene = axiom_language::parse(&input)
        .and_then(|ir| ir.evaluate_with(&changes))
        .map_err(|e| json!(e))?;
    let parts = &scene.parts;
    let fail = |e: String| error("MOTION", e);
    let start = std::time::Instant::now();
    if cmd == "transmit" {
        let path = opts.remove("--motion").ok_or_else(usage)?;
        let loads = opts.remove("--plan").ok_or_else(usage)?;
        if !opts.is_empty() {
            return Err(usage());
        }
        let plan: axiom_motion::LoadPlan =
            serde_json::from_str(&read_limited(loads, 65536)?).map_err(|e| error("PLAN", e))?;
        let tl = Clip::parse(&read_limited(path, 65536)?)
            .and_then(|c| c.bind(parts))
            .map_err(fail)?;
        let report = tl.transmit(&plan, budget).map_err(fail)?;
        let mut message = format!(
            "Ideal quasi-static transmission, {} samples, peak drive {:.6} N m, peak rod {:.6} N",
            report.samples.len(),
            report.peak_abs_input_nm,
            report.peak_abs_rod_n
        );
        if let Some(f) = report.peak_abs_slot_n {
            message.push_str(&format!(", peak slot {f:.6} N"));
        }
        return Ok((
            json!({"command":cmd,"status":"evaluated","method":"ideal quasi-static, signed delivered loads, positive rod compression","excluded":["inertia","friction","gravity","contact","material failure"],"clip":tl.name,"report":report,"seconds":start.elapsed().as_secs_f64(),"overrides":changes}),
            message,
            true,
        ));
    }
    if cmd == "sweep" {
        let path = opts.remove("--motion").ok_or_else(usage)?;
        let (a, b) = opts
            .remove("--pair")
            .and_then(|s| s.split_once(':'))
            .ok_or_else(usage)?;
        let tl = Clip::parse(&read_limited(path, 65536)?)
            .and_then(|c| c.bind(parts))
            .map_err(fail)?;
        let from = opts
            .remove("--start")
            .map(str::parse)
            .transpose()
            .map_err(|_| usage())?
            .unwrap_or(0.);
        let to = opts
            .remove("--end")
            .map(str::parse)
            .transpose()
            .map_err(|_| usage())?
            .unwrap_or(tl.duration());
        if !opts.is_empty() {
            return Err(usage());
        }
        let report = tl.sweep(a, b, from, to, budget).map_err(fail)?;
        let clear = report.first_contact_s.is_none();
        let msg = report.first_contact_s.map_or_else(
            || "clear".to_string(),
            |t| format!("first contact at {t:.10} s"),
        );
        return Ok((
            json!({"command":cmd,"status":if clear{"clear"}else{"contact"},"method":"continuous swept triangle SAT, piecewise translation, f64 with numerical padding","sweep":report,"seconds":start.elapsed().as_secs_f64(),"overrides":changes}),
            format!("{a} / {b} {msg}"),
            clear,
        ));
    }
    let plan = read_limited(opts.remove("--plan").ok_or_else(usage)?, 65536)?;
    let dest = Path::new(opts.remove("--out").ok_or_else(usage)?);
    if !opts.is_empty() || dest.extension().and_then(|s| s.to_str()) != Some("json") {
        return Err(usage());
    }
    let parse_error = |e: serde_json::Error| error("PLAN", e);
    let (clip, report, method) = match cmd.as_str() {
        "simulate" => {
            let sim: Simulation = serde_json::from_str(&plan).map_err(parse_error)?;
            let (clip, r) = sim
                .bake(parts, budget)
                .map_err(|e| match e.split_once(": ") {
                    Some((code, message)) if code.starts_with("SHAFT_") => error(code, message),
                    _ => fail(e),
                })?;
            (
                clip,
                json!(r),
                "fixed-step velocity Verlet, world joints and unilateral stops",
            )
        }
        "flight" => {
            let sim: Flight = serde_json::from_str(&plan).map_err(parse_error)?;
            let (clip, r) = sim.bake(parts, budget).map_err(fail)?;
            (
                clip,
                json!(r),
                "analytic ballistics, circumscribed sphere proxies, frictionless continuous impacts",
            )
        }
        "ik" => {
            let reach: Reach = serde_json::from_str(&plan).map_err(parse_error)?;
            let (clip, r) = reach.solve(parts).map_err(fail)?;
            (
                clip,
                json!(r),
                "joint-limited cyclic coordinate descent at target times",
            )
        }
        _ => return Err(usage()),
    };
    let text = serde_json::to_string(&clip).map_err(parse_error)?;
    let tl = Clip::parse(&text)
        .and_then(|c| c.bind(parts))
        .map_err(fail)?;
    let elapsed = start.elapsed().as_secs_f64();
    write_new(dest, text.as_bytes())?;
    Ok((
        json!({"command":cmd,"status":"baked","method":method,"clip":tl.name,"duration_s":tl.duration(),"tracks":tl.joints().len(),"report":report,"overrides":changes,"seconds":elapsed,"output":{"path":dest,"bytes":text.len()}}),
        format!(
            "Baked {} tracks over {} s to {}",
            tl.joints().len(),
            tl.duration(),
            dest.display()
        ),
        true,
    ))
}
