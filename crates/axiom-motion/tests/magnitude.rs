use axiom_motion::spindle::response::balance::{Vector, magnitude::*};

fn example() -> Magnitudes {
    serde_json::from_str(include_str!("../../../examples/magnitudes.json")).unwrap()
}
fn near(a: f64, b: f64, t: f64) {
    assert!((a - b).abs() <= t, "{a} vs {b}");
}
fn v(m: f64, d: f64) -> Vector {
    Vector {
        magnitude: m,
        phase_deg: d,
    }
}
fn run(m: f64, d: f64, r: f64) -> Run {
    Run {
        weight: v(m, d),
        readings: vec![r],
    }
}
fn one(q: &Magnitudes) -> Envelope {
    q.estimate().unwrap().forecasts.remove(0)
}

#[test]
fn two_readings_give_tight_triangle_extrema() {
    let mut q = example();
    q.absolute_error = 0.;
    q.runs = vec![run(3., 60., 2.), run(7., 60., 4.)];
    q.target = v(5., 60.);
    let p = one(&q);
    let [l, h] = p.amplitude_range.unwrap();
    near(l, 1., 1e-10);
    near(h, 3., 1e-10);
    assert_eq!(p.relative_phase_deg, None);
    q.target = v(9., 60.);
    let [l, h] = one(&q).amplitude_range.unwrap();
    near(l, 5., 1e-10);
    near(h, 7., 1e-10);
    q.target = v(3., 60.);
    let exact = one(&q);
    near(exact.relative_phase_deg.unwrap(), 0., 1e-10);
    near(exact.half_width_deg.unwrap(), 0., 1e-9);
}

#[test]
fn redundant_noncollinear_trials_recover_relative_phase_and_cancellation() {
    let mut q = example();
    q.absolute_error = 0.;
    // Response 1+w
    q.runs = vec![
        run(0., 0., 1.),
        run(1., 90., 2_f64.sqrt()),
        run(1., 0., 2.),
        run(1., -90., 2_f64.sqrt()),
    ];
    q.target = v(2., 90.);
    let p = one(&q);
    assert_eq!(p.pairs_checked, 6);
    let [lo, hi] = p.amplitude_range.unwrap();
    near(lo, 5_f64.sqrt(), 2e-6);
    near(hi, 5_f64.sqrt(), 2e-6);
    near(
        p.relative_phase_deg.unwrap(),
        2_f64.atan().to_degrees(),
        1e-4,
    );
    assert!(p.half_width_deg.unwrap() < 1e-4);
    q.target = v(1., 180.);
    let p = one(&q);
    assert!(p.amplitude_range.unwrap()[1] < 1e-5);
    assert_eq!(p.relative_phase_deg, None);
}

#[test]
fn collinear_mirror_solutions_and_wraparound_are_retained() {
    let mut q = example();
    q.absolute_error = 0.;
    // 1 + i*w and 1 - i*w match all the measured magnitudes.
    q.runs = vec![
        run(0., 0., 1.),
        run(1., 0., 2_f64.sqrt()),
        run(1., 180., 2_f64.sqrt()),
    ];
    q.target = v(1., 90.);
    let p = one(&q);
    let [lo, hi] = p.amplitude_range.unwrap();
    assert!(lo < 1e-6 && hi > 1.99999);
    assert_eq!(p.relative_phase_deg, None);
    q.runs.push(run(1., 90., 0.));
    let p = one(&q);
    assert!(p.amplitude_range.unwrap()[1] < 1e-6);
}

#[test]
fn zero_first_reading_never_supplies_an_angle() {
    let mut q = example();
    q.absolute_error = 0.;
    q.runs = vec![run(0., 0., 0.), run(2., 0., 6.), run(4., 90., 12.)];
    q.target = v(1., -180.);
    let p = one(&q);
    let [lo, hi] = p.amplitude_range.unwrap();
    near(lo, 3., 1e-9);
    near(hi, 3., 1e-9);
    assert!(p.relative_phase_deg.is_none());
}

#[test]
fn conflict_on_one_probe_preserves_the_others() {
    let mut q = example();
    q.absolute_error = 0.01;
    q.runs = vec![run(0., 0., 1.), run(1., 0., 2.), run(1., 0., 9.)];
    for r in &mut q.runs {
        r.readings.push(2.);
    }
    let p = q.estimate().unwrap();
    assert_eq!(p.inconsistent_probes, 1);
    assert!(p.forecasts[0].amplitude_range.is_none());
    assert!(p.forecasts[1].amplitude_range.is_some());
}

#[test]
fn independent_complex_responses_with_and_without_error() {
    for i in 0..128 {
        let mut q = example();
        let t = i as f64;
        let exact = |w: Vector| {
            let d = (w.phase_deg + t * 17.).to_radians();
            let (x, y) = (2.2 + w.magnitude * d.cos(), 1.4 + w.magnitude * d.sin());
            (x.hypot(y), y.atan2(x))
        };
        let settings = [v(0., 0.), v(2., 15.), v(3., -55.), v(4., 156.), v(1., 240.)];
        q.absolute_error = if i % 2 == 0 { 0. } else { 0.02 };
        q.runs = settings
            .iter()
            .enumerate()
            .map(|(j, &w)| {
                let noise = if j % 2 == 0 {
                    q.absolute_error
                } else {
                    -q.absolute_error
                };
                run(w.magnitude, w.phase_deg, exact(w).0 + noise)
            })
            .collect();
        if i % 3 == 0 {
            q.runs.reverse();
        }
        q.target = v(t * 0.05, t * 2. - 127.);
        let (r, a) = exact(q.target);
        let dir = (a - exact(q.runs[0].weight).1).to_degrees();
        let p = one(&q);
        let [lo, hi] = p.amplitude_range.unwrap();
        assert!(lo <= r + 1e-8 && hi >= r - 1e-8);
        if let Some(d) = p.relative_phase_deg {
            assert!(
                ((d - dir + 180.).rem_euclid(360.) - 180.).abs()
                    <= p.half_width_deg.unwrap() + 1e-6
            );
        }
        if q.absolute_error == 0. {
            assert!(hi - lo < 1e-6);
            assert!(p.relative_phase_deg.is_some());
        }
    }
}

#[test]
fn refuse_uninformative_or_invalid_inputs() {
    for i in 0..9 {
        let mut q = example();
        match i {
            0 => q.absolute_error = -1.,
            1 => q.rpm = f64::NAN,
            2 => q.runs.clear(),
            3 => q.runs[0].readings.clear(),
            4 => q.runs[0].readings[0] = -1.,
            5 => q.runs.resize(17, q.runs[0].clone()),
            6 => q.runs.iter_mut().for_each(|r| r.weight = v(2., -30.)),
            7 => q.runs[0].weight.phase_deg = 361.,
            _ => q.target.magnitude = f64::INFINITY,
        }
        assert!(q.estimate().is_err());
    }
}
