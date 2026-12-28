use axiom_motion::spindle::{Spectrum, response::*};

fn example() -> Response {
    serde_json::from_str(include_str!("../../../examples/response.json")).unwrap()
}
fn near(a: f64, b: f64, tol: f64) {
    assert!((a - b).abs() < tol, "{a} vs {b} +/- {tol}")
}
fn phase(a: Reading, b: Reading) -> f64 {
    (a.phase_deg.unwrap() - b.phase_deg.unwrap() + 180.).rem_euclid(360.) - 180.
}
fn probe(at_mm: f64, axis: Axis) -> Probe {
    Probe {
        axis,
        location: Location::Shaft { at_mm },
    }
}

#[test]
fn peak_phase_axes_and_motor_equilibrium() {
    let mut q = example();
    q.probes.extend([
        probe(0., Axis::Radial),
        probe(228.1, Axis::Radial),
        probe(228.1, Axis::Transverse),
    ]);
    q.sweep = Sweep {
        from_rpm: 0.,
        to_rpm: 14000.,
        samples: 8,
    };
    let t = q.analyze().unwrap();
    assert!(t.max_relative_residual < 1e-10);
    assert!(
        t.samples[0]
            .readings
            .iter()
            .all(|p| p.phase_deg.is_none() && p.peak_to_peak_um == 0.)
    );
    let m = q.motor.unwrap();
    for s in &t.samples[1..] {
        let p = &s.readings;
        near(phase(p[5], p[4]), -90., 1e-6);
        near(p[5].peak_to_peak_um / p[4].peak_to_peak_um, 1., 1e-7);
        let w = s.rpm * std::f64::consts::PI / 30.;
        let k = 1000. * q.machine.drive_n_mm.unwrap();
        let a = w * m.link_ns_m;
        let b = k + 1000. * m.mount_n_mm - w * w * m.mass_kg;
        let c = a + w * m.mount_ns_m;
        near(
            p[2].peak_to_peak_um / p[3].peak_to_peak_um,
            k.hypot(a) / b.hypot(c),
            1e-8,
        );
        near(
            phase(p[2], p[3]),
            (a.atan2(k) - c.atan2(b)).to_degrees(),
            1e-6,
        );
    }
    q.unbalance[0].phase_deg = -71.;
    q.unbalance[0].g_mm *= 3.;
    let u = q.analyze().unwrap();
    for (a, b) in u.samples[2].readings.iter().zip(&t.samples[2].readings) {
        near(phase(*a, *b), -71., 1e-5);
        near(a.peak_to_peak_um / b.peak_to_peak_um, 3., 1e-6)
    }
    q.mounts[0].transverse_n_mm = Some(200.);
    let s = q.analyze().unwrap();
    let p = &s.samples[6].readings;
    assert!((p[5].peak_to_peak_um / p[4].peak_to_peak_um - 1.).abs() > 0.001);
}

#[test]
fn low_loss_peak_matches_forward_crossing_and_converges() {
    let mut q = example();
    q.motor = None;
    q.probes.truncate(1);
    q.shaft_loss_s = 1e-8;
    for b in &mut q.mounts {
        b.branch = None;
        b.viscous_ns_m = 0.5;
    }
    let Spectrum::Circular { forward_rpm, .. } = q.machine.analyze().unwrap().critical else {
        panic!()
    };
    let rpm = forward_rpm[0].unwrap();
    q.sweep = Sweep {
        from_rpm: rpm * 0.8,
        to_rpm: rpm * 1.21,
        samples: 25,
    };
    let t = q.analyze().unwrap();
    near(t.peaks[0].rpm, rpm, rpm * 0.0001);
    assert_eq!(t.solves, 57);
    q.machine.elements *= 2;
    q.sweep.samples = 51;
    near(q.analyze().unwrap().peaks[0].rpm, rpm, rpm * 0.0001);
}
#[test]
fn contacts_and_limits() {
    let mut q = example();
    q.machine = serde_json::from_str(include_str!("../../../examples/installed.json")).unwrap();
    q.machine.speeds_rpm.clear();
    q.sweep.samples = 5;
    assert!(q.analyze().is_err());
    q.motor = None;
    assert!(q.analyze().is_err());
    q.probes[2] = probe(172., Axis::Radial);
    let t = q.analyze().unwrap();
    let s = &t.samples[2];
    assert!(s.contact_motion_um.iter().all(|c| c.unwrap() > 0.));
    assert_ne!(s.readings[1].peak_to_peak_um, s.readings[2].peak_to_peak_um);
    q.unbalance[0].g_mm = 1e5;
    assert!(q.analyze().unwrap().outside_linear_range);
    q.mounts[0].branch.as_mut().unwrap().time_s = -1.;
    assert!(q.analyze().is_err());
    q.mounts[0].branch = None;
    q.probes.push(probe(300., Axis::Radial));
    assert!(q.analyze().is_err());
}

fn identification() -> Identification {
    serde_json::from_str(include_str!("../../../examples/identify.json")).unwrap()
}
#[test]
fn fit_two_unknowns_and_enforce_measurement_contract() {
    let mut q = identification();
    q.observations[0].peak_to_peak_um[1] = None;
    let a = q.fit().unwrap();
    near(a.estimates[0].factor, 1.17, 1e-5);
    near(a.estimates[1].factor, 1.6, 1e-5);
    assert!(
        a.evaluations <= q.budget
            && a.readings == 32
            && a.rms_log < 1e-6
            && !a.weak_local_information
    );
    let mut b = q.clone();
    b.variables[0].upper = 1.06;
    b.budget = 32;
    let f = b.fit().unwrap();
    assert!(f.evaluations <= 32 && f.estimates[0].at_limit);
    b.variables.push(b.variables[0]);
    assert!(b.fit().is_err());
    b = q.clone();
    b.response.shaft_loss_s = 0.;
    b.variables[0].parameter = Parameter::ShaftLoss;
    assert!(b.fit().is_err());
    q.observations.swap(0, 1);
    assert!(q.fit().is_err());
    q.observations.swap(0, 1);
    q.observations[0].peak_to_peak_um[0] = Some(0.);
    assert!(q.fit().is_err());
}
#[test]
fn invisible_motor_properties_are_flagged() {
    let mut q = identification();
    q.response.machine.drive_n_mm = Some(1e-8);
    q.response.motor.as_mut().unwrap().link_ns_m = 0.;
    q.observations.truncate(3);
    for row in &mut q.observations {
        row.peak_to_peak_um[2] = None;
    }
    q.budget = 32;
    assert!(q.fit().unwrap().weak_local_information)
}
