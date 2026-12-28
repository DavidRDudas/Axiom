use axiom_language::Session;
use axiom_motion::Clip;

const MODEL: &str = include_str!("../../../examples/relay.ax");
const MOTION: &str = include_str!("../../../examples/relay.json");

#[test]
fn both_loops_follow_fresh_dimensions_and_rollback() {
    check_edits(MODEL, MOTION, [("crank", "46mm"), ("reachPitch", "161mm")]);
    check_edits(
        include_str!("../../../examples/press.ax"),
        include_str!("../../../examples/press.json"),
        [("offset", "58mm"), ("reachPitch", "160mm")],
    );
}

fn check_edits(model: &str, motion: &str, settings: [(&str, &str); 2]) {
    let clip = Clip::parse(motion).unwrap();
    let mut session = Session::new(model).unwrap();
    session.save_checkpoint("initial").unwrap();
    let base = |s: &Session| {
        s.current()
            .parts
            .iter()
            .find(|p| p.name == "base__link")
            .unwrap()
            .mesh
            .positions()
            .to_vec()
    };
    let fixed = base(&session);
    let e = session.edit(&settings).unwrap();
    let fresh = Session::with_settings(model, &settings).unwrap();
    assert_eq!(fixed, base(&fresh));
    let rest = fresh.current();
    assert_eq!(e.scene.solve.residuals, rest.scene.solve.residuals);
    assert_eq!(
        e.scene.rotation.residuals_rad,
        rest.scene.rotation.residuals_rad
    );
    assert!(e.scene.solve.max_hard_error_m < 1e-9 && e.scene.rotation.max_error_rad < 1e-9);
    assert_eq!(e.scene.clearances.len(), 66);
    assert_eq!(e.scene.check_f32_clearance(&e.parts).unwrap().len(), 66);
    for (p, q) in e.parts.iter().zip(&rest.parts) {
        assert_eq!(p.mesh.positions(), q.mesh.positions());
    }
    let timeline = clip.bind(&e.parts).unwrap();
    assert_eq!(timeline.linkage_count(), 2);
    let time = 1.73456;
    let posed = timeline.pose(time).unwrap();
    let edited =
        Session::with_settings(model, &[settings[0], settings[1], ("drive", "271.1104deg")])
            .unwrap();
    for (p, q) in posed.iter().zip(&edited.current().parts) {
        assert_eq!(p.name, q.name);
        let center = |part: &axiom_geometry::Part| {
            let b = part.mesh.bounds().unwrap();
            (b.min + b.max) * 0.5
        };
        assert!(center(p).distance(center(q)) < 1e-12, "{}", p.name);
        // Pin meshes spin with the arms in playback. The static model
        // explicitly locks their orientation, so compare only pin centres.
        if p.name.ends_with("__link") {
            for (&v, &w) in p.mesh.positions().iter().zip(q.mesh.positions()) {
                assert!(v.distance(w) < 1e-12, "{}", p.name);
            }
        }
    }
    let expected = timeline.transforms(time).unwrap();
    let rev = session.revision();
    let err = session
        .edit(&[(settings[0].0, "42mm"), ("reachPitch", "5mm")])
        .unwrap_err();
    assert_eq!(err.code, "LINKAGE_UNREACHABLE");
    assert_eq!(session.revision(), rev);
    let now = |s: &Session| {
        clip.bind(&s.current().parts)
            .unwrap()
            .transforms(time)
            .unwrap()
    };
    assert_eq!(expected, now(&session));
    assert!(session.undo());
    let initial = now(&session);
    assert_ne!(initial, expected);
    assert!(session.redo());
    assert_eq!(expected, now(&session));
    session.restore_checkpoint("initial").unwrap();
    assert_eq!(initial, now(&session));
}

#[test]
fn invalid_topologies_do_not_fall_back_to_keyed_motion() {
    let e = Session::new(MODEL).unwrap();
    for change in 0..12 {
        let mut c = Clip::parse(MOTION).unwrap();
        match change {
            0 => c.linkages.reverse(),
            1 => c.linkages[0].output = "Coupler".into(),
            2 => c.linkages[1].pin = "ne".into(),
            3 => c.tracks[3].parent = None,
            4 => c.tracks[2].axis = [0., 0., -1.],
            5 => c.tracks[2].limits = Some([0., 1.]),
            6 => c.tracks[0].keys[0][1] = 5.,
            7 => c.tracks[4].keys = vec![[0., 0.], [1., 0.]],
            8 => c.tracks[4].pivot_part = "nw".into(),
            9 => c.linkages[1].input = "Rocker".into(),
            10 => c.tracks[0].keys[1][1] = 1800.,
            _ => c.linkages[0].pin = "missing".into(),
        }
        assert!(c.bind(&e.current().parts).is_err(), "case {change}");
    }
}

#[test]
fn singular_pose_between_endpoints_is_rejected() {
    let e = Session::with_settings(
        include_str!("../../../examples/rocker.ax"),
        &[("barPitch", "112mm"), ("drive", "115.17deg")],
    )
    .unwrap();
    let clip = Clip::parse(include_str!("../../../examples/rocker.live.json")).unwrap();
    // The only tangent is at 180 degrees, strictly between subdivision knots.
    let Err(message) = clip.bind(&e.current().parts) else {
        panic!("accepted a toggle")
    };
    assert!(message.contains("cannot bound span"), "{message}");
}

#[test]
fn camera_planes_and_floor_enclose_refitted_vertices() {
    use axiom_geometry::Point as V;
    use axiom_render::{Settings, packed::Scene};
    let session = Session::new(include_str!("../../../examples/rocker.ax")).unwrap();
    let e = session.current();
    let tl = Clip::parse(include_str!("../../../examples/rocker.live.json"))
        .unwrap()
        .bind(&e.parts)
        .unwrap();
    let settings = Settings {
        width: 1280,
        height: 720,
        azimuth: -22.,
        elevation: 17.,
        fov: 26.,
        samples: 4,
        ..Default::default()
    };
    let xyz = |v: [f32; 4]| V::new(v[0].into(), v[1].into(), v[2].into());
    for count in [Some(96), None] {
        let fit = tl.framing(count).unwrap();
        assert!(fit.bounds.min.y < -0.0519);
        let scene =
            Scene::with_framing(&e.parts, &e.finishes, &settings, Some(fit.bounds)).unwrap();
        let other = Settings {
            width: 480,
            height: 800,
            azimuth: 67.,
            elevation: 38.,
            quad: true,
            ..settings.clone()
        };
        let cameras = [&settings, &other].map(|opts| scene.camera(opts, 1., [0.; 2], false, false));
        for i in [0, 17, 41, 42, 73, 95] {
            let t = if count.is_some() {
                4. * (f64::from(i) / 96.)
            } else {
                (f64::from(i) + 0.331) / 24.
            };
            let (_, triangles) = scene.pose_buffers(&tl.transforms(t).unwrap()).unwrap();
            for tri in triangles.as_chunks::<10>().0 {
                let origin = xyz(tri[0]);
                for p in [origin, origin + xyz(tri[1]), origin + xyz(tri[2])] {
                    for (cam, n) in cameras.iter().zip([1, 4]) {
                        assert!(p.y > cam[2][0] as f64);
                        for view in cam[4..4 + 4 * n].as_chunks::<4>().0 {
                            let v = p - xyz(view[0]);
                            let depth = v.dot(xyz(view[1]));
                            assert!(depth > 0.);
                            for axis in [xyz(view[2]), xyz(view[3])] {
                                assert!(v.dot(axis).abs() < 0.86 * depth * axis.length_squared());
                            }
                        }
                    }
                }
            }
        }
    }
}
