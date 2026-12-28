use axiom_geometry::{Part, Point as V, Transform, cuboid};
use axiom_motion::{Clip, Flight, Reach, Simulation};
fn block(name: &str, p: V) -> Part {
    Part {
        name: name.into(),
        mesh: cuboid(V::splat(0.2))
            .unwrap()
            .transformed(Transform::from_translation(p))
            .unwrap()
            .with_material(3),
    }
}
fn close(x: f64, y: f64) {
    assert!((x - y).abs() < 1e-10, "{x} vs {y}")
}
#[test]
fn mid_step_tunneling_reversal_and_budget() {
    let parts = [block("a", -V::X), block("b", V::X)];
    let s = r#"{"name":"hit","tracks":[
        {"kind":"slider","name":"L","pivot_part":"a","members":["a"],"axis":[1,0,0],"keys":[[0,0],[0.1,2],[1,0]]},
        {"kind":"slider","name":"R","pivot_part":"b","members":["b"],"axis":[-1,0,0],"keys":[[0,0],[0.1,2],[1,0]]}]}"#;
    let tl = Clip::parse(s).unwrap().bind(&parts).unwrap();
    let query = |a| tl.sweep("a", "b", a, 1., 1_000_000).unwrap();
    close(query(0.).first_contact_s.unwrap(), 0.045);
    close(query(0.1).first_contact_s.unwrap(), 0.505);
    assert!(query(0.05).initial_overlap_or_touch);
    assert!(query(0.7).first_contact_s.is_none());
    assert!(tl.sweep("a", "b", 0., 1., 1).is_err());
}
#[test]
fn closed_form_block_inertia_and_quadratic_convergence() {
    let parts = [block("hinge", V::ZERO), block("bob", -V::Y)];
    let mut sim:Simulation=serde_json::from_str(r#"{"name":"Swing","gravity":[0,-9.81,0],"hz":30,"steps":150,
    "bodies":[{"name":"arm","members":["bob"],"pivot_part":"hinge","axis":[0,0,1],"kind":"hinge","initial":0.1,"velocity":0,"mass_kg":2}]}"#).unwrap();
    let mut previous = (1., 1.);
    for hz in [30, 60, 120] {
        sim.hz = hz;
        sim.steps = hz as usize * 5;
        let (clip, r) = sim.bake(&parts, 100000).unwrap();
        let b = &r[0];
        close(b.pivot_inertia_kg_m2, 2. * (1. + 0.04 / 6.));
        let err = (b.measured_period_s.unwrap() - b.small_angle_period_s.unwrap()).abs();
        assert!(err < previous.0 * 0.32 && b.peak_energy_change_j < previous.1 * 0.32);
        previous = (err, b.peak_energy_change_j);
        assert_eq!(
            clip.tracks[0].keys,
            sim.bake(&parts, 100000).unwrap().0.tracks[0].keys
        );
    }
    sim.bodies[0].spring = 1e9;
    assert!(sim.bake(&parts, 100000).is_err());
}
#[test]
fn guide_stops_are_geometry_dependent() {
    let mut parts = [
        block("saddle", -V::X * 0.24),
        block("label", -V::X),
        block("stop", V::ZERO),
    ];
    let mut s: Simulation =
        serde_json::from_str(include_str!("../../../examples/shuttle.physics.json")).unwrap();
    let b = &mut s.bodies[0];
    b.velocity = 1.;
    b.spring = 0.;
    b.damping = 0.;
    b.restitution = 0.5;
    s.steps = 10;
    let (clip, r) = s.bake(&parts, 100000).unwrap();
    close(r[0].impacts[0].time_s, 0.04);
    close(r[0].impacts[0].outgoing, -0.5);
    assert!(clip.tracks[0].keys.iter().all(|k| k[1] <= 0.04));
    parts[2] = block("stop", V::Y);
    assert!(s.bake(&parts, 100000).unwrap().1[0].impacts.is_empty());
    parts[2] = block("stop", -V::X * 0.24);
    assert!(s.bake(&parts, 100000).is_err());
}
#[test]
fn unilateral_resting_contact_and_release() {
    let parts = [block("saddle", V::ZERO), block("label", V::Y)];
    let mut s: Simulation =
        serde_json::from_str(include_str!("../../../examples/shuttle.physics.json")).unwrap();
    let b = &mut s.bodies[0];
    b.obstacles.clear();
    b.velocity = 0.;
    b.spring = 0.;
    b.drive = -1.;
    let (clip, r) = s.bake(&parts, 100000).unwrap();
    assert!(r[0].impacts.is_empty());
    assert!(clip.tracks[0].keys.iter().all(|k| k[1] == 0.));
    s.bodies[0].drive = 1.;
    assert!(s.bake(&parts, 100000).unwrap().0.tracks[0].keys[1][1] > 0.);
}
#[test]
fn elastic_flight_and_spin() {
    let parts = [block("a", -V::X * 0.3), block("b", V::X * 0.3)];
    let mut f: Flight =
        serde_json::from_str(include_str!("../../../examples/carom.flight.json")).unwrap();
    f.hz = 1;
    f.steps = 1;
    f.spheres[0].mass_kg = 2.;
    let (clip, r) = f.bake(&parts, 10000).unwrap();
    close(r.initial_energy_j, r.final_energy_j);
    close(r.events[0].time_s, (0.6 - 2. * 0.03f64.sqrt()) / 0.64);
    close(
        2. * r.final_velocities_m_s[0].x + r.final_velocities_m_s[1].x,
        0.32,
    );
    let tl = clip.bind(&parts).unwrap();
    let x = tl.transforms(1.).unwrap()[0];
    close(x.transform_vector3(V::X).y, 190f64.to_radians().sin());
    close(x.transform_point3(-V::X * 0.3).y, -0.125);
    f.spheres[1].part = "a".into();
    assert!(f.bake(&parts, 10000).is_err());
}
#[test]
fn skin_weights_provenance_and_unreachable_ik() {
    let parts = [
        block("a", V::ZERO),
        block("b", V::Y),
        block("s", V::Y * 0.5),
    ];
    let text = r#"{"rig":{"name":"pose","tracks":[
        {"name":"base","pivot_part":"a","members":["a"],"limits":[0,0],"axis":[0,0,1],"keys":[[0,0],[1,0]]},
        {"name":"top","parent":"base","kind":"slider","pivot_part":"b","members":["b"],"axis":[1,0,0],"limits":[0,1],"keys":[[0,0],[1,0]]}],
        "skins":[{"part":"s","axis":[0,1,0],"stops":[[0,"base"],[1,"top"]]}]},
        "effector_part":"b","iterations":8,"tolerance_m":1e-8,"targets":[[0,[0,1,0]],[1,[1,1,0]]]}"#;
    let mut r: Reach = serde_json::from_str(text).unwrap();
    let (clip, _) = r.solve(&parts).unwrap();
    let tl = clip.bind(&parts).unwrap();
    let end = tl.pose(1.).unwrap();
    for (&p, &q) in parts[2]
        .mesh
        .positions()
        .iter()
        .zip(end[2].mesh.positions())
    {
        close(q.x, p.x + p.y);
    }
    assert_eq!(parts[2].mesh.labels(), end[2].mesh.labels());
    let fit = tl.framing(None).unwrap();
    for t in [0., 0.236, 0.8, 1.] {
        for p in tl.pose(t).unwrap() {
            for v in p.mesh.positions() {
                assert!(v.cmpge(fit.bounds.min).all() && v.cmple(fit.bounds.max).all());
            }
        }
    }
    assert!(tl.transforms(0.).is_err());
    assert!(tl.sweep("s", "a", 0., 1., 100000).is_err());
    assert!(tl.sweep("b", "a", 0., 1., 100000).is_err());
    r.targets[1].1[0] = 1.01;
    assert!(r.solve(&parts).unwrap_err().contains("residual"));
    r.rig.skins[0].part = "b".into();
    assert!(r.rig.bind(&parts).is_err());
}

#[test]
fn rack_reflects_rotor_inertia_and_keeps_impact_keys() {
    let parts = [block("rack", V::ZERO), block("rotor", V::Z)];
    let mut sim:Simulation=serde_json::from_str(r#"{"name":"Rack","gravity":[0,-9.81,0],"hz":60,"steps":60,
    "bodies":[{"name":"Slide","kind":"slider","pivot_part":"rack","members":["rack"],"axis":[1,0,0],"mass_kg":1,"initial":0,"velocity":0,"drive":2},
    {"name":"Index","kind":"hinge","pivot_part":"rotor","members":["rotor"],"axis":[0,1,0],"mass_kg":3,"initial":0,"velocity":0,"rack_deg_per_mm":-0.5}]}"#).unwrap();
    let reflected = 3. * (0.2f64.powi(2) / 6.) * 500f64.to_radians().powi(2);
    let (clip, report) = sim.bake(&parts, 120).unwrap();
    close(report[0].reflected_mass_kg.unwrap(), reflected);
    let x = 1. / (1. + reflected);
    close(clip.tracks[0].keys.last().unwrap()[1], x);
    close(report[1].final_velocity, -1000. * x);
    // The slider report includes the constant drive potential -F*x.
    close(report[1].final_energy_j, 0.5 * reflected * (2. * x).powi(2));
    close(report[0].final_energy_j + report[1].final_energy_j, 0.);
    sim.bodies[0].limits = Some([0., 0.123]);
    sim.bodies[0].restitution = 0.8;
    for ratio in [-0.5, 0.5] {
        sim.bodies[1].rack_deg_per_mm = Some(ratio);
        let (clip, report) = sim.bake(&parts, 1000).unwrap();
        assert!(report[0].impacts[0].outgoing < 0.);
        let slide = &clip.tracks[0].keys;
        let index = &clip.tracks[1].keys;
        assert_eq!(slide.len(), index.len());
        assert!(slide.len() > 61);
        for (s, t) in slide.iter().zip(index) {
            assert_eq!(s[0], t[0]);
            close(s[1] * 1000. * ratio, t[1]);
        }
        assert!(sim.bake(&parts, 120).is_err());
    }
    sim.bodies[1].drive = 0.1;
    assert!(sim.bake(&parts, 1000).is_err());
    sim.bodies[1].drive = 0.;
    sim.bodies[1].axis = [1., 0., 0.];
    assert!(sim.bake(&parts, 1000).is_err());
}

#[test]
fn rack_play_inserts_keys_and_consumes_budget() {
    let parts = [block("rack", V::ZERO), block("rotor", V::Z)];
    let mut s:Simulation=serde_json::from_str(r#"{"name":"Play","gravity":[0,-9.81,0],"hz":10,"steps":10,
    "bodies":[{"name":"Slide","kind":"slider","pivot_part":"rack","members":["rack"],"axis":[1,0,0],"mass_kg":1,"initial":0,"velocity":1,"limits":[0,0.45],"restitution":1},
    {"name":"Wheel","kind":"hinge","pivot_part":"rotor","members":["rotor"],"axis":[0,1,0],"mass_kg":1,"initial":0,"velocity":0,"rack_deg_per_mm":-0.1,"rack_backlash_deg":2}]}"#).unwrap();
    let (clip, rows) = s.bake(&parts, 100).unwrap();
    assert!(rows[0].reflected_mass_kg.is_none());
    assert_eq!(rows[1].rack_backlash_deg, Some(2.));
    let bound = clip.bind(&parts).unwrap();
    let joint = &bound.joints()[1];
    close(joint.at(0.46), -45.);
    close(joint.at(0.47), -45.);
    close(joint.at(0.49), -43.);
    let count = clip.tracks.iter().map(|t| t.keys.len() - 1).sum::<usize>();
    assert!(s.bake(&parts, count - 1).is_err());
    assert!(s.bake(&parts, count).is_ok());
    s.bodies[1].rack_backlash_deg = -1.;
    assert!(s.bake(&parts, 100).is_err());
    s.bodies[1].rack_backlash_deg = 2.;
    s.bodies[1].rack_deg_per_mm = None;
    assert!(s.bake(&parts, 100).is_err());
}
