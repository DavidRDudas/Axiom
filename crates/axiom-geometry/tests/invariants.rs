use axiom_geometry::*;
use proptest::{prop_assert, test_runner::TestRunner};

#[test]
fn primitives_and_half_edges() {
    for (m, g) in [
        (cuboid(Point::ONE), 0),
        (sphere(1., 24, 12), 0),
        (cylinder(1., 2., 24), 0),
        (cone(1., 3., 48), 0),
        (torus(2., 1., 32, 16), 1),
    ] {
        let m = m.unwrap();
        let graph = m.topology();
        let r = graph.report();
        assert!(r.passes_basic_checks, "{r:?}");
        assert_eq!(r.genus, Some(g));
        assert_eq!(r.components, 1);
        for i in 0..3 * r.triangles as u32 {
            let twin = graph.twin(i).unwrap();
            assert_eq!(graph.twin(twin), Some(i));
            assert_eq!(graph.origin(twin), graph.origin(HalfEdges::next(i)));
        }
        assert_eq!(graph.neighbors(0).count(), 3);
    }
}

#[test]
fn analytic_measures() {
    use std::f64::consts::PI;
    for (m, expected) in [
        (sphere(1., 96, 48), 4. * PI / 3.),
        (cylinder(1., 2., 96), 2. * PI),
        (cone(1., 3., 96), PI),
        (torus(2., 1., 96, 64), 4. * PI * PI),
    ] {
        assert!((m.unwrap().inspect().signed_volume / expected - 1.).abs() < 0.003);
    }
    let m = cuboid(Point::new(2., 3., 4.)).unwrap();
    let far = m
        .transformed(Transform::from_translation(Point::splat(1e12)))
        .unwrap();
    let r = Mesh::compose([&m, &far]).unwrap().inspect();
    assert_eq!((r.area, r.signed_volume, r.components), (104., 48., 2));
}

#[test]
fn similarity_invariance() {
    TestRunner::deterministic()
        .run(
            &(-8..9i32, -300..300i32, 3..48usize),
            |(power, degrees, n)| {
                let s = 10_f64.powi(power);
                let m = cylinder(0.3, 0.8, n).unwrap();
                let a = m.inspect();
                let b = m
                    .transformed(Transform::from_scale_rotation_translation(
                        Point::new(-s, s, s),
                        Rotation::from_rotation_z((degrees as f64).to_radians()),
                        Point::splat(s * 10.),
                    ))
                    .unwrap()
                    .inspect();
                prop_assert!(b.passes_basic_checks);
                prop_assert!((b.area / (s * s * a.area) - 1.).abs() < 1e-12);
                prop_assert!((b.signed_volume / (s.powi(3) * a.signed_volume) - 1.).abs() < 1e-12);
                Ok(())
            },
        )
        .unwrap();
}

#[test]
fn defective_inputs() {
    let m = cuboid(Point::ONE).unwrap();
    let mut t = m.triangles().to_vec();
    let inspect = |t: Vec<_>| Mesh::new(m.positions().to_vec(), t).unwrap().inspect();
    t[0].swap(1, 2);
    assert_eq!(inspect(t.clone()).inconsistent_edges, 3);
    t.remove(0);
    assert_eq!(inspect(t.clone()).boundary_edges, 3);
    t.push(t[0]);
    t.push([0, 0, 0]);
    let r = inspect(t);
    assert!(!r.watertight);
    assert_eq!((r.duplicate_faces, r.degenerate_faces), (1, 1));
    assert!(r.non_manifold_edges > 0);
    let mut t = m.triangles().to_vec();
    t.extend(
        m.triangles()
            .iter()
            .map(|f| f.map(|i| if i == 0 { 0 } else { i + 8 })),
    );
    let r = Mesh::new(m.positions().repeat(2), t).unwrap().inspect();
    assert_eq!((r.non_manifold_edges, r.non_manifold_vertices), (0, 1));
    assert_eq!(r.genus, None);
}
