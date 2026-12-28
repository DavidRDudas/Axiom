use axiom_language::Session;
use axiom_motion::{Clip, LoadPlan};
use serde_json::json;

const MODEL: &str = include_str!("../../../examples/press.ax");
const CLIP: &str = include_str!("../../../examples/press.json");

fn plan(loads: serde_json::Value) -> LoadPlan {
    serde_json::from_value(json!({"start_s":0,"end_s":4,"steps":137,"loads":loads})).unwrap()
}

#[test]
fn simultaneous_loads_match_work_in_both_directions() {
    let session = Session::new(MODEL).unwrap();
    let parts = &session.current().parts;
    let index = |id: &str| parts.iter().position(|p| p.name == id).unwrap();
    let pin = index("tip");
    let bar = index("reach__link");
    let bounds = parts[pin].mesh.bounds().unwrap();
    let point = (bounds.min + bounds.max) * 0.5;
    let load = plan(json!([{"joint":"Ram","force_n":100},{"joint":"Follower","torque_nm":0.7}]));
    for turn in [360., -360.] {
        let mut clip = Clip::parse(CLIP).unwrap();
        clip.tracks[0].keys[1][1] = turn;
        let tl = clip.bind(parts).unwrap();
        let report = tl.transmit(&load, 2000).unwrap();
        assert!(report.max_power_residual_w < 1e-12);
        assert!(report.peak_abs_rod_n > 100.);
        assert!(tl.sweep("carriage", "guide", 0., 4., 1_000_000).is_err());
        for row in &report.samples {
            let t = row.time_s;
            let x = tl.transforms(t).unwrap();
            let on = |i: usize| x[i].transform_point3(point);
            assert!(on(bar).distance(on(pin)) < 1e-12);
            assert!((on(pin).y - point.y).abs() < 1e-13);
            if t > 0. && t < 4. {
                let a = tl.joint_values(t - 1e-5).unwrap();
                let b = tl.joint_values(t + 1e-5).unwrap();
                let work = 100. * (b[4] - a[4]) + 0.7 * (b[2] - a[2]).to_radians();
                let torque = work / (b[0] - a[0]).to_radians();
                assert!((row.input_torque_nm["Crank"] - torque).abs() < 1e-7);
                assert!((row.delivered_power_w - work / 2e-5).abs() < 1e-7);
            }
        }
    }
}

#[test]
fn reject_bad_axes_loads_units_and_budgets() {
    let session = Session::new(MODEL).unwrap();
    let parts = &session.current().parts;
    let mut clip = Clip::parse(CLIP).unwrap();
    let tl = clip.bind(parts).unwrap();
    for d in [
        json!([]),
        json!([{"joint":"Ram","torque_nm":1}]),
        json!([{"joint":"Ram","force_n":1},{"joint":"Ram","force_n":2}]),
        json!([{"joint":"Follower","force_n":2}]),
        json!([{"joint":"Crank","torque_nm":2}]),
        json!([{"joint":"Ram","force_n":2,"torque_nm":1}]),
    ] {
        assert!(tl.transmit(&plan(d), 2000).is_err());
    }
    let mut load = plan(json!([{"joint":"Ram","force_n":-20}]));
    assert!(tl.transmit(&load, 1517).is_err());
    assert!(tl.transmit(&load, 1518).unwrap().samples[0].stages[1].rod_compression_n < 0.);
    load.steps = 16385;
    assert!(tl.transmit(&load, usize::MAX).is_err());
    clip.tracks[4].axis = [0., 0., 1.];
    assert!(clip.bind(parts).is_err());
    for args in [
        "",
        "1mm,1mm,0mm,0deg",
        "1mm,1mm,1rad,0deg,1",
        "1mm,1mm,1mm,1mm,1",
        "1mm,1mm,0mm,0deg,0",
    ] {
        assert!(Session::new(&format!("p=slider_position({args})\nm=box(p,1mm,1mm)")).is_err());
    }
}

#[test]
fn reduction_keeps_pin_axes_and_shaft_surfaces() {
    use axiom_game::{Collision, Options, build_with_motion};
    let session = Session::new(MODEL).unwrap();
    let e = session.current();
    let opts = Options {
        triangles: 7000,
        lods: 2,
        instances: true,
        collision: Collision::None,
        textures: 1024,
        ao: 0,
        max_error_m: Some(0.00025),
        ..Default::default()
    };
    let clip = Clip::parse(CLIP).unwrap();
    let check = |lod: &[axiom_geometry::Part]| {
        assert_eq!(e.scene.check_f32_clearance(lod)?.len(), 66);
        for p in lod
            .iter()
            .filter(|p| matches!(p.name.as_str(), "sw" | "se" | "ne" | "nw" | "tip"))
        {
            let src = e.parts.iter().find(|q| q.name == p.name).unwrap();
            let b = src.mesh.bounds().unwrap();
            let c = (b.min + b.max) * 0.5;
            let dim = p.mesh.bounds().unwrap();
            assert!(c.distance((dim.min + dim.max) * 0.5) < 1e-7);
            for &v in src.mesh.positions() {
                if (v - c).truncate().length() < 0.0041 {
                    assert!(p.mesh.positions().iter().any(|&w| v.distance(w) < 1e-7));
                }
            }
        }
        Ok(())
    };
    let run = |o: &Options| build_with_motion(&e.parts, &e.finishes, o, Some(&clip), check);
    let a = run(&opts).unwrap();
    let levels = a.report["levels"].as_array().unwrap();
    assert_eq!(levels.len(), 2);
    assert!(levels[1]["triangles"].as_u64().unwrap() < 3668);
    assert_eq!(a.report["motion"]["protection"]["pivot_count"], 5);
    assert_eq!(a.bytes, run(&opts).unwrap().bytes);
    assert!(
        run(&Options {
            triangles: 2000,
            ..opts
        })
        .is_err()
    );
}
