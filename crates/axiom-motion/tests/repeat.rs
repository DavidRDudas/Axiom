use axiom_motion::spindle::{
    modal::{ModalTest, Standard},
    response::balance::{Phasor, Vector, repeat::*},
};
fn example() -> RepeatTest {
    serde_json::from_str(include_str!("../../../examples/repeats.json")).unwrap()
}
fn near(a: f64, b: f64, t: f64) {
    assert!((a - b).abs() < t, "{a} vs {b}");
}
fn exact() -> Limits {
    Limits {
        reading_um: 0.,
        phase_deg: 0.,
        amount: 0.,
        angle_deg: 0.,
    }
}
#[test]
fn synchronized_averages_and_cancellation() {
    let q = example();
    let p = q.estimate().unwrap();
    assert!(p.all_settings_repeated);
    near(p.settings[0].means[0].peak_to_peak_um, 10., 1e-9);
    near(p.settings[0].max_scatter_um[0], 0.01, 1e-9);
    near(p.forecasts[0].peak_to_peak_um, 0.15, 1e-7);
    assert_eq!(p.unresolved_phases, 1);
    assert_eq!(p.forecasts[0].phase_deg, None);
    assert_eq!(p.forecasts[0].half_width_deg, None);
    assert_eq!(p.forecasts[0].amplitude_range_um.unwrap()[0], 0.);
    near(p.forecasts[1].peak_to_peak_um, 5.85, 1e-7);
    assert!(p.forecasts[1].half_width_deg.unwrap() < 10.);
    let mut reordered = q;
    reordered.reference.reverse();
    for t in &mut reordered.trials {
        t.records.reverse();
    }
    for (a, b) in p
        .forecasts
        .iter()
        .zip(reordered.estimate().unwrap().forecasts)
    {
        near(a.peak_to_peak_um, b.peak_to_peak_um, 1e-12);
        near(a.radius_um.unwrap(), b.radius_um.unwrap(), 1e-12);
    }
}
#[test]
fn wrapped_angles_share_a_datum() {
    let mut q = example();
    q.limits = exact();
    q.reference.truncate(2);
    for (r, phase) in q.reference.iter_mut().zip([179., -179.]) {
        r.datum_deg = 0.;
        r.readings[0] = Phasor {
            peak_to_peak_um: 10.,
            phase_deg: Some(phase),
        };
    }
    let p = q.estimate().unwrap();
    let z = p.settings[0].means[0];
    near(z.peak_to_peak_um, 10. * 1_f64.to_radians().cos(), 1e-10);
    near(z.phase_deg.unwrap().abs(), 180., 1e-9);
}
#[test]
fn exactly_one_trial_and_duplicated_reference_correlation() {
    let mut q = example();
    q.reference.truncate(1);
    q.trials[0].records.truncate(1);
    q.limits = exact();
    q.limits.reading_um = 0.1;
    q.change = q.trials[0].additions.clone();
    let p = q.estimate().unwrap();
    assert!(!p.all_settings_repeated);
    for (i, f) in p.forecasts.iter().enumerate() {
        near(
            f.peak_to_peak_um,
            q.trials[0].records[0].readings[i].peak_to_peak_um,
            1e-10,
        );
        near(f.radius_um.unwrap(), 0.1, 1e-10);
    }
}
#[test]
fn rank_loss_declines_bounds_instead_of_reporting_zero_uncertainty() {
    let mut q = example();
    q.limits.amount = 3.;
    let p = q.estimate().unwrap();
    assert!(p.rank_perturbation > 1.);
    assert!(
        p.forecasts
            .iter()
            .all(|v| v.amplitude_range_um.is_none() && v.phase_deg.is_none())
    );
}
#[test]
fn reject_bad_studies() {
    for case in 0..9 {
        let mut q = example();
        match case {
            0 => q.reference[0].datum_deg = f64::NAN,
            1 => {
                q.reference[0].readings.pop();
            }
            2 => q.trials[0].records.clear(),
            3 => q.limits.reading_um = -0.01,
            4 => q.change.clear(),
            5 => q.trials[0].additions[0].magnitude = 0.,
            6 => q.reference[0].readings[0].phase_deg = None,
            7 => q.limits.angle_deg = 180.1,
            _ => q.reference.resize(33, q.reference[0].clone()),
        }
        assert!(q.estimate().is_err());
    }
}

fn modal(k: f64) -> ModalTest {
    let hz = |v: f64| [1., 2., 4.].map(|s| s / (0.001 + 10. / v).sqrt()).to_vec();
    ModalTest {
        calibration: [2000., 4000., 8000., 16000.]
            .map(|rate_n_mm| Standard {
                rate_n_mm,
                modes_hz: hz(rate_n_mm),
            })
            .to_vec(),
        observed_hz: hz(k),
        frequency_error_hz: 0.01,
    }
}
#[test]
fn exact_modal_law_contained_and_extrapolation_flagged() {
    for rate in [1000., 5500., 25000.] {
        let q = modal(rate);
        let p = q.estimate().unwrap();
        near(p.rate_n_mm, rate, 1e-7);
        assert_eq!(p.extrapolated, rate != 5500.);
        assert!(p.scenario_lower_n_mm < rate && p.scenario_upper_n_mm.unwrap() > rate);
        for corner in 0..8 {
            let mut r = q.clone();
            for (j, f) in r.observed_hz.iter_mut().enumerate() {
                *f += if (corner >> j) & 1 == 1 { 0.01 } else { -0.01 };
            }
            let rate = r.estimate().unwrap().rate_n_mm;
            assert!(
                p.scenario_lower_n_mm <= rate + 1e-8
                    && rate <= p.scenario_upper_n_mm.unwrap() + 1e-8
            );
        }
    }
}
#[test]
fn deleted_residual_matches_explicit_refit() {
    let q: ModalTest =
        serde_json::from_str(include_str!("../../../examples/stiffness.json")).unwrap();
    let result = q.estimate().unwrap();
    assert!(result.deleted_lower_n_mm <= result.scenario_lower_n_mm);
    assert!(result.deleted_upper_n_mm.unwrap() >= result.scenario_upper_n_mm.unwrap());
    for (j, m) in result.modes.iter().enumerate() {
        let mut largest = 0_f64;
        for i in 0..q.calibration.len() {
            let mut t = q.clone();
            let row = t.calibration.remove(i);
            let r = t.estimate().unwrap();
            let model = &r.modes[j];
            let residual =
                row.modes_hz[j].powi(-2) - model.fixed_s2 - model.slope_s2_n_mm / row.rate_n_mm;
            largest = largest.max(residual.abs());
        }
        near(m.max_deleted_residual_s2, largest, 1e-15);
    }
}
#[test]
fn modal_median_preserves_unphysical_individual_mode() {
    let mut q = modal(6500.);
    q.observed_hz[2] = 500.;
    let result = q.estimate().unwrap();
    assert!(result.discordant_modes && result.modes[2].rate_n_mm.is_none());
    near(result.rate_n_mm, 6500., 1e-8);
    q.observed_hz = vec![75., 150., 300.];
    assert!(q.estimate().is_err());
}
#[test]
fn no_modal_inversion_on_inconsistent_calibration() {
    for case in 0..6 {
        let mut q = modal(7000.);
        match case {
            0 => q.calibration.swap(1, 2),
            1 => q.observed_hz.swap(1, 2),
            2 => q.frequency_error_hz = -1.,
            3 => q.calibration.truncate(2),
            4 => q.calibration[0].modes_hz.clear(),
            _ => {
                for s in &mut q.calibration {
                    s.modes_hz[0] = 1.;
                }
            }
        }
        assert!(q.estimate().is_err());
    }
}
#[test]
fn overdetermined_radius_contains_perturbed_trials() {
    let mut q = example();
    let mut third = q.trials[0].clone();
    third.additions[0] = Vector {
        magnitude: 3.,
        phase_deg: -15.,
    };
    third.records[0].readings[1].peak_to_peak_um += 0.03;
    q.trials.push(third);
    let bounds = q.estimate().unwrap();
    for seed in 0..64 {
        let sign = |i: u32| if seed & (1 << i) != 0 { 1. } else { -1. };
        let mut variation = q.clone();
        let l = q.limits;
        variation.reference.truncate(1);
        for v in &mut variation.reference[0].readings {
            v.peak_to_peak_um += sign(0) * l.reading_um;
            v.phase_deg = Some(v.phase_deg.unwrap() + l.phase_deg * sign(1));
        }
        for (i, t) in variation.trials.iter_mut().enumerate() {
            t.records = vec![t.records[seed as usize % 3].clone()];
            t.additions[0].phase_deg += sign(2 + i as u32) * l.angle_deg;
            t.additions[0].magnitude += sign(3 + i as u32) * l.amount;
            for v in &mut t.records[0].readings {
                v.peak_to_peak_um += sign(2) * l.reading_um;
                v.phase_deg = Some(v.phase_deg.unwrap() + l.phase_deg * sign(3));
            }
        }
        variation.change[0].magnitude += sign(5) * l.amount;
        variation.change[0].phase_deg += sign(4) * l.angle_deg;
        variation.limits = exact();
        let fit = variation.estimate().unwrap();
        for (a, b) in bounds.forecasts.iter().zip(fit.forecasts) {
            let [lo, hi] = a.amplitude_range_um.unwrap();
            assert!((lo..=hi).contains(&b.peak_to_peak_um));
            if let Some(phase) = a.phase_deg {
                let d = (phase - b.phase_deg.unwrap() + 180.).rem_euclid(360.) - 180.;
                assert!(d.abs() <= a.half_width_deg.unwrap());
            }
        }
    }
}
