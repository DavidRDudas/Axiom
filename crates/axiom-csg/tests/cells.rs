use axiom_csg::{Operation::*, boolean};
use axiom_geometry::*;

fn reference(m: &Mesh) {
    assert_eq!(m.inspect(), *m.topology().report());
    let scan = Bvh::new(m).scan_all(DEFAULT_SCAN_BUDGET);
    assert!(scan.complete && scan.suspect_pairs == 0);
}

#[test]
fn rectilinear_arrangement_preserves_thin_overlaps_and_face_contacts() {
    let a = cuboid(Point::splat(2.)).unwrap().labeled("a");
    for k in 0..3 {
        for d in [0.25, 1., 2. - 1e-10, 2.] {
            let mut p = Point::ZERO;
            p[k] = d;
            let b = cuboid(Point::splat(2.))
                .unwrap()
                .labeled("b")
                .transformed(Transform::from_translation(p))
                .unwrap();
            let out = boolean(&a, &b, Union).unwrap();
            assert_eq!(out.info.algorithm, "orthogonal_cells");
            assert!((out.mesh.inspect().signed_volume - (8. + 4. * d)).abs() < 1e-13);
            reference(&out.mesh);
        }
    }
}

#[test]
fn repeated_perpendicular_windows_give_five_handles() {
    let mut m = cuboid(Point::splat(2.)).unwrap();
    for k in [1, 0, 2] {
        let mut d = Point::splat(1.6);
        d[k] = 3.;
        let out = boolean(&m, &cuboid(d).unwrap(), Difference).unwrap();
        assert_eq!(
            out.info.algorithm,
            if k == 1 {
                "prism_through"
            } else {
                "orthogonal_cells"
            }
        );
        m = out.mesh;
        reference(&m);
    }
    assert_eq!(m.inspect().genus, Some(5));
    assert_eq!(
        m.intersection_scan(DEFAULT_SCAN_BUDGET).certificate,
        Some("rectilinear_cells")
    );
    assert!(
        (m.inspect().signed_volume - (8. - 3. * 2. * 1.6f64.powi(2) + 2. * 1.6f64.powi(3))).abs()
            < 1e-12
    );
}
