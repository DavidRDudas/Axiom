use axiom_motion::spindle::response::balance::{
    Vector,
    bridge::{Bridge, Mode, Model, Run, Target},
    sweep::Sample,
};
fn v(magnitude: f64, phase_deg: f64) -> Vector {
    Vector {
        magnitude,
        phase_deg,
    }
}
fn example() -> Bridge {
    serde_json::from_str(include_str!("../../../examples/bridge.json")).unwrap()
}

#[test]
fn direct_matches_fresh_bearing_and_force_assembly() {
    let mut q = example();
    q.targets[0].rpm = 3500.;
    let p = q.analyze().unwrap();
    assert!(p.fit.is_none());
    let Model::Shaft { response, .. } = &mut q.model else {
        panic!()
    };
    for b in &mut response.machine.bearings {
        b.stiffness_n_mm *= 0.70;
    }
    response.sweep.from_rpm = 3500.;
    response.sweep.to_rpm = 3502.;
    response.sweep.samples = 3;
    response.unbalance[1].g_mm = 79.9;
    response.unbalance[1].phase_deg = 90.;
    response.unbalance[2].g_mm = 369.4;
    response.unbalance[2].phase_deg = 50.;
    let check = response.analyze().unwrap();
    for (z, r) in p.forecasts[0].probes.iter().zip(&check.samples[0].readings) {
        assert!((z.magnitude - r.peak_to_peak_um).abs() < 1e-7);
        assert!((z.phase_deg.unwrap() - r.phase_deg.unwrap()).abs() < 1e-7);
    }
    assert!(
        p.forecasts
            .iter()
            .all(|f| f.relative_residual.unwrap() < 1e-8)
    );
}

#[test]
fn loads_do_not_accumulate_and_null_has_no_phase() {
    let mut q = example();
    let Model::Shaft { response, .. } = &mut q.model else {
        panic!()
    };
    response.unbalance[1].g_mm = 50.;
    response.unbalance[1].phase_deg = 180.;
    q.targets[1].weights = [v(50., 0.), v(0., 0.)];
    let a = q.analyze().unwrap();
    assert!(
        a.forecasts[1]
            .probes
            .iter()
            .all(|p| p.magnitude < 1e-9 && p.phase_deg.is_none())
    );
    q.targets.reverse();
    let b = q.analyze().unwrap();
    for (x, y) in a.forecasts.iter().zip(b.forecasts.iter().rev()) {
        assert_eq!(
            serde_json::to_value(x).unwrap(),
            serde_json::to_value(y).unwrap()
        );
    }
}

#[test]
fn refuse_ambiguous_planes_or_speed_law() {
    let mut q = example();
    if let Model::Shaft { disks, .. } = &mut q.model {
        *disks = [2, 2];
    }
    assert!(q.analyze().is_err());
    let mut q = example();
    if let Model::Shaft { support_curve, .. } = &mut q.model {
        support_curve.swap(1, 2);
    }
    assert!(q.analyze().is_err());
    let mut q = example();
    q.targets[0].rpm = 11001.;
    assert!(q.analyze().is_err());
    let mut q = example();
    q.targets[1].id = q.targets[0].id.clone();
    assert!(q.analyze().is_err());
}

#[test]
fn anchored_weights_split_direct_and_conjugate_at_new_speeds() {
    use axiom_motion::spindle::response::balance::bridge::Anchor;
    let mut q = modal();
    q.model = Model::Anchored {
        units: "um".into(),
        reference_rpm: 1000.,
        channels: vec![Anchor {
            mode: Mode {
                rpm: 2000.,
                damping_ratio: 0.1,
            },
            baseline: v(1., 0.),
            direct: [v(3., 0.), v(1., 0.)],
            conjugate: [v(1., 0.), v(0., 0.)],
        }],
    };
    // At 1000 the complex base is 1 + 3i - 1 - i. The transfer
    // ratio to resonance is -5i * (3 + 0.4i).
    let p = q.analyze().unwrap();
    let z = &p.forecasts[0].probes[0];
    assert!((z.magnitude - 30_f64.hypot(4.)).abs() < 1e-10);
    assert!((z.phase_deg.unwrap() - 4_f64.atan2(30.).to_degrees()).abs() < 1e-10);
    q.targets[0].rpm = 1000.;
    assert!(q.analyze().is_err());
}

fn modal() -> Bridge {
    let mut calibration = vec![];
    for rpm in [1000., 1600., 2400., 3100.] {
        for (a, b) in [(0., 0.), (2., 0.), (0., 2.)] {
            let r: f64 = rpm / 2000.;
            let phase = -(0.1 * r).atan2(1. - r * r).to_degrees();
            let magnitude = (1. + 2. * a + 3. * b) * r * r / (1. - r * r).hypot(0.1 * r);
            calibration.push(Run {
                rpm,
                weights: [v(a, 0.), v(b, 0.)],
                readings: vec![Sample {
                    value: v(magnitude, phase),
                    radius: 0.001,
                }],
            });
        }
    }
    Bridge {
        machine_id: "test".into(),
        model: Model::Modal {
            modes: vec![Mode {
                rpm: 2000.,
                damping_ratio: 0.05,
            }],
            units: "um".into(),
            calibration,
            separation_rpm: 20.,
        },
        targets: vec![Target {
            id: "quadrature".into(),
            rpm: 2000.,
            weights: [v(1., 90.), v(1., 180.)],
        }],
    }
}

#[test]
fn global_fit_crosses_resonance_and_propagates_error() {
    let mut q = modal();
    let p = q.analyze().unwrap();
    let z = &p.forecasts[0].probes[0];
    assert!((z.magnitude - 800_f64.sqrt()).abs() < 1e-10);
    assert!((z.phase_deg.unwrap() - 45.).abs() < 1e-10);
    assert!(p.fit.unwrap().rms[0] < 1e-11);
    assert_eq!(p.forecasts[0].nearest_rpm_distance, Some(400.));
    let Model::Modal { calibration, .. } = &mut q.model else {
        panic!()
    };
    for row in calibration {
        row.readings[0].value.magnitude += 0.001;
    }
    let perturbed = q.analyze().unwrap();
    let d = &perturbed.forecasts[0].probes[0];
    assert!((d.magnitude - z.magnitude).abs() <= z.reading_radius.unwrap());
    assert!((d.phase_deg.unwrap() - 45.).abs() <= z.phase_half_width_deg.unwrap());
}

#[test]
fn disjoint_speeds_pairs_and_independent_columns() {
    for rpm in [999., 1010., 1600., 3101.] {
        let mut q = modal();
        q.targets[0].rpm = rpm;
        assert!(q.analyze().is_err());
    }
    let mut q = modal();
    q.targets[0].weights = [v(0., 23.), v(2., 360.)];
    assert!(q.analyze().is_err());
    let mut q = modal();
    if let Model::Modal { calibration, .. } = &mut q.model {
        for r in calibration {
            r.weights[1] = r.weights[0];
        }
    }
    assert!(q.analyze().is_err());
}

#[test]
fn refuse_target_outcomes_and_suppress_unresolved_phase() {
    let mut x = serde_json::to_value(modal()).unwrap();
    x["targets"][0]["readings"] = serde_json::json!([]);
    assert!(serde_json::from_value::<Bridge>(x).is_err());
    let mut q = modal();
    if let Model::Modal { calibration, .. } = &mut q.model {
        for r in calibration {
            r.readings[0].radius = 100.;
        }
    }
    let p = q.analyze().unwrap();
    assert!(p.forecasts[0].probes[0].phase_deg.is_none());
}
