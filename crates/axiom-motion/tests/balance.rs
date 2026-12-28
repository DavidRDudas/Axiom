use axiom_motion::spindle::response::{Unbalance, balance::*};
fn model() -> Balance {
    serde_json::from_str(include_str!("../../../examples/balance.json")).unwrap()
}
fn trials() -> Balance {
    serde_json::from_str(include_str!("../../../examples/trials.json")).unwrap()
}
fn near(a: f64, b: f64, t: f64) {
    assert!((a - b).abs() < t, "{a} vs {b}");
}
fn point(x: f64, y: f64) -> Phasor {
    Phasor {
        peak_to_peak_um: x.hypot(y),
        phase_deg: Some(y.atan2(x).to_degrees()),
    }
}
fn vec2(x: f64, y: f64) -> Vector {
    Vector {
        magnitude: x.hypot(y),
        phase_deg: y.atan2(x).to_degrees(),
    }
}
#[test]
fn recover_both_disks_and_compare_known_additions_to_a_fresh_solve() {
    let mut q = model();
    let fit = q.fit().unwrap();
    assert_eq!(fit.channels.len(), 20);
    assert_eq!(fit.extra_readings, 18);
    assert_eq!(fit.harmonic_solves, 28);
    assert!(fit.relative_error.unwrap() < 3e-9 && !fit.weak_separation);
    let mut fitted = fit.fitted_response.unwrap();
    for (u, (m, p)) in fitted.unbalance.iter().zip([(17., 179.), (26., -71.)]) {
        near(u.g_mm, m, 1e-6);
        near(u.phase_deg, p, 1e-6);
    }
    if let Balance::Modeled {
        response, change, ..
    } = &mut q
    {
        for (u, d) in fitted.unbalance.iter_mut().zip(change.as_ref().unwrap()) {
            let (s, c) = u.phase_deg.to_radians().sin_cos();
            let (t, v) = d.phase_deg.to_radians().sin_cos();
            let r = vec2(u.g_mm * c + d.magnitude * v, u.g_mm * s + d.magnitude * t);
            *u = Unbalance {
                g_mm: r.magnitude,
                phase_deg: r.phase_deg,
            };
        }
        response.unbalance[0].g_mm = 20000.;
    }
    let changed = fitted.analyze().unwrap();
    for row in &fit.channels {
        let a = row.after_change.unwrap();
        let b = changed
            .samples
            .iter()
            .find(|p| p.rpm == row.rpm)
            .unwrap()
            .readings[row.probe];
        near(a.peak_to_peak_um, b.peak_to_peak_um, 2e-6);
        near(a.phase_deg.unwrap(), b.phase_deg.unwrap(), 2e-4);
    }
    near(q.fit().unwrap().rms_error_um, fit.rms_error_um, 1e-15);
}
#[test]
fn reject_indistinguishable_planes_and_invalid_measurements() {
    for case in 0..8 {
        let mut q = model();
        if let Balance::Modeled {
            response,
            observations,
            change,
            ..
        } = &mut q
        {
            match case {
                0 => response.machine.disks[1].at_mm = response.machine.disks[0].at_mm,
                1 => observations[0].readings[0].as_mut().unwrap().phase_deg = None,
                2 => observations[0].readings.fill(None),
                3 => observations[0].rpm = 0.,
                4 => observations.swap(0, 1),
                5 => {
                    observations[0].readings[0]
                        .as_mut()
                        .unwrap()
                        .peak_to_peak_um = -1.
                }
                6 => change.as_mut().unwrap().clear(),
                _ => observations[0].readings[0].as_mut().unwrap().phase_deg = Some(f64::NAN),
            }
        }
        assert!(q.fit().is_err(), "case {case}")
    }
}
#[test]
fn retained_trial_matches_published_influence_coefficients() {
    let mut q = trials();
    let fit = q.fit().unwrap();
    let expected = [
        [(0.040, 58.), (0.029, 47.9)],
        [(0.034, 123.3), (0.051, 358.)],
        [(0.039, 31.8), (0.025, 115.4)],
        [(0.046, 311.5), (0.034, 57.)],
    ];
    for (row, y) in fit.channels.iter().zip(expected) {
        for (a, (m, p)) in row.influence_um_per_unit.iter().zip(y) {
            near(a.magnitude / 25.4, m, 0.00051);
            near(a.phase_deg.rem_euclid(360.), p, 0.051);
        }
    }
    assert_eq!(fit.outside_linear_range, None);
    assert_eq!(fit.harmonic_solves, 0);
    assert!(fit.calibration.unwrap().trial_rms_um < 1e-11);
    if let Balance::Measured { trials, .. } = &mut q {
        trials.swap(0, 1);
    }
    let b = q.fit().unwrap();
    for (a, b) in fit.planes.iter().zip(&b.planes) {
        near(a.equivalent.magnitude, b.equivalent.magnitude, 1e-10);
        near(a.equivalent.phase_deg, b.equivalent.phase_deg, 1e-10);
    }
}

fn empirical(delta: f64) -> Balance {
    // H = [[1,i], [1,i+delta]]. True equivalent [2+i, -1+3i].
    let readings = |r: f64, t: f64| {
        vec![
            point(-1. + r, t),
            point(-1. - delta + r + delta * t, 3. * delta + t),
        ]
    };
    Balance::Measured {
        rpm: 3000.,
        unit: Unit::GMm,
        reference: readings(0., 0.),
        trials: [(1., 0.), (0., 1.), (1., 2.)]
            .map(|(r, t)| Trial {
                additions: vec![vec2(r, 0.), vec2(t, 0.)],
                readings: readings(r, t),
            })
            .to_vec(),
        change: Some(vec![vec2(-2., -1.), vec2(1., -3.)]),
    }
}
#[test]
fn measurement_separation_gain_and_overdetermined_trials() {
    for delta in [2., 0.0001] {
        let f = empirical(delta).fit().unwrap();
        assert_eq!(f.weak_separation, delta < 0.01);
        assert_eq!(f.calibration.unwrap().extra_trials, 1);
        assert_eq!(f.extra_readings, 0);
        near(f.planes[0].equivalent.magnitude, 5f64.sqrt(), 1e-8);
        near(f.planes[1].equivalent.magnitude, 10f64.sqrt(), 1e-8);
        near(f.planes[1].gain_per_um, 2f64.sqrt() / delta, 1e-5);
        for c in &f.channels {
            near(c.after_change.unwrap().peak_to_peak_um, 0., 1e-10);
        }
    }
    assert!(empirical(0.).fit().is_err());
}
#[test]
fn phase_wrap_single_plane_and_true_zero() {
    let mut q = Balance::Measured {
        rpm: 1700.,
        unit: Unit::GMm,
        reference: vec![Phasor {
            peak_to_peak_um: 0.,
            phase_deg: None,
        }],
        trials: vec![Trial {
            additions: vec![vec2(0., 1.)],
            readings: vec![Phasor {
                peak_to_peak_um: 5.,
                phase_deg: Some(270.),
            }],
        }],
        change: Some(vec![vec2(0., -1.)]),
    };
    let f = q.fit().unwrap();
    assert!(f.relative_error.is_none());
    assert!(f.channels[0].observed.phase_deg.is_none());
    near(
        f.channels[0].after_change.unwrap().phase_deg.unwrap(),
        90.,
        1e-8,
    );
    if let Balance::Measured { trials, .. } = &mut q {
        trials[0].additions[0].magnitude = 0.;
    }
    assert!(q.fit().is_err())
}
#[test]
fn variable_projection_recovers_support_and_checks_bounds() {
    let mut q = model();
    if let Balance::Modeled {
        response,
        support_fit,
        ..
    } = &mut q
    {
        response.machine.bearings[1].stiffness_n_mm = 22000.;
        *support_fit = Some(SupportSearch {
            index: 1,
            lower_n_mm: 11000.,
            upper_n_mm: 44000.,
        });
    }
    let a = q.fit().unwrap();
    let s = a.support.unwrap();
    near(s.rate_n_mm, 20000., 0.1);
    assert!(!s.at_limit && s.initial_rms_um > a.rms_error_um * 1000.);
    assert_eq!(a.harmonic_solves, 574);
    assert_eq!(s.evaluations, 40);
    if let Balance::Modeled {
        support_fit: Some(s),
        ..
    } = &mut q
    {
        s.lower_n_mm = 21000.;
    }
    assert!(q.fit().unwrap().support.unwrap().at_limit);
    if let Balance::Modeled {
        support_fit: Some(s),
        ..
    } = &mut q
    {
        s.index = 2;
    }
    assert!(q.fit().is_err());
}
#[test]
fn support_fit_rejects_minimal_or_silent_data() {
    let mut q = model();
    if let Balance::Modeled {
        support_fit,
        observations,
        ..
    } = &mut q
    {
        *support_fit = Some(SupportSearch {
            index: 0,
            lower_n_mm: 10000.,
            upper_n_mm: 40000.,
        });
        observations.truncate(1);
        observations[0].readings[0] = None;
    }
    assert!(q.fit().is_err());
    if let Balance::Modeled { observations, .. } = &mut q {
        observations[0].readings.fill(Some(point(0., 0.)));
    }
    assert!(q.fit().is_err());
}
#[test]
fn malformed_or_dependent_trials_are_refused() {
    for i in 0..5 {
        let mut q = trials();
        if let Balance::Measured {
            trials, reference, ..
        } = &mut q
        {
            match i {
                0 => trials[1].additions = trials[0].additions.clone(),
                1 => trials[1].readings.clear(),
                2 => trials.truncate(1),
                3 => reference.clear(),
                _ => trials[0].additions[0].phase_deg = 361.,
            }
        }
        assert!(q.fit().is_err());
    }
}
