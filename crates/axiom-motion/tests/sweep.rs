use axiom_motion::spindle::response::balance::{
    Vector,
    sweep::{Band, DriveUnit, Law, Record, Sample, SensorUnit, Sweep, Target, Trial},
};
fn v(x: f64) -> Vector {
    Vector {
        magnitude: x.abs(),
        phase_deg: if x < 0. { 180. } else { 0. },
    }
}
fn record(x: f64) -> Record {
    Record {
        rpm: 1200.,
        readings: vec![Sample {
            value: v(x),
            radius: 0.02,
        }],
    }
}
fn curve(a: f64, b: f64) -> f64 {
    let x = a + b;
    let y = a - b;
    1. + 2. * x + 0.3 * x.powi(3) - 0.2 * y + 0.1 * y.powi(3)
}
fn data() -> Sweep {
    let trials = [(1., 0.), (2., 0.), (0., 1.), (0., 2.), (1., -1.)]
        .into_iter()
        .map(|(a, b)| Trial {
            weights: [v(a), v(b)],
            measurement: record(curve(a, b)),
        })
        .collect();
    let band = Band {
        condition: "seated".into(),
        rpm: 1200.,
        tolerance_rpm: 10.,
        baseline: record(1.),
        trials,
    };
    let target = Target {
        id: "pair".into(),
        condition: "seated".into(),
        rpm: 1204.,
        weights: [v(1.2), v(0.5)],
        weight_radius: [0.; 2],
    };
    Sweep {
        drive_unit: DriveUnit::GMm,
        sensor_unit: SensorUnit::PeakUm,
        reference_probe: None,
        law: Law::Cubic,
        discrepancy_factor: None,
        bands: vec![band],
        targets: vec![target],
    }
}
fn close(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-9, "{a} vs {b}");
}
fn amplitude(q: &Sweep) -> f64 {
    q.analyze().unwrap().forecasts[0].probes[0].magnitude
}
#[test]
fn withheld_combination_uses_common_and_differential_terms() {
    let mut q = data();
    close(amplitude(&q), curve(1.2, 0.5));
    let fit = &q.analyze().unwrap().fits[0];
    assert_eq!(fit.terms, 4);
    assert_eq!(fit.extra_trials, 1);
    close(fit.fit_rms[0], 0.);
    q.bands[0].trials.reverse();
    close(amplitude(&q), curve(1.2, 0.5));
    q.law = Law::Linear;
    assert!((amplitude(&q) - curve(1.2, 0.5)).abs() > 0.01);
}
#[test]
fn matching_speed_and_bearing_are_both_required() {
    let mut q = data();
    let mut other = q.bands[0].clone();
    other.condition = "worn".into();
    for t in &mut other.trials {
        t.measurement.readings[0].value.magnitude *= 2.;
    }
    other.baseline = record(2.);
    q.bands.push(other);
    close(amplitude(&q), curve(1.2, 0.5));
    q.targets[0].condition = "worn".into();
    close(amplitude(&q), 2. * curve(1.2, 0.5));
    q.targets[0].rpm = 1211.;
    assert!(q.analyze().is_err());
    q.targets[0].rpm = 1200.;
    q.bands.push(q.bands[0].clone());
    assert!(q.analyze().is_err());
}
#[test]
fn cubic_requires_distinct_levels_and_linear_cannot_invent_second_disk() {
    let mut q = data();
    q.bands[0].trials.truncate(2);
    assert!(q.analyze().is_err());
    q.targets[0].weights[1] = v(0.);
    close(amplitude(&q), curve(1.2, 0.));
    q.bands[0].trials[1].weights[0] = v(-1.);
    assert!(q.analyze().is_err());
    q.law = Law::Linear;
    q.targets[0].weights[1] = v(0.5);
    assert!(q.analyze().is_err());
}
#[test]
fn rotated_loads_rotate_only_the_trial_response() {
    let mut q = data();
    for w in &mut q.targets[0].weights {
        w.phase_deg = 90.;
    }
    let f = q.analyze().unwrap();
    let z = &f.forecasts[0].probes[0];
    let y = curve(1.2, 0.5) - 1.;
    close(z.magnitude, 1_f64.hypot(y));
    close(z.phase_deg.unwrap(), y.atan().to_degrees());
    q.targets[0].weights = [v(2.), v(2.)];
    assert!(q.analyze().unwrap().forecasts[0].outside_drive_range);
}
#[test]
fn shared_measurement_and_placement_bound_covers_joint_disturbances() {
    let mut q = data();
    q.targets[0].weight_radius = [0.1, 0.07];
    let f = q.analyze().unwrap();
    let z = &f.forecasts[0].probes[0];
    assert!(z.placement_radius > 0. && z.reading_radius > 0.);
    for k in 0..256 {
        let mut test = q.clone();
        let sign = |i| if k & (1_i32 << i) == 0 { -1. } else { 1. };
        test.bands[0].baseline.readings[0].value.magnitude += 0.02 * sign(0);
        for (i, tr) in test.bands[0].trials.iter_mut().enumerate() {
            tr.measurement.readings[0].value.magnitude += 0.02 * sign(i + 1);
        }
        for i in 0..2 {
            test.targets[0].weights[i].magnitude += sign(i + 6) * q.targets[0].weight_radius[i];
        }
        let m = amplitude(&test);
        assert!(m >= z.amplitude_range[0] && m <= z.amplitude_range[1]);
    }
    q.targets[0].weight_radius = [0.; 2];
    q.targets[0].weights = [v(0.); 2];
    close(q.analyze().unwrap().forecasts[0].reading_gain, 1.);
}
#[test]
fn reference_phase_is_relative_and_widens_when_uncertain() {
    let mut q = data();
    q.reference_probe = Some(0);
    let b = &mut q.bands[0];
    for row in
        std::iter::once(&mut b.baseline).chain(b.trials.iter_mut().map(|t| &mut t.measurement))
    {
        let mut s = row.readings[0];
        s.value.phase_deg = 72.;
        row.readings.push(s);
    }
    let a = q.analyze().unwrap();
    let p = &a.forecasts[0].probes;
    close(p[0].phase_deg.unwrap(), 0.);
    close(p[0].phase_half_width_deg, 0.);
    close(p[1].phase_deg.unwrap(), 72.);
    assert!(p[1].phase_half_width_deg > 0.);
    q.targets[0].weight_radius = [5., 5.];
    close(
        q.analyze().unwrap().forecasts[0].probes[1].phase_half_width_deg,
        180.,
    );
    q.bands[0].baseline.readings[0].radius = 1.;
    assert!(q.analyze().is_err());
}
#[test]
fn empirical_error_is_separate_from_signal_and_reading_bounds() {
    let mut q = data();
    let a = q.analyze().unwrap();
    q.discrepancy_factor = Some(0.5);
    let b = q.analyze().unwrap();
    let p = &a.forecasts[0].probes[0];
    let t = &b.forecasts[0].probes[0];
    close(p.magnitude, t.magnitude);
    close(p.reading_radius, t.reading_radius);
    let peak = q.bands[0]
        .trials
        .iter()
        .map(|t| t.measurement.readings[0].value.magnitude)
        .fold(1., f64::max);
    close(t.discrepancy_radius.unwrap(), 0.5 * peak);
    close(t.amplitude_range[1] - p.amplitude_range[1], 0.5 * peak);
    assert!(t.phase_half_width_deg > p.phase_half_width_deg);
    q.discrepancy_factor = Some(-0.3);
    assert!(q.analyze().is_err());
}
#[test]
fn refuse_leakage_and_invalid_ranges() {
    let mut q = data();
    let mut value = serde_json::to_value(&q).unwrap();
    value["targets"][0]["readings"] = serde_json::json!([]);
    assert!(serde_json::from_value::<Sweep>(value).is_err());
    q.targets[0].weight_radius[0] = -1.;
    assert!(q.analyze().is_err());
    q.targets[0].weight_radius[0] = 0.;
    q.bands[0].trials[0].measurement.rpm = 1190. - 1e-5;
    assert!(q.analyze().is_err());
    q.bands[0].trials[0].measurement.rpm = 1190.;
    q.bands[0].trials[0].measurement.readings[0].radius = f64::INFINITY;
    assert!(q.analyze().is_err());
}
