use axiom_csg::{Operation, RimBlend, blend_rim, boolean};
use axiom_geometry::{Mesh, Point, Point2, Rotation, Transform, extrude};

const MM: f64 = 0.001;
fn stock(profile: &[[f64; 2]]) -> (Mesh, Vec<Point>) {
    let p: Vec<_> = profile
        .iter()
        .map(|&[x, y]| Point2::new(x, y) * MM)
        .collect();
    let loop3 = p.iter().map(|v| Point::new(v.x, 20. * MM, -v.y)).collect();
    (extrude(&p, 20. * MM).unwrap().with_material(3), loop3)
}
fn plate() -> (Mesh, Vec<Point>) {
    stock(&[[-56., -29.], [56., -29.], [56., 29.], [-56., 29.]])
}
fn spec(count: usize, radii: [f64; 3], branch: [f64; 2]) -> RimBlend {
    RimBlend {
        count,
        radii: radii.map(|x| x * MM),
        upright: branch.map(|x| x * MM),
    }
}
fn vertex(m: &Mesh, mm: Point) {
    assert!(
        m.positions().iter().any(|&p| p.distance(mm * MM) < 1e-10),
        "missing {mm}"
    );
}

#[test]
fn three_variable_arms_share_one_transition() {
    let (mesh, cap) = plate();
    let out = blend_rim(&mesh, &cap, spec(2, [2., 6., 3.], [10., 4.])).unwrap();
    assert!(out.inspect().watertight);
    assert_eq!(out.inspect().genus, Some(0));
    assert!(out.labels().unwrap().iter().all(|l| l.material == 3));
    let s = 0.5f64.sqrt();
    // Halfway along each trimmed side, on the bisector of the section.
    vertex(&out, Point::new(-5., 16. + 4. * s, 25. + 4. * s));
    vertex(&out, Point::new(51.5 + 4.5 * s, 15.5 + 4.5 * s, -5.));
    // Quarter torus at 45 degrees about both local axes.
    let rho = 4. + 6. * s;
    vertex(&out, Point::new(46. + rho * s, 14. + 6. * s, 19. + rho * s));
    vertex(&out, Point::new(49. + 7. * s, 7., 22. + 7. * s));
    vertex(&out, Point::new(52. + 4. * s, 0., 25. + 4. * s));
}

#[test]
fn reflex_fillet_adds_material_and_tracks_a_rotated_frame() {
    let (mesh, cap) = stock(&[
        [55., -5.],
        [5., -5.],
        [5., 35.],
        [-55., 35.],
        [-55., -35.],
        [55., -35.],
    ]);
    let law = spec(2, [3., 6., 4.], [7., 3.]);
    let result = blend_rim(&mesh, &cap, law).unwrap();
    let miter = blend_rim(&mesh, &cap, spec(2, [3., 6., 4.], [0., 0.])).unwrap();
    assert!(result.inspect().signed_volume > miter.inspect().signed_volume);
    let s = 0.5f64.sqrt();
    vertex(&result, Point::new(12. - 7. * s, 14., -2. + 7. * s));
    vertex(&result, Point::new(10. - 5. * s, 7., 5. * s));
    vertex(&result, Point::new(12. - 13. * s, 20., -2. + 13. * s));
    let rotate = Transform::from_rotation_translation(
        Rotation::from_rotation_x(0.37) * Rotation::from_rotation_z(-0.81),
        Point::splat(0.02),
    );
    let other = blend_rim(
        &mesh.transformed(rotate).unwrap(),
        &cap.iter()
            .map(|p| rotate.transform_point3(*p))
            .collect::<Vec<_>>(),
        law,
    )
    .unwrap();
    assert!((other.inspect().signed_volume - result.inspect().signed_volume).abs() < 1e-12);
}

#[test]
fn holes_and_pocket_floors_survive_or_block_the_blend() {
    let (mesh, cap) = plate();
    let tool = axiom_geometry::cylinder(0.004, 0.030, 24)
        .unwrap()
        .with_material(7);
    let law = spec(4, [2., 6., 2.], [9., 4.]);
    for (x, y, genus) in [(0., 0.01, 1), (0., 0.028, 0), (0.050, 0.01, 1)] {
        let cut = boolean(
            &mesh,
            &tool.translated(Point::new(x, y, 0.)).unwrap(),
            Operation::Difference,
        )
        .unwrap()
        .mesh;
        let out = blend_rim(&cut, &cap, law);
        if x != 0. {
            assert!(out.is_err());
            continue;
        }
        let out = out.unwrap();
        assert_eq!(out.inspect().genus, Some(genus));
        let retained = |m: &Mesh| {
            m.labels()
                .unwrap()
                .iter()
                .filter(|f| f.material == 7)
                .count()
        };
        assert!(retained(&cut) > 0);
        assert_eq!(retained(&out), retained(&cut));
        for &v in cut
            .positions()
            .iter()
            .filter(|p| p.x.abs() < 0.005 && p.z.abs() < 0.005)
        {
            assert!(out.positions().contains(&v));
        }
    }
}

#[test]
fn overlapping_short_sides_and_ambiguous_rims_are_refused() {
    let (mesh, cap) = plate();
    for law in [
        spec(4, [1., 2., 3.], [4., 2.]),
        spec(4, [2., 6., 2.], [8., 31.]),
        spec(2, [2., 5., 2.], [3., 4.]),
        spec(2, [2., 4., 2.], [0., 1.]),
        spec(5, [2., 4., 2.], [9., 5.]),
        spec(2, [2., 21., 2.], [0., 0.]),
    ] {
        assert!(blend_rim(&mesh, &cap, law).is_err());
    }
    let mut broken = cap;
    broken[1].x += 0.001;
    assert!(blend_rim(&mesh, &broken, spec(2, [2., 5., 3.], [9., 5.])).is_err());
}

#[test]
fn odd_length_and_non_square_turns_rebuild_deterministically() {
    let (mesh, cap) = stock(&[
        [-40., -20.],
        [25., -20.],
        [45., 0.],
        [32., 23.],
        [-40., 23.],
    ]);
    let law = spec(3, [2., 4., 3.], [7., 5.]);
    let first = blend_rim(&mesh, &cap, law).unwrap();
    let second = blend_rim(&mesh, &cap, law).unwrap();
    assert_eq!(first.positions(), second.positions());
    assert_eq!(first.triangles(), second.triangles());
    assert_eq!(first.inspect().components, 1);
}
