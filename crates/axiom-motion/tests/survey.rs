use axiom_motion::spindle::response::balance::{
    Vector,
    survey::{Direction, FirstTrial, InputUnit, Survey, Target},
};
fn example() -> Survey {
    serde_json::from_str(include_str!("../../../examples/survey.json")).unwrap()
}
fn v(magnitude: f64, phase_deg: f64) -> Vector {
    Vector {
        magnitude,
        phase_deg,
    }
}
fn close(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-9, "{a} != {b}");
}
fn target(a: Vec<Vector>, b: Vec<Vector>) -> Target {
    Target {
        id: "run".into(),
        disks: [a, b],
    }
}
#[test]
fn replays_each_measurement_in_either_layout() {
    let mut m = example().calibration;
    for keep in [false, true] {
        m.first_trial = if keep {
            FirstTrial::Retained
        } else {
            FirstTrial::Removed
        };
        m.reading_error = Some(0.2);
        let model = m.fit().unwrap();
        let a = vec![m.trials[0].weight];
        for (q, obs) in [
            (target(vec![], vec![]), &m.baseline),
            (target(a.clone(), vec![]), &m.trials[0].readings),
            (
                target(if keep { a } else { vec![] }, vec![m.trials[1].weight]),
                &m.trials[1].readings,
            ),
        ] {
            let f = model.predict(&q).unwrap();
            close(f.error_radius.unwrap(), 0.2);
            for (p, z) in f.channels.iter().zip(obs) {
                close(p.predicted.magnitude, z.magnitude);
                close(
                    (p.predicted.phase_deg.unwrap() - z.phase_deg)
                        .to_radians()
                        .cos(),
                    1.,
                );
            }
        }
    }
}
#[test]
fn real_printed_influences_and_irreversible_trials() {
    let mut q: Survey = serde_json::from_str(include_str!(
        "../../../benchmarks/motion/measurements/survey-feb.json"
    ))
    .unwrap();
    let a = q.analyze().unwrap();
    for (row, components) in a.influence_by_probe.iter().zip([
        [(0.0011001, -0.0014759), (-0.003647, 0.0011849)],
        [(0.00078703, -0.0031073), (-0.0034175, -0.00026228)],
    ]) {
        for (z, (x, y)) in row.iter().zip(components) {
            let t = z.phase_deg.unwrap().to_radians();
            assert!((z.magnitude * t.cos() / 25.4 - x).abs() < 2e-6);
            assert!((z.magnitude * t.sin() / 25.4 - y).abs() < 2e-6);
        }
    }
    q.calibration.first_trial = FirstTrial::Removed;
    assert!(q.analyze().is_err());
    q.calibration.first_trial = FirstTrial::Retained;
    q.targets[0].disks[0][0].magnitude = 0.5;
    assert!(q.analyze().is_err());
}
fn simple() -> Survey {
    let mut q = example();
    let m = &mut q.calibration;
    m.baseline = vec![v(2., 0.)];
    for t in &mut m.trials {
        t.weight = v(1., 0.);
        t.readings = vec![v(3., 0.)];
    }
    m.reading_error = Some(0.1);
    q.targets = vec![target(vec![v(1., 90.)], vec![v(1., 90.)])];
    q
}
#[test]
fn forward_projection_survives_unidentifiable_inverse_and_reversed_reference() {
    let mut q = simple();
    for sign in [1., -1.] {
        let a = q.analyze().unwrap();
        assert!(a.second_independent_fraction.is_none());
        let f = &a.forecasts[0];
        let z = &f.channels[0];
        close(z.predicted.magnitude, 8f64.sqrt());
        close(z.predicted.phase_deg.unwrap(), sign * 45.);
        let radius = (5f64.sqrt() + 2.) * 0.1;
        close(f.error_radius.unwrap(), radius);
        close(z.amplitude_range.unwrap()[0], 8f64.sqrt() - radius);
        close(
            z.phase_half_width_deg.unwrap(),
            (radius / 8f64.sqrt()).asin().to_degrees(),
        );
        q.calibration.angle_to_phase = Direction::Opposite;
    }
}
#[test]
fn near_cancellation_and_shared_reference_guard() {
    let mut q = simple();
    q.targets[0] = target(vec![v(1., 180.), v(1., -180.)], vec![]);
    let a = q.analyze().unwrap();
    let f = &a.forecasts[0];
    close(f.reading_error_gain, 5.);
    let p = &f.channels[0];
    assert!(p.predicted.phase_deg.is_none());
    close(p.amplitude_range.unwrap()[0], 0.);
    close(p.phase_half_width_deg.unwrap(), 180.);
    q.calibration.first_trial = FirstTrial::Retained;
    q.targets[0] = target(vec![v(2., 0.)], vec![v(2., 0.)]);
    close(q.analyze().unwrap().forecasts[0].reading_error_gain, 3.);
}
#[test]
fn targets_are_isolated_and_outcomes_cannot_be_passed() {
    let mut q = example();
    let a = q.analyze().unwrap();
    q.targets.reverse();
    q.targets[0].disks[0].clear();
    let b = q.analyze().unwrap();
    assert_eq!(
        serde_json::to_string(&a.forecasts[0]).unwrap(),
        serde_json::to_string(&b.forecasts[1]).unwrap()
    );
    let mut data = serde_json::to_value(q).unwrap();
    data["targets"][0]["observed"] = serde_json::json!([]);
    assert!(serde_json::from_value::<Survey>(data).is_err());
}
#[test]
fn refuse_invalid_units_budgets_and_shapes() {
    let mut q = example();
    q.targets.push(q.targets[0].clone());
    assert!(q.analyze().is_err());
    q.targets.pop();
    q.targets[0].disks[0] = vec![v(1., 0.); 65];
    assert!(q.analyze().is_err());
    q.targets[0].disks[0].clear();
    q.calibration.input_unit = InputUnit::GMm;
    q.calibration.trials[1].weight = v(0., 0.);
    assert!(q.analyze().is_err());
    q.calibration.trials[1].weight = v(1., 0.);
    q.calibration.trials[1].readings.pop();
    assert!(q.analyze().is_err());
    let mut q = simple();
    q.calibration.reading_error = Some(f64::NAN);
    assert!(q.analyze().is_err());
    q.calibration.reading_error = None;
    q.targets[0].disks[0][0].magnitude = -1.;
    assert!(q.analyze().is_err());
}
