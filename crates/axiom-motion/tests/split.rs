use axiom_motion::spindle::response::balance::split::{Request, Sweep, Target};
fn response(n: f64, g: f64) -> f64 {
    let power = |center: f64, ratio: f64, peak: f64| {
        let r = n / (center * (1. - 2. * ratio * ratio).sqrt());
        let gain = 2. * ratio * (1. - ratio * ratio).sqrt() * peak;
        (gain * r * r).powi(2) / ((1. - r * r).powi(2) + (2. * ratio * r).powi(2))
    };
    (power(1400. - g * 20., 0.04, 2. * g) + power(2000. + g * 30., 0.06, g)).sqrt()
}
fn fixture() -> Request {
    Request {
        machine_id: "two modes".into(),
        unit: "um".into(),
        bands_rpm: vec![[1000., 1650.], [1750., 2400.]],
        calibration: [1., 3.]
            .map(|grams| Sweep {
                grams,
                samples: (0..151)
                    .map(|i| {
                        let n = 950. + i as f64 * 10.;
                        [n, response(n, grams)]
                    })
                    .collect(),
            })
            .to_vec(),
        targets: vec![Target {
            id: "held".into(),
            grams: 2.,
            rpm: vec![1350., 1800., 2060.],
        }],
    }
}
#[test]
fn predicts_opposite_shifts_and_sums_modal_power() {
    let q = fixture();
    let e = q.analyze().unwrap();
    let t = &e.forecasts[0];
    for (p, rpm) in t.peaks.iter().zip([1360., 2060.]) {
        assert!((p.unwrap().rpm - rpm).abs() < 3.);
    }
    for (i, &n) in q.targets[0].rpm.iter().enumerate() {
        assert!((t.amplitude[i] / response(n, 2.) - 1.).abs() < 0.03);
    }
    assert!(!t.extrapolated_load && !t.outside_common_speed_support);
}
#[test]
fn changing_speed_grid_does_not_recalibrate() {
    let mut q = fixture();
    let a = q.analyze().unwrap();
    q.targets[0].rpm = vec![800., 1350.];
    let b = q.analyze().unwrap();
    assert!(b.forecasts[0].outside_common_speed_support);
    assert_eq!(a.forecasts[0].amplitude[0], b.forecasts[0].amplitude[1]);
    assert_eq!(
        a.forecasts[0].peaks[1].unwrap().rpm,
        b.forecasts[0].peaks[1].unwrap().rpm
    );
}
#[test]
fn flags_extrapolation_and_rejects_distant_targets() {
    let mut q = fixture();
    q.targets[0].grams = 4.;
    assert!(q.analyze().unwrap().forecasts[0].extrapolated_load);
    q.targets[0].grams = 8.;
    assert!(q.analyze().is_err());
}
#[test]
fn rejects_aliases_missing_peaks_and_corrupt_samples() {
    let mut q = fixture();
    q.bands_rpm[0][1] = 1800.;
    assert!(q.analyze().is_err());
    let mut q = fixture();
    q.calibration[0].samples[6][1] = f64::NAN;
    assert!(q.analyze().is_err());
    let mut q = fixture();
    for s in &mut q.calibration[0].samples {
        s[1] = 0.;
    }
    assert!(q.analyze().is_err());
    let mut q = fixture();
    q.calibration.reverse();
    assert!(q.analyze().is_err());
}
