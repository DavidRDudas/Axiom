use axiom_motion::spindle::response::balance::interference::{Request, Run, Target};

fn sample(n: f64, g: f64) -> (f64, f64) {
    let mut x = 0.03;
    let mut y = -0.04;
    for (f, z, a, b) in [
        (1400. - 20. * g, 0.035, 0.3 * g, 0.2 * g),
        (1970. + 20. * g, 0.09, 0.27 * g, 0.1 * g),
    ] {
        let u = f * f - n * n;
        let v = 2. * z * f * n;
        x += n * n * (u * a + v * b) / (u * u + v * v);
        y += n * n * (u * b - v * a) / (u * u + v * v);
    }
    (x.hypot(y), y.atan2(x).to_degrees())
}
fn fixture() -> Request {
    let grid: Vec<_> = (0..151).map(|i| 950. + 10. * i as f64).collect();
    Request {
        machine_id: "interacting modes".into(),
        unit: "um".into(),
        background_degree: 0,
        bands_rpm: [[1000., 1650.], [1700., 2400.]],
        calibration: [1., 3.]
            .map(|g| Run {
                grams: Some(g),
                samples: grid.iter().map(|&n| [n, sample(n, g).0]).collect(),
                phase_deg: Some(grid.iter().map(|&n| sample(n, g).1).collect()),
            })
            .to_vec(),
        targets: vec![Target {
            id: "blind".into(),
            grams: Some(2.),
            rpm: vec![1212., 1367., 1631., 2020., 2349.],
        }],
    }
}

#[test]
fn coherent_interpolation_predicts_interference_and_signed_response() {
    let q = fixture();
    let e = q.analyze().unwrap();
    let f = &e.forecasts[0];
    assert!(f.modal_cross_power.iter().any(|&x| x < 0.));
    assert!(f.modal_cross_power.iter().any(|&x| x > 0.));
    for (j, &n) in q.targets[0].rpm.iter().enumerate() {
        let (a, p) = sample(n, 2.);
        assert!((f.amplitude[j] - a).abs() < 0.001);
        assert!((f.phase_deg.as_ref().unwrap()[j].unwrap() - p).abs() < 0.01);
    }
    let [a, b] = &f.regions;
    assert!(b.spans_rpm[0][1] - b.spans_rpm[0][0] > a.spans_rpm[0][1] - a.spans_rpm[0][0]);
    assert!(f.shift_from_first_rpm[0].unwrap()[1] < 0.);
    let [x, y] = f.shift_from_first_rpm[1].unwrap();
    assert!(x < 0. && y > 0.);
}

#[test]
fn single_run_is_grid_independent_and_no_phase_is_fabricated() {
    let mut q = fixture();
    q.calibration.truncate(1);
    q.calibration[0].grams = None;
    q.calibration[0].phase_deg = None;
    q.targets[0].grams = None;
    q.targets.push(Target {
        id: "other".into(),
        grams: None,
        rpm: vec![500., 1500.],
    });
    let e = q.analyze().unwrap();
    let f = &e.forecasts[0];
    assert!(f.phase_deg.is_none() && !e.phase_referenced);
    assert!(e.forecasts[1].outside_common_speed_support);
    assert_eq!(
        f.regions[0].center_rpm,
        e.forecasts[1].regions[0].center_rpm
    );
    assert!(e.calibration[0].rms < 0.06);
    q.targets[0].grams = Some(1.);
    assert!(q.analyze().is_err());
}

#[test]
fn reject_mixed_references_invalid_inputs_and_unbounded_projection() {
    let mut q = fixture();
    q.calibration[1].phase_deg = None;
    assert!(q.analyze().is_err());
    let mut q = fixture();
    q.calibration[0].phase_deg.as_mut().unwrap().pop();
    assert!(q.analyze().is_err());
    let mut q = fixture();
    q.calibration[0].samples[1][0] = 950.;
    assert!(q.analyze().is_err());
    let mut q = fixture();
    q.targets[0].grams = Some(20.);
    assert!(q.analyze().is_err());
    let mut q = fixture();
    q.bands_rpm[1][0] = 1500.;
    assert!(q.analyze().is_err());
}

#[test]
fn smooth_background_only_with_phase_and_within_calibration() {
    let mut q = fixture();
    q.background_degree = 2;
    for r in &mut q.calibration {
        for (v, p) in r.samples.iter_mut().zip(r.phase_deg.as_mut().unwrap()) {
            let t = (v[0] / 1700.) - 1.;
            let (s, c) = p.to_radians().sin_cos();
            let (x, y) = (c * v[1] + t * 3., s * v[1] - t * t * 5.);
            v[1] = x.hypot(y);
            *p = y.atan2(x).to_degrees();
        }
    }
    let result = q.analyze().unwrap();
    assert!(result.calibration[0].rms < 1e-4);
    assert_eq!(result.forecasts[0].model.at_limit, [false; 2]);
    let b = result.forecasts[0].model.background_xy;
    assert!((b[1][0] - 3.).abs() < 0.001 && (b[2][1] + 5.).abs() < 0.001);
    q.targets[0].rpm[0] = 300.;
    assert!(q.analyze().is_err());
    q.targets[0].rpm[0] = 1222.;
    for r in &mut q.calibration {
        r.phase_deg = None
    }
    assert!(q.analyze().is_err());
}
