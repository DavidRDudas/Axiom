use axiom_motion::spindle::response::balance::{Unit, Vector, transfer::*};
fn v(real: f64, im: f64) -> Vector {
    Vector {
        magnitude: real.hypot(im),
        phase_deg: im.atan2(real).to_degrees(),
    }
}
fn z(real: f64, im: f64) -> [f64; 2] {
    let a = v(real, im);
    [a.magnitude, a.phase_deg]
}
fn near(a: f64, b: f64, t: f64) {
    assert!((a - b).abs() < t, "{a} vs {b}");
}
fn base() -> Transfer {
    Transfer {
        rpm: 1200.,
        unit: Unit::GMm,
        signal: Signal::PeakToPeakUm,
        errors: Errors {
            amplitude: 0.,
            phase_deg: 0.,
        },
        weight_error: 0.,
        angle_error_deg: 0.,
        runs: [(0., 0.), (1., 0.), (0., 2.), (-1., 0.)]
            .into_iter()
            .map(|(x, y)| Run {
                weights: vec![v(x, y)],
                readings: vec![z(1. + x, y), z(-y, 2. + x), z(1., 0.)],
                errors: None,
            })
            .collect(),
        target: Some(vec![v(2., 1.)]),
    }
}
#[test]
fn affine_response_and_constant_intercept() {
    let p = base().analyze().unwrap();
    assert!(
        !p.installed_limits.excluded
            && !p.arbitrary_weights.excluded
            && !p.arbitrary_weights_and_datums.excluded
    );
    let f = p.prediction.unwrap();
    for (c, (x, y)) in f.channels.iter().zip([(3., 1.), (-1., 4.), (1., 0.)]) {
        near(c.amplitude, v(x, y).magnitude, 1e-12);
        near(c.nominal_phase_deg.unwrap(), v(x, y).phase_deg, 1e-10);
        near(c.calibration_rms, 0., 1e-12);
        assert_eq!(c.input_radius, Some(0.));
    }
    near(
        f.multipliers
            .iter()
            .map(|t| t.magnitude * t.phase_deg.to_radians().cos())
            .sum(),
        1.,
        1e-12,
    );
}
#[test]
fn distinguish_one_wrong_weight_from_wrong_readings() {
    let mut q = base();
    q.runs[2].weights[0] = v(-3., 2.);
    let p = q.analyze().unwrap();
    assert!(p.installed_limits.excluded);
    assert!(!p.arbitrary_weights.excluded && !p.arbitrary_weights_and_datums.excluded);
    q.weight_error = 3.;
    let p = q.analyze().unwrap();
    assert!(!p.installed_limits.excluded);
    assert!(
        p.prediction
            .unwrap()
            .channels
            .iter()
            .all(|v| v.input_radius.is_none())
    );
}
#[test]
fn probe_omissions_match_separate_audits_and_preserve_original_forecast() {
    let mut q = base();
    q.runs[2].readings[2] = [5., 80.];
    let p = q.analyze().unwrap();
    assert!(p.arbitrary_weights.excluded);
    assert_eq!(p.prediction.unwrap().channels.len(), 3);
    assert_eq!(p.probe_omissions.len(), 3);
    for item in p.probe_omissions {
        let mut trial = q.clone();
        trial.target = None;
        for run in &mut trial.runs {
            run.readings.remove(item.probe);
        }
        let check = trial.analyze().unwrap();
        near(
            item.arbitrary_weights.tail_norm,
            check.arbitrary_weights.tail_norm,
            1e-12,
        );
        assert_eq!(item.arbitrary_weights.excluded, item.probe != 2);
        assert!(!item.arbitrary_weights_and_datums.informative);
    }
}
#[test]
fn per_run_phase_and_independent_channel_discrepancy() {
    let mut q = base();
    for t in &mut q.runs[1].readings {
        t[1] -= 62.;
    }
    let p = q.analyze().unwrap();
    assert!(p.arbitrary_weights.excluded && !p.arbitrary_weights_and_datums.excluded);
    q.runs[2].readings[2] = [1.6, 65.];
    let p = q.analyze().unwrap();
    assert!(p.arbitrary_weights_and_datums.excluded);
    let lower = p.arbitrary_weights_and_datums.tail_norm;
    q.runs.reverse();
    for r in &mut q.runs {
        r.readings.reverse();
    }
    near(
        q.analyze().unwrap().arbitrary_weights_and_datums.tail_norm,
        lower,
        1e-10,
    );
}
#[test]
fn known_singular_values_and_error_budget() {
    let mut q = base();
    q.target = None;
    for (i, r) in q.runs.iter_mut().enumerate() {
        for (j, t) in r.readings.iter_mut().enumerate() {
            *t = if i == j {
                [1. + i as f64, 39.]
            } else {
                [0., 0.]
            };
        }
    }
    let c = q.analyze().unwrap().arbitrary_weights_and_datums;
    near(c.tail_norm, 1., 1e-10);
    near(c.lower_bound, 1., 1e-9);
    assert!(c.excluded);
    q.runs[0].errors = Some(Errors {
        amplitude: 1.,
        phase_deg: 0.,
    });
    assert!(!q.analyze().unwrap().arbitrary_weights_and_datums.excluded);
}
#[test]
fn rank_limited_experiment_is_inconclusive() {
    let mut q = base();
    q.runs.truncate(2);
    let p = q.analyze().unwrap();
    assert!(
        !p.arbitrary_weights.informative
            && !p.arbitrary_weights_and_datums.informative
            && !p.installed_limits.informative
    );
    q.runs[1].weights[0] = v(0., 0.);
    assert!(q.analyze().is_err());
    q.target = None;
    assert!(q.analyze().unwrap().prediction.is_none());
}
#[test]
fn physical_example_uses_all_but_last_setting() {
    let q: Transfer =
        serde_json::from_str(include_str!("../../../examples/transfer.json")).unwrap();
    let p = q.analyze().unwrap();
    assert_eq!(p.settings, 8);
    assert!(!p.arbitrary_weights.informative);
    assert!(p.installed_limits.informative);
    let f = p.prediction.unwrap();
    // Three complete opposite pairs plus the original determine the intercept.
    for i in 0..4 {
        let cart = |j: usize| {
            let [a, t] = q.runs[j].readings[i];
            [a * t.to_radians().cos(), a * t.to_radians().sin()]
        };
        let part = |k: usize| {
            2. * (0..8).filter(|&j| j != 4).map(|j| cart(j)[k]).sum::<f64>() / 7. - cart(4)[k]
        };
        near(f.channels[i].amplitude, part(0).hypot(part(1)), 1e-9);
    }
}
#[test]
fn radius_contains_perturbations_across_all_installed_weights() {
    let mut q = base();
    q.weight_error = 0.01;
    q.angle_error_deg = 0.15;
    q.errors = Errors {
        amplitude: 0.01,
        phase_deg: 0.2,
    };
    let p = q.analyze().unwrap().prediction.unwrap();
    for seed in 0..128 {
        let sign = |j: usize| if seed & (1 << j) != 0 { 1. } else { -1. };
        let mut changed = q.clone();
        for (j, r) in changed.runs.iter_mut().enumerate() {
            let t = &mut r.weights[0];
            t.magnitude = (t.magnitude + sign(j) * q.weight_error).abs();
            t.phase_deg += sign(j + 1) * q.angle_error_deg;
            for (i, z) in r.readings.iter_mut().enumerate() {
                z[0] = (z[0] + sign(j + i) * q.errors.amplitude).abs();
                z[1] += sign(j + i + 1) * q.errors.phase_deg;
            }
        }
        let d = &mut changed.target.as_mut().unwrap()[0];
        d.magnitude += sign(6) * q.weight_error;
        d.phase_deg += sign(0) * q.angle_error_deg;
        let trial = changed.analyze().unwrap();
        assert!(!trial.installed_limits.excluded);
        for (a, b) in p.channels.iter().zip(trial.prediction.unwrap().channels) {
            let theta = (a.nominal_phase_deg.unwrap() - b.nominal_phase_deg.unwrap()).to_radians();
            let delta = (a.amplitude - b.amplitude * theta.cos()).hypot(b.amplitude * theta.sin());
            assert!(delta <= a.input_radius.unwrap());
        }
    }
}
#[test]
fn refuse_malformed_or_out_of_budget() {
    for i in 0..10 {
        let mut q = base();
        match i {
            0 => q.errors.amplitude = -1.,
            1 => q.runs.resize(33, q.runs[0].clone()),
            2 => q.runs[0].readings.clear(),
            3 => q.runs[0].readings[1][1] = 361.,
            4 => q.target = Some(vec![]),
            5 => q.weight_error = f64::NAN,
            6 => q.runs[1].weights.clear(),
            7 => q.runs[2].readings[0][0] = f64::INFINITY,
            8 => q.angle_error_deg = 180.01,
            _ => {
                q.runs[0].errors = Some(Errors {
                    amplitude: 0.,
                    phase_deg: -1.,
                })
            }
        }
        assert!(q.analyze().is_err());
    }
}
