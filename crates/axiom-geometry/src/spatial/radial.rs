//! Certify embedding by radial projection onto a sphere. No primitive tags.
//! On a closed oriented two-manifold, strict outward orientation gives every
//! face positive local degree. The two sides of each edge cover opposite
//! sides of its image. At a vertex the link winds a positive number of times.
//! Thus one generic ray with degree one rules out even boundary coincidences.
use super::*;

// Specialize the same degree test when the submitted vertices and the
// entire triangle array match a box or two aligned fans. Each pair of
// upright wall triangles then has the same projected edge determinant.
fn aligned(mesh: &Mesh, bounds: Bounds, c: Point) -> bool {
    let p = mesh.positions();
    let t = mesh.triangles();
    let Bounds { min, max } = bounds;
    if !min.cmplt(c).all() || !c.cmplt(max).all() {
        return false;
    }
    if p.len() == 8 && t == primitive::BOX_FACES {
        return p
            .iter()
            .enumerate()
            .all(|(i, v)| (0..3).all(|k| v[k] == if i & (1 << k) == 0 { min[k] } else { max[k] }));
    }
    let n = t.len() / 4;
    if n < 3
        || p.len() != 2 * n + 2
        || p[0].y != min.y
        || p[2 * n + 1].y != max.y
        || t[n - 1][0] != 0
        || t[n][0] == 0
        || !topology::regular::matches(t, p.len())
    {
        return false;
    }
    let uv = |v: Point| Point2::new(v.z, v.x);
    let o = uv(p[0]);
    if o != uv(p[2 * n + 1]) || o != uv(c) {
        return false;
    }
    let mut a = uv(p[n]);
    let mut wraps = 0;
    for i in 1..=n {
        let b = uv(p[i]);
        if p[i].y != min.y
            || p[i + n].y != max.y
            || b != uv(p[i + n])
            || predicate::turn(o, a, b) <= 0.
        {
            return false;
        }
        // Positive sector angles below pi. Count crossings of the
        // positive horizontal half-ray, including its initial endpoint.
        wraps += usize::from(a.y <= o.y && o.y < b.y);
        a = b;
    }
    wraps == 1
}

pub(super) fn certify(mesh: &Mesh) -> Option<IntersectionScan> {
    let report = &mesh.component_report().0;
    if !report.passes_basic_checks || report.components != 1 || report.genus != Some(0) {
        return None;
    }
    let bounds = report.bounds?;
    let center = (bounds.min + bounds.max) * 0.5;
    // Leave ample exponent range for the adaptive predicates, including
    // products of the least significant bits of three coordinates.
    if mesh
        .positions
        .iter()
        .chain([&center])
        .any(|p| p.to_array().iter().any(|x| *x != 0. && x.abs() < 1e-60))
    {
        return None;
    }
    let complete = IntersectionScan {
        complete: true,
        budget: DEFAULT_SCAN_BUDGET,
        work: report.triangles,
        certificate: Some("radial_degree_one"),
        ..Default::default()
    };
    if aligned(mesh, bounds, center) {
        return Some(complete);
    }
    let mut crossings = 0;
    for t in mesh.triangles.iter() {
        let [a, b, c] = t.map(|i| mesh.positions[i as usize]);
        if predicate::side(a, b, c, center) <= 0. {
            return None;
        }
        // A closed YZ interval also includes vertex/edge hits. Count those
        // with the same half-open tie rule as the containment ray.
        if a.y.min(b.y).min(c.y) <= center.y
            && center.y <= a.y.max(b.y).max(c.y)
            && a.z.min(b.z).min(c.z) <= center.z
            && center.z <= a.z.max(b.z).max(c.z)
            && predicate::ray_crossing(center, [a, b, c])
        {
            crossings += 1;
            if crossings > 1 {
                return None;
            }
        }
    }
    (crossings == 1).then_some(complete)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generic_screens_agree_on_closed_surfaces_and_rounded_coordinates() {
        for n in [3, 4, 5, 13, 32, 63, 96] {
            for m in [
                cylinder(0.5, 1., n).unwrap(),
                cone(1., 2., n).unwrap(),
                sphere(1., n, 13).unwrap(),
            ] {
                let rounded = m
                    .with_positions(m.positions.iter().map(|p| p.as_vec3().as_dvec3()).collect())
                    .unwrap();
                for candidate in [&m, &rounded] {
                    let s = candidate.intersection_scan(DEFAULT_SCAN_BUDGET);
                    let full = Bvh::new(candidate).scan_all(DEFAULT_SCAN_BUDGET);
                    assert_eq!(candidate.inspect(), *candidate.topology().report());
                    assert!(
                        full.complete
                            && full.suspect_pairs == 0
                            && s.complete
                            && s.suspect_pairs == 0
                    );
                    if n >= 5 {
                        assert_eq!(s.certificate, Some("radial_degree_one"));
                    }
                }
            }
        }
    }

    #[test]
    fn aligned_requires_corresponding_corners_and_walls() {
        for m in [
            cuboid(Point::splat(2.)).unwrap(),
            cylinder(1., 2., 24).unwrap(),
        ] {
            assert!(aligned(&m, m.bounds().unwrap(), Point::ZERO));
            let mut positions = m.positions().to_vec();
            positions[1].x -= 0.01;
            let edited = m.with_positions(positions).unwrap();
            assert!(!aligned(&edited, edited.bounds().unwrap(), Point::ZERO));
            let full = Bvh::new(&edited).scan_all(DEFAULT_SCAN_BUDGET);
            let default = edited.intersection_scan(DEFAULT_SCAN_BUDGET);
            assert_eq!(
                (default.complete, default.suspect_pairs),
                (full.complete, full.suspect_pairs)
            );
        }
    }

    #[test]
    fn double_cover_has_outward_faces_but_fails_degree_check() {
        let m = cylinder(1., 1., 16).unwrap();
        let mut pos = m.positions().to_vec();
        for base in [1, 17] {
            for j in 0..16 {
                pos[base + j] = m.positions()[base + 2 * j % 16];
            }
        }
        let twice = m.with_positions(pos).unwrap();
        assert!(twice.inspect().passes_basic_checks);
        assert!(twice.triangles.iter().all(|t| {
            let [a, b, c] = t.map(|v| twice.positions[v as usize]);
            predicate::side(a, b, c, Point::ZERO) > 0.
        }));
        assert!(certify(&twice).is_none());
        let full = Bvh::new(&twice).scan_all(DEFAULT_SCAN_BUDGET);
        assert!(full.suspect_pairs > 0);
        assert_eq!(twice.intersection_scan(DEFAULT_SCAN_BUDGET), full);
        assert!(certify(&torus(1., 0.3, 16, 8).unwrap()).is_none());
    }
}
