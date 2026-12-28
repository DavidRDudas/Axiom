use axiom_motion::spindle::response::balance::{
    Vector,
    load::{Law, Request, Target, Trial},
};

fn m(magnitude: f64, phase_deg: f64) -> Vector {
    Vector {
        magnitude,
        phase_deg,
    }
}
fn fixture() -> Request {
    let zero = m(0., 0.);
    let mut calibration = vec![Trial {
        masses_g: [zero; 2],
        readings: vec![zero],
    }];
    for j in 0..2 {
        for weight in [0.25, 0.5, 1., 2.] {
            for angle in [0., 90., 180., 270.] {
                let mut masses_g = [zero; 2];
                masses_g[j] = m(weight, angle);
                let real = 1. - (1. + weight / 1000.) * 0.64;
                let lag = 0.064_f64.atan2(real).to_degrees();
                let z = m(
                    weight * (1. + j as f64) * 0.64 / real.hypot(0.064),
                    if j == 0 { angle - lag } else { -angle - lag },
                );
                calibration.push(Trial {
                    masses_g,
                    readings: vec![z],
                });
            }
        }
    }
    Request {
        machine_id: "rig".into(),
        probes: vec!["x".into()],
        reference_rpm: 800.,
        mode_rpm: 1000.,
        modal_mass_g: 1000.,
        radius_mm: 30.,
        scale_g_mm: 30.,
        damping_ratio: 0.04,
        candidates: vec![
            Law {
                stiffness: 0.,
                damping: 0.,
            },
            Law {
                stiffness: 0.01,
                damping: 0.01,
            },
        ],
        calibration,
        targets: vec![
            Target {
                id: "sum".into(),
                rpm: 1000.,
                masses_g: [m(1., 90.), m(2., -90.)],
            },
            Target {
                id: "opposed".into(),
                rpm: 600.,
                masses_g: [m(1., 0.), m(1., 180.)],
            },
        ],
    }
}
#[test]
fn single_speed_fit_predicts_both_angle_senses_and_added_inertia() {
    let s = fixture().analyze().unwrap();
    assert_eq!(s.mass_folds, 4);
    assert!(s.cv_rms_um < 1e-12 && s.candidate_cv_rms_um[1].unwrap() > 0.01);
    let f = &s.forecasts[0];
    assert!((f.effective_mode_rpm - 1000. / 1.003_f64.sqrt()).abs() < 1e-9);
    assert!((f.probes[0].magnitude - 5. / 0.003_f64.hypot(0.08)).abs() < 1e-9);
    assert!((f.probes[0].phase_deg - 90. + 0.08_f64.atan2(-0.003).to_degrees()).abs() < 1e-9);
    let g = &s.forecasts[1];
    assert!(g.resultant_g_mm < 1e-12 && g.probes[0].magnitude > 0.1);
}
#[test]
fn joint_load_obeys_the_nonlinear_balance_and_cancellation() {
    let mut q = fixture();
    q.candidates.remove(0);
    q.targets[0].masses_g = [m(1.5, 45.); 2];
    let s = q.analyze().unwrap();
    let f = &s.forecasts[0];
    let x = f.modal_amplitude.powi(2);
    assert!((x * ((0.01 * x - 0.003).powi(2) + (0.08 + 0.01 * x).powi(2)) - 9.).abs() < 1e-9);
    assert!(
        f.effective_damping_ratio > 0.04
            && f.effective_mode_rpm > 1000.
            && f.outside_trial_resultant
    );
    assert!(s.forecasts[1].modal_amplitude < 1e-12);
}
#[test]
fn folds_are_refused_instead_of_selecting_a_jump() {
    let mut q = fixture();
    q.damping_ratio = 0.02;
    q.candidates = vec![Law {
        stiffness: 0.02,
        damping: 0.,
    }];
    q.targets[0].rpm = 1200.;
    q.targets[0].masses_g = [m(0.2, 0.); 2];
    assert!(q.analyze().unwrap_err().contains("multiple harmonic roots"));
}
#[test]
fn rejects_paired_calibration_missing_datum_and_unobservable_angles() {
    let mut q = fixture();
    q.calibration[1].masses_g[1] = m(0.1, 20.);
    assert!(q.analyze().is_err());
    let mut q = fixture();
    q.calibration.remove(0);
    assert!(q.analyze().is_err());
    let mut q = fixture();
    for t in &mut q.calibration {
        for w in &mut t.masses_g {
            w.phase_deg = 0.;
        }
    }
    assert!(q.analyze().is_err());
}
#[test]
fn exact_linear_probes_stay_unchanged() {
    let q = fixture();
    let base = q.analyze().unwrap();
    let corrected = q.analyze_probes().unwrap();
    assert!(corrected.probe_fits[0].width_g.is_none());
    assert_eq!(
        base.forecasts[0].probes[0].magnitude,
        corrected.forecasts[0].probes[0].magnitude
    );
}
#[test]
fn cross_validation_selects_only_the_affected_channel() {
    let mut q = fixture();
    q.probes.push("y".into());
    for t in &mut q.calibration {
        let g = t.masses_g[0].magnitude + t.masses_g[1].magnitude;
        let a = 1. - (1. + g / 1000.) * 0.64;
        let u = g / 0.5;
        t.readings.push(m(
            0.64 * u * (1. - u).exp() / a.hypot(0.064),
            -0.064_f64.atan2(a).to_degrees(),
        ));
    }
    q.candidates.truncate(1);
    let f = q.analyze_probes().unwrap();
    assert!(f.probe_fits[0].width_g.is_none());
    assert_eq!(f.probe_fits[1].width_g, Some(0.5));
    assert!(f.probe_fits[1].cv_mae_um < 1e-10);
}
#[test]
fn targets_cannot_change_fitting_or_bypass_limits() {
    let mut q = fixture();
    let a = q.analyze().unwrap();
    q.targets.reverse();
    q.targets[0].rpm = 1300.;
    let b = q.analyze().unwrap();
    assert_eq!(a.candidate_cv_rms_um, b.candidate_cv_rms_um);
    assert_eq!(
        a.forecasts[0].probes[0].magnitude,
        b.forecasts[1].probes[0].magnitude
    );
    q.targets.push(q.targets[1].clone());
    assert!(q.analyze().is_err());
    q.targets.pop();
    q.targets[0].rpm = f64::NAN;
    assert!(q.analyze().is_err());
    q.targets.clear();
    assert!(q.analyze().is_err());
}
