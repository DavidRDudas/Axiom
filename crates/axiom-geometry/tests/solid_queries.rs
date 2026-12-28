use axiom_geometry::*;

#[test]
fn shared_checks_follow_geometry_and_respect_each_budget() {
    let base = cylinder(1., 2., 32).unwrap();
    let mesh = base.clone().with_material(2);
    let fresh = |m: &Mesh| Mesh::new(m.positions().to_vec(), m.triangles().to_vec()).unwrap();
    let scan = |m: &Mesh| m.intersection_scan(DEFAULT_SCAN_BUDGET);
    assert!(base.inspect().passes_basic_checks);
    let full = scan(&base);
    assert!(full.complete && full.suspect_pairs == 0);
    assert_eq!(scan(&mesh), full);
    assert_eq!(full.certificate, Some("radial_degree_one"));
    let reference_work = Bvh::new(&mesh).scan_all(DEFAULT_SCAN_BUDGET).work;
    for budget in [
        0,
        1,
        full.work - 1,
        full.work,
        reference_work - 1,
        reference_work,
        DEFAULT_SCAN_BUDGET - 1,
    ] {
        assert_eq!(
            mesh.intersection_scan(budget),
            Bvh::new(&fresh(&mesh)).scan_all(budget)
        );
    }
    assert!(mesh.shell_report(0).is_err());
    assert!(mesh.shell_report(1).is_ok());
    let collapsed = mesh
        .with_positions(vec![Point::ZERO; mesh.positions().len()])
        .unwrap();
    assert!(!collapsed.inspect().passes_basic_checks);
    assert!(scan(&collapsed).suspect_pairs > 0);
    let scaled = mesh
        .transformed(Transform::from_scale(Point::new(-1., 2., 3.)))
        .unwrap();
    for m in [&scaled, &collapsed, &mesh] {
        let reference = fresh(m);
        assert_eq!(m.inspect(), *reference.topology().report());
        assert_eq!(scan(m), scan(&reference));
        let bvh = Bvh::new(&reference).scan_all(DEFAULT_SCAN_BUDGET);
        assert_eq!(
            (scan(m).complete, scan(m).suspect_pairs),
            (bvh.complete, bvh.suspect_pairs)
        );
        if scan(m).certificate.is_none() {
            assert_eq!(scan(m), bvh);
        }
    }
    let separate = mesh
        .transformed(Transform::from_translation(4. * Point::X))
        .unwrap();
    let pair = Mesh::compose([&mesh, &separate]).unwrap();
    assert_eq!(pair.inspect().components, 2);
    assert!(pair.shell_report(3).is_err());
    assert_eq!(pair.shell_report(4).unwrap().len(), 2);
}

#[test]
fn exact_translation_rejects_world_rounding_even_if_deltas_round_equal() {
    let unit = cuboid(Point::ONE).unwrap();
    let shift = |x| {
        unit.transformed(Transform::from_translation(Point::X * x))
            .unwrap()
    };
    assert!(shift(2.).is_exact_translation_of(&unit));
    let collapsed = shift(1e16);
    assert!(
        collapsed
            .positions()
            .iter()
            .zip(unit.positions())
            .all(|(a, b)| a.x - b.x == 1e16)
    );
    assert!(!collapsed.is_exact_translation_of(&unit));
    assert!(!collapsed.inspect().passes_basic_checks);
    assert!(!shift(2.).is_exact_translation_of(&cuboid(Point::ONE).unwrap()));
}
#[test]
fn profiles_and_repair() {
    let square = [[-1., -1.], [1., -1.], [1., 1.], [-1., 1.]].map(Point2::from_array);
    let concave =
        [[0., 0.], [2., 0.], [2., 1.], [1., 1.], [1., 2.], [0., 2.]].map(Point2::from_array);
    assert_eq!(extrude(&concave, 3.).unwrap().inspect().signed_volume, 9.);
    let b = bevel(&square, 2., 0.2).unwrap();
    assert!(b.inspect().signed_volume < 8.);
    assert!(bevel(&square, 2., 1.).is_err());
    let path = [Point::ZERO, Point::Y * 4., Point::new(1., 6., 2.)];
    assert_eq!(sweep(&concave, &path).unwrap().inspect().genus, Some(0));
    let nested = Mesh::compose([
        &cuboid(Point::splat(4.)).unwrap(),
        &cuboid(Point::ONE).unwrap(),
    ])
    .unwrap();
    let candidate = nested
        .plan_repair(RepairPolicy {
            max_removed_duplicates: 0,
            max_flipped_faces: 12,
        })
        .unwrap()
        .accept()
        .unwrap();
    assert_eq!(candidate.inspect().signed_volume, 63.);
    assert_eq!(nested.inspect().signed_volume, 65.);
}

#[test]
fn shared_vertex_and_edge_foldovers() {
    for (pts, f) in [
        (
            vec![Point::ZERO, Point::X, Point::Y, Point::new(0.3, 0.2, 0.)],
            [1, 0, 3],
        ),
        (
            vec![
                Point::ZERO,
                Point::X,
                Point::Y,
                Point::new(0.3, 0.2, -1.),
                Point::new(0.3, 0.2, 1.),
            ],
            [0, 3, 4],
        ),
    ] {
        let mesh = Mesh::new(pts, vec![[0, 1, 2], f]).unwrap();
        let tree = Bvh::new(&mesh);
        assert_eq!(tree.scan_non_adjacent(100).suspect_pairs, 0);
        assert_eq!(tree.scan_all(100).suspect_pairs, 1);
    }
}
#[test]
fn shell_parity_and_proximity() {
    let big = cuboid(Point::splat(4.)).unwrap();
    let small = cuboid(Point::ONE).unwrap();
    let bad = Mesh::compose([&big, &small]).unwrap();
    assert!(bad.check_shells(1000).is_err());
    let a = Bvh::new(&big);
    let b = Bvh::new(&small);
    assert!(a.proximity(&b, 1).is_err());
    let d = a.proximity(&b, 10000).unwrap();
    assert!(a.proximity(&b, d.work - 1).is_err());
    assert!(a.proximity(&b, d.work).unwrap().containment);
    assert_eq!(
        (d.surface_distance_m, d.solid_distance_m, d.containment),
        (1.5, 0., true)
    );
    for gap in [0., 0.2, -0.2] {
        let m = small
            .transformed(Transform::from_translation(Point::X * (2.5 + gap)))
            .unwrap();
        let q = a.proximity(&Bvh::new(&m), 10000).unwrap();
        assert!((q.solid_distance_m - gap.max(0.)).abs() < 1e-12);
        assert_eq!(q.surfaces_meet, gap <= 0.);
    }
}
