use axiom_motion::spindle::response::{Axis, Location, Probe, operating::*};
use std::f64::consts::PI;

fn rotor() -> Operating {
    serde_json::from_str(include_str!("../../../examples/operating-rotor.json")).unwrap()
}
fn journal() -> Operating {
    serde_json::from_str(include_str!("../../../examples/operating.json")).unwrap()
}

#[test]
fn similarity_and_monotonicity() {
    let Estimate::Journal { points: p } = journal().analyze().unwrap() else {
        panic!()
    };
    assert!(p[0].min_film_um < p[1].min_film_um && p[1].min_film_um < p[2].min_film_um);
    assert!(p[4].eccentricity_ratio > p[1].eccentricity_ratio);
    for i in [3, 5] {
        assert!((p[0].eccentricity_ratio - p[i].eccentricity_ratio).abs() < 1e-12);
    }
    assert!((p[3].stiffness_n_m[0][0] / p[0].stiffness_n_m[0][0] - 2.).abs() < 1e-12);
    assert!((p[3].damping_ns_m[1][1] / p[0].damping_ns_m[1][1] - 1.).abs() < 1e-12);
    assert!(p.iter().all(|x| x.load_residual_n.abs() < 1e-9));
}

#[test]
fn direct_half_film_pressure_and_velocity_derivatives() {
    let oil = Journal {
        length_mm: 10.,
        radial_clearance_um: 25.,
        viscosity_mpa_s: 16.,
    };
    let rpm = 3000.;
    let omega = rpm * PI / 30.;
    // Numerical integration in the stationary frame. Both the gap and the
    // boundary of the positive-pressure sector change in each perturbation.
    let force = |x: [f64; 2], v: [f64; 2]| {
        let mut f = [0.; 2];
        let step = 2. * PI / 65536.;
        for i in 0..65536 {
            let (s, c) = ((i as f64 + 0.5) * step).sin_cos();
            let h = 25e-6 - x[0] * c - x[1] * s;
            let squeeze = 2. * (v[0] * c + v[1] * s);
            let wedge = omega * (x[1] * c - x[0] * s);
            let df = 0.0125 * 0.016 * 0.01_f64.powi(3) * step * 0.5 * (squeeze + wedge).max(0.)
                / h.powi(3);
            f[0] += c * df;
            f[1] += s * df;
        }
        f
    };
    for load in [10., 200., 850.] {
        let p = oil.resolve(25., rpm, load).unwrap();
        let x = p.offset_um.map(|t| t * 1e-6);
        let f = force(x, [0.; 2]);
        assert!((f[0] - load).hypot(f[1]) < 1e-7 * load);
        for j in 0..2 {
            for (is_velocity, m, h) in [
                (false, p.stiffness_n_m, 1e-10),
                (true, p.damping_ns_m, 1e-8),
            ] {
                let sample = |delta: f64| {
                    let mut y = x;
                    let mut v = [0.; 2];
                    if is_velocity {
                        v[j] += delta
                    } else {
                        y[j] += delta
                    }
                    force(y, v)
                };
                let (a, b) = (sample(h), sample(-h));
                for i in 0..2 {
                    let diff = (a[i] - b[i]) / (2. * h) - m[i][j];
                    assert!(
                        diff.abs() < 0.001 * m[i][i].hypot(m[i][j]),
                        "{diff} in {m:?}"
                    );
                }
            }
        }
    }
}

#[test]
fn housing_balances_actual_two_axis_phasors() {
    let mut q = rotor();
    if let Operating::Rotor { response: r, .. } = &mut q {
        r.probes.clear();
        for location in [
            Location::Shaft { at_mm: 370. },
            Location::Housing { index: 1 },
        ] {
            for axis in [Axis::Radial, Axis::Transverse] {
                r.probes.push(Probe { location, axis });
            }
        }
    }
    let Estimate::Rotor { cases, .. } = q.analyze().unwrap() else {
        panic!()
    };
    for sample in cases.iter().flatten() {
        let frame = &sample.frame;
        let p = sample.bearings[1];
        let z = frame
            .readings
            .iter()
            .map(|r| {
                let a = r.phase_deg.unwrap().to_radians();
                [a.cos() * r.peak_to_peak_um, a.sin() * r.peak_to_peak_um]
            })
            .collect::<Vec<_>>();
        let w = frame.rpm * PI / 30.;
        for i in 0..2 {
            let mut f = [0.; 2];
            for j in 0..2 {
                let k = p.stiffness_n_m[i][j];
                let b = w * p.damping_ns_m[i][j];
                let x = z[j][0] - z[j + 2][0];
                let y = z[j][1] - z[j + 2][1];
                f[0] += k * x - b * y;
                f[1] += k * y + b * x;
            }
            let [x, y] = z[i + 2];
            let k = 2e7 - w * w * 0.5;
            assert!(
                (f[0] - k * x + w * 60. * y).hypot(f[1] - k * y - w * 60. * x)
                    < 1e-7 * f[0].hypot(f[1])
            );
        }
    }
}

#[test]
fn gravity_reactions_and_fresh_replay() {
    let mut q = rotor();
    let Estimate::Rotor { cases: c, .. } = q.analyze().unwrap() else {
        panic!()
    };
    let weight = (3. + 0.4 * PI * 0.0125_f64.powi(2) * 7850.) * 9.80665;
    for (i, s) in c.iter().enumerate() {
        let [l, r] = s[0].bearings;
        let extra = if i == 1 { 700. } else { 350. };
        assert!((l.load_n + r.load_n - weight - extra).abs() < 1e-10);
        assert!(
            (r.load_n * 340. - (weight - 3. * 9.80665) * 170. - (extra + 3. * 9.80665) * 154.)
                .abs()
                < 1e-8
        );
        assert!(s.iter().all(|a| a.frame.relative_residual < 1e-7
            && a.frame.contact_motion_um.iter().all(Option::is_some)));
        if i > 0 {
            assert!(
                (s[3].frame.readings[0].peak_to_peak_um
                    - c[0][3].frame.readings[0].peak_to_peak_um)
                    .abs()
                    > 1e-8
            )
        }
    }
    if let Operating::Rotor { cases, .. } = &mut q {
        cases.rotate_left(2);
        cases.truncate(1)
    }
    let Estimate::Rotor { cases: r, .. } = q.analyze().unwrap() else {
        panic!()
    };
    assert_eq!(
        serde_json::to_string(&c[2]).unwrap(),
        serde_json::to_string(&r[0]).unwrap()
    );
}

#[test]
fn refuses_unresolved_states_and_flags_large_orbit() {
    let Operating::Journal {
        diameter_mm,
        points,
    } = journal()
    else {
        panic!()
    };
    let j = points[0].journal;
    for (speed, load) in [(0., 1.), (10., -1.), (1., 1e8), (f64::NAN, 1.)] {
        assert!(j.resolve(diameter_mm, speed, load).is_err());
    }
    assert!(j.resolve(15., 3000., 10.).is_err());
    assert!(
        Operating::Journal {
            diameter_mm,
            points: vec![points[0]; 129]
        }
        .analyze()
        .is_err()
    );
    for i in 0..7 {
        let mut q = rotor();
        if let Operating::Rotor { response: r, cases } = &mut q {
            match i {
                0 => r.machine.drive_n_mm = Some(1.),
                1 => r.machine.bearings[1].tilt_nm_rad = 1.,
                2 => r.sweep.samples = 300,
                3 => r.sweep.from_rpm = 0.,
                4 => cases[3].journals[1].viscosity_mpa_s = 0.,
                5 => r.machine.disks[0].at_mm = 400.,
                _ => r.unbalance[0].g_mm = 1000.,
            }
        }
        if i == 6 {
            assert!(matches!(
                q.analyze(),
                Ok(Estimate::Rotor {
                    outside_linear_range: true,
                    ..
                })
            ));
        } else {
            assert!(q.analyze().is_err())
        }
    }
    let mut bad = serde_json::to_value(rotor()).unwrap();
    bad["cases"][0]["measured"] = 1.into();
    assert!(serde_json::from_value::<Operating>(bad).is_err());
}
