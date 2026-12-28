use axiom_motion::breakaway::{Breakaway, Elastic, Loading, Ranges, Support};
use std::f64::consts::PI;
fn example() -> Breakaway {
    serde_json::from_str(include_str!("../../../examples/breakaway.json")).unwrap()
}
fn close(x: f64, y: f64) {
    assert!((x - y).abs() < 1e-10 * (1. + y.abs()), "{x} versus {y}");
}
#[test]
fn uniform_lame_at_zero_poisson_or_zero_friction() {
    let mut x = example();
    x.hub.poisson = 0.;
    x.shaft.poisson = 0.;
    let p = x.predict().unwrap();
    let expected = 0.016 * 207000. / (2. * 17.) * (1. - (17f64 / 35.).powi(2));
    close(p.uniform_mpa, expected);
    close(p.force_n, expected * 0.25 * PI * 17. * 13.);
    for s in p.profile {
        close(s.pressure_mpa, expected)
    }
    x.friction = 0.;
    let zero = x.predict().unwrap();
    assert!(zero.flags.contains(&"NO_FRICTION"));
    close(zero.force_n, 0.);
    let clear = Breakaway {
        effective_um: 0.,
        ..example()
    }
    .predict()
    .unwrap();
    assert!(clear.flags.contains(&"NO_INTERFERENCE"));
    close(clear.force_n, 0.);
}

#[test]
fn all_boundary_conditions_satisfy_equilibrium_and_compatibility() {
    let mut x = example();
    x.hub = Elastic {
        modulus_mpa: 71000.,
        poisson: 0.33,
        yield_mpa: Some(80.),
    };
    for support in [Support::OppositeEnd, Support::SameEnd] {
        for loading in [Loading::Push, Loading::Pull] {
            x.support = support;
            x.loading = loading;
            let elastic = x.predict().unwrap();
            assert!(elastic.hub_vm_mpa > 70. && elastic.hub_vm_mpa < 80.);
            assert!(!elastic.flags.contains(&"HUB_YIELD_RISK"));
            let p = Breakaway {
                hub: Elastic {
                    yield_mpa: Some(70.),
                    ..x.hub
                },
                ..x
            }
            .predict()
            .unwrap();
            assert!(
                p.flags.contains(&"SHAFT_YIELD_UNKNOWN") && p.flags.contains(&"HUB_YIELD_RISK")
            );
            let d = x.diameter_mm;
            let a = PI * d * d / 4.;
            let b = PI * x.outer_mm.powi(2) / 4. - a;
            let end = p.profile.last().unwrap();
            close(end.shaft_n.abs(), p.force_n);
            close(p.profile[0].shaft_n, 0.);
            close(end.from_free_end_mm, x.length_mm);
            for slice in &p.profile {
                close(
                    slice.hub_n + slice.shaft_n,
                    if matches!(support, Support::OppositeEnd) {
                        end.shaft_n
                    } else {
                        0.
                    },
                );
                let pressure = slice.pressure_mpa;
                let us = (-(1. - x.shaft.poisson) * pressure - x.shaft.poisson * slice.shaft_n / a)
                    / x.shaft.modulus_mpa;
                let uh = ((1. + 2. * a / b + x.hub.poisson) * pressure
                    - x.hub.poisson * slice.hub_n / b)
                    / x.hub.modulus_mpa;
                close((uh - us) * d * 1000., x.effective_um);
                close(slice.shear_mpa, x.friction * pressure);
            }
            let slices = &p.profile;
            let integral: f64 = slices
                .windows(2)
                .map(|w| {
                    let (p, q) = (w[0].pressure_mpa, w[1].pressure_mpa);
                    (q - p) / (q / p).ln() * (w[1].from_free_end_mm - w[0].from_free_end_mm)
                })
                .sum();
            close(integral * PI * d * x.friction, p.force_n);
        }
    }
}

#[test]
fn pressure_gradients_reverse_and_the_support_matters() {
    let mut x = example();
    x.loading = Loading::Pull;
    let pull = x.predict().unwrap();
    x.support = Support::SameEnd;
    let same = x.predict().unwrap();
    assert!(same.force_n < pull.force_n && pull.force_n < pull.uniform_n);
    close(same.profile[0].pressure_mpa, same.uniform_mpa);
    assert!(same.profile[8].pressure_mpa < same.uniform_mpa);
    x.loading = Loading::Push;
    let push = x.predict().unwrap();
    assert!(
        push.force_n > example().predict().unwrap().force_n
            && push.profile[8].pressure_mpa > push.uniform_mpa
    );
    x.shaft.poisson = 1e-18;
    x.hub.poisson = 1e-18;
    close(x.predict().unwrap().force_n, push.uniform_n);
}
#[test]
fn range_contains_interior_points_for_all_four_load_cases() {
    let mut x = example();
    x.ranges = Some(Ranges {
        effective_um: [8., 24.],
        friction: [0.17, 0.39],
    });
    for loading in [Loading::Push, Loading::Pull] {
        for support in [Support::OppositeEnd, Support::SameEnd] {
            x.support = support;
            x.loading = loading;
            let [lo, hi] = x.predict().unwrap().force_range_n.unwrap();
            assert!(hi > lo && lo > 0.);
            for i in 0..=26 {
                for j in 0..=31 {
                    let u = Breakaway {
                        effective_um: 8. + 16. * i as f64 / 26.,
                        friction: 0.17 + 0.22 * j as f64 / 31.,
                        ranges: None,
                        ..x
                    };
                    let f = u.predict().unwrap().force_n;
                    assert!(lo <= f + 1e-9 && hi >= f - 1e-9);
                }
            }
        }
    }
}
#[test]
fn invalid_material_bounds_or_coupling_are_refused() {
    for x in [
        Breakaway {
            shaft: Elastic {
                modulus_mpa: 0.,
                ..example().shaft
            },
            ..example()
        },
        Breakaway {
            length_mm: 1e4,
            ..example()
        },
        Breakaway {
            outer_mm: 17.,
            ..example()
        },
        Breakaway {
            effective_um: -1.,
            ..example()
        },
        Breakaway {
            friction: f64::NAN,
            ..example()
        },
        Breakaway {
            ranges: Some(Ranges {
                effective_um: [20., 22.],
                friction: [0.1, 0.4],
            }),
            ..example()
        },
        Breakaway {
            ranges: Some(Ranges {
                effective_um: [15., 20.],
                friction: [0.25, 2.1],
            }),
            ..example()
        },
    ] {
        assert!(x.predict().is_err())
    }
    let request =
        include_str!("../../../examples/breakaway.json").replace("effective_um", "measured_force");
    assert!(serde_json::from_str::<Breakaway>(&request).is_err());
}
