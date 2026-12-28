use axiom_motion::spindle::{Contact, Inertia, Installed, Machine, Spectrum};
fn machine() -> Machine {
    let mut q: Machine =
        serde_json::from_str(include_str!("../../../examples/installed.json")).unwrap();
    q.elements = 14;
    q.speeds_rpm = vec![];
    q
}
fn bearing() -> Installed {
    let Some(Contact::Installed(b)) = machine().bearings[0].contact else {
        panic!()
    };
    b
}
fn close(x: f64, y: f64, tol: f64) {
    assert!((x - y).abs() <= tol, "{x} vs {y}, tol {tol}")
}
fn pair(s: Spectrum) -> [f64; 2] {
    let Spectrum::Coupled { ordered_rpm: v } = s else {
        panic!()
    };
    v.map(Option::unwrap)
}
#[test]
fn rigid_race_and_dry_limit_recovers_previous_law() {
    for half_pitch in [false, true] {
        let mut c = bearing();
        c.race = None;
        c.film = None;
        c.half_pitch = half_pitch;
        c.inner_minus_outer_k = 0.;
        c.interference_um = 0.;
        let dry = Contact::Balls {
            gap_mm: c.gap_mm,
            count: c.count,
            coefficient: c.coefficient,
            half_pitch,
        };
        for f in [240., 500., 1200.] {
            let x = dry.resolve(14., f).unwrap();
            let y = Contact::Installed(c).resolve(14., f).unwrap();
            close(x.offset_mm, y.offset_mm, 1e-9);
            close(x.radial_n_mm, y.radial_n_mm, 1e-3);
            close(x.transverse_n_mm, y.transverse_n_mm, 1e-3);
            assert_eq!(x.loaded_balls, y.loaded_balls);
        }
    }
}
#[test]
fn pressure_shortens_film_and_thermal_closure_controls_preload() {
    let mut q = bearing();
    let a = Contact::Installed(q).resolve(14., 250.).unwrap();
    let s = a.installed.unwrap();
    close(s.thermal_closure_um, 1.74, 1e-10);
    close(s.working_gap_um, 2.41, 1e-9);
    assert_eq!(s.preload_per_ball_n, 0.);
    let film = q.film.unwrap();
    let exp = film.thickness_um * (-a.peak_ball_n.unwrap() / (film.area_mm2 * film.bulk_mpa)).exp();
    close(s.min_film_um.unwrap(), exp, 1e-9);
    q.interference_um = 15.;
    let p = Contact::Installed(q).resolve(14., 10.).unwrap();
    assert_eq!(p.loaded_balls, Some(q.count));
    let preload = p.installed.unwrap().preload_per_ball_n;
    assert!(preload > 0.);
    q.race = None;
    assert!(
        Contact::Installed(q)
            .resolve(14., 10.)
            .unwrap()
            .installed
            .unwrap()
            .preload_per_ball_n
            > preload
    );
    q.film = None;
    let p = Contact::Installed(q).resolve(14., 1.).unwrap();
    close(
        p.installed.unwrap().preload_per_ball_n,
        q.coefficient * 0.00924_f64.powf(1.5),
        1e-6,
    );
}
#[test]
fn nonlinear_tangents_include_race_and_film() {
    for backing in [0., 100., 1000.] {
        let mut q = bearing();
        q.race.as_mut().unwrap().backing_n_mm3 = backing;
        let law = Contact::Installed(q);
        for load in [100., 400., 900.] {
            let p = law.resolve(14., load).unwrap();
            let du = law.resolve(14., load + 0.01).unwrap().offset_mm
                - law.resolve(14., load - 0.01).unwrap().offset_mm;
            close(p.radial_n_mm, 0.02 / du, p.radial_n_mm * 1e-5);
            let a = p.installed.unwrap();
            assert!(a.max_race_motion_um > 0. && a.residual_n < 1e-6);
        }
    }
    let mut q = bearing();
    let flex = Contact::Installed(q).resolve(14., 600.).unwrap();
    q.race = None;
    let stiff = Contact::Installed(q).resolve(14., 600.).unwrap();
    assert!(flex.offset_mm > stiff.offset_mm && flex.radial_n_mm < stiff.radial_n_mm);
}
#[test]
fn moving_pedestals_change_modes_preserve_equilibrium_and_replay() {
    let mut m = machine();
    let p = m.analyze().unwrap();
    let speeds = pair(p.critical);
    assert!(speeds[1] > speeds[0]);
    m.speeds_rpm = speeds.to_vec();
    let q = m.analyze().unwrap();
    for (i, sample) in q.campbell.iter().enumerate() {
        close(pair(sample.whirl)[i], speeds[i], 0.002);
    }
    let h = p.bearings[0].housing.unwrap();
    assert!(h.radial_pole_hz.unwrap() > h.bare_hz && h.transverse_pole_hz.unwrap() > h.bare_hz);
    for b in &mut m.bearings {
        b.housing_kg = None
    }
    let bare = m.analyze().unwrap();
    assert!(pair(bare.critical)[0] > speeds[0]);
    assert_eq!(p.disks[0].sag_mm, bare.disks[0].sag_mm);
    assert!(p.moment_residual_nm.abs() < 1e-6 && p.force_residual_n.abs() < 1e-6);
}
#[test]
fn housing_without_contact_is_exact_added_translational_inertia() {
    let mut a = machine();
    a.inertia = Inertia::Point;
    for s in &mut a.bearings {
        s.contact = None
    }
    let mut b = a.clone();
    for s in &mut b.bearings {
        let mut disk = b.disks[0];
        disk.at_mm = s.at_mm;
        disk.radial_n = 0.;
        disk.mass_kg = s.housing_kg.take().unwrap();
        b.disks.push(disk);
    }
    let forward = |q: Machine| {
        let Spectrum::Circular { forward_rpm: f, .. } = q.analyze().unwrap().critical else {
            panic!()
        };
        f
    };
    assert_eq!(forward(a), forward(b));
}
#[test]
fn radial_test_can_measure_single_ball_without_lateral_restraint() {
    let mut c = bearing();
    c.gap_mm = 0.05;
    c.half_pitch = false;
    let mut test = axiom_motion::spindle::BearingTest {
        diameter_mm: 14.,
        contact: Contact::Installed(c),
        loads_n: vec![5., 10.],
    };
    let curve = test.curve().unwrap();
    assert_eq!(curve[0].transverse_n_mm, 0.);
    assert_eq!(curve[1].loaded_balls, Some(1));
    let mut q = machine();
    q.bearings[0].contact = Some(test.contact);
    assert!(q.analyze().unwrap_err().to_string().contains("transverse"));
    for loads in [
        vec![],
        vec![5., 5.],
        vec![1., -1.],
        (1..130).map(f64::from).collect(),
    ] {
        test.loads_n = loads;
        assert!(test.curve().is_err());
    }
}
#[test]
fn adjacent_housings_respect_bandwidth_and_match_refinement() {
    let mut q = machine();
    q.elements = 12;
    q.bearings[0].at_mm = 152.;
    let coarse = pair(q.analyze().unwrap().critical);
    q.elements = 48;
    let refined = pair(q.analyze().unwrap().critical);
    for (a, b) in coarse.into_iter().zip(refined) {
        close(a, b, 0.1);
    }
}
#[test]
fn reject_invalid_installed_parameters() {
    let mut q = bearing();
    q.race.as_mut().unwrap().harmonics = 17;
    assert!(Contact::Installed(q).resolve(14., 200.).is_err());
    q.race = None;
    q.film.as_mut().unwrap().area_mm2 = 0.;
    assert!(Contact::Installed(q).resolve(14., 200.).is_err());
    let mut m = machine();
    m.bearings[1].housing_kg = Some(-1.);
    assert!(m.analyze().is_err());
    m.bearings[1].housing_kg = None;
    m.bearings[0].tilt_nm_rad = 1.;
    assert!(m.analyze().is_err());
}
