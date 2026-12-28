//! Sample the imported Babylon geometry and world matrices from benchmarks/game/relay.mjs.
use axiom_geometry::{Bvh, Mesh, Point, Transform};
use serde::Deserialize;
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Deserialize)]
struct Pair {
    left: [String; 1],
    right: [String; 1],
    minimum_m: f64,
}
#[derive(Deserialize)]
struct Part {
    positions: Vec<[f64; 3]>,
    faces: Vec<[u32; 3]>,
    matrices: Vec<[f64; 16]>,
}
#[derive(Deserialize)]
struct Audit {
    parts: BTreeMap<String, Part>,
    groups: Vec<Pair>,
    times_s: Vec<f64>,
}
fn main() {
    let Audit {
        parts,
        groups,
        times_s,
    } = serde_json::from_reader(std::io::stdin().lock()).unwrap();
    assert!(matches!(parts.len(), 7 | 8 | 12));
    assert_eq!(groups.len(), parts.len() * (parts.len() - 1) / 2);
    assert_eq!(times_s.len(), 50);
    let mut seen = BTreeSet::new();
    let mut distance = f64::INFINITY;
    let mut margin = f64::INFINITY;
    let mut closest = None;
    for g in &groups {
        let mut pair = [&g.left[0], &g.right[0]];
        pair.sort();
        assert!(pair[0] != pair[1] && g.minimum_m > 0. && seen.insert(pair));
    }
    for (k, t) in times_s.iter().enumerate() {
        let meshes: BTreeMap<_, _> = parts
            .iter()
            .map(|(name, p)| {
                assert_eq!(p.matrices.len(), times_s.len());
                let m = p.matrices[k];
                let x = Transform::from_cols_array(&[
                    m[0], m[1], m[2], m[4], m[5], m[6], m[8], m[9], m[10], m[12], m[13], m[14],
                ]);
                let points = p
                    .positions
                    .iter()
                    .map(|&v| x.transform_point3(Point::from(v)).as_vec3().as_dvec3())
                    .collect();
                let mesh = Mesh::new(points, p.faces.clone()).unwrap();
                let report = mesh.inspect();
                assert!(report.passes_basic_checks, "{name} at {t}: {report:?}");
                (name, mesh)
            })
            .collect();
        let bvh: BTreeMap<_, _> = meshes
            .iter()
            .map(|(&name, m)| (name, Bvh::new(m)))
            .collect();
        for g in &groups {
            let (a, b) = (&g.left[0], &g.right[0]);
            let d = bvh[a]
                .proximity(&bvh[b], 2_000_000)
                .unwrap()
                .solid_distance_m;
            assert!(d >= g.minimum_m, "{a}/{b} gap {d} at {t} s");
            distance = distance.min(d);
            if d - g.minimum_m < margin {
                margin = d - g.minimum_m;
                closest =
                    Some(json!({"pair":[a,b],"time_s":t,"distance_m":d,"minimum_m":g.minimum_m}));
            }
        }
    }
    println!(
        "{}",
        json!({"times_s":times_s,"pairs":seen.len(),"pair_samples":groups.len()*times_s.len(),
        "minimum_gap_m":distance,"minimum_margin_m":margin,"least_margin":closest})
    );
}
