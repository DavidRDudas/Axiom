use axiom_csg::{Operation::*, boolean};
use axiom_geometry::*;
#[test]
fn ambiguous_identity_material() {
    let a = cuboid(Point::ONE).unwrap().with_material(1);
    let b = a.clone().with_material(2);
    for op in [Union, Intersection] {
        assert!(
            boolean(&a, &b, op)
                .unwrap_err()
                .contains("conflicting material")
        );
    }
    assert!(
        boolean(&a, &b, Difference)
            .unwrap()
            .mesh
            .triangles()
            .is_empty()
    );
}
#[test]
fn xor_regions() {
    let a = cuboid(Point::ONE).unwrap();
    let b = a
        .transformed(Transform::from_translation(Point::X * 0.25))
        .unwrap();
    let result = axiom_csg::symmetric_difference(&a, &b).unwrap();
    for out in result {
        assert!((out.mesh.inspect().signed_volume - 0.25).abs() < 1e-10)
    }
}

#[test]
fn cuts_retain_sources_and_materials() {
    let m = cuboid(Point::ONE)
        .unwrap()
        .labeled("block")
        .with_material(1);
    let tool = cylinder(0.2, 2., 32)
        .unwrap()
        .labeled("drill")
        .with_material(2);
    let out = boolean(&m, &tool, Difference).unwrap();
    let tags = out.mesh.labels().unwrap();
    assert!(tags.iter().any(|t| t.material == 2));
    assert!(tags.iter().any(|t| t.material == 1));
    for t in tags {
        let (name, n) = if t.material == 1 {
            ("block", 12)
        } else {
            ("drill", 128)
        };
        assert_eq!(&*t.source, name);
        assert!(t.face < n && t.other_faces.iter().all(|&i| i < n));
    }
}

#[test]
fn concave_and_cavity_classification() {
    let profile =
        [[0., 0.], [3., 0.], [3., 1.], [1., 1.], [1., 3.], [0., 3.]].map(Point2::from_array);
    let l = extrude(&profile, 2.).unwrap();
    let small = cuboid(Point::splat(0.3))
        .unwrap()
        .transformed(Transform::from_translation(Point::new(0.5, 1., -0.5)))
        .unwrap();
    assert!(
        boolean(&small, &l, Difference)
            .unwrap()
            .mesh
            .triangles()
            .is_empty()
    );
    let cut = boolean(&l, &small, Difference).unwrap().mesh;
    assert_eq!(cut.inspect().components, 2);
    let tiny = small
        .transformed(Transform::from_translation(Point::new(0.03, 0., 0.)))
        .unwrap();
    assert!(
        boolean(&tiny, &cut, Intersection)
            .unwrap()
            .mesh
            .inspect()
            .signed_volume
            > 0.
    );
    let inset = cuboid(Point::splat(0.1))
        .unwrap()
        .transformed(Transform::from_translation(Point::new(0.5, 1., -0.5)))
        .unwrap();
    assert!(
        boolean(&inset, &cut, Intersection)
            .unwrap()
            .mesh
            .triangles()
            .is_empty()
    );
    assert_eq!(
        boolean(&cut, &inset, Union)
            .unwrap()
            .mesh
            .inspect()
            .components,
        3
    );
}
