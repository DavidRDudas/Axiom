use axiom_csg::{Operation::*, boolean};
use axiom_geometry::*;
#[test]
fn enclosed_and_near_contact() {
    let a = cuboid(Point::ONE).unwrap();
    let outer = cuboid(Point::splat(2.)).unwrap();
    let result = boolean(&a, &outer, Difference).unwrap();
    assert_eq!(result.info.algorithm, "convex_containment");
    assert!(result.mesh.triangles().is_empty());
    assert_eq!(
        boolean(&outer, &a, Intersection)
            .unwrap()
            .mesh
            .inspect()
            .signed_volume,
        1.
    );
    // The void of a torus is inside its bounds and outside the solid.
    let ring = torus(2., 0.7, 32, 12).unwrap();
    let r = boolean(&a, &ring, Difference).unwrap();
    assert_ne!(r.info.algorithm, "convex_containment");
    assert!((r.mesh.inspect().signed_volume - 1.).abs() < 1e-10);
    let shift = |d: Point| a.transformed(Transform::from_translation(d)).unwrap();
    let edge_contact = shift(Point::new(1., 1., 0.));
    assert!(boolean(&a, &edge_contact, Union).is_err());
    let s = sphere(1., 24, 12).unwrap();
    let tangent = s
        .transformed(Transform::from_translation(Point::X * 2.))
        .unwrap();
    assert!(
        boolean(&s, &tangent, Intersection)
            .unwrap()
            .mesh
            .triangles()
            .is_empty()
    );
}

#[test]
fn narrow_overlap_and_large_offset() {
    let m = cuboid(Point::ONE).unwrap();
    let shift = |x| {
        m.transformed(Transform::from_translation(Point::X * x))
            .unwrap()
    };
    for (offset, d) in [(0., 0.9999999), (1e9, 0.5)] {
        let diff = boolean(&shift(offset), &shift(offset + d), Difference).unwrap();
        let r = diff.mesh.inspect();
        assert!((r.signed_volume - d).abs() < 1e-12 && r.passes_basic_checks);
    }
}

#[test]
fn identities_and_coplanar_cuts() {
    let a = cuboid(Point::ONE).unwrap();
    for (op, expected) in [(Union, 1.), (Intersection, 1.), (Difference, 0.)] {
        let out = boolean(&a, &a, op).unwrap();
        assert_eq!(out.mesh.inspect().signed_volume, expected);
        assert!(out.info.exact);
    }
    let b = a
        .transformed(Transform::from_translation(Point::X * 0.25))
        .unwrap();
    for (op, volume) in [(Union, 1.25), (Intersection, 0.75), (Difference, 0.25)] {
        let r = boolean(&a, &b, op).unwrap().mesh.inspect();
        assert!(
            r.passes_basic_checks && (r.signed_volume - volume).abs() < 1e-10,
            "{r:?}"
        );
    }
}

#[test]
fn disjoint_nested_and_shared_face() {
    let a = cuboid(Point::ONE).unwrap();
    let small = cuboid(Point::splat(0.5)).unwrap();
    let r = boolean(&a, &small, Difference).unwrap().mesh.inspect();
    assert_eq!(r.components, 2);
    assert!((r.signed_volume - 0.875).abs() < 1e-12);
    for d in [1., 2.] {
        let b = a
            .transformed(Transform::from_translation(Point::X * d))
            .unwrap();
        let out = boolean(&a, &b, Union).unwrap();
        let r = out.mesh.inspect();
        assert_eq!(r.components, d as usize);
        assert!((r.signed_volume - 2.).abs() < 1e-10);
        assert!(
            boolean(&a, &b, Intersection)
                .unwrap()
                .mesh
                .triangles()
                .is_empty()
        );
    }
}

#[test]
fn repeated_bores() {
    for scale in [1e-6, 1., 1e5] {
        let mut m = cuboid(Point::splat(scale)).unwrap();
        for x in [-0.25, 0.25] {
            let tool = cylinder(scale * 0.12, scale * 2., 32)
                .unwrap()
                .transformed(Transform::from_translation(Point::X * x * scale))
                .unwrap();
            m = boolean(&m, &tool, Difference).unwrap().mesh;
        }
        assert_eq!(m.inspect().genus, Some(2));
    }
}
