use axiom_motion::manufacturing::{AgeCurve, Deformation, Method, Process};

fn joint() -> Process {
    let mut p: Process =
        serde_json::from_str(include_str!("../../../examples/manufacture.json")).unwrap();
    p.bore_min_mm = 109.9;
    p.bore_max_mm = 109.9;
    p.method = Method::Shrink;
    p.cycles[0].measured_press_n = None;
    p.cycles.truncate(2);
    p.loss_factor = 0.;
    p.friction_run_in = p.friction_initial;
    p
}
fn close(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-8 * (1. + b.abs()), "{a} vs {b}");
}

#[test]
fn delayed_recovery_changes_only_the_next_installation() {
    let mut p = joint();
    p.cycles[0].dwell_hours = std::f64::consts::E - 1.;
    p.pressure_exponent = 0.;
    p.relaxation_per_log_hour = 1.;
    let original = p.predict().unwrap();
    p.deformation = Some(Deformation {
        recoverable_fraction: 0.6,
        recovery_time_hours: 2.,
        unloaded_hours: 2. * 2_f64.ln(),
        ..Default::default()
    });
    let r = p.predict().unwrap();
    let c = &r.cycles[0];
    close(c.mean_elastic_um, 50.);
    close(c.permanent_relief_um, 20.);
    close(c.recoverable_um, 15.);
    close(c.recovered_this_cycle_um, 15.);
    close(c.residual_after_rest_um, 35.);
    close(c.release_n, original.cycles[0].release_n);
    close(r.cycles[1].mean_elastic_um, 65.);
    close(r.cycles[1].residual_after_rest_um, 27.5);
    close(r.cycles[1].permanent_relief_um, 20.);
    close(original.cycles[1].mean_elastic_um, 50.);
}
#[test]
fn ovality_and_seating_are_bounded_one_time_losses() {
    let mut p = joint();
    p.bore_max_mm = 109.98;
    p.deformation = Some(Deformation {
        seating_um: 5.,
        ovality_fraction: 0.5,
        ..Default::default()
    });
    let r = p.predict().unwrap();
    let c = &r.cycles[0];
    close(c.seating_um, 5.);
    close(c.ovality_set_um, 20.);
    close(c.mean_elastic_um, 55.);
    close(r.cycles[1].mean_elastic_um, 35.);
    close(r.cycles[1].permanent_relief_um, 25.);
    p.bore_max_mm = 110.1;
    p.deformation.as_mut().unwrap().ovality_fraction = 1.;
    let r = p.predict().unwrap();
    assert!(r.cycles[0].seating_um <= 2.5);
    close(r.cycles[1].release_n, 0.);
    p.loss_factor = 0.1;
    assert!(p.predict().is_err());
}
#[test]
fn matched_reference_stays_separate_and_refuses_unbounded_extension() {
    let mut p = joint();
    p.cycles[0].dwell_hours = 3.;
    p.cycles[1].dwell_hours = 15.;
    let old = p.predict().unwrap();
    p.age_curve = Some(AgeCurve {
        hours: 15.,
        points: vec![[60., 400.], [80., 300.], [120., 200.]],
    });
    let r = p.predict().unwrap();
    let a = &r.cycles[0];
    close(
        a.age_estimate.as_ref().unwrap().release_n,
        0.5 * (250. + a.fresh_release_n),
    );
    close(r.cycles[1].age_estimate.as_ref().unwrap().release_n, 250.);
    close(r.cycles[1].release_n, old.cycles[1].release_n);
    assert!(r.warnings.contains(&"AGE_TIME_INTERPOLATION"));
    p.bore_min_mm = 109.84;
    p.bore_max_mm = 109.84;
    let r = p.predict().unwrap();
    assert!(r.warnings.contains(&"AGE_REFERENCE_EXTRAPOLATION"));
    close(r.cycles[1].age_estimate.as_ref().unwrap().release_n, 100.);
    p.cycles[0].dwell_hours = 16.;
    assert!(p.predict().unwrap().cycles[0].age_estimate.is_none());
    p.bore_max_mm = 109.82;
    p.bore_min_mm = 109.82;
    assert!(p.predict().unwrap().cycles[1].age_estimate.is_none());
    p.bore_max_mm = 110.02;
    assert!(p.predict().unwrap().cycles[1].age_estimate.is_none());
}
#[test]
fn ambiguous_or_invalid_history_refused() {
    let mut p = joint();
    p.age_curve = Some(AgeCurve {
        hours: 15.,
        points: vec![[60., 400.], [60., 300.], [120., 200.]],
    });
    assert!(p.predict().is_err());
    p.age_curve = None;
    p.deformation = Some(Deformation {
        recoverable_fraction: 1.,
        ..Default::default()
    });
    assert!(p.predict().is_err());
    p.deformation = Some(Deformation {
        unloaded_hours: f64::NAN,
        ..Default::default()
    });
    assert!(p.predict().is_err());
}
