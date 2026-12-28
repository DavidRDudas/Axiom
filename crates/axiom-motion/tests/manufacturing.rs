use axiom_motion::manufacturing::{Method, Process};
use std::f64::consts::PI;
const EXAMPLE: &str = include_str!("../../../examples/manufacture.json");

fn reference() -> Process {
    let mut p: Process = serde_json::from_str(EXAMPLE).unwrap();
    p.bore_min_mm = 109.9;
    p.bore_max_mm = 109.9;
    p.inner_mm = 0.;
    p.floor_ra_um = p.initial_ra_um;
    p.friction_run_in = p.friction_initial;
    p.cycles.truncate(1);
    p.cycles[0].measured_press_n = None;
    p
}
fn close(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-9 * (1. + b.abs()), "{a} vs {b}");
}

#[test]
fn uniform_analytic_press_work_and_release() {
    let p = reference();
    let r = p.predict().unwrap();
    let c = &r.cycles[0];
    let pressure =
        0.1 / 110. / (0.7 / 210000. + ((22500. + 12100.) / (22500. - 12100.) + 0.39) / 3300.);
    let peak = PI * 110. * 27. * pressure * 0.3;
    close(c.seated_mean_mpa, pressure);
    close(c.mean_elastic_um, 100.);
    close(c.peak_press_n.unwrap(), peak);
    for &[x, f] in &c.press_curve {
        close(f, peak * x / 27.);
    }
    close(c.sliding_work_j.unwrap(), peak * 0.027 / 2.);
    close(c.release_n, peak * 1.15);
    close(c.contact_fraction, 1.);
}
#[test]
fn shape_changes_engagement_and_force_history() {
    let mut p = reference();
    p.bore_max_mm = 110.1;
    let r = p.predict().unwrap();
    close(r.cycles[0].contact_fraction, 0.5);
    assert!(r.warnings.contains(&"INCOMPLETE_CONTACT"));
    assert_eq!(r.cycles[0].sector_mpa[0], 0.);
    assert!(r.cycles[0].sector_mpa[16] > 0.);
    p.bore_min_mm = 110.;
    p.bore_max_mm = 110.;
    p.taper_um = 200.;
    let a = p.predict().unwrap();
    p.taper_um = -200.;
    let b = p.predict().unwrap();
    close(a.cycles[0].release_n, b.cycles[0].release_n);
    assert!(a.cycles[0].sliding_work_j.unwrap() > b.cycles[0].sliding_work_j.unwrap());
}
#[test]
fn persistent_history_and_independent_peak_conditioning() {
    let mut p: Process = serde_json::from_str(EXAMPLE).unwrap();
    let a = p.predict().unwrap();
    let c = &a.cycles[0];
    close(
        c.conditioned_release_n.unwrap(),
        c.release_n * 8190. / c.peak_press_n.unwrap(),
    );
    p.cycles[0].measured_press_n = None;
    let b = p.predict().unwrap();
    for (i, x) in b.cycles.iter().enumerate() {
        assert!(x.conditioned_release_n.is_none());
        close(x.release_n, a.cycles[i].release_n);
        if i > 0 {
            assert!(x.after_ra_um < b.cycles[i - 1].after_ra_um);
            assert!(x.release_n < b.cycles[i - 1].release_n);
        }
    }
    p.sectors = 128;
    p.slices = 64;
    let fine = p.predict().unwrap();
    assert!((c.release_n / fine.cycles[0].release_n - 1.).abs() < 0.001);
}
#[test]
fn shrink_dwell_relaxation_and_cap() {
    let mut p = reference();
    p.method = Method::Shrink;
    p.pressure_cap_mpa = Some(0.5);
    p.cycles[0].dwell_hours = 9.;
    p.gain_per_log_hour = 0.1;
    p.relaxation_per_log_hour = 0.05;
    p.pressure_exponent = 0.;
    p.cycles.push(p.cycles[0]);
    let r = p.predict().unwrap();
    let c = &r.cycles[0];
    assert!(c.press_curve.is_empty() && c.peak_press_n.is_none() && c.sliding_work_j.is_none());
    close(c.seated_mean_mpa, 0.5);
    close(c.aged_mean_mpa, 0.5 / (1. + 0.05 * 10_f64.ln()));
    close(
        c.mean_static_friction.unwrap(),
        0.3 * 1.15 * (1. + 0.1 * 10_f64.ln()),
    );
    close(c.mean_elastic_um + c.permanent_relief_um, 100.);
    close(r.cycles[1].seated_mean_mpa, c.aged_mean_mpa);
    close(r.cycles[1].indentation_um, c.indentation_um);
}
#[test]
fn gaps_and_exhausted_surface_do_not_keep_wearing() {
    let mut p = reference();
    p.bore_min_mm = 110.01;
    p.bore_max_mm = 110.01;
    p.floor_ra_um = 0.;
    p.cycles[0].measured_press_n = Some(400.);
    let a = p.predict().unwrap();
    assert!(a.cycles[0].conditioned_release_n.is_none());
    close(a.cycles[0].after_ra_um, p.initial_ra_um);
    close(a.cycles[0].release_n, 0.);
    p.bore_min_mm = 109.999;
    p.bore_max_mm = 109.999;
    p.flatten_mm = 0.01;
    let c = &p.predict().unwrap().cycles[0];
    close(c.permanent_relief_um, 1.);
    close(c.release_n, 0.);
}
#[test]
fn fixture_fit_is_independent_and_flags_extrapolation() {
    let mut p = reference();
    let a = p.predict().unwrap();
    let x = a.cycles[0].peak_press_n.unwrap();
    p.reference_peaks_n = vec![[1., 5.], [2., 7.], [3., 9.]];
    p.cycles[0].measured_press_n = Some(450.);
    let b = p.predict().unwrap();
    let fit = b.installation_fit.unwrap();
    close(fit.estimated_peak_n.unwrap(), 2. * x + 3.);
    close(b.cycles[0].release_n, a.cycles[0].release_n);
    assert!(fit.extrapolated);
    p.bore_min_mm = 110.;
    p.bore_max_mm = 110.;
    assert!(
        p.predict()
            .unwrap()
            .installation_fit
            .unwrap()
            .estimated_peak_n
            .is_none()
    );
    p.reference_peaks_n = vec![[1., 5.]; 3];
    assert!(p.predict().is_err());
}

#[test]
fn invalid_dimensions_evidence_and_work_refused() {
    let mut p = reference();
    p.method = Method::Shrink;
    p.cycles[0].measured_press_n = Some(300.);
    assert!(p.predict().is_err());
    p = reference();
    p.cycles.resize(17, p.cycles[0]);
    assert!(p.predict().is_err());
    p = reference();
    p.taper_um = f64::NAN;
    assert!(p.predict().is_err());
    p = reference();
    p.inner_mm = p.diameter_mm;
    assert!(p.predict().is_err());
    assert!(
        serde_json::from_str::<Process>(&EXAMPLE.replace(
            "\"dwell_hours\":",
            "\"measured_release_n\":1,\"dwell_hours\":"
        ))
        .is_err()
    );
}
