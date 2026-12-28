use axiom_motion::{
    mechanics::elastic_withdrawal_n,
    retention::{AxialLaw, Retention},
};

fn sample() -> Retention {
    let doc: serde_json::Value =
        serde_json::from_str(include_str!("../../../examples/retention.json")).unwrap();
    serde_json::from_value(doc["fit"].clone()).unwrap()
}

#[test]
fn matches_elastic_reference_and_zero_twist() {
    let fit = Retention {
        tolerance_um: 0.,
        shaft_rz_um: 0.,
        hub_rz_um: 0.,
        torque_nm: 0.,
        ..sample()
    };
    let e = fit.estimate().unwrap();
    for (f, mu) in e.current.axial_limit_n.into_iter().zip(fit.friction) {
        let reference = elastic_withdrawal_n(-0.015, 30., 60., 12., 206000., mu).unwrap();
        assert!((f - reference).abs() < 1e-9);
    }
    assert_eq!(e.shaft_twist_deg, 0.);
    assert_eq!(e.reversal_span_deg, fit.play_deg);
    assert!(e.proposed.is_none());
}

#[test]
fn exact_first_grid_point_and_combined_load() {
    let fit = sample();
    let e = fit.estimate().unwrap();
    assert_eq!(e.current.flags, ["SLIP"]);
    assert!(e.length_trials <= 17);
    assert!((e.smoothing_um - 2.4).abs() < 1e-12);
    let p = e.proposed.unwrap();
    assert!(p.flags.is_empty());
    assert!(e.current.required_n > fit.factor * fit.axial_n);
    assert!(e.current.required_n > fit.factor * 2000. * fit.torque_nm / fit.diameter_mm);
    let shorter = Retention {
        max_length_mm: p.length_mm - 0.0001,
        ..fit
    };
    assert!(shorter.estimate().unwrap().proposed.is_none());
    for i in 0..=100 {
        let t = i as f64 / 100.;
        let u = 26. + 8. * t;
        for mu in fit.friction {
            for loss in [0., 2.4] {
                let f =
                    elastic_withdrawal_n(-0.0005 * (u - loss), 30., 60., p.length_mm, 206000., mu)
                        .unwrap();
                assert!(
                    p.required_n <= f
                        && p.axial_limit_n[0] <= f + 1e-9
                        && f <= p.axial_limit_n[1] + 1e-9
                );
            }
        }
    }
    let reversed = Retention {
        length_mm: p.length_mm,
        axial_n: -fit.axial_n,
        torque_nm: -fit.torque_nm,
        ..fit
    }
    .estimate()
    .unwrap();
    assert!(reversed.current.flags.is_empty());
    assert_eq!(reversed.current.grip_margin_n, p.grip_margin_n);
    assert_eq!(reversed.shaft_twist_deg, -e.shaft_twist_deg);
    assert_eq!(
        reversed.reversal_span_deg,
        fit.play_deg + 2. * e.shaft_twist_deg
    );
}

#[test]
fn no_length_rescues_loss_of_contact_or_yield() {
    for (fit, flag) in [
        (
            Retention {
                shaft_rz_um: 70.,
                ..sample()
            },
            "POSSIBLE_CLEARANCE",
        ),
        (
            Retention {
                friction: [0., 0.3],
                ..sample()
            },
            "ZERO_MIN_FRICTION",
        ),
        (
            Retention {
                yield_mpa: 100.,
                ..sample()
            },
            "YIELD_RISK",
        ),
    ] {
        let e = fit.estimate().unwrap();
        assert!(e.current.flags.contains(&flag));
        assert!(e.proposed.is_none());
    }
}

#[test]
fn refuses_bad_requests_and_degenerate_calibration() {
    for fit in [
        Retention {
            tolerance_um: -1.,
            ..sample()
        },
        Retention {
            poisson: f64::NAN,
            ..sample()
        },
        Retention {
            friction: [0.2, 0.1],
            ..sample()
        },
        Retention {
            max_length_mm: 11.,
            ..sample()
        },
        Retention {
            axial_n: f64::INFINITY,
            ..sample()
        },
        Retention {
            outer_mm: 30.,
            ..sample()
        },
        Retention {
            factor: 0.9,
            ..sample()
        },
        Retention {
            torque_nm: f64::NAN,
            ..sample()
        },
    ] {
        assert!(fit.estimate().is_err());
    }
    for pair in [
        [[3., 9.], [3., 20.]],
        [[3., 9.], [4., 5.]],
        [[3., 1.], [4., 100.]],
        [[3., 1.], [4., f64::INFINITY]],
    ] {
        assert!(AxialLaw::calibrate(pair).is_err());
    }
}

#[test]
fn power_law_keeps_endpoints_and_labels_extrapolation() {
    let law = AxialLaw::calibrate([[1., 10.], [4., 20.]]).unwrap();
    for (x, y, outside) in [
        (0.25, 5., true),
        (1., 10., false),
        (2.25, 15., false),
        (4., 20., false),
        (9., 30., true),
    ] {
        let (f, extra) = law.predict(x).unwrap();
        assert!((f - y).abs() < 1e-10);
        assert_eq!(extra, outside);
    }
    assert!(law.predict(0.).is_err());
}
