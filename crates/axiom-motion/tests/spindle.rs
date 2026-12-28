use axiom_motion::spindle::{Contact, Inertia, Machine, Spectrum};
use std::f64::consts::PI;

fn rotor() -> Machine {
    let mut m: Machine =
        serde_json::from_str(include_str!("../../../examples/spindle.json")).unwrap();
    m.elements = 16;
    m.speeds_rpm = vec![0., 6000.];
    m
}
fn close(a: f64, b: f64, t: f64) {
    assert!((a - b).abs() <= t, "{a} vs {b} tolerance {t}");
}
fn first(s: Spectrum) -> (f64, f64) {
    let Spectrum::Circular {
        forward_rpm: f,
        backward_rpm: b,
    } = s
    else {
        panic!()
    };
    (f[0].unwrap(), b[0].unwrap())
}
fn pair(s: Spectrum) -> (f64, f64) {
    let Spectrum::Coupled { ordered_rpm: v } = s else {
        panic!()
    };
    (v[0].unwrap(), v[1].unwrap())
}
#[test]
fn pinned_beam_weight_sag_and_exact_first_two_modes() {
    let mut m = rotor();
    m.length_mm = 500.;
    m.diameter_mm = 10.;
    m.inertia = Inertia::Point;
    m.bearings[0].at_mm = 0.;
    m.bearings[1].at_mm = 500.;
    for s in &mut m.bearings {
        s.stiffness_n_mm = 1e9;
    }
    let d = &mut m.disks[0];
    d.at_mm = 250.;
    d.mass_kg = 0.8;
    d.radial_n = 0.;
    let p = m.analyze().unwrap();
    let l = 500_f64;
    let ei = m.modulus_mpa * PI * 10_f64.powi(4) / 64.;
    let r = (p.shaft_kg + 0.8) * 9.80665 * 0.5;
    close(p.bearings[0].reaction_n, r, 1e-6);
    close(
        p.disks[0].sag_mm,
        r / 1e9 + (0.8 / 48. + 5. * p.shaft_kg / 384.) * 9.80665 * l.powi(3) / ei,
        1e-8,
    );
    m.disks.clear();
    m.elements = 32;
    let p = m.analyze().unwrap();
    let Spectrum::Circular { forward_rpm: f, .. } = p.critical else {
        panic!()
    };
    let hz = PI / 2. * (ei * 1000. / (p.shaft_kg * l.powi(3))).sqrt();
    close(f[0].unwrap(), 60. * hz, 0.005);
    close(f[1].unwrap(), 240. * hz, 0.1);
}
#[test]
fn overhang_signed_reactions_split_crossings_and_rotational_inertia() {
    let mut m = rotor();
    let p = m.analyze().unwrap();
    assert!(p.bearings[0].reaction_n < 0.);
    assert!(p.force_residual_n.abs() < 1e-5 && p.moment_residual_nm.abs() < 1e-5);
    let j = 0.125 * m.disks[0].mass_kg * (0.1_f64.powi(2) + 0.014_f64.powi(2));
    close(p.disks[0].polar_kg_m2, j, 1e-14);
    close(
        p.disks[0].diametral_kg_m2,
        j / 2. + m.disks[0].mass_kg * 0.018_f64.powi(2) / 12.,
        1e-14,
    );
    let (f, b) = first(p.critical);
    let (z, other) = first(p.campbell[0].whirl);
    assert!(f > z && b < z && z == other);
    m.speeds_rpm = vec![b, f];
    let q = m.analyze().unwrap();
    close(first(q.campbell[0].whirl).1, b, 1e-3);
    close(first(q.campbell[1].whirl).0, f, 1e-3);
    m.elements = 32;
    close(first(m.analyze().unwrap().critical).0, f, 0.01);
    m.inertia = Inertia::Rotary;
    let q = m.analyze().unwrap();
    close(first(q.critical).0, z, 0.01);
    assert_eq!(first(q.critical), first(q.campbell[1].whirl));
    m.inertia = Inertia::Point;
    assert!(first(m.analyze().unwrap().critical).0 > z);
}
#[test]
fn supports_and_angular_stiffness_change_both_sag_and_critical() {
    let mut m = rotor();
    let base = m.analyze().unwrap();
    m.bearings[1].stiffness_n_mm *= 0.25;
    let soft = m.analyze().unwrap();
    assert!(
        first(soft.critical).0 < first(base.critical).0
            && soft.disks[0].sag_mm > base.disks[0].sag_mm
    );
    m.bearings[1].tilt_nm_rad = 3000.;
    let stiff = m.analyze().unwrap();
    assert!(
        first(stiff.critical).0 > first(soft.critical).0
            && stiff.disks[0].sag_mm < soft.disks[0].sag_mm
    );
    assert!(stiff.bearings[1].moment_nm.abs() > 0.1 && stiff.moment_residual_nm.abs() < 1e-5);
}
fn sleeve(gap_mm: f64) -> Contact {
    Contact::Sleeve {
        gap_mm,
        width_mm: 14.,
        foundation_n_mm3: 500.,
    }
}
fn balls(half_pitch: bool) -> Contact {
    Contact::Balls {
        gap_mm: 0.05,
        count: 8,
        half_pitch,
        coefficient: 650000.,
    }
}
#[test]
fn contact_tangents_match_derivatives_and_discrete_loads() {
    let k = 500. * 14. * 7. * PI / 2.;
    let p = sleeve(0.).resolve(14., 120.).unwrap();
    close(p.radial_n_mm, k, 1e-8);
    close(p.transverse_n_mm, k, 1e-8);
    close(p.peak_mpa.unwrap(), 500. * 120. / k, 1e-8);
    for c in [sleeve(0.035), balls(false), balls(true)] {
        let p = c.resolve(14., 120.).unwrap();
        let dx =
            c.resolve(14., 120.01).unwrap().offset_mm - c.resolve(14., 119.99).unwrap().offset_mm;
        close(p.radial_n_mm, 0.02 / dx, p.radial_n_mm * 1e-7);
        close(p.resolved_n, 120., 1e-8);
    }
    let p = balls(false).resolve(14., 120.).unwrap();
    assert_eq!(p.loaded_balls, Some(1));
    close(p.peak_ball_n.unwrap(), 120., 1e-8);
    let p = balls(true).resolve(14., 120.).unwrap();
    assert_eq!(p.loaded_balls, Some(2));
    close(p.peak_ball_n.unwrap(), 60. / (PI / 8.).cos(), 1e-8);
}
#[test]
fn paired_solver_recovers_circular_case_and_handles_unequal_tangents() {
    let mut m = rotor();
    let mut linear = m.clone();
    for s in &mut m.bearings {
        s.contact = Some(sleeve(0.));
    }
    for s in &mut linear.bearings {
        s.stiffness_n_mm = 1. / (1. / s.stiffness_n_mm + 1. / (500. * 14. * 7. * PI / 2.));
    }
    let p = m.analyze().unwrap();
    let q = linear.analyze().unwrap();
    for (s, t) in std::iter::once((p.critical, q.critical)).chain(
        p.campbell
            .iter()
            .zip(&q.campbell)
            .map(|(a, b)| (a.whirl, b.whirl)),
    ) {
        close(pair(s).0, first(t).1, 1e-3);
        close(pair(s).1, first(t).0, 1e-3);
    }
    m.bearings[0].contact = Some(sleeve(0.025));
    m.bearings[1].contact = Some(balls(true));
    let q = m.analyze().unwrap();
    for s in q.bearings {
        assert!(s.transverse_n_mm < s.radial_n_mm);
        let patch = s.contact.unwrap();
        close(
            s.displacement_mm.abs(),
            patch.offset_mm + patch.resolved_n / 20000.,
            1e-6,
        );
    }
    let (a, b) = pair(q.critical);
    assert!(a < b);
    m.speeds_rpm = vec![a, b];
    let q = m.analyze().unwrap();
    close(pair(q.campbell[0].whirl).0, a, 0.001);
    close(pair(q.campbell[1].whirl).1, b, 0.001);
}
#[test]
fn end_coupling_supplies_force_at_zero_station() {
    let mut m = rotor();
    let base = m.analyze().unwrap();
    m.drive_n_mm = Some(1500.);
    let q = m.analyze().unwrap();
    assert!(q.drive_reaction_n.unwrap().abs() > 0.1);
    assert!(q.force_residual_n.abs() < 1e-6 && q.moment_residual_nm.abs() < 1e-6);
    assert!(first(q.critical).0 > first(base.critical).0);
    m.drive_n_mm = Some(-1.);
    assert!(m.analyze().is_err());
    m.drive_n_mm = Some(100.);
    m.bearings[1].contact = Some(sleeve(0.02));
    assert!(m.analyze().is_err());
}
#[test]
fn limits_are_explicit_and_invalid_states_declined() {
    let mut m = rotor();
    m.ceiling_rpm = 100.;
    let Spectrum::Circular { forward_rpm, .. } = m.analyze().unwrap().critical else {
        panic!()
    };
    assert_eq!(forward_rpm, [None, None]);
    m.bearings[0].contact = Some(balls(false));
    assert!(m.analyze().unwrap_err().to_string().contains("transverse"));
    m.bearings[1].tilt_nm_rad = 1.;
    assert!(m.analyze().unwrap_err().to_string().contains("freely"));
    assert!(sleeve(-1.).resolve(14., 1.).is_err());
    assert!(balls(true).resolve(14., 0.).is_err());
    let mut m = rotor();
    m.elements = 81;
    assert!(m.analyze().is_err());
    m.elements = 12;
    m.speeds_rpm = vec![5., 3.];
    assert!(m.analyze().is_err());
    m.speeds_rpm.clear();
    m.disks[0].at_mm = m.bearings[0].at_mm + 0.01;
    assert!(m.analyze().is_err());
    m.disks[0].at_mm = 220.;
    m.disks[0].radial_n = 1e7;
    assert!(m.analyze().is_err());
}
