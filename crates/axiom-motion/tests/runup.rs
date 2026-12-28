use axiom_motion::spindle::response::runup::{Runup, Weight};

fn demo() -> Runup {
    serde_json::from_str(include_str!("../../../examples/runup.json")).unwrap()
}
fn quiet() -> Runup {
    let mut q = demo();
    q.weights.clear();
    q.residual.g_mm = 0.;
    q.bow.peak_um = 0.;
    q.runout = Default::default();
    q
}
#[test]
fn linear_limit_matches_frequency_domain() {
    let mut q = quiet();
    q.start_rpm = 1800.;
    q.end_rpm = 1800.;
    q.lead_turns = 0;
    q.hold_turns = 100;
    q.ramp_turns = 0;
    q.steps_per_turn = 512;
    q.span_fraction = 0.5;
    for b in &mut q.bearings {
        b.hertz_n_mm15 = 0.;
    }
    q.residual.g_mm = 5.;
    q.residual.phase_deg = 0.;
    // S=k+i*w*c, B=kb+i*w*cb-mb*w^2. Disk phasor in um is
    // U*w^2/(S*B/(B+S/2)-M*w^2), bearing motion X*S/(S+2B).
    let out = q.analyze().unwrap();
    let row = out.turns.last().unwrap();
    assert!((row.disk_x_um.peak - 2.96942345).abs() < 0.0002);
    assert!((row.disk_x_um.phase_deg.unwrap() + 2.144359).abs() < 0.002);
    for a in &row.bearing_x_m_s2 {
        assert!((a.peak - 0.03327949).abs() < 0.000003);
        assert!((a.phase_deg.unwrap() - 177.658145).abs() < 0.002);
    }
}

#[test]
fn probe_error_does_not_drive_motion() {
    let mut q = quiet();
    q.runout = demo().runout;
    let out = q.analyze().unwrap();
    for row in &out.turns {
        assert!(row.disk_x_um.phase_deg.is_none());
        assert!((row.probe_x_um.peak - 12.).abs() < 1e-8);
        assert!((row.probe_x_um.phase_deg.unwrap() - 60.).abs() < 1e-8);
        assert!((row.probe_2x_um.peak - 4.).abs() < 1e-8);
        assert!((row.probe_2x_um.phase_deg.unwrap() + 20.).abs() < 1e-8);
    }
    q.bow = demo().bow;
    let a = q.analyze().unwrap();
    q.runout = Default::default();
    let b = q.analyze().unwrap();
    assert_eq!(a.contact_changes, b.contact_changes);
    assert!(a.turns[a.peak_disk_turn - 1].disk_x_um.peak > 80.);
    for (x, y) in a.turns.iter().zip(b.turns) {
        assert_eq!(x.disk_x_um.peak, y.disk_x_um.peak);
        assert_eq!(x.peak_bearing_radius_um, y.peak_bearing_radius_um);
    }
}

#[test]
fn weights_combine_vectorially_while_mass_adds() {
    let mut q = quiet();
    q.weights = vec![
        Weight {
            mass_g: 5.,
            radius_mm: 42.,
            angle_deg: 0.,
        },
        Weight {
            mass_g: 5.,
            radius_mm: 42.,
            angle_deg: 180.,
        },
    ];
    let out = q.analyze().unwrap();
    assert!((out.loaded_disk_kg - 1.41).abs() < 1e-12);
    assert!(out.turns.iter().all(|t| t.disk_x_um.peak < 1e-8));
}

#[test]
fn resonance_depends_on_contact_and_history() {
    let mut q = demo();
    let a = q.analyze().unwrap();
    let peak = |x: &axiom_motion::spindle::response::runup::Estimate| {
        x.turns[x.peak_disk_turn - 1].mean_rpm
    };
    assert!(a.contact_changes.iter().all(|&x| x > 90));
    assert!(a.max_residual_n <= 1e-7);
    assert_eq!(a.peak_disk_turn, 56);
    let elapsed = 60. * 24. / 900. + 120. * 90. / 6300. + 60. * 16. / 5400.;
    assert!((a.turns.last().unwrap().end_s - elapsed).abs() < 1e-10);
    q.steps_per_turn *= 2;
    let b = q.analyze().unwrap();
    assert_eq!(a.peak_disk_turn, b.peak_disk_turn);
    assert!((a.turns[55].disk_x_um.peak - b.turns[55].disk_x_um.peak).abs() < 0.25);
    std::mem::swap(&mut q.start_rpm, &mut q.end_rpm);
    let coast = q.analyze().unwrap();
    assert!(coast.acceleration_rad_s2 < 0. && peak(&coast) < peak(&a) - 400.);
    q = demo();
    for b in &mut q.bearings {
        b.hertz_n_mm15 = 0.;
    }
    let linear = q.analyze().unwrap();
    assert_eq!(linear.contact_changes, [0, 0]);
    assert!(peak(&linear) < peak(&a) - 200.);
}

#[test]
fn bounded_inputs_and_unresolved_motion_fail_closed() {
    for i in 0..8 {
        let mut q = demo();
        match i {
            0 => q.hold_turns = usize::MAX,
            1 => q.steps_per_turn = 31,
            2 => q.ramp_turns = 0,
            3 => q.bearings[0].mass_kg = 0.,
            4 => q.bending_n_mm = 0.001,
            5 => q.bow.phase_deg = f64::NAN,
            6 => q.steps_per_turn = usize::MAX,
            _ => q.weights = vec![q.weights[0]; 33],
        }
        assert!(q.analyze().is_err());
    }
}
