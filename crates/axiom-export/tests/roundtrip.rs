use axiom_export::*;
use axiom_geometry::*;
use std::io::Cursor;
#[test]
fn pbr_and_emission_survive_export() {
    let p = Part {
        name: "diffuser".into(),
        mesh: cuboid(Point::ONE).unwrap().with_material(5),
    };
    let s = Surface {
        glass: None,
        texture: None,
        color: Point::new(1., 0.5, 0.25),
        metallic: 0.125,
        roughness: 0.375,
        emission: 6.,
    };
    let bytes = glb_with_finishes(&[p], &Palette::from([(5, s)]))
        .unwrap()
        .bytes;
    let gltf = gltf::Gltf::from_slice(&bytes).unwrap();
    let m = gltf.materials().next().unwrap();
    assert_eq!(m.pbr_metallic_roughness().metallic_factor(), 0.125);
    assert_eq!(m.pbr_metallic_roughness().roughness_factor(), 0.375);
    assert_eq!(m.emissive_factor(), [1., 0.5, 0.25]);
    let header = gltf::binary::Glb::from_slice(&bytes).unwrap();
    let json: serde_json::Value = serde_json::from_slice(&header.json).unwrap();
    assert_eq!(
        json["materials"][0]["extensions"]["KHR_materials_emissive_strength"]["emissiveStrength"],
        6.
    );
}
#[test]
fn glb_face_metadata() {
    let part = Part {
        name: "part".into(),
        mesh: cuboid(Point::ONE)
            .unwrap()
            .labeled("block")
            .with_material(7),
    };
    let data = glb(&[part]).unwrap();
    let decoded = gltf::Gltf::from_slice(&data.bytes).unwrap();
    let material = decoded
        .meshes()
        .next()
        .unwrap()
        .primitives()
        .next()
        .unwrap()
        .material();
    assert_eq!(material.name(), Some("slot_7"));
    assert_eq!(material.pbr_metallic_roughness().metallic_factor(), 0.);
    let glb = gltf::binary::Glb::from_slice(&data.bytes).unwrap();
    let doc: serde_json::Value = serde_json::from_slice(&glb.json).unwrap();
    let extra = &doc["meshes"][0]["extras"];
    assert_eq!(extra["axiomSources"]["block"], 0);
    assert_eq!(extra["axiomFaces"][11], serde_json::json!([0, 11, 7, []]));
}

#[test]
fn readers_agree_on_every_triangle() {
    let parts = [
        Part {
            name: "hub".into(),
            mesh: cylinder(0.13, 0.1, 18).unwrap(),
        },
        Part {
            name: "rim".into(),
            mesh: torus(0.2, 0.02, 32, 12).unwrap(),
        },
    ];
    let data = glb(&parts).unwrap();
    assert_eq!(data.bytes, glb(&parts).unwrap().bytes);
    let file = gltf::Gltf::from_slice(&data.bytes).unwrap();
    let nodes = file.default_scene().unwrap().nodes().collect::<Vec<_>>();
    let obj_data = obj(&parts).unwrap();
    let (models, _) = tobj::load_obj_buf(
        &mut Cursor::new(obj_data.bytes),
        &tobj::LoadOptions {
            single_index: true,
            triangulate: true,
            ..Default::default()
        },
        |_| unreachable!(),
    )
    .unwrap();
    assert_eq!((nodes.len(), models.len()), (parts.len(), parts.len()));
    for (i, part) in parts.iter().enumerate() {
        assert_eq!(nodes[i].name(), Some(part.name.as_str()));
        assert_eq!(models[i].name, part.name);
        let prim = nodes[i].mesh().unwrap().primitives().next().unwrap();
        let reader = prim.reader(|_| file.blob.as_deref());
        let pts: Vec<_> = reader
            .read_positions()
            .unwrap()
            .map(|p| Point::from_array(p.map(f64::from)))
            .collect();
        let ids: Vec<_> = reader.read_indices().unwrap().into_u32().collect();
        assert_eq!(ids, part.mesh.triangles().as_flattened());
        let obj = &models[i].mesh;
        assert_eq!(obj.indices.len(), ids.len());
        for (&a, &b) in ids.iter().zip(&obj.indices) {
            let p = part.mesh.positions()[a as usize];
            assert!(p.distance(pts[a as usize]) <= data.max_position_error_m);
            let offset = b as usize * 3;
            assert_eq!(p, Point::from_slice(&obj.positions[offset..]));
        }
    }
}
#[test]
fn fail_before_exporting_invalid_or_lossy_solid() {
    let mut p = Part {
        name: "tiny".into(),
        mesh: cuboid(Point::ONE)
            .unwrap()
            .transformed(Transform::from_translation(Point::splat(1e10)))
            .unwrap(),
    };
    assert!(glb(&[p.clone()]).is_err());
    assert!(obj(&[p.clone()]).is_ok());
    p.mesh = Mesh::new(vec![Point::ZERO], vec![[0; 3]]).unwrap();
    assert!(obj(&[p]).is_err());
}

#[test]
fn mixed_precision_preserves_the_exact_prefix_and_face_order() {
    let base = cuboid(Point::ONE).unwrap();
    let exact = Part {
        name: "exact".into(),
        mesh: base.clone(),
    };
    assert_eq!(
        glb(std::slice::from_ref(&exact))
            .unwrap()
            .max_position_error_m,
        0.
    );
    // Move just one corner by less than half an f32 ulp. Check the
    // transition at every possible prefix length, including the last corner.
    for index in 0..base.positions().len() {
        let mut positions = base.positions().to_vec();
        positions[index].x += 1e-9;
        let delta = positions[index].distance(base.positions()[index]);
        let changed = Part {
            name: "changed".into(),
            mesh: base.with_positions(positions).unwrap(),
        };
        let encoded = glb(&[exact.clone(), changed]).unwrap();
        assert_eq!(encoded.max_position_error_m, delta);
        let decoded = gltf::Gltf::from_slice(&encoded.bytes).unwrap();
        let scene = decoded.default_scene().unwrap();
        assert_eq!(
            scene.nodes().map(|n| n.name().unwrap()).collect::<Vec<_>>(),
            ["exact", "changed"]
        );
        for mesh in decoded.meshes() {
            let prim = mesh.primitives().next().unwrap();
            let reader = prim.reader(|_| decoded.blob.as_deref());
            assert_eq!(
                reader
                    .read_positions()
                    .unwrap()
                    .map(|p| Point::from_array(p.map(f64::from)))
                    .collect::<Vec<_>>(),
                base.positions()
            );
            assert_eq!(
                reader
                    .read_indices()
                    .unwrap()
                    .into_u32()
                    .collect::<Vec<_>>(),
                base.triangles().as_flattened()
            );
        }
    }
}
