use axiom_motion::spindle::response::film::{Estimate, FilmTest, State};
use axiom_motion::spindle::response::operating::Journal;

fn single() -> FilmTest {
    serde_json::from_str(include_str!("../../../examples/film.json")).unwrap()
}
fn rotor() -> FilmTest {
    serde_json::from_str(include_str!("../../../examples/film-rotor.json")).unwrap()
}
fn run(q: &FilmTest) -> State {
    let Estimate::Journal { state } = q.analyze().unwrap() else {
        panic!()
    };
    *state
}

#[test]
fn coupled_heat_pressure_and_grid() {
    let mut q = single();
    let mut last = None;
    for n in [32, 64] {
        if let FilmTest::Journal { cells, .. } = &mut q {
            *cells = n
        }
        let s = run(&q);
        let rise = s.bulk_c.unwrap() - 40.;
        assert!((s.shear_w + s.pressure_loss_w - (1.5 + 0.12 * 1700. / 60.) * rise).abs() < 5e-5);
        assert!(s.pressure_loss_w > 0. && s.pressure_defect < 1e-10 && s.peak_pressure_kpa > 150.);
        assert!(s.force_residual_n.iter().all(|v| v.abs() <= 2e-5));
        assert!((s.viscosity_mpa_s - 32. * (-0.032 * rise).exp()).abs() < 1e-10);
        assert!((s.clearance_um - 25. + 0.04 * rise).abs() < 1e-10);
        let d = s.equilibrium.damping_ns_m;
        assert!((d[0][1] - d[1][0]).abs() < 1e-7 * d[0][0]);
        assert!(d[0][0] > 0. && d[0][0] * d[1][1] > d[0][1].powi(2));
        if let Some(a) = last {
            let diff: f64 = s.equilibrium.min_film_um - a;
            assert!(diff.abs() < 0.12);
        }
        last = Some(s.equilibrium.min_film_um);
    }
}

#[test]
fn separate_groove_pressure_and_cooling() {
    let mut q = single();
    if let FilmTest::Journal { cells, .. } = &mut q {
        *cells = 32
    }
    let base = run(&q);
    if let FilmTest::Journal { bearing, .. } = &mut q {
        bearing.thermal.as_mut().unwrap().flow_l_min *= 5.
    }
    let cooler = run(&q);
    assert!(cooler.bulk_c.unwrap() < base.bulk_c.unwrap());
    if let FilmTest::Journal { bearing, .. } = &mut q {
        bearing.thermal = None
    }
    let cold = run(&q);
    assert!(cold.heat_residual_w.is_none() && cold.viscosity_mpa_s == 32.);
    if let FilmTest::Journal { bearing, .. } = &mut q {
        bearing.feed.as_mut().unwrap().pressure_kpa = 0.
    }
    let vent = run(&q);
    assert!((cold.equilibrium.offset_um[0] - vent.equilibrium.offset_um[0]).abs() > 0.01);
    if let FilmTest::Journal { bearing, .. } = &mut q {
        bearing.feed = None
    }
    let plain = run(&q);
    // The supply groove at 180 degrees is in the cavitated region.
    assert!((plain.equilibrium.min_film_um - vent.equilibrium.min_film_um).abs() < 1e-6);
    if let FilmTest::Journal { bearing, .. } = &mut q {
        bearing.feed = Some(axiom_motion::spindle::response::film::Feed {
            angle_deg: 0.,
            pressure_kpa: 0.,
        });
    }
    let loaded_vent = run(&q);
    assert!((plain.equilibrium.min_film_um - loaded_vent.equilibrium.min_film_um).abs() > 0.01);
}

#[test]
fn short_limit_and_finite_length_departure() {
    for (length, load) in [(1.25, 1.), (12.5, 1000.)] {
        let mut q = single();
        if let FilmTest::Journal {
            bearing, load_n, ..
        } = &mut q
        {
            bearing.thermal = None;
            bearing.feed = None;
            bearing.length_mm = length;
            *load_n = load;
        }
        let reference = Journal {
            length_mm: length,
            radial_clearance_um: 25.,
            viscosity_mpa_s: 32.,
        }
        .resolve(25., 4500., load)
        .unwrap();
        let diff = (run(&q).equilibrium.eccentricity_ratio - reference.eccentricity_ratio).abs();
        if length < 2. {
            assert!(diff < 0.01)
        } else {
            assert!(diff > 0.02)
        }
    }
}

#[test]
fn rotor_closure_replay_and_residual() {
    let mut q = rotor();
    if let FilmTest::Rotor { response, .. } = &mut q {
        response.sweep.samples = 3
    }
    let Estimate::Rotor {
        samples,
        node_updates,
        outside_linear_range,
    } = q.analyze().unwrap()
    else {
        panic!()
    };
    assert!(!outside_linear_range);
    let mut updates = 0;
    for s in &samples {
        assert!(
            s.frame.relative_residual < 1e-7
                && s.frame.readings.iter().all(|p| p.phase_deg.is_some())
        );
        for b in &s.bearings {
            updates += b.node_updates;
            assert!((b.equilibrium.rpm - s.frame.rpm).abs() < 1e-10);
        }
    }
    assert_eq!(node_updates, updates);
    let b = &samples[2].bearings[0];
    let mut sleeved = q.clone();
    if let FilmTest::Rotor {
        journal_diameters_mm,
        ..
    } = &mut sleeved
    {
        *journal_diameters_mm = Some([30., 25.])
    }
    let Estimate::Rotor { samples: other, .. } = sleeved.analyze().unwrap() else {
        panic!()
    };
    assert_ne!(
        other[2].bearings[0].equilibrium.min_film_um,
        b.equilibrium.min_film_um
    );
    assert_eq!(
        other[2].bearings[1].equilibrium.min_film_um,
        samples[2].bearings[1].equilibrium.min_film_um
    );
    let mut independent = single();
    if let FilmTest::Journal { cells, load_n, .. } = &mut independent {
        *cells = 32;
        *load_n = b.equilibrium.load_n
    }
    assert_eq!(
        serde_json::to_value(run(&independent)).unwrap(),
        serde_json::to_value(b).unwrap()
    );
}

#[test]
fn rejects_unsolved_or_unsupported_conditions() {
    for i in 0..7 {
        let mut q = single();
        if let FilmTest::Journal {
            bearing,
            cells,
            load_n,
            ..
        } = &mut q
        {
            let t = bearing.thermal.as_mut().unwrap();
            *cells = 32;
            match i {
                0 => *cells = 63,
                1 => bearing.feed.as_mut().unwrap().pressure_kpa = -1.,
                2 => {
                    t.flow_l_min = 0.;
                    t.housing_w_k = 0.
                }
                3 => t.clearance_change_um_k = -5.,
                4 => *load_n = 1e8,
                5 => bearing.length_mm = 63.,
                _ => t.viscosity_decay_per_k = f64::NAN,
            }
        }
        assert!(q.analyze().is_err(), "{i}");
    }
    let mut q = rotor();
    if let FilmTest::Rotor { response, .. } = &mut q {
        response.sweep.samples = 42
    }
    assert!(q.analyze().is_err());
    let mut q = serde_json::to_value(single()).unwrap();
    q["bearing"]["measured_phase"] = 0.into();
    assert!(serde_json::from_value::<FilmTest>(q).is_err());
}
