//! Independent on-disk readers and a separate oriented edge and volume audit.
use serde_json::json;
use std::{collections::BTreeSet, env};

fn main() {
    let args: Vec<_> = env::args().collect();
    assert_eq!(args.len(), 3, "verify file.glb file.obj");
    let glb = gltf::Gltf::open(&args[1]).unwrap();
    let (models, _) = tobj::load_obj(
        &args[2],
        &tobj::LoadOptions {
            single_index: true,
            triangulate: true,
            ..Default::default()
        },
    )
    .unwrap();
    let scene = glb.default_scene().unwrap();
    assert_eq!(models.len(), scene.nodes().count());
    assert!(!models.is_empty());
    let mut reports = vec![];
    for (model, node) in models.iter().zip(scene.nodes()) {
        assert_eq!(Some(model.name.as_str()), node.name());
        let mesh = node.mesh().unwrap();
        assert_eq!(mesh.primitives().count(), 1);
        let prim = mesh.primitives().next().unwrap();
        assert_eq!(prim.mode(), gltf::mesh::Mode::Triangles);
        let reader = prim.reader(|b| {
            assert_eq!(b.index(), 0);
            glb.blob.as_deref()
        });
        let pts = reader.read_positions().unwrap().collect::<Vec<_>>();
        let ids = reader
            .read_indices()
            .unwrap()
            .into_u32()
            .collect::<Vec<_>>();
        let obj = &model.mesh;
        assert_eq!(ids.len(), obj.indices.len());
        assert_eq!(ids.len() % 3, 0);
        let mut max_error = 0_f64;
        let mut edges = BTreeSet::new();
        let mut volume = 0.;
        for (&i, &j) in ids.iter().zip(&obj.indices) {
            let p = pts[i as usize];
            let mut d = 0.;
            for (k, &v) in p.iter().enumerate() {
                let q = obj.positions[3 * j as usize + k];
                assert_eq!(q as f32, v);
                d += (q - v as f64).powi(2);
            }
            max_error = max_error.max(d.sqrt());
        }
        for tri in ids.as_chunks::<3>().0.iter() {
            for k in 0..3 {
                assert!(edges.insert((tri[k], tri[(k + 1) % 3])));
            }
            let [a, b, c] = [0, 1, 2].map(|k| pts[tri[k] as usize].map(f64::from));
            volume += (a[0] * (b[1] * c[2] - b[2] * c[1])
                + a[1] * (b[2] * c[0] - b[0] * c[2])
                + a[2] * (b[0] * c[1] - b[1] * c[0]))
                / 6.;
        }
        for &(i, j) in &edges {
            assert!(edges.contains(&(j, i)));
        }
        assert!(volume > 0.);
        let faces = ids.len() / 3;
        reports.push(json!({"object":model.name,"vertices":pts.len(),"triangles":faces,
            "euler":(pts.len()+faces) as i64-(edges.len()/2) as i64,
            "signed_volume_m3":volume,"max_position_error_m":max_error,"all_directed_edges_paired":true,
            "all_glb_corners_match_rounded_obj":true}));
    }
    println!("{}", serde_json::to_string_pretty(&reports).unwrap());
}
