use axiom_csg::blend_path;
use axiom_geometry::{Mesh, Point, Point2, Rotation, Transform, revolve, sweep};
use std::f64::consts::{FRAC_1_SQRT_2, FRAC_PI_4, TAU};

fn flank(i: i32) -> Point2 {
    let a = 40. * FRAC_1_SQRT_2;
    let (s, c) = (FRAC_PI_4 + 0.02 * f64::from(i.abs())).sin_cos();
    Point2::new(
        38. - a + 40. * c,
        18. + f64::from(i.signum()) * (40. * s - a),
    ) * 0.001
}

fn wheel() -> Vec<Point2> {
    let mut p = vec![Point2::new(0., flank(-14).y)];
    p.extend((-14..=14).map(flank));
    p.push(Point2::new(0., flank(14).y));
    p
}

// Independent of the constructor's diagonals. Split an uneven set of faces
// at interior points, and split one sharp outer edge on both incident faces.
fn irregular(mesh: &Mesh, twist: f64) -> Mesh {
    let mut p: Vec<_> = mesh
        .positions()
        .iter()
        .map(|&q| {
            let angle = (q.y - 0.018) * twist;
            Rotation::from_rotation_y(angle).mul_vec3(q)
        })
        .collect();
    let mut triangles = vec![];
    let high = p.iter().map(|q| q.y).fold(f64::NEG_INFINITY, f64::max);
    let [x, y] = mesh
        .triangles()
        .iter()
        .flat_map(|&[a, b, c]| [[a, b], [b, c], [c, a]])
        .find(|e| {
            e.iter()
                .all(|&v| p[v as usize].y == high && p[v as usize].x > 0.028)
        })
        .unwrap();
    let mid = p.len() as u32;
    p.push(p[x as usize].lerp(p[y as usize], 0.37));
    for (i, &[a, b, c]) in mesh.triangles().iter().enumerate() {
        if let Some([u, v, w]) = [[a, b, c], [b, c, a], [c, a, b]]
            .into_iter()
            .find(|&[u, v, _]| [u, v] == [x, y] || [u, v] == [y, x])
        {
            triangles.extend([[u, mid, w], [mid, v, w]]);
        } else if i % 3 != 0 {
            let center = p.len() as u32;
            p.push(0.2 * p[a as usize] + 0.35 * p[b as usize] + 0.45 * p[c as usize]);
            triangles.extend([[a, b, center], [b, c, center], [c, a, center]]);
        } else {
            triangles.push([a, b, c]);
        }
    }
    Mesh::new(p, triangles).unwrap().with_material(3)
}

#[test]
fn irregular_diagonals_and_an_extra_rail_vertex_preserve_the_seam() {
    let stock = revolve(&wheel(), 96).unwrap();
    for twist in [0., 7.] {
        let input = irregular(&stock, twist);
        let m = blend_path(&input, seed(), LAW).unwrap();
        assert!(m.inspect().watertight);
        assert_eq!(m.inspect().genus, Some(0));
        assert!(m.labels().unwrap().iter().all(|l| l.material == 3));
        for v in input
            .positions()
            .iter()
            .filter(|p| (p.y - 0.018).abs() > 0.0067)
        {
            assert!(m.positions().contains(v));
        }
        let mut reverse = seed();
        reverse[1].z *= -1.;
        let back = blend_path(&input, reverse, LAW).unwrap();
        assert!((back.inspect().signed_volume - m.inspect().signed_volume).abs() < 1e-10);
    }
}

#[test]
fn surface_recovery_refuses_to_cross_a_material_boundary() {
    let m = irregular(&revolve(&wheel(), 96).unwrap(), 0.);
    let mut labels = m.labels().unwrap().to_vec();
    for (tag, tri) in labels.iter_mut().zip(m.triangles()) {
        if tri
            .iter()
            .all(|&i| (m.positions()[i as usize].y - 0.021).abs() < 0.0005)
        {
            tag.material = 17;
        }
    }
    let error = blend_path(&m.with_labels(labels).unwrap(), seed(), LAW).unwrap_err();
    assert!(error.contains("material"), "{error}");
}

fn seed() -> [Point; 2] {
    [0., TAU / 96.].map(|t| Point::new(0.038 * t.cos(), 0.018, -0.038 * t.sin()))
}
const LAW: [f64; 3] = [0.002, 0.006, 0.002];

#[test]
fn tangent_to_both_flanks_after_several_rows_in_either_direction() {
    let mesh = revolve(&wheel(), 96).unwrap().with_material(7);
    let blended = blend_path(&mesh, seed(), LAW).unwrap();
    assert!(blended.labels().unwrap().iter().all(|t| t.material == 7));
    assert_eq!(blended.inspect().genus, Some(0));
    let [a, b] = seed();
    let backwards = blend_path(&mesh, [a, Point::new(b.x, b.y, -b.z)], LAW).unwrap();
    assert!((blended.inspect().signed_volume - backwards.inspect().signed_volume).abs() < 1e-12);
    // Both centers of the original circular flanks are 40/sqrt(2)
    // from the symmetry plane. A radius r tangent internally to each
    // has its center at distance 40-r from both original centers.
    let offset = 40. * FRAC_1_SQRT_2;
    for i in 0..96 {
        let t = TAU * i as f64 / 96.;
        let u = (48 - i32::abs(i - 48)) as f64 / 48.;
        let r = 2. + 4. * u * u * (3. - 2. * u);
        let x = 38. - offset + ((40. - r).powi(2) - offset.powi(2)).sqrt();
        let limit = (offset / (40. - r)).asin();
        for a in [-limit, 0., limit] {
            let d = x + r * a.cos();
            let expected = Point::new(d * t.cos(), 18. + r * a.sin(), -d * t.sin()) * 0.001;
            assert!(
                blended
                    .positions()
                    .iter()
                    .any(|p| p.distance(expected) < 1e-7),
                "{i} {a}"
            );
        }
    }
    // Uncut outer rings retain the original vertices exactly.
    for &p in mesh
        .positions()
        .iter()
        .filter(|p| (p.y - 0.018).abs() > 0.0064)
    {
        assert!(blended.positions().contains(&p));
    }
    let transform =
        Transform::from_rotation_translation(Rotation::from_rotation_x(0.73), Point::splat(0.08));
    let rotated = blend_path(
        &mesh.transformed(transform).unwrap(),
        seed().map(|p| transform.transform_point3(p)),
        LAW,
    )
    .unwrap();
    assert_eq!(rotated.triangles(), blended.triangles());
    assert!(
        blended
            .positions()
            .iter()
            .zip(rotated.positions())
            .all(|(a, b)| transform.transform_point3(*a).distance(*b) < 1e-9)
    );
}

#[test]
fn planar_cap_and_sharp_boundary() {
    let mut p = wheel();
    p.truncate(16);
    p.push(Point2::new(0., 0.018));
    let mesh = revolve(&p, 96).unwrap();
    let m = blend_path(&mesh, seed(), [0.001, 0.003, 0.001]).unwrap();
    assert!(m.inspect().signed_volume < mesh.inspect().signed_volume);
    assert!(m.positions().iter().all(|p| p.y <= 0.018 + 1e-12));
    let mesh = revolve(&wheel(), 96).unwrap();
    let message = blend_path(&mesh, seed(), [0.002, 0.010, 0.002]).unwrap_err();
    assert!(message.contains("support") && message.contains("section"));
}

#[test]
fn open_bent_rail_trims_both_planar_ends() {
    let mut profile = wheel();
    for p in &mut profile {
        *p -= Point2::new(0.020, 0.018);
    }
    let centers: Vec<_> = (0..17)
        .map(|i| {
            let t = (i as f64 - 2.).max(0.);
            Point::new(
                i as f64 * 8. - 64.,
                4. * (1. - (0.31 * t).cos()),
                2. * ((0.25 * t).cos() - 1.),
            ) * 0.001
        })
        .collect();
    let stock = sweep(&profile, &centers).unwrap();
    let mut seed = [-0.064, -0.056].map(|x| Point::new(x, 0.018, 0.));
    let part = blend_path(&stock, seed, [0.002, 0.006, 0.003]).unwrap();
    seed.reverse();
    let other = blend_path(&stock, seed, [0.003, 0.006, 0.002]).unwrap();
    assert!(
        part.inspect().watertight && part.inspect().signed_volume < stock.inspect().signed_volume
    );
    assert!((part.inspect().signed_volume - other.inspect().signed_volume).abs() < 1e-10);
    assert!(
        part.positions()
            .iter()
            .filter(|p| (p.x + 0.064).abs() < 1e-10)
            .count()
            > 40
    );
}
