use axiom_motion::calibration::{Calibration, Sensor};
use std::f64::consts::PI;
fn sample() -> Calibration {
    serde_json::from_str(include_str!("../../../examples/calibrate.json")).unwrap()
}
fn close(x: f64, y: f64) {
    assert!((x - y).abs() < 1e-9 * x.abs().max(1.), "{x} != {y}");
}

#[test]
fn split_and_full_loads_are_distinct() {
    let mut c = sample();
    let p = c.predict().unwrap();
    close(p.normal_load_n, 110. * PI);
    close(p.median_friction, 2. / PI);
    close(p.release_n, 220.);
    assert!(p.mean_pressure_mpa.is_none());
    c.sensor = Sensor::NormalN;
    c.target.radial *= PI;
    c.radial_error *= PI;
    for r in &mut c.references {
        r.radial *= PI;
    }
    let q = c.predict().unwrap();
    close(p.normal_load_n, q.normal_load_n);
    close(p.median_friction, q.median_friction);
    close(p.reading_bounds_n[0], q.reading_bounds_n[0]);
}

#[test]
fn error_extrema_match_all_corners_even_if_median_changes() {
    let mut c = sample();
    c.radial_error = 5.;
    c.release_error_n = 15.;
    let p = c.predict().unwrap();
    let mut lo = f64::INFINITY;
    let mut hi = 0_f64;
    for mask in 0..128 {
        let mut b = c.clone();
        let sign = |i: usize| if mask & (1 << i) == 0 { -1. } else { 1. };
        for (i, row) in b.references.iter_mut().enumerate() {
            row.release_n += sign(2 * i) * c.release_error_n;
            row.radial += sign(2 * i + 1) * c.radial_error;
        }
        b.target.radial += sign(6) * c.radial_error;
        b.radial_error = 0.;
        b.release_error_n = 0.;
        let q = b.predict().unwrap();
        close(q.reading_bounds_n[0], q.reading_bounds_n[1]);
        lo = lo.min(q.release_n);
        hi = hi.max(q.release_n);
    }
    close(p.reading_bounds_n[0], lo);
    close(p.reading_bounds_n[1], hi);
}

#[test]
fn open_sleeve_matches_uniform_pressure() {
    let mut c = sample();
    c.sensor = Sensor::HoopMicrostrain {
        bore_mm: 20.,
        length_mm: 30.,
        outer_mm: 40.,
        modulus_mpa: 200000.,
    };
    let a = c.predict().unwrap();
    close(a.mean_pressure_mpa.unwrap(), 33.);
    close(a.normal_load_n, PI * 20. * 30. * 33.);
    c.sensor = Sensor::PressureMpa {
        bore_mm: 20.,
        length_mm: 30.,
    };
    c.target.radial *= 0.3;
    c.radial_error *= 0.3;
    for r in &mut c.references {
        r.radial *= 0.3
    }
    let b = c.predict().unwrap();
    close(a.release_n, b.release_n);
    close(a.median_friction, b.median_friction);
}

#[test]
fn stable_order_even_median_outlier_and_load_flag() {
    let mut c = sample();
    let mut outlier = c.references[0].clone();
    outlier.id = "last".into();
    outlier.release_n = 480.;
    c.references.push(outlier);
    c.target.radial = 150.;
    let expected = c.predict().unwrap();
    close(expected.median_friction, 2.05 / PI);
    assert!(expected.warnings.contains(&"OUTSIDE_REFERENCE_LOADS"));
    c.references.reverse();
    assert_eq!(
        serde_json::to_value(&expected).unwrap(),
        serde_json::to_value(c.predict().unwrap()).unwrap()
    );
}

#[test]
fn reject_self_reference_unknown_observations_and_bad_readings() {
    let mut c = sample();
    c.target.id = "COUPON_b".into();
    assert!(c.predict().is_err());
    let mut c = sample();
    c.references[0].id = c.references[2].id.clone();
    assert!(c.predict().is_err());
    let mut raw = serde_json::to_value(sample()).unwrap();
    raw["target"]["release_n"] = serde_json::json!(200.);
    assert!(serde_json::from_value::<Calibration>(raw).is_err());
    for n in [0., 1., -1., f64::NAN, f64::INFINITY] {
        let mut c = sample();
        c.references[0].radial = n;
        assert!(c.predict().is_err());
    }
    let mut c = sample();
    c.references.pop();
    assert!(c.predict().is_err());
    let mut c = sample();
    c.release_error_n = 180.;
    assert!(c.predict().is_err());
    c = sample();
    c.sensor = Sensor::HoopMicrostrain {
        bore_mm: 20.,
        length_mm: 30.,
        outer_mm: 15.,
        modulus_mpa: 200000.,
    };
    assert!(c.predict().is_err());
}
