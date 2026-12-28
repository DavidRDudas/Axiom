use axiom_game::{Collision, Options, build, build_checked};
use axiom_geometry::{
    Mesh, Palette, Part, Pattern, Point as V, Surface, Texture, Transform, cuboid, torus,
};
fn part(name: &str, mesh: Mesh) -> Part {
    Part {
        name: name.into(),
        mesh,
    }
}
fn opts() -> Options {
    Options {
        textures: 128,
        lods: 1,
        ao: 0,
        ..Default::default()
    }
}
#[test]
fn read_back_pbr_and_lods() {
    let src = [part(
        "loop",
        torus(0.7, 0.2, 48, 24).unwrap().with_material(1),
    )];
    let mut surface = Surface::swatch(1);
    surface.texture = Some(Texture {
        kind: Pattern::Wood,
        scale_m: 0.07,
        second: V::ONE,
    });
    let colors = Palette::from([(1, surface)]);
    let o = Options {
        triangles: 860,
        lods: 3,
        ao: 4,
        sockets: vec![("attach".into(), "loop".into())],
        ..opts()
    };
    let asset = build(&src, &colors, &o).unwrap();
    assert_eq!(build(&src, &colors, &o).unwrap().bytes, asset.bytes);
    let glb = gltf::Gltf::from_slice(&asset.bytes).unwrap();
    assert_eq!(glb.default_scene().unwrap().name(), Some("LOD0"));
    assert_eq!(glb.scenes().count(), 4);
    let bin = glb.blob.as_deref().unwrap();
    for (level, scene) in glb.scenes().take(3).enumerate() {
        let info = &asset.report["levels"][level];
        let mut nodes = scene.nodes();
        let part = nodes.next().unwrap().mesh().unwrap();
        assert_eq!(nodes.next().unwrap().name(), Some("attach"));
        let prim = part.primitives().next().unwrap();
        let r = prim.reader(|_| Some(bin));
        let triangles = r.read_indices().unwrap().into_u32().count() / 3;
        assert_eq!(triangles as u64, info["triangles"].as_u64().unwrap());
        assert!(triangles <= 860 >> level);
        assert!(info["uv"]["coverage"].as_f64().unwrap() > 0.);
        let uv: Vec<_> = r.read_tex_coords(0).unwrap().into_f32().collect();
        assert!(uv.iter().flatten().all(|v| (0.0..=1.).contains(v)));
        assert_eq!(uv.len(), r.read_positions().unwrap().count());
        for (a, b) in r.read_normals().unwrap().zip(r.read_tangents().unwrap()) {
            let n = V::from(a.map(f64::from));
            let t = V::new(b[0] as f64, b[1] as f64, b[2] as f64);
            assert!(n.dot(t).abs() < 1e-5 && (t.length() - 1.).abs() < 1e-5 && b[3] == 1.);
        }
    }
    assert_eq!(glb.images().count(), 9);
    let mut images = vec![];
    for im in glb.images() {
        let gltf::image::Source::View { view, .. } = im.source() else {
            panic!()
        };
        let src = std::io::Cursor::new(&bin[view.offset()..view.offset() + view.length()]);
        let mut png = png::Decoder::new(src).read_info().unwrap();
        let mut pixels = vec![0; png.output_buffer_size().unwrap()];
        let info = png.next_frame(&mut pixels).unwrap();
        assert_eq!((info.width, info.height), (128, 128));
        images.push(pixels);
    }
    // On smooth tori, modest deviations change tangent X/Y before the encoded Z changes.
    let normals = images[1].as_chunks::<3>().0;
    assert!(
        normals
            .iter()
            .filter(|p| p[0].abs_diff(128) > 4 || p[1].abs_diff(128) > 4)
            .count()
            > 50
    );
    for &rgb in normals {
        let n = V::from(rgb.map(|v| f64::from(v) / 127.5 - 1.));
        assert!((n.length() - 1.).abs() < 0.008 && n.z >= 0.);
    }
    assert!(images[2].as_chunks::<3>().0.iter().any(|x| x[0] < 255));
    assert!(
        images[0]
            .as_chunks::<3>()
            .0
            .iter()
            .map(|x| x[0])
            .collect::<std::collections::BTreeSet<_>>()
            .len()
            > 15
    );
}
#[test]
fn instance_budget_and_rejection() {
    let cube = cuboid(V::ONE).unwrap();
    let p = [
        part("a", cube.clone()),
        part(
            "b",
            cube.transformed(Transform::from_translation(2. * V::X))
                .unwrap(),
        ),
    ];
    let mut o = Options {
        triangles: 24,
        instances: true,
        collision: Collision::None,
        lods: 4,
        ..opts()
    };
    let a = build(&p, &Palette::new(), &o).unwrap();
    assert_eq!(a.report["levels"][0]["stored_triangles"], 12);
    assert_eq!(a.report["levels"][0]["triangles"], 24);
    assert_eq!(a.report["levels"].as_array().unwrap().len(), 1);
    let g = gltf::Gltf::from_slice(&a.bytes).unwrap();
    assert_eq!(g.meshes().count(), 1);
    assert_eq!(g.nodes().count(), 2);
    assert!(
        build_checked(&p, &Palette::new(), &o, |_| Err(
            "clearance violation".into()
        ))
        .is_err()
    );
    o.triangles = 23;
    assert!(build(&p, &Palette::new(), &o).is_err());
    o.triangles = 24;
    o.textures = 100;
    assert!(build(&p, &Palette::new(), &o).is_err());
}
#[test]
fn mixed_slots_static_collision_and_empty_rejection() {
    let m = cuboid(V::ONE).unwrap().labeled("box");
    let mut labels = m.labels().unwrap().to_vec();
    labels[0].material = 9;
    let p = part("box", m.with_labels(labels).unwrap());
    let o = Options {
        collision: Collision::Mesh,
        ..opts()
    };
    let out = build(&[p], &Palette::new(), &o).unwrap();
    let g = gltf::Gltf::from_slice(&out.bytes).unwrap();
    assert_eq!(g.meshes().next().unwrap().primitives().count(), 2);
    assert_eq!(out.report["collision"]["triangles"], 12);
    assert!(build(&[], &Palette::new(), &o).is_err());
}

#[test]
fn sampled_cap_rejects_unreachable_lod0_and_limits_later_drift() {
    let source = [part(
        "terrain",
        axiom_geometry::beveled_box(V::new(21.83, 0.29, 18.83), 0.072).unwrap(),
    )];
    let o = Options {
        max_error_m: Some(0.04),
        lods: 3,
        ..opts()
    };
    let game = build(&source, &Palette::new(), &o).unwrap();
    for level in game.report["levels"].as_array().unwrap() {
        assert!(level["max_lod_to_source_sample_m"].as_f64().unwrap() <= 0.04);
        assert!(level["max_source_to_lod_sample_m"].as_f64().unwrap() <= 0.04);
    }
    let ring = [part("loop", torus(1., 0.3, 32, 16).unwrap())];
    let impossible = Options {
        triangles: 128,
        max_error_m: Some(1e-5),
        ..opts()
    };
    assert!(build(&ring, &Palette::new(), &impossible).is_err());
}

#[test]
fn articulated_mesh_hierarchy_survives_lod_and_glb_roundtrip() {
    let parts = [
        part("root_arm", torus(0.7, 0.2, 32, 16).unwrap()),
        part("follower", cuboid(V::ONE).unwrap()),
    ];
    let clip=axiom_game::motion::Clip::parse(r#"{"name":"test","tracks":[
    {"name":"shoulder","axis":[0,1,0],"pivot_part":"root_arm","members":["root_arm"],"keys":[[0,0],[2,360]]},
    {"name":"elbow","parent":"shoulder","axis":[1,0,0],"pivot_part":"follower","members":["follower"],"keys":[[0,0],[1,45],[2,0]]}
    ]}"#).unwrap();
    let options = Options {
        lods: 2,
        triangles: 900,
        collision: Collision::None,
        instances: true,
        ..opts()
    };
    let asset =
        axiom_game::build_with_motion(&parts, &Palette::default(), &options, Some(&clip), |_| {
            Ok(())
        })
        .unwrap();
    let glb = gltf::Gltf::from_slice(&asset.bytes).unwrap();
    assert_eq!(glb.scenes().count(), 2);
    let animation = glb.animations().next().unwrap();
    assert_eq!(animation.channels().count(), 4);
    assert_eq!(animation.samplers().count(), 2);
    for scene in glb.scenes() {
        assert_eq!(scene.nodes().count(), 1);
        let shoulder = scene.nodes().next().unwrap();
        assert_eq!(shoulder.name(), Some("shoulder"));
        let elbow = shoulder
            .children()
            .next()
            .unwrap()
            .children()
            .find(|n| n.name() == Some("elbow"))
            .unwrap();
        assert_eq!(
            elbow
                .children()
                .next()
                .unwrap()
                .children()
                .next()
                .unwrap()
                .name(),
            Some("follower")
        );
        for node in [shoulder, elbow] {
            assert!(
                animation
                    .channels()
                    .any(|c| c.target().node().index() == node.index())
            );
        }
    }
}

#[test]
fn weighted_skin_is_present_and_normalized_on_both_levels() {
    let parts = [part("hose", torus(0.7, 0.2, 32, 16).unwrap())];
    let clip=axiom_game::motion::Clip::parse(r#"{"name":"arm","tracks":[
    {"name":"root","pivot_part":"hose","members":[],"axis":[0,0,1],"keys":[[0,0],[1,40]]},
    {"name":"child","parent":"root","pivot_part":"hose","members":[],"axis":[0,0,1],"keys":[[0,0],[1,-40]]}],
    "skins":[{"part":"hose","axis":[1,0,0],"stops":[[-0.5,"root"],[0.5,"child"]]}]}"#).unwrap();
    let mut options = Options {
        lods: 2,
        triangles: 900,
        collision: Collision::None,
        instances: false,
        ..opts()
    };
    let build = |o: &Options| {
        axiom_game::build_with_motion(&parts, &Palette::new(), o, Some(&clip), |_| Ok(()))
    };
    let asset = build(&options).unwrap();
    let glb = gltf::Gltf::from_slice(&asset.bytes).unwrap();
    let bin = glb.blob.as_deref().unwrap();
    assert_eq!(glb.skins().count(), 2);
    for scene in glb.scenes() {
        let node = scene.nodes().find(|n| n.skin().is_some()).unwrap();
        let skin = node.skin().unwrap();
        assert_eq!(skin.joints().count(), 2);
        assert_eq!(
            skin.reader(|_| Some(bin))
                .read_inverse_bind_matrices()
                .unwrap()
                .count(),
            2
        );
        let p = node.mesh().unwrap().primitives().next().unwrap();
        let reader = p.reader(|_| Some(bin));
        let mut blended = 0;
        for (j, w) in reader
            .read_joints(0)
            .unwrap()
            .into_u16()
            .zip(reader.read_weights(0).unwrap().into_f32())
        {
            assert!(j.into_iter().all(|k| k < 2));
            assert_eq!(w.iter().sum::<f32>(), 1.);
            if w[0] * w[1] > 0. {
                blended += 1
            }
        }
        assert!(blended > 10);
    }
    options.instances = true;
    assert!(build(&options).is_err());
}
