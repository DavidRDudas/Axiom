use axiom_motion::spindle::response::{
    duplex::{Duplex, Sources},
    runup::Harmonic,
};

fn demo() -> Duplex {
    serde_json::from_str(include_str!("../../../examples/duplex.json")).unwrap()
}
fn fit() -> Duplex {
    serde_json::from_str(include_str!("../../../examples/duplex-fit.json")).unwrap()
}
fn hold(q: &mut Duplex, rpm: f64) {
    let s = &mut q.schedule;
    s.start_rpm = rpm;
    s.end_rpm = rpm;
    s.lead_turns = 0;
    s.ramp_turns = 0;
    s.hold_turns = 65;
    s.steps_per_turn = 512;
    q.weights = Default::default();
    for b in &mut q.bearings {
        b.radial.hertz_n_mm15 = 0.;
    }
}

#[test]
fn recover_six_sources_from_independent_quadrature() {
    let mut q = fit();
    q.schedule.ramp_turns = 8;
    let fit = q.analyze().unwrap().calibration.unwrap();
    assert!(fit.fit_rms_um < 1e-8 && fit.max_balance_residual < 1e-9);
    assert!(fit.gain_per_um[0] > 50.);
    let Sources::Known {
        residual,
        bow,
        runout,
    } = demo().sources
    else {
        unreachable!()
    };
    for i in 0..2 {
        assert!((residual[i].g_mm - fit.residual[i].g_mm).abs() < 1e-6);
        assert!((residual[i].phase_deg - fit.residual[i].phase_deg).abs() < 1e-6);
        for (a, b) in [(bow[i], fit.bow[i]), (runout[i], fit.runout[i])] {
            assert!(
                (a.peak_um - b.peak_um).abs() < 1e-6 && (a.phase_deg - b.phase_deg).abs() < 1e-6
            );
        }
    }
    assert!(fit.influence[1].um_per_g_mm[0][1][0].abs() > 0.001);
}

#[test]
fn time_and_frequency_domains_agree_after_settling() {
    let mut q = demo();
    hold(&mut q, 2100.);
    let a = q.baseline(2100.).unwrap();
    let out = q.analyze().unwrap();
    let t = out.turns.last().unwrap();
    for (i, h) in a.iter().enumerate() {
        let z = &t.probe_x_um[i];
        assert!((z.peak - h.peak_um).abs() < 0.01);
        assert!((z.phase_deg.unwrap() - h.phase_deg).abs() < 0.03);
    }
    q.spinning = false;
    let b = q.baseline(2100.).unwrap();
    assert!((a[0].peak_um - b[0].peak_um).abs() > 0.01);
}

#[test]
fn equal_opposite_weights_excite_a_couple() {
    let mut q = demo();
    hold(&mut q, 2400.);
    q.schedule.hold_turns = 24;
    q.gravity_m_s2 = 0.;
    q.bearings = [q.bearings[0]; 2];
    q.disks[1].mass_kg = q.disks[0].mass_kg;
    let Sources::Known {
        residual,
        bow,
        runout,
    } = &mut q.sources
    else {
        unreachable!()
    };
    for u in residual {
        u.g_mm = 0.;
    }
    *bow = Default::default();
    *runout = Default::default();
    let w = demo().weights[0][0];
    q.weights = [vec![w], vec![w]];
    q.weights[1][0].angle_deg -= 180.;
    let out = q.analyze().unwrap();
    let row = out.turns.last().unwrap();
    assert!(row.bearings[0].x_um.peak > 0.01);
    let [a, b] = &row.disks;
    assert!(a.x_um.peak > 0.1 && (a.x_um.peak - b.x_um.peak).abs() < 1e-8);
    assert!(((a.x_um.phase_deg.unwrap() - b.x_um.phase_deg.unwrap()).abs() - 180.).abs() < 1e-6);
}

#[test]
fn contact_ramp_refinement_and_probe_isolation() {
    let mut q = demo();
    let a = q.analyze().unwrap();
    assert_eq!(a.peak_probe_turns, [50, 51]);
    assert!(a.max_residual_n <= 1e-7 && a.max_moment_residual_nm <= 1e-8);
    let engaged: usize = a.turns.iter().map(|t| t.engaged_steps[0]).sum();
    assert!(engaged > 0 && engaged < a.steps);
    let Sources::Known { runout, .. } = &mut q.sources else {
        unreachable!()
    };
    runout[0] = Harmonic::default();
    let b = q.analyze().unwrap();
    for (x, y) in a.turns.iter().zip(&b.turns) {
        assert_eq!(x.disks[0].x_um.peak, y.disks[0].x_um.peak);
        assert_eq!(x.bearings[1].y_um.peak, y.bearings[1].y_um.peak);
        assert_eq!(x.probe_x_um[1].peak, y.probe_x_um[1].peak);
        assert!((y.probe_x_um[0].peak - y.disks[0].x_um.peak).abs() < 1e-8);
    }
    q.schedule.steps_per_turn *= 2;
    let c = q.analyze().unwrap();
    assert!((a.turns[49].disks[0].x_um.peak - c.turns[49].disks[0].x_um.peak).abs() < 0.1);
    assert!(
        (c.turns.last().unwrap().end_s - (18. / 15. + 12000. / 6300. + 12. / 90.)).abs() < 1e-9
    );
}

#[test]
fn weak_baselines_and_nonlinear_identification_are_rejected() {
    let mut q = fit();
    q.bearings[0].radial.hertz_n_mm15 = 1.;
    assert!(q.analyze().is_err());
    q.bearings[0].radial.hertz_n_mm15 = 0.;
    let Sources::Identify { observations } = &mut q.sources else {
        unreachable!()
    };
    for (i, o) in observations.iter_mut().enumerate() {
        o.rpm = 600. + i as f64 * 1e-6;
    }
    assert!(q.analyze().is_err());
}

#[test]
fn bounds_geometry_and_unsafe_excursions() {
    for i in 0..8 {
        let mut q = demo();
        match i {
            0 => q.disks[0].at_mm = q.disks[1].at_mm,
            1 => q.schedule.lead_turns = usize::MAX,
            2 => q.weights[0][0].radius_mm = 61.,
            3 => q.bearings[1].transverse_n_mm = 0.,
            4 => q.weights[1][0].angle_deg = f64::NAN,
            5 => q.disks[1].radial_n = 1e6,
            6 => q.schedule.ramp_turns = 0,
            _ => q.bearings[0].tilt_nm_rad[0] = -1.,
        }
        assert!(q.analyze().is_err());
    }
}
