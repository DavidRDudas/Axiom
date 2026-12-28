use axiom_motion::spindle::response::balance::{
    Vector,
    bridge::Mode,
    curves::{Basis, Convention, Curves, Plane, Reference, Target, Trial},
    sweep::Sample,
};

fn v(magnitude: f64, phase_deg: f64) -> Vector {
    Vector {
        magnitude,
        phase_deg,
    }
}
fn read(m: f64, a: f64) -> Vec<Sample> {
    vec![Sample {
        value: v(m, a),
        radius: 0.,
    }]
}
fn example() -> Curves {
    serde_json::from_str(include_str!("../../../examples/curves.json")).unwrap()
}
fn basis(rpm: f64) -> Basis {
    Basis {
        constant: false,
        modes: vec![Mode {
            rpm,
            damping_ratio: 0.05,
        }],
        ridge: 0.,
    }
}
fn harmonic(rpm: f64, mode: f64, gain: f64) -> Vec<Sample> {
    let r = rpm / mode;
    read(
        gain * r * r / (1. - r * r).hypot(0.1 * r),
        -(0.1 * r).atan2(1. - r * r).to_degrees(),
    )
}
fn known() -> Curves {
    let speeds = [1100., 1500., 2100., 2900.];
    let mut refs = speeds
        .map(|rpm| Reference {
            rpm,
            readings: harmonic(rpm, 1800., 2.),
        })
        .to_vec();
    refs.extend(speeds.map(|rpm| Reference {
        rpm,
        readings: read(0., 0.),
    }));
    let planes = [1700., 2500.]
        .into_iter()
        .map(|mode| Plane {
            label: format!("disk{mode}"),
            basis: basis(mode),
            conjugate: false,
            trials: speeds
                .iter()
                .enumerate()
                .map(|(i, &rpm)| Trial {
                    reference: 4 + i,
                    addition: v(2., 0.),
                    readings: harmonic(rpm, mode, 6.),
                })
                .collect(),
        })
        .collect();
    Curves {
        machine_id: "independent".into(),
        weight_unit: "g mm".into(),
        sensor_unit: "um".into(),
        convention: Convention::Lead,
        references: refs,
        rotor_indices: vec![0, 1, 2, 3],
        rotor_basis: basis(1800.),
        planes,
        separation_rpm: 50.,
        max_extension_rpm: 0.,
        targets: [1700., 1800., 2500.]
            .map(|rpm| Target {
                id: format!("{rpm}"),
                rpm,
                weights: vec![v(1., 90.), v(1., -90.)],
            })
            .to_vec(),
    }
}
#[test]
fn distinct_resonances_follow_their_own_forcing() {
    let q = known();
    let r = q.analyze().unwrap();
    assert_eq!(r.calibration.len(), 3);
    for (i, f) in r.forecasts.iter().enumerate() {
        let p = &f.probes[0];
        let z = [p.increments[0], p.rotor, p.increments[1]][i];
        assert!((z.magnitude - [30., 20., 30.][i]).abs() < 1e-10);
        assert!((z.phase_deg.abs() - 90. * i as f64).abs() < 1e-10);
        let (mut x, mut y) = (0., 0.);
        for (m, g, a) in [(1800., 2., 0.), (1700., 3., 90.), (2500., 3., -90.)] {
            let expected = harmonic(f.rpm, m, g)[0].value;
            let (s, c) = (expected.phase_deg + a).to_radians().sin_cos();
            x += expected.magnitude * c;
            y += expected.magnitude * s;
        }
        assert!((x.hypot(y) - p.magnitude).abs() < 1e-9);
        assert!((y.atan2(x).to_degrees() - p.phase_deg.unwrap()).abs() < 1e-9);
    }
}

#[test]
fn changing_one_disk_preserves_other_sources() {
    let mut q = example();
    let r = q.analyze().unwrap();
    assert_eq!(r.forecasts[1].extension_rpm, vec![400.; 3]);
    assert!(r.forecasts[0].outside_weight_range.iter().all(|&t| t));
    q.planes[0].trials[0].readings[0].value.phase_deg = 42.;
    q.targets.reverse();
    let s = q.analyze().unwrap();
    let old = &r.forecasts[0].probes[0];
    let new = &s.forecasts[1].probes[0];
    assert_eq!(old.rotor.magnitude, new.rotor.magnitude);
    assert_eq!(old.increments[1].phase_deg, new.increments[1].phase_deg);
    assert_ne!(old.increments[0].magnitude, new.increments[0].magnitude);
    q.targets.truncate(1);
    let fresh = q.analyze().unwrap();
    assert_eq!(
        serde_json::to_value(&s.calibration).unwrap(),
        serde_json::to_value(&fresh.calibration).unwrap()
    );
    assert_eq!(
        serde_json::to_value(&s.forecasts[0]).unwrap(),
        serde_json::to_value(&fresh.forecasts[0]).unwrap()
    );
}

#[test]
fn lag_and_lead_are_mirrors() {
    let mut q = example();
    let before = q.analyze().unwrap();
    q.convention = Convention::Lead;
    for r in &mut q.references {
        for s in &mut r.readings {
            s.value.phase_deg *= -1.;
        }
    }
    for p in &mut q.planes {
        for t in &mut p.trials {
            for s in &mut t.readings {
                s.value.phase_deg *= -1.;
            }
        }
    }
    for t in &mut q.targets {
        for w in &mut t.weights {
            w.phase_deg *= -1.;
        }
    }
    let after = q.analyze().unwrap();
    for (a, b) in before.forecasts.iter().zip(&after.forecasts) {
        for (z, y) in a.probes.iter().zip(&b.probes) {
            assert!((z.magnitude - y.magnitude).abs() < 1e-10);
            assert!((z.phase_deg.unwrap() + y.phase_deg.unwrap()).abs() < 1e-10);
        }
    }
}

fn fixed() -> Curves {
    let mut q = known();
    let flat = Basis {
        constant: true,
        modes: vec![],
        ridge: 0.,
    };
    q.rotor_basis = flat.clone();
    q.rotor_indices = vec![0];
    q.references = vec![Reference {
        rpm: 1200.,
        readings: read(3., 0.),
    }];
    for p in &mut q.planes {
        p.basis = flat.clone();
        p.trials = vec![Trial {
            reference: 0,
            addition: v(1., 0.),
            readings: read(4., 0.),
        }];
    }
    q.targets = vec![Target {
        id: "both".into(),
        rpm: 1200.,
        weights: vec![v(0.5, 0.); 2],
    }];
    q.separation_rpm = 0.;
    q
}

#[test]
fn shared_errors_are_combined_before_taking_magnitudes() {
    let mut q = fixed();
    q.references[0].readings[0].radius = 10.;
    let r = q.analyze().unwrap();
    let z = &r.forecasts[0].probes[0];
    assert!(r.fixed_speed);
    assert_eq!(z.reading_radius, 0.);
    assert_eq!(z.magnitude, 4.);
    q.targets[0].weights[0].magnitude = 2.;
    let r = q.analyze().unwrap();
    let z = &r.forecasts[0].probes[0];
    assert_eq!(z.reading_radius, 15.);
    assert!(z.phase_deg.is_none());
    q.targets[0].rpm = 1250.;
    assert!(q.analyze().is_err());
}

#[test]
fn conjugate_terms_require_angular_excitation_even_with_ridge() {
    let mut q = fixed();
    q.planes[0].conjugate = true;
    q.planes[0].basis.ridge = 1.;
    let t = q.planes[0].trials[0].clone();
    q.planes[0].trials.push(t);
    assert!(q.analyze().is_err());
    q.planes[0].basis.ridge = 0.;
    q.planes[0].trials[1].addition = v(1., 90.);
    q.planes[0].trials[1].readings = read(3., 0.);
    q.targets[0].weights[0] = v(2., 90.);
    assert!((q.analyze().unwrap().forecasts[0].probes[0].magnitude - 3.5).abs() < 1e-10);
}

#[test]
fn reject_leakage_invalid_references_and_extrapolation() {
    for rpm in [2800., 2900., 3201.] {
        let mut q = example();
        q.targets[0].rpm = rpm;
        assert!(q.analyze().is_err());
    }
    let mut q = example();
    q.planes[1].trials[0].reference = 100;
    assert!(q.analyze().is_err());
    let mut q = example();
    q.rotor_indices.clear();
    assert!(q.analyze().is_err());
    let mut q = example();
    q.planes[0].trials.clear();
    assert!(q.analyze().is_err());
    let mut q = example();
    q.targets[0].weights[1].magnitude = 0.;
    assert!(q.analyze().is_err());
    let mut q = example();
    q.planes[0].trials[0].readings[0].radius = -1.;
    assert!(q.analyze().is_err());
    let mut data = serde_json::to_value(example()).unwrap();
    data["targets"][0]["observed"] = serde_json::json!(1.);
    assert!(serde_json::from_value::<Curves>(data).is_err());
}
