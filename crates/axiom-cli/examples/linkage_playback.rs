//! Verify actual native transforms independently of the circle-chord solver.
use axiom_geometry::Point2 as P;
use axiom_language::Session;
use axiom_motion::Clip;
use serde_json::{Value, json};
use std::time::Instant;

fn arm(tip: P, base: P, bar: f64, r: f64, side: f64) -> P {
    let v = tip - base;
    let d = v.length();
    let cos = (d * d + r * r - bar * bar) / (2. * r * d);
    assert!(cos.abs() < 1.);
    base + P::from_angle(v.to_angle() - side * cos.acos()) * r
}

fn measure(model: &str, edited: bool, turns: i32, side: i32, baked: bool) -> Value {
    let relay = model == "relay";
    let press = model == "press";
    let (source, clip) = if press {
        (
            include_str!("../../../examples/press.ax"),
            include_str!("../../../examples/press.json"),
        )
    } else if relay {
        (
            include_str!("../../../examples/relay.ax"),
            include_str!("../../../examples/relay.json"),
        )
    } else {
        (
            include_str!("../../../examples/rocker.ax"),
            if baked {
                include_str!("../../../examples/rocker.json")
            } else {
                include_str!("../../../examples/rocker.live.json")
            },
        )
    };
    let branch = side.to_string();
    let mut edits = vec![("branch", branch.as_str())];
    if relay {
        edits.push(("secondBranch", branch.as_str()));
    }
    if edited {
        if press {
            edits.extend([("offset", "58mm"), ("reachPitch", "160mm")]);
        } else {
            edits.push(("crank", "46mm"));
            if relay {
                edits.push(("reachPitch", "161mm"));
            }
        }
    }
    let model = Session::with_settings(source, &edits).unwrap();
    let e = model.current();
    let mut c = Clip::parse(clip).unwrap();
    if !baked {
        c.tracks[0].keys[1][1] = 360. * f64::from(turns);
    }
    let tl = c.bind(&e.parts).unwrap();
    let index = |name: &str| e.parts.iter().position(|p| p.name == name).unwrap();
    let center = |i: usize| {
        let b = e.parts[i].mesh.bounds().unwrap();
        (b.min + b.max) * 0.5
    };
    let mut links = vec![("bar__link", "nw", "ne")];
    if relay || press {
        links.push(("reach__link", "ne", "tip"));
    }
    let markers: Vec<_> = links
        .iter()
        .map(|&(bar, a, b)| {
            let i = index(a);
            let j = index(b);
            (index(bar), i, j, center(i), center(j))
        })
        .collect();
    let offset = if relay { 0.153 } else { 0.08 };
    let mut errors = vec![0_f64; links.len()];
    let mut reference = 0_f64;
    let mut max_keys = 0_f64;
    let n = 14400;
    let side_f = f64::from(side);
    let start = Instant::now();
    for k in 0..=n {
        let u = f64::from(k) / f64::from(n);
        let x = tl.transforms(4. * u).unwrap();
        let theta = (115. + 360. * u * f64::from(turns)).to_radians();
        let left = P::new(-offset, 0.)
            + P::from_angle(theta) * if edited && !press { 0.046 } else { 0.042 };
        let middle = arm(left, P::new(0.16 - offset, 0.), 0.144, 0.09, side_f);
        let mut expected = [left, middle, P::ZERO];
        if press {
            let (y, length) = if edited {
                (0.058, 0.160_f64)
            } else {
                (0.055, 0.158)
            };
            expected[2] = P::new(
                middle.x + (length * length - (y - middle.y).powi(2)).sqrt(),
                y,
            );
        }
        if relay {
            expected[2] = arm(
                middle,
                P::new(0.153, 0.),
                if edited { 0.161 } else { 0.158 },
                0.105,
                side_f,
            );
        }
        for (j, &(bar, a, b, p, q)) in markers.iter().enumerate() {
            for (part, v, target) in [(a, p, expected[j]), (b, q, expected[j + 1])] {
                let actual = x[part].transform_point3(v);
                let error = x[bar].transform_point3(v).distance(actual);
                errors[j] = errors[j].max(error);
                if k % 40 == 0 {
                    max_keys = max_keys.max(error);
                }
                reference = reference.max(actual.truncate().distance(target));
            }
        }
    }
    let seconds = start.elapsed().as_secs_f64();
    for t in [3.991, 0.12572, 1.04391, 0., 4.] {
        let x = tl.transforms(t).unwrap();
        let _ = tl.pose(2.185).unwrap();
        assert_eq!(tl.transforms(t).unwrap(), x);
    }
    assert!(max_keys < 1e-12);
    if baked {
        assert!(errors[0] > 2e-6 && errors[0] < 3e-6);
    } else {
        assert!(reference < 1e-12 && errors.iter().all(|x| *x < 1e-12));
    }
    let mut min_margin = f64::INFINITY;
    for count in [None, Some(96)] {
        let fit = tl.framing(count).unwrap();
        let steps = count.unwrap_or(1009);
        for i in 0..steps {
            let x = tl
                .transforms(4. * (f64::from(i) / f64::from(steps)))
                .unwrap();
            for (p, m) in e.parts.iter().zip(x) {
                for &v in p.mesh.positions() {
                    let q = m.transform_point3(v);
                    let margin = (q - fit.bounds.min).min(fit.bounds.max - q).min_element();
                    assert!(margin >= -1e-13);
                    min_margin = min_margin.min(margin);
                }
            }
        }
    }
    let rounded = e.scene.check_f32_clearance(&e.parts).unwrap();
    let min_glb = rounded
        .iter()
        .map(|q| q.query.solid_distance_m)
        .fold(f64::INFINITY, f64::min);
    json!({"clip":tl.name,"turns":turns,"branch":side,"baked":baked,"edits":edits,"samples":n+1,"seconds_with_reference":seconds,"max_pin_reference_m":reference,"max_closure_m":errors,"max_closure_at_integer_degree_samples_m":max_keys,"min_bounds_margin_m":min_margin,"live_probe_times":1009,"sequence_frames":96,"rest_pairs":rounded.len(),"rest_min_glb_m":min_glb,"max_hard_m":e.scene.solve.max_hard_error_m,"max_rad":e.scene.rotation.max_error_rad})
}
fn main() {
    let results = [
        measure("rocker", false, 1, 1, true),
        measure("rocker", false, 1, 1, false),
        measure("relay", false, 1, 1, false),
        measure("relay", true, -1, 1, false),
        measure("relay", false, -1, -1, false),
        measure("relay", true, 2, 1, false),
        measure("press", false, 1, 1, false),
        measure("press", true, -1, 1, false),
        measure("press", false, 2, 1, false),
    ];
    println!("{}", serde_json::to_string_pretty(&results).unwrap());
}
