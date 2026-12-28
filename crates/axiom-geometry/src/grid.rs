//! Solid sampled height grid. Rows follow +Z, columns follow +X.
use super::*;

/// (nx+1) by (nz+1) vertex heights, nx by nz top materials. Origin is the
/// minimum X,Z corner. All cells split along the same low-low to high-high diagonal.
pub fn height_grid(
    nx: usize,
    nz: usize,
    pitch: f64,
    h: &[f64],
    slots: &[u32],
    side: u32,
) -> Result<Mesh> {
    if !(1..=480).contains(&nx)
        || !(1..=480).contains(&nz)
        || h.len() != (nx + 1) * (nz + 1)
        || slots.len() != nx * nz
    {
        return Err(
            "height grid needs 1..480 cells per axis, (nx+1)(nz+1) heights and nx*nz materials"
                .into(),
        );
    }
    if !(1e-8..=1e9).contains(&pitch) || h.iter().any(|v| !(1e-8..=1e9).contains(v)) {
        return Err("grid pitch and heights must be finite and positive in 1e-8..1e9 m".into());
    }
    let stride = h.len() as u32;
    let mut p = Vec::with_capacity(h.len() * 2);
    for (i, &y) in h.iter().enumerate() {
        p.push(Point::new(
            (i % (nx + 1)) as f64 * pitch,
            y,
            (i / (nx + 1)) as f64 * pitch,
        ));
    }
    p.extend_from_within(..);
    for v in &mut p[h.len()..] {
        v.y = 0.;
    }
    let mut faces = Vec::with_capacity(4 * (nx * nz + nx + nz));
    let mut labels = Vec::with_capacity(faces.capacity());
    let source: Arc<str> = Arc::from("");
    let mut pair = |a, b, material| {
        for t in [a, b] {
            labels.push(FaceLabel {
                source: source.clone(),
                face: faces.len() as u32,
                material,
                other_faces: vec![],
            });
            faces.push(t);
        }
    };
    for z in 0..nz {
        for x in 0..nx {
            let a = (z * (nx + 1) + x) as u32;
            let b = a + 1;
            let d = a + (nx + 1) as u32;
            let c = d + 1;
            pair([a, d, c], [a, c, b], slots[z * nx + x]);
            pair(
                [a + stride, c + stride, d + stride],
                [a + stride, b + stride, c + stride],
                side,
            );
            for (u, v, boundary) in [
                (a, d, x == 0),
                (d, c, z + 1 == nz),
                (c, b, x + 1 == nx),
                (b, a, z == 0),
            ] {
                if boundary {
                    pair([v, u, u + stride], [v, u + stride, v + stride], side);
                }
            }
        }
    }
    Mesh::new(p, faces)?.with_labels(labels)
}

#[test]
fn affine_volume_and_orientation() {
    let m = height_grid(2, 1, 0.5, &[1., 2., 3., 2., 3., 4.], &[7, 8], 9).unwrap();
    let r = m.inspect();
    assert!(r.passes_basic_checks && r.euler == 2);
    m.check_intersections().unwrap();
    assert!((r.signed_volume - 1.25).abs() < 1e-12);
    let labels = m.labels().unwrap();
    for slot in [7, 8] {
        assert_eq!(labels.iter().filter(|l| l.material == slot).count(), 2);
    }
    assert!(height_grid(1, 1, 1., &[0.; 4], &[2], 3).is_err());
    assert!(height_grid(usize::MAX, 1, 1., &[], &[], 0).is_err());
}
