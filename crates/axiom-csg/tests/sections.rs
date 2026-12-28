use axiom_csg::{Operation::*, boolean};
use axiom_geometry::*;

fn check(m: &Mesh, genus: i64) {
    let report = m.inspect();
    assert!(report.passes_basic_checks);
    assert_eq!(report.genus, Some(genus));
    assert_eq!(report, *m.topology().report());
    let scan = m.intersection_scan(DEFAULT_SCAN_BUDGET);
    assert_eq!(scan.certificate, Some("prism_layers"));
    let reference = Bvh::new(m).scan_all(DEFAULT_SCAN_BUDGET);
    assert!(reference.complete && reference.suspect_pairs == 0);
}
#[test]
fn flanges_and_bore_keep_exact_planes_and_sources() {
    let disc = |r, h, n, y, name: &str, slot| {
        cylinder(r, h, n)
            .unwrap()
            .transformed(Transform::from_translation(Point::Y * y))
            .unwrap()
            .labeled(name)
            .with_material(slot)
    };
    for n in [12, 48, 65] {
        let shaft = disc(0.4, 1., n, 0., "shaft", 1);
        let top = disc(1., 0.1, n, 0.5, "top", 2);
        let bottom = disc(1., 0.1, n, -0.5, "bottom", 3);
        let bore = disc(0.15, 1.4, 32, 0., "tool", 4);
        let first = boolean(&top, &shaft, Union).unwrap();
        assert_eq!(first.info.algorithm, "prism_flange");
        check(&first.mesh, 0);
        let pair = boolean(&first.mesh, &bottom, Union).unwrap();
        assert_eq!(pair.info.algorithm, "prism_flange");
        check(&pair.mesh, 0);
        let out = boolean(&pair.mesh, &bore, Difference).unwrap();
        assert_eq!(out.info.algorithm, "prism_stack_bore");
        check(&out.mesh, 1);
        let m = &out.mesh;
        let rounded = m
            .with_positions(
                m.positions()
                    .iter()
                    .map(|v| v.as_vec3().as_dvec3())
                    .collect(),
            )
            .unwrap();
        check(&rounded, 1);
        let area =
            |r: f64, n: usize| 0.5 * (std::f64::consts::TAU / n as f64).sin() * r * r * n as f64;
        let volume = 0.9 * area(0.4, n) + 0.2 * area(1., n) - 1.1 * area(0.15, 32);
        assert!((m.inspect().signed_volume - volume).abs() < 1e-12);
        assert!(
            m.positions()
                .iter()
                .all(|v| [0.45, 0.55].contains(&v.y.abs()))
        );
        for (i, name) in ["shaft", "top", "bottom", "tool"].iter().enumerate() {
            let tags = m
                .labels()
                .unwrap()
                .iter()
                .filter(|l| l.source.as_ref() == *name)
                .collect::<Vec<_>>();
            assert!(!tags.is_empty());
            assert!(
                tags.iter().all(|l| l.material == i as u32 + 1
                    && l.face < 4 * if i == 3 { 32 } else { n as u32 })
            );
        }
        let too_wide = disc(0.55, 1.4, n, 0., "wide", 5);
        if let Ok(other) = boolean(&pair.mesh, &too_wide, Difference) {
            assert_ne!(other.info.algorithm, "prism_stack_bore");
        }
    }
}
#[test]
fn layer_screen_rejects_contact_after_edit() {
    let base = cuboid(Point::new(4., 1., 3.)).unwrap();
    let tool = cylinder(0.5, 2., 24).unwrap();
    let ring = boolean(&base, &tool, Difference).unwrap().mesh;
    check(&ring, 1);
    for dx in [1.5, 1.75] {
        let p = ring
            .positions()
            .iter()
            .map(|v| {
                if v.x.abs() < 1. {
                    *v + dx * Point::X
                } else {
                    *v
                }
            })
            .collect();
        let contact = ring.with_positions(p).unwrap();
        let full = Bvh::new(&contact).scan_all(DEFAULT_SCAN_BUDGET);
        assert!(full.suspect_pairs > 0);
        assert_eq!(contact.intersection_scan(DEFAULT_SCAN_BUDGET), full);
    }
}
