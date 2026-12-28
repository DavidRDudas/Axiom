use axiom_motion::removal::{Contact, Removal};
use std::f64::consts::PI;
fn sample() -> Removal {
    serde_json::from_str(include_str!("../../../examples/removal.json")).unwrap()
}
fn close(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-9 * (1. + b.abs()), "{a} vs {b}");
}
#[test]
fn normal_load_and_split_are_distinct() {
    let mut r = sample();
    if let Contact::Compression(c) = &mut r.contact {
        c.bore_mm = 18.;
    }
    let p = r.predict().unwrap();
    let c = &p.cycles[0];
    close(c.mean_pressure_mpa, 1.25);
    close(c.split_reaction_n.unwrap(), 1.25 * 44. * 18.);
    close(c.normal_load_n, PI * 1.25 * 44. * 18.);
    close(c.release_n, c.normal_load_n * 0.1);
    assert_eq!(c.release_n, c.original_release_n);
}
#[test]
fn no_extrapolation_or_force_across_a_gap() {
    let mut r = sample();
    if let Contact::Compression(c) = &mut r.contact {
        c.bore_mm = 15.;
    }
    assert!(r.predict().is_err());
    if let Contact::Compression(c) = &mut r.contact {
        c.bore_mm = 25.;
    }
    r.references = vec![[10., 2.]; 3];
    r.reference_weight = 1.;
    let p = r.predict().unwrap();
    assert_eq!(p.cycles[0].release_n, 0.);
    assert!(p.cycles[0].effective_friction.is_none());
}
#[test]
fn reference_blend_is_robust_and_order_independent() {
    let mut r = sample();
    r.references = vec![[100., 30.], [10., 5.], [200., 30.], [100., 190.]];
    r.reference_weight = 0.5;
    let a = r.predict().unwrap();
    close(a.reference_median.unwrap(), 0.4);
    close(a.cycles[0].release_n, 2. * a.cycles[0].original_release_n);
    r.references.reverse();
    close(
        r.predict().unwrap().cycles[0].release_n,
        a.cycles[0].release_n,
    );
    r.reference_weight = 1.;
    close(
        r.predict().unwrap().cycles[0].release_n,
        4. * a.cycles[0].original_release_n,
    );
}
#[test]
fn fit_state_is_unchanged_and_measurement_leaks_fail() {
    let mut r = sample();
    let mut p: axiom_motion::manufacturing::Process =
        serde_json::from_str(include_str!("../../../examples/manufacture.json")).unwrap();
    r.contact = Contact::Fit(Box::new(p.clone()));
    assert!(r.predict().is_err());
    p.cycles[0].measured_press_n = None;
    r.contact = Contact::Fit(Box::new(p.clone()));
    let raw = p.predict().unwrap();
    r.references = vec![[100., 40.]; 3];
    r.reference_weight = 1.;
    let result = r.predict().unwrap();
    for (c, old) in result.cycles.iter().zip(raw.cycles) {
        close(c.original_release_n, old.release_n);
        close(c.release_n, c.normal_load_n * 0.4);
        close(c.mean_pressure_mpa, old.aged_mean_mpa);
        assert!(c.split_reaction_n.is_none());
    }
    assert_eq!(
        r.predict().unwrap().cycles[0].normal_load_n,
        result.cycles[0].normal_load_n
    );
}
#[test]
fn invalid_pressure_curves_and_coupon_inputs_fail() {
    let mut r = sample();
    r.references = vec![[1., 1.]; 129];
    assert!(r.predict().is_err());
    r.references = vec![[0., 1.]; 3];
    assert!(r.predict().is_err());
    r.references.clear();
    r.reference_weight = 0.1;
    assert!(r.predict().is_err());
    r.reference_weight = 0.;
    if let Contact::Compression(c) = &mut r.contact {
        c.curve[2][0] = 0.1;
    }
    assert!(r.predict().is_err());
    if let Contact::Compression(c) = &mut r.contact {
        c.curve = vec![[0., 0.], [0.2, 1.], [0.3, 0.5]];
    }
    assert!(r.predict().is_err());
}
