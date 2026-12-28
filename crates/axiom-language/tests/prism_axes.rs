use axiom_geometry::{Bvh, DEFAULT_SCAN_BUDGET};
use axiom_language::parse;
#[test]
fn local_bores_cut_two_different_walls() {
    let src = "base = translate(box(2,0.4,1),0,-0.8,0)
arm = translate(box(0.4,2,1),-0.8,0,0)
body = union(base,arm)
a = translate(cylinder(0.25,0.6,48),0.4,-0.8,0) | material(2)
b = rotate(cylinder(0.25,0.6,48),0,0,90) | translate(-0.8,0.4,0) | material(3)
part = difference(body,a) | difference(b)";
    let r = parse(src).unwrap().evaluate_detailed().unwrap();
    assert_eq!(
        r.booleans.iter().map(|b| b.algorithm).collect::<Vec<_>>(),
        ["orthogonal_cells", "local_prism_bore", "local_prism_bore"]
    );
    let m = &r.parts[0].mesh;
    let r = m.inspect();
    assert_eq!(r.genus, Some(2));
    assert!(
        (r.signed_volume
            - (1.44 - 0.8 * 24. * 0.25f64.powi(2) * (std::f64::consts::TAU / 48.).sin()))
        .abs()
            < 1e-12
    );
    for slot in [2, 3] {
        assert_eq!(
            m.labels()
                .unwrap()
                .iter()
                .filter(|t| t.material == slot)
                .count(),
            96
        );
    }
    let full = Bvh::new(m).scan_all(DEFAULT_SCAN_BUDGET);
    assert!(full.complete && full.suspect_pairs == 0);
    assert!(m.intersection_scan(DEFAULT_SCAN_BUDGET).reused_faces > 0);
    let rounded = m
        .with_positions(
            m.positions()
                .iter()
                .map(|p| p.as_vec3().as_dvec3())
                .collect(),
        )
        .unwrap();
    for sample in [m, &rounded] {
        let check = sample.intersection_scan(DEFAULT_SCAN_BUDGET);
        assert_eq!(check.certificate, Some("drilled_cells"));
        let independent = Bvh::new(sample).scan_all(DEFAULT_SCAN_BUDGET);
        assert_eq!(
            (check.complete, check.suspect_pairs),
            (independent.complete, independent.suspect_pairs)
        );
        assert!(check.complete && check.tested_pairs == 0 && independent.tested_pairs > 0);
        let budget = independent.work - 1;
        assert_eq!(
            sample.intersection_scan(budget),
            Bvh::new(sample).scan_all(budget)
        );
    }
    // Reordering triangles and cycling the axes must not affect the proof.
    let mut t = m.triangles().to_vec();
    t.reverse();
    for tri in &mut t {
        tri.rotate_left(1);
    }
    let z = axiom_geometry::Mesh::new(
        m.positions()
            .iter()
            .map(|p| axiom_geometry::Point::new(p.y, p.z, p.x))
            .collect(),
        t,
    )
    .unwrap();
    assert_eq!(
        z.intersection_scan(DEFAULT_SCAN_BUDGET).certificate,
        Some("drilled_cells")
    );
    let mut positions = m.positions().to_vec();
    // Move the first circular wall into the cell boundary and then across it.
    let wall: std::collections::BTreeSet<_> = m
        .triangles()
        .iter()
        .zip(m.labels().unwrap())
        .filter(|(_, label)| label.material == 2)
        .flat_map(|(t, _)| t.iter().copied())
        .collect();
    for offset in [0.25, 0.3] {
        for &i in &wall {
            positions[i as usize].z = m.positions()[i as usize].z + offset;
        }
        let bad = m.with_positions(positions.clone()).unwrap();
        let reference = Bvh::new(&bad).scan_all(DEFAULT_SCAN_BUDGET);
        assert!(reference.suspect_pairs > 0);
        assert_eq!(bad.intersection_scan(DEFAULT_SCAN_BUDGET), reference);
    }
    // One moved corner breaks an upright panel, even without a crossing.
    let mut perturbed = m.positions().to_vec();
    let first = *wall.first().unwrap() as usize;
    perturbed[first].x += 1e-8;
    let edited = m.with_positions(perturbed).unwrap();
    assert_eq!(
        edited.intersection_scan(DEFAULT_SCAN_BUDGET),
        Bvh::new(&edited).scan_all(DEFAULT_SCAN_BUDGET)
    );
}
#[test]
fn exact_quarter_turns_permit_cross_sections_but_nearby_turns_remain_distinct() {
    for n in [8, 12, 20, 48, 64] {
        let program = format!(
            "part = rotate(cylinder(0.5,2,{n}),0,0,90) | intersection(rotate(cylinder(0.5,2,{n}),90deg,0,0))"
        );
        let r = parse(&program).unwrap().evaluate_detailed().unwrap();
        assert_eq!(r.booleans[0].algorithm, "crossed_prisms");
        let m = &r.parts[0].mesh;
        let scan = Bvh::new(m).scan_all(DEFAULT_SCAN_BUDGET);
        assert!(scan.complete && scan.suspect_pairs == 0);
        let info = m.inspect();
        assert_eq!(info.genus, Some(0));
        assert_eq!(info.triangles, 4 * n - 8);
        // Integral of the square of the linearly interpolated polygon width.
        let mut volume = 0.;
        for i in 0..n / 2 {
            let f = |j: usize| std::f64::consts::TAU * j as f64 / n as f64;
            let (a, b) = (f(i), f(i + 1));
            volume +=
                (a.cos() - b.cos()) * (a.sin().powi(2) + a.sin() * b.sin() + b.sin().powi(2)) / 6.;
        }
        assert!((info.signed_volume - volume).abs() < 1e-13);
    }
    let p = |angle: &str| {
        parse(&format!("m = rotate(box(1,2,3),0,0,{angle})"))
            .unwrap()
            .evaluate_detailed()
            .unwrap()
            .parts[0]
            .mesh
            .clone()
    };
    assert_eq!(p("90").positions(), p("90deg").positions());
    assert_ne!(p("90").positions(), p("90.00000001").positions());
}
