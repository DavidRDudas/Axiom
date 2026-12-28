use super::*;

/// Uniform, flat setback on all twelve edges of a centered cuboid.
/// Three vertices per corner, indexed by the axis whose face they lie on.
pub fn beveled_box(size: Point, width: f64) -> Result<Mesh> {
    if !size.is_finite() || !width.is_finite() || width <= 0. || size.min_element() <= 2. * width {
        return Err("bevel width must be positive and below half the shortest box side".into());
    }
    let h = size * 0.5;
    let mut points = Vec::with_capacity(24);
    let mut tris = Vec::with_capacity(44);
    for corner in 0..8 {
        for axis in 0..3 {
            let mut p = h - Point::splat(width);
            p[axis] = h[axis];
            for k in 0..3 {
                if corner & (1 << k) == 0 {
                    p[k] = -p[k]
                }
            }
            points.push(p)
        }
    }
    let mut polygon = |ids: &[usize]| {
        for i in 2..ids.len() {
            let mut f = [ids[0], ids[i - 1], ids[i]];
            let [a, b, c] = f.map(|j| points[j]);
            if (b - a).cross(c - a).dot(a) < 0. {
                f.swap(1, 2)
            }
            tris.push(f.map(|j| j as u32))
        }
    };
    for axis in 0..3 {
        let b = (axis + 1) % 3;
        let c = (axis + 2) % 3;
        for mask in [0, 1 << axis] {
            polygon(
                &[
                    mask,
                    mask | (1 << b),
                    mask | (1 << b) | (1 << c),
                    mask | (1 << c),
                ]
                .map(|m| m * 3 + axis),
            );
        }
        for i in 0..8 {
            if i & (1 << axis) == 0 {
                let j = i | (1 << axis);
                polygon(&[3 * i + b, 3 * j + b, 3 * j + c, 3 * i + c]);
            }
        }
    }
    for i in 0..8 {
        polygon(&[3 * i, 3 * i + 1, 3 * i + 2]);
    }
    let mesh = Mesh::new(points, tris)?;
    if !mesh.inspect().passes_basic_checks {
        return Err("bevel collapses at this scale".into());
    }
    Ok(mesh)
}

#[test]
fn flat_bevel() {
    let m = beveled_box(Point::new(1., 2., 3.), 0.125).unwrap();
    let r = m.inspect();
    assert_eq!((r.triangles, r.vertices, r.genus), (44, 24, Some(0)));
    assert!(r.signed_volume < 6. && r.signed_volume > 5.);
    assert!(m.check_intersections().is_ok());
    assert!(beveled_box(Point::ONE, 0.5).is_err());
}
