use axiom_csg::{Operation::Difference, boolean};
use axiom_geometry::*;

fn cut(stock: &Mesh, tool: &Mesh) -> Mesh {
    let result = boolean(stock, tool, Difference).unwrap();
    assert_eq!(result.info.algorithm, "prism_through");
    assert!(result.info.exact);
    assert_eq!(result.info.tolerance_m, 0.);
    result.mesh
}

#[test]
fn repeated_prisms_on_three_axes_preserve_volume_winding_and_sources() {
    for axis in 0..3 {
        for scale in [1e-5, 1., 1e4] {
            let mut dims = Point::splat(6. * scale);
            dims[axis] = scale;
            let mut part = cuboid(dims).unwrap().labeled("base").with_material(1);
            for i in 0..3 {
                let mut t = Point::splat(0.75 * scale);
                t[axis] = 3. * scale;
                let mut delta = Point::ZERO;
                delta[(axis + 1) % 3] = (i as f64 - 1.) * 1.5 * scale;
                let tool = cuboid(t)
                    .unwrap()
                    .transformed(Transform::from_translation(delta))
                    .unwrap()
                    .labeled(&format!("hole_{i}"))
                    .with_material(2 + i);
                let next = cut(&part, &tool);
                let again = cut(&part, &tool);
                assert_eq!(next.positions(), again.positions());
                assert_eq!(next.triangles(), again.triangles());
                assert_eq!(next.labels(), again.labels());
                let r = next.inspect();
                let topology = next.topology();
                assert_eq!(topology.report(), &r);
                for edge in 0..(r.triangles as u32 * 3) {
                    let twin = topology.twin(edge).unwrap();
                    assert_eq!(topology.twin(twin), Some(edge));
                    assert_eq!(
                        topology.origin(HalfEdges::next(edge)),
                        topology.origin(twin)
                    );
                }
                assert_eq!(r.genus, Some(i as i64 + 1));
                let count = f64::from(i + 1);
                assert!(
                    (r.signed_volume / scale.powi(3) - (36. - count * 0.75 * 0.75)).abs() < 1e-10
                );
                assert!(
                    (r.area / scale.powi(2) - (96. + count * (3. - 2. * 0.75 * 0.75))).abs()
                        < 1e-10
                );
                let labels = next.labels().unwrap();
                for slot in 0..=i {
                    let id = format!("hole_{slot}");
                    let walls: Vec<_> = labels.iter().filter(|l| l.material == slot + 2).collect();
                    assert_eq!(walls.len(), 8);
                    assert!(
                        walls
                            .iter()
                            .all(|l| l.source.as_ref() == id && l.other_faces.len() == 1)
                    );
                }
                for tag in labels {
                    assert!(
                        tag.face < 12 && tag.other_faces.iter().all(|&f| f < 12 && f != tag.face)
                    );
                    if tag.material == 1 {
                        assert_eq!(&*tag.source, "base");
                    }
                }
                let fresh =
                    Mesh::new(next.positions().to_vec(), next.triangles().to_vec()).unwrap();
                fresh.check_intersections().unwrap();
                assert_eq!(fresh.inspect(), r);
                let incremental = next.intersection_scan(DEFAULT_SCAN_BUDGET);
                let full = Bvh::new(&fresh).scan_all(DEFAULT_SCAN_BUDGET);
                assert_eq!(incremental.certificate, Some("prism_layers"));
                assert_eq!(
                    incremental.certificate,
                    fresh.intersection_scan(DEFAULT_SCAN_BUDGET).certificate
                );
                assert!(incremental.complete && full.complete);
                assert_eq!(incremental.suspect_pairs, full.suspect_pairs);
                assert_eq!(incremental.first_pair, full.first_pair);
                assert!(incremental.reused_faces >= 8 * (i as usize + 1));
                if i > 0 {
                    assert!(incremental.reused_edges > 0 && incremental.reused_edges < r.edges);
                    assert!(incremental.refit_nodes + incremental.reused_nodes > 0);
                }
                assert!(
                    incremental.work < full.work && incremental.tested_pairs < full.tested_pairs
                );
                assert_eq!(incremental, again.intersection_scan(DEFAULT_SCAN_BUDGET));
                part = next;
            }
        }
    }
}

#[test]
fn blind_cuts_and_enclosed_shells_keep_only_exact_survivors() {
    let mut part = cuboid(Point::new(4., 2., 2.)).unwrap().labeled("base");
    for x in [-1., 0., 1.] {
        let pocket = cuboid(Point::new(0.5, 1., 0.5))
            .unwrap()
            .transformed(Transform::from_translation(Point::new(x, 1., 0.)))
            .unwrap();
        let output = boolean(&part, &pocket, Difference).unwrap();
        assert_eq!(output.info.algorithm, "boolmesh_f64");
        let next = output.mesh;
        let scan = next.intersection_scan(DEFAULT_SCAN_BUDGET);
        let fresh = Bvh::new(&next).scan_all(DEFAULT_SCAN_BUDGET);
        assert!(scan.reused_faces > 0 && scan.reused_faces < next.triangles().len());
        assert!(scan.complete && fresh.complete && scan.tested_pairs < fresh.tested_pairs);
        assert_eq!(scan.suspect_pairs, fresh.suspect_pairs);
        assert_eq!(next.inspect(), *next.topology().report());
        part = next;
    }
    assert!((part.inspect().signed_volume - (16. - 3. * 0.125)).abs() < 1e-10);
    let core = cuboid(Point::splat(0.25)).unwrap();
    let out = boolean(&part, &core, Difference).unwrap();
    assert_eq!(out.info.algorithm, "separated_shells");
    let scan = out.mesh.intersection_scan(DEFAULT_SCAN_BUDGET);
    assert_eq!(scan.reused_faces, part.triangles().len());
    assert_eq!(out.mesh.shell_report(DEFAULT_SCAN_BUDGET).unwrap().len(), 2);
}

#[test]
fn faceted_drills_strict_clearance_and_fallbacks() {
    let a = cuboid(Point::new(4., 1., 3.)).unwrap();
    let drill = cylinder(0.5, 3., 32).unwrap();
    let part = cut(&a, &drill);
    let expected = 12. - 16. * 0.25 * (std::f64::consts::TAU / 32.).sin();
    assert!((part.inspect().signed_volume - expected).abs() < 1e-12);
    assert_eq!(part.inspect().genus, Some(1));
    let washer = cut(&cylinder(1., 1., 48).unwrap(), &drill);
    assert_eq!(washer.inspect().genus, Some(1));
    let shift = |x| {
        drill
            .transformed(Transform::from_translation(Point::X * x))
            .unwrap()
    };
    assert_eq!(cut(&part, &shift(1.00001)).inspect().genus, Some(2));
    for (stock, tool) in [
        (&part, drill.clone()),           // repeated identical tool
        (&part, shift(0.42)),             // overlapping bores
        (&a, shift(1.75)),                // open side
        (&a, cone(0.5, 3., 24).unwrap()), // tapered wall
        (
            &a,
            drill.transformed(Transform::from_rotation_x(0.12)).unwrap(),
        ),
        (
            &a,
            drill
                .transformed(Transform::from_translation(Point::Y * 1.35))
                .unwrap(),
        ),
    ] {
        if let Ok(other) = boolean(stock, &tool, Difference) {
            assert_ne!(other.info.algorithm, "prism_through");
            assert!(other.mesh.inspect().passes_basic_checks);
        }
    }
    let mut material = a.clone().labeled("stock").with_material(1);
    let mut tags = material.labels().unwrap().to_vec();
    let cap = a
        .triangles()
        .iter()
        .position(|tri| tri.iter().all(|&v| a.positions()[v as usize].y == 0.5))
        .unwrap();
    tags[cap].material = 2;
    material = material.with_labels(tags).unwrap();
    match boolean(&material, &drill, Difference) {
        Ok(result) => {
            assert_ne!(result.info.algorithm, "prism_through");
            assert!(
                result
                    .mesh
                    .labels()
                    .unwrap()
                    .iter()
                    .any(|t| t.material == 2)
            );
        }
        Err(error) => assert!(error.contains("mixed source or material")),
    }
}

#[test]
fn hole_inside_previous_void_keeps_original_surface() {
    let block = cuboid(Point::new(4., 1., 4.)).unwrap();
    let ring = cut(&block, &cuboid(Point::new(2., 3., 2.)).unwrap());
    let inside = cylinder(0.25, 2., 32).unwrap();
    let r = boolean(&ring, &inside, Difference).unwrap();
    assert_ne!(r.info.algorithm, "prism_through");
    assert!((r.mesh.inspect().signed_volume - 12.).abs() < 1e-12);
    assert_eq!(r.mesh.inspect().genus, Some(1));
}
