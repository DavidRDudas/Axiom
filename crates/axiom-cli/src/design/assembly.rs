use super::*;
use axiom_motion::{Clip, LoadPlan, Plan, Verdict};

const PARTS: [&str; 8] = [
    "bed",
    "guide",
    "carriage",
    "input__link",
    "rod__link",
    "shaft",
    "wrist",
    "tip",
];
pub(super) const GAP: f64 = 0.00045;
const START: f64 = 115.;
fn parts(d: Drive) -> &'static [&'static str] {
    if d.scotch_yoke {
        &[
            "bed",
            "guide",
            "yoke",
            "input__link",
            "block",
            "shaft",
            "wrist",
        ]
    } else {
        &PARTS
    }
}

pub(super) fn source(d: Drive) -> String {
    manufactured(d, d, None)
}

// The stationary guide, slot length and bed stay at their drawing dimensions
// when the machined crank or connecting rod differs from the design pitch.
pub(super) fn manufactured(d: Drive, drawing: Drive, widths: Option<[f64; 2]>) -> String {
    let mut src = if d.scotch_yoke {
        include_str!("yoke.ax")
    } else {
        include_str!("slider.ax")
    }
    .to_string();
    if let Some([slot, block]) = widths {
        let travel = drawing.request.stroke_mm;
        src=src.replace("@stock@",&format!("param travel = {travel:.12}mm\nparam slotWidth = {slot:.12}mm\nparam blockWidth = {block:.12}mm"))
            .replace("@slot@","slotWidth").replace("@block@","blockWidth");
    } else {
        src = src
            .replace("@stock@", "travel = 2*crank")
            .replace("@slot@", "20mm")
            .replace("@block@", "18mm");
    }
    for (key, v) in [
        ("crank", 1000. * d.crank_m),
        ("rod", 1000. * d.rod_m),
        ("offset", d.request.offset_mm),
        ("stroke", 1000. * drawing.stroke_m),
        ("center", 500. * (drawing.min_x_m + drawing.max_x_m)),
    ] {
        src = src.replace(&format!("@{key}@"), &format!("{v:.12}"));
    }
    for (a, b) in pairs(d) {
        src.push_str(&format!("\nclearance({a},{b},{}mm)", GAP * 1000.));
    }
    src.push('\n');
    src
}
fn pairs(d: Drive) -> impl Iterator<Item = (&'static str, &'static str)> {
    let list = parts(d);
    list.iter()
        .copied()
        .enumerate()
        .flat_map(move |(i, a)| list.iter().copied().skip(i + 1).map(move |b| (a, b)))
}

pub(super) fn motion(d: Drive) -> Value {
    let end = d.request.duration();
    if d.scotch_yoke {
        return json!({"name":"Yoke","tracks":[
            {"name":"Crank","pivot_part":"shaft","members":["input__link","wrist"],"axis":[0,0,1],"keys":[[0,0],[end,360]]},
            {"name":"Block","pivot_part":"wrist","members":["block"],"parent":"Crank","axis":[0,0,1]},
            {"name":"Ram","kind":"slider","axis":[1,0,0],"pivot_part":"guide","members":["yoke"]}
        ],"linkages":[{"input":"Crank","coupler":"Block","output":"Ram","pin":"yoke","scotch_yoke":true}]});
    }
    json!({"name":"Drive","tracks":[
        {"name":"Crank","pivot_part":"shaft","members":["input__link","wrist"],"axis":[0,0,1],"keys":[[0,0],[end,360]]},
        {"name":"Rod","pivot_part":"wrist","members":["rod__link"],"parent":"Crank","axis":[0,0,1]},
        {"name":"Ram","kind":"slider","axis":[1,0,0],"pivot_part":"guide","members":["carriage","tip"]}
    ],"linkages":[{"input":"Crank","coupler":"Rod","output":"Ram","pin":"tip"}]})
}
pub(super) fn plan(d: Drive) -> Value {
    let end = d.request.duration();
    let groups = pairs(d)
        .map(|(a, b)| json!({"left":[a],"right":[b],"minimum_m":GAP}))
        .collect::<Vec<_>>();
    json!({"start_s":0,"end_s":end,"steps":48,"max_depth":12,"groups":groups})
}

pub(super) fn verify(d: Drive, src: &str, remaining: &mut usize) -> Result<Value, String> {
    verify_size(d, src, choice::envelope(d), remaining)
}
pub(super) fn verify_size(
    d: Drive,
    src: &str,
    expected: [f64; 2],
    remaining: &mut usize,
) -> Result<Value, String> {
    let e = axiom_language::parse(src)
        .and_then(|p| p.evaluate_with(&[]))
        .map_err(|e| format!("{}: {}", e.code, e.message))?;
    let tl = Clip::parse(&motion(d).to_string())?.bind(&e.parts)?;
    let plan = Plan::parse(&plan(d).to_string())?;
    if e.parts.len() != parts(d).len()
        || e.scene.clearances.len() != plan.groups.len()
        || e.scene.solve.max_hard_error_m > 1e-9
        || e.scene.rotation.max_error_rad > 1e-9
    {
        return Err("incomplete assembly or excessive assembly residual".into());
    }
    let rounded = e.scene.check_f32_clearance(&e.parts)?;
    if rounded.len() != plan.groups.len() {
        return Err("incomplete rounded clearance coverage".into());
    }
    let idx = |id: &str| {
        e.parts
            .iter()
            .position(|p| p.name == id)
            .ok_or_else(|| format!("missing {id}"))
    };
    let wrist = idx("wrist")?;
    let (pin, bar) = if d.scotch_yoke {
        (idx("yoke")?, idx("block")?)
    } else {
        (idx("tip")?, idx("rod__link")?)
    };
    let center = |i: usize| {
        let b = e.parts[i].mesh.bounds().unwrap();
        (b.min + b.max) * 0.5
    };
    let (p, q) = (center(wrist), center(pin));
    // An independent unit-load transmission through the solved assembly
    // must reproduce the analytical displacement rate used for sizing.
    let end = tl.duration();
    let unit: LoadPlan = serde_json::from_value(json!({"start_s":0,"end_s":end,"steps":720,
        "loads":[{"joint":"Ram","force_n":1}]}))
    .map_err(|e| e.to_string())?;
    let report = tl.transmit(&unit, *remaining)?;
    *remaining = remaining
        .checked_sub(report.work + report.samples.len() * 4)
        .ok_or("drive verification budget exhausted")?;
    let mut closure = 0_f64;
    let mut track = 0_f64;
    let mut speed = 0_f64;
    let mut moment = 0_f64;
    let mut lo = axiom_geometry::Point::splat(f64::INFINITY);
    let mut hi = -lo;
    if d.request.offset_mm == 0. {
        *remaining = remaining
            .checked_sub(
                report.samples.len()
                    * e.parts
                        .iter()
                        .map(|p| p.mesh.positions().len())
                        .sum::<usize>(),
            )
            .ok_or("envelope budget exhausted")?;
    }
    for row in &report.samples {
        let t = row.time_s;
        let angle = START.to_radians() + std::f64::consts::TAU * (t / end);
        let state = d.sample(angle);
        let x = tl.transforms(t)?;
        if d.request.offset_mm == 0. {
            for (part, pose) in e.parts.iter().zip(&x) {
                for &v in part.mesh.positions() {
                    let p = pose.transform_point3(v);
                    lo = lo.min(p);
                    hi = hi.max(p);
                }
            }
        }
        let a = x[wrist].transform_point3(p);
        let b = x[pin].transform_point3(q);
        closure = closure.max(a.distance(x[bar].transform_point3(p)));
        if d.scotch_yoke {
            let axis = axiom_geometry::Point::Y;
            if x[bar].transform_vector3(axis).distance(axis) > 1e-9 {
                return Err("sliding block rotated relative to slot".into());
            }
            closure = closure.max((a.x - b.x).abs());
        } else {
            closure = closure.max(b.distance(x[bar].transform_point3(q)));
        }
        track = track
            .max((a.x - d.crank_m * angle.cos()).abs())
            .max((a.y - d.crank_m * angle.sin()).abs())
            .max((b.x - state.x_m).abs())
            .max((b.y - d.request.offset_mm * 0.001).abs());
        speed = speed.max((row.stages[0].output_speed_rad_s_or_m_s - state.speed_m_s).abs());
        moment = moment.max(
            (row.input_torque_nm["Crank"] * state.ground_reaction_n[0] - state.torque_nm).abs(),
        );
    }
    if closure > 1e-9 || track > 1e-9 || speed > 1e-8 || moment > 1e-7 {
        return Err(format!(
            "sized and generated motion disagree: closure {closure}, path {track}, speed {speed}, torque {moment}"
        ));
    }
    let envelope = if d.request.offset_mm == 0. {
        let [width, height] = expected;
        let size = (hi - lo) * 1000.;
        if (size.x - width).abs() > 1e-6 || (size.y - height).abs() > 1e-6 {
            return Err(format!(
                "envelope mismatch {size:?} vs {width} x {height} mm"
            ));
        }
        Some([size.x, size.y, size.z])
    } else {
        None
    };
    let clearance = tl.check(&plan, *remaining)?;
    *remaining -= clearance.work;
    if clearance.verdict != Verdict::Clear || clearance.pairs.len() != plan.groups.len() {
        let pair = clearance.pairs.iter().find(|p| p.verdict != Verdict::Clear);
        return Err(format!(
            "interval {:?} at {:?}",
            clearance.verdict,
            pair.map(|p| (&p.a, &p.b, p.witness_time_s))
        ));
    }
    Ok(
        json!({"parts":e.parts.len(),"triangles":e.parts.iter().map(|p|p.mesh.triangles().len()).sum::<usize>(),
        "translation_residual_m":e.scene.solve.max_hard_error_m,"rotation_residual_rad":e.scene.rotation.max_error_rad,
        "rounded_rest_pairs":rounded.len(),"minimum_rounded_rest_gap_m":rounded.iter().map(|p|p.query.solid_distance_m).fold(f64::INFINITY,f64::min),
        "sampled_size_mm":envelope,"checks":report.samples.len(),"max_closure_m":closure,"max_path_error_m":track,
        "max_rate_error_m_s":speed,"max_torque_error_nm":moment,"interval":clearance}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use axiom_language::Session;

    #[test]
    fn yoke_reverses_between_keys_and_survives_edits() {
        let q = Requirements {
            offset_mm: 0.,
            ..brief::parse(include_str!("../../../../examples/drive.txt")).unwrap()
        };
        let d = q.yoke().unwrap();
        let src = source(d);
        let mut session = Session::new(&src).unwrap();
        let mut clip = motion(d);
        clip["tracks"][0]["keys"] = json!([[0, 0], [1, -720], [2, 360]]);
        let valid = Clip::parse(&clip.to_string()).unwrap();
        let check = |s: &Session, r: f64| {
            let e = s.current();
            let timeline = valid.bind(&e.parts).unwrap();
            let idx = |name: &str| e.parts.iter().position(|p| p.name == name).unwrap();
            let (b, y) = (idx("block"), idx("yoke"));
            for i in 0..1000 {
                let t = (i as f64 + 0.362) / 500.;
                let phi = (115.
                    + if t < 1. {
                        -720. * t
                    } else {
                        -720. + 1080. * (t - 1.)
                    })
                .to_radians();
                let x = timeline.transforms(t).unwrap();
                let centre = |j: usize| {
                    let p = e.parts[j].mesh.bounds().unwrap();
                    x[j].transform_point3((p.max + p.min) * 0.5)
                };
                assert!((centre(b).x - centre(y).x).abs() < 1e-10);
                assert!((centre(b).y - r * phi.sin()).abs() < 1e-10);
                assert!((centre(y).x - r * phi.cos()).abs() < 1e-10);
                assert!(
                    x[b].transform_vector3(axiom_geometry::Point::Y)
                        .distance(axiom_geometry::Point::Y)
                        < 1e-10
                );
            }
            timeline.transforms(1.2356).unwrap()
        };
        let original = check(&session, 0.04);
        let edit = [("crank", "45mm")];
        session.edit(&edit).unwrap();
        let other = Session::with_settings(&src, &edit).unwrap();
        let after = check(&session, 0.045);
        assert_eq!(after, check(&other, 0.045));
        assert_eq!(
            session
                .current()
                .scene
                .check_f32_clearance(&session.current().parts)
                .unwrap()
                .len(),
            21
        );
        for (p, fresh) in session.current().parts.iter().zip(&other.current().parts) {
            assert_eq!(p.mesh.positions(), fresh.mesh.positions());
        }
        let rev = session.revision();
        assert!(
            session
                .edit(&[("drive", "40deg"), ("crank", "-2mm")])
                .is_err()
        );
        assert_eq!(session.revision(), rev);
        assert_eq!(check(&session, 0.045), after);
        assert!(session.undo());
        assert_eq!(check(&session, 0.04), original);
        assert!(session.redo());
        assert_eq!(check(&session, 0.045), after);
        let misaligned =
            Session::new(&src.replace("pin(yoke,slide,", "pin(yoke,slide+0.1mm,")).unwrap();
        assert!(valid.bind(&misaligned.current().parts).is_err());
        clip["tracks"][2]["axis"] = json!([0, 0, 1]);
        assert!(
            Clip::parse(&clip.to_string())
                .unwrap()
                .bind(&session.current().parts)
                .is_err()
        );
    }

    #[test]
    fn generated_drive_is_editable_and_failed_edits_roll_back() {
        let q = brief::parse(include_str!("../../../../examples/drive.txt")).unwrap();
        let chosen = (1..=q.max_rod_mm)
            .filter_map(|i| q.size(i))
            .find(|d| {
                let mut budget = 100_000;
                d.test(&mut budget).unwrap().outcome == Outcome::WithinLimits
            })
            .unwrap();
        assert_eq!(chosen.rod_m, 0.195);
        let src = source(chosen);
        let mut session = Session::new(&src).unwrap();
        let clip = Clip::parse(&motion(chosen).to_string()).unwrap();
        let transforms = |s: &Session| {
            clip.bind(&s.current().parts)
                .unwrap()
                .transforms(0.11221)
                .unwrap()
        };
        let initial = transforms(&session);
        session.save_checkpoint("first").unwrap();
        let edit = [("rodLength", "196mm"), ("offset", "11mm")];
        let updated = session.edit(&edit).unwrap();
        let fresh = Session::with_settings(&src, &edit).unwrap();
        assert!(
            updated.scene.solve.max_hard_error_m < 1e-9
                && updated.scene.rotation.max_error_rad < 1e-9
        );
        assert_eq!(updated.scene.clearances.len(), 28);
        assert_eq!(
            updated
                .scene
                .check_f32_clearance(&updated.parts)
                .unwrap()
                .len(),
            28
        );
        for (a, b) in updated.parts.iter().zip(&fresh.current().parts) {
            assert_eq!(a.mesh.positions(), b.mesh.positions());
        }
        let after = transforms(&session);
        assert_eq!(after, transforms(&fresh));
        assert_ne!(after, initial);
        let revision = session.revision();
        let err = session
            .edit(&[("crank", "41mm"), ("rodLength", "1mm")])
            .unwrap_err();
        assert_eq!(err.code, "LINKAGE_UNREACHABLE");
        assert_eq!(revision, session.revision());
        assert_eq!(after, transforms(&session));
        assert!(session.undo());
        assert_eq!(initial, transforms(&session));
        assert!(session.redo());
        assert_eq!(after, transforms(&session));
        session.restore_checkpoint("first").unwrap();
        assert_eq!(initial, transforms(&session));
    }
}
