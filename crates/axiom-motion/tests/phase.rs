use axiom_motion::spindle::response::balance::{
    Vector,
    phase::{Disk, Phase, Request, Rotation, Target, Trial},
};
fn v(magnitude: f64, phase_deg: f64) -> Vector {
    Vector {
        magnitude,
        phase_deg,
    }
}
fn response(rpm: f64, angle: f64, j: usize) -> Vector {
    let r = rpm / [2000., 2800.][j];
    let gain = [1., 2.][j];
    let a = -(0.16 * r).atan2(1. - r * r).to_degrees();
    v(
        gain * r * r / (1. - r * r).hypot(0.16 * r),
        a + angle * [1., -1.][j],
    )
}
fn fixture() -> Request {
    Request {
        machine_id: "paired".into(),
        phase: Phase::Auto,
        probes: vec!["x".into()],
        mode_rpm: vec![1800., 2000., 2400., 2800., 3200.],
        damping_ratios: vec![0.04, 0.08, 0.16],
        separation_rpm: 50.,
        max_extension_rpm: 100.,
        disks: [0, 1].map(|j| Disk {
            label: j.to_string(),
            rotation: Rotation::Infer,
            trials: (0..15)
                .flat_map(|i| {
                    [0., 90.].map(move |angle| {
                        let rpm = 1100. + 200. * i as f64;
                        Trial {
                            rpm,
                            addition: v(1., angle),
                            readings: vec![response(rpm, angle, j)],
                        }
                    })
                })
                .collect(),
        }),
        targets: vec![Target {
            id: "both".into(),
            rpm: 2000.,
            weights: [v(2., 90.), v(1., -90.)],
        }],
    }
}
#[test]
fn distinguishes_phase_winding_from_the_sign_of_each_disk() {
    let r = fixture().analyze().unwrap();
    assert_eq!(r.phase, Phase::Lead);
    assert!(r.lead_cv_relative_rms < 1e-11);
    for (j, rot) in [Rotation::Same, Rotation::Opposite].into_iter().enumerate() {
        let d = &r.calibration[j];
        assert_eq!(d.angles.rotation, Some(rot));
        assert_eq!(d.angles.pairs, 15);
        assert!(d.channels[0].bracketed);
        assert_eq!(d.channels[0].pole.rpm, [2000., 2800.][j]);
    }
    let z = &r.forecasts[0].probes[0];
    let f = response(2000., -90., 1);
    assert!((z.increments[0].magnitude - 12.5).abs() < 1e-10);
    assert!(z.increments[0].phase_deg.abs() < 1e-9);
    assert!((z.increments[1].phase_deg - f.phase_deg).abs() < 1e-9);
    let x = 12.5 + f.magnitude * f.phase_deg.to_radians().cos();
    let y = f.magnitude * f.phase_deg.to_radians().sin();
    assert!((z.magnitude - x.hypot(y)).abs() < 1e-9);
    assert!((z.phase_deg.unwrap() - y.atan2(x).to_degrees()).abs() < 1e-9);
}
#[test]
fn mirroring_the_instrument_reverses_winding_and_angles() {
    let mut q = fixture();
    let r = q.analyze().unwrap();
    for d in &mut q.disks {
        for t in &mut d.trials {
            t.readings[0].phase_deg *= -1.
        }
    }
    let m = q.analyze().unwrap();
    assert_eq!(m.phase, Phase::Lag);
    assert_eq!(m.calibration[0].angles.rotation, Some(Rotation::Opposite));
    let a = &r.forecasts[0].probes[0];
    let b = &m.forecasts[0].probes[0];
    assert!((a.magnitude - b.magnitude).abs() < 1e-10);
    assert!((a.phase_deg.unwrap() + b.phase_deg.unwrap()).abs() < 1e-9);
}
#[test]
fn require_angular_evidence_for_off_axis_loads() {
    let mut q = fixture();
    q.disks[0].rotation = Rotation::Opposite;
    assert!(q.analyze().is_err());
    q.disks[0].rotation = Rotation::Infer;
    q.disks[0].trials.retain(|t| t.addition.phase_deg == 0.);
    assert!(q.analyze().is_err());
    q.targets[0].weights[0] = v(1., 180.);
    let r = q.analyze().unwrap();
    assert!(r.calibration[0].angles.rotation.is_none());
    q.disks[0].rotation = Rotation::Same;
    q.targets[0].weights[0] = v(1., -45.);
    assert!(q.analyze().unwrap().calibration[0].angles.declared);
}
#[test]
fn reject_conflicting_trials_and_silent_channels() {
    let mut q = fixture();
    for t in &mut q.disks[0].trials {
        t.readings[0] = v(1., 0.)
    }
    assert!(q.analyze().is_err());
    for t in &mut q.disks[0].trials {
        t.readings[0] = v(0., 0.)
    }
    q.disks[0].rotation = Rotation::Same;
    assert!(q.analyze().is_err());
}
#[test]
fn exact_cancellation_has_no_angle() {
    let mut q = fixture();
    q.disks[1] = q.disks[0].clone();
    q.disks[1].label = "other".into();
    q.targets[0].weights = [v(1., 0.), v(1., 180.)];
    let r = q.analyze().unwrap();
    assert!(r.forecasts[0].probes[0].phase_deg.is_none());
}
#[test]
fn calibration_is_independent_of_the_forecast_batch() {
    let mut q = fixture();
    let a = q.analyze().unwrap();
    q.targets.insert(
        0,
        Target {
            id: "extra".into(),
            rpm: 4000.,
            weights: [v(1., 0.), v(0., 0.)],
        },
    );
    let b = q.analyze().unwrap();
    assert_eq!(
        serde_json::to_value(a.calibration).unwrap(),
        serde_json::to_value(b.calibration).unwrap()
    );
    assert_eq!(
        serde_json::to_value(&a.forecasts[0]).unwrap(),
        serde_json::to_value(&b.forecasts[1]).unwrap()
    );
    assert_eq!(b.forecasts[0].extension_rpm, [100., 100.]);
}
#[test]
fn guard_training_partition_and_search_budget() {
    for n in [1100., 1910., 4001.] {
        let mut q = fixture();
        q.targets[0].rpm = n;
        assert!(q.analyze().is_err());
    }
    let mut q = fixture();
    q.mode_rpm = (1..200).map(|x| x as f64).collect();
    assert!(q.analyze().is_err());
    let mut q = fixture();
    q.disks[0].trials.truncate(14);
    assert!(q.analyze().is_err());
    let mut obj = serde_json::to_value(fixture()).unwrap();
    obj["targets"][0]["measurement"] = true.into();
    assert!(serde_json::from_value::<Request>(obj).is_err());
}
#[test]
fn critical_preset_uses_only_light_trials() {
    let q: Request = serde_json::from_str(include_str!("../../../examples/phase.json")).unwrap();
    let r = q.analyze().unwrap();
    assert_eq!(r.phase, Phase::Lag);
    assert_eq!(r.forecasts.len(), 8);
    assert!(r.forecasts.iter().all(
        |t| t.outside_weight_range == [true, false] && t.nearest_training_rpm_distance == 100.
    ));
    assert!(r.calibration.iter().all(|d| d.angles.rotation.is_none()));
}
