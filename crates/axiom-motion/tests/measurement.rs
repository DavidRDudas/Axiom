use axiom_motion::rotor::lifecycle::{Beam, Bedding, Experiment, Request, RunUp, Stations};
use std::f64::consts::PI;
fn close(a: f64, b: f64) {
    assert!((a - b).abs() <= 1e-11 * b.abs().max(1.), "{a} vs {b}")
}
#[test]
fn observation_does_not_scale_disk() {
    let rig = RunUp {
        critical_rpm: [2500., 3000.],
        damping: [0.025; 2],
        eccentricity_mm: 0.025,
        end_rpm: 3600.,
        ramp_s: 2.,
        hold_s: 0.1,
    };
    let stations = Stations {
        span_mm: 14.,
        disk_mm: 7.,
        probe_mm: 3.,
    };
    let p = Experiment::ProbePassage {
        rig,
        stations,
        per_turn: 48,
    }
    .predict()
    .unwrap();
    let raw = rig.integrate(48, &mut 50000).unwrap();
    close(p["disk"]["radius_mm"].as_f64().unwrap(), raw.radius_mm);
    close(
        p["probe_radius_mm"].as_f64().unwrap(),
        raw.radius_mm * 3. / 7.,
    );
    for (probe_mm, want) in [(0., 0.), (5., 1.), (8., 2. / 3.), (14., 0.)] {
        close(
            Stations {
                disk_mm: 5.,
                probe_mm,
                ..stations
            }
            .linear_scale()
            .unwrap(),
            want,
        )
    }
    assert!(
        Stations {
            probe_mm: 15.,
            ..stations
        }
        .linear_scale()
        .is_err()
    );
    assert!(
        Stations {
            disk_mm: 0.,
            ..stations
        }
        .linear_scale()
        .is_err()
    );
}
#[test]
fn pinned_mode_and_refinement() {
    let b = Beam {
        span_mm: 500.,
        diameter_mm: 10.,
        modulus_mpa: 210000.,
        density_kg_m3: 7850.,
        disk_mm: 135.,
        disk_kg: 0.8,
    };
    let bare = Beam { disk_kg: 0., ..b }.critical_rpm(1).unwrap();
    close(
        bare,
        30. * PI / 0.25 * 0.01 / 4. * (210e9_f64 / 7850.).sqrt(),
    );
    close(Beam { disk_mm: 0., ..b }.critical_rpm(64).unwrap(), bare);
    let rpm = b.critical_rpm(128).unwrap();
    close(rpm, Beam { disk_mm: 365., ..b }.critical_rpm(128).unwrap());
    assert!(
        rpm < b.critical_rpm(1).unwrap()
            && rpm > Beam { disk_mm: 250., ..b }.critical_rpm(128).unwrap()
    );
    assert!((rpm - b.critical_rpm(64).unwrap()).abs() < 0.002);
    assert!(b.critical_rpm(0).is_err());
    assert!(Beam { disk_mm: 501., ..b }.critical_rpm(128).is_err());
}
#[test]
fn sliding_history_has_one_bedding_period() {
    let predict = |blocks, prior_m, initial_multiple| {
        Experiment::BearingHistory {
            blocks,
            prior_m,
            rate_mm3_nm: 1e-5,
            area_mm2: 80.,
            bedding: Bedding {
                initial_multiple,
                decay_m: 100.,
            },
        }
        .predict()
    };
    let a = predict(vec![[160., 100.]], 0., 4.).unwrap();
    let x = a["depth_mm"].as_f64().unwrap();
    close(x, 2e-5 * (100. + 300. * (1. - (-1_f64).exp())));
    let b = predict(vec![[160., 30.], [160., 70.]], 0., 4.).unwrap();
    close(x, b["depth_mm"].as_f64().unwrap());
    let c = predict(vec![[160., 70.]], 30., 4.).unwrap();
    close(
        c["depth_mm"].as_f64().unwrap(),
        b["profile"][1]["increment_mm"].as_f64().unwrap(),
    );
    let first = predict(vec![[160., 100.], [20., 100.]], 0., 4.).unwrap();
    let last = predict(vec![[20., 100.], [160., 100.]], 0., 4.).unwrap();
    assert!(first["depth_mm"].as_f64() > last["depth_mm"].as_f64());
    close(
        predict(vec![[160., 100.]], 0., 1.).unwrap()["depth_mm"]
            .as_f64()
            .unwrap(),
        0.002,
    );
    assert!(predict(vec![[160., 1.]], -1., 4.).is_err());
    assert!(predict(vec![[10., -1.]], 0., 4.).is_err());
    assert!(predict(vec![], 0., 4.).is_err());
}
#[test]
fn bedding_enters_wear_and_clearance_gates() {
    let mut q: Request =
        serde_json::from_str(include_str!("../../../examples/bedding.json")).unwrap();
    q.rotor.budget = 1;
    let mut old = q.clone();
    old.service.bedding = None;
    let a = old
        .search()
        .unwrap()
        .trace
        .remove(0)
        .lifecycle
        .unwrap()
        .adverse;
    q.service.wear_limit_mm = a.wear_mm[0] + 0.00001;
    let t = q.search().unwrap().trace.remove(0);
    assert!(t.envelope.failures.contains(&"BEARING_WEAR"));
    let b = t.lifecycle.unwrap().adverse;
    close(a.wear_mm[0] + b.bedding_mm.unwrap()[0], b.wear_mm[0]);
    assert!(b.passage_gap_mm < a.passage_gap_mm && b.worn_gap_mm < a.worn_gap_mm);
    close(a.peak.radius_mm, b.peak.radius_mm);
    q.service.bedding.as_mut().unwrap().decay_m = 0.;
    assert!(q.search().is_err());
}
