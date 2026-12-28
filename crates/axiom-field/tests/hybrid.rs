use axiom_field::{Field, Metric, Op, bezier_lathe, bezier_panel};
use axiom_geometry::{DistanceIndex, Point as V, Point2 as P, cuboid};
fn close(x: f64, y: f64) {
    assert!((x - y).abs() < 1e-10, "{x} != {y}")
}
#[test]
fn analytic_signs_and_bounds() {
    let f = Field::sphere(1.).unwrap();
    let b = Field::rounded_box(V::splat(2.), 0.1).unwrap();
    close(f.sample(V::ZERO), -1.);
    close(b.sample(V::ONE), 0.1 * (3f64.sqrt() - 1.));
    close(
        Field::cylinder(1., 2.).unwrap().sample(V::new(2., 2., 0.)),
        2f64.sqrt(),
    );
    close(Field::cone(2., 4.).unwrap().sample(V::X), 0.);
    close(
        Field::capsule(-V::Y, V::Y, 0.25).unwrap().sample(2. * V::Y),
        0.75,
    );
    close(Field::torus(2., 0.5).unwrap().sample(V::ZERO), 1.5);
    let e = Field::ellipsoid(V::new(1., 2., 3.)).unwrap();
    close(e.sample(2. * V::Y), 0.);
    assert_eq!(e.metric(), Metric::Implicit);
    assert_eq!(b.metric(), Metric::SignedDistance);
    let a = f.translated(V::X).unwrap();
    let c = f.translated(-V::X).unwrap();
    let u = a.combine(&c, Op::Union, 0.4).unwrap();
    close(u.sample(V::ZERO), -0.1);
    close(
        a.combine(&c, Op::Intersection, 0.4)
            .unwrap()
            .sample(V::ZERO),
        0.1,
    );
    close(
        a.combine(&c, Op::Difference, 0.4).unwrap().sample(V::ZERO),
        0.1,
    );
    assert!(u.bounds().unwrap().contains(V::X * 2.09));
    assert!(Field::plane(V::Y, 0.).unwrap().extract(0.1).is_err());
    assert!(f.extract(0.).is_err());
    assert!(f.extract(1e-8).is_err());
    assert!(Field::rounded_box(V::ONE, 0.6).is_err());
}
#[test]
fn extraction_sphere_torus_and_cavity() {
    for (f, genus, components) in [
        (Field::sphere(1.).unwrap(), 0, 1),
        (Field::torus(1., 0.32).unwrap(), 1, 1),
        (Field::sphere(1.).unwrap().shell(0.28).unwrap(), 0, 2),
    ] {
        let m = f.extract(0.05).unwrap();
        let r = m.mesh.inspect();
        assert!(r.passes_basic_checks);
        assert_eq!(r.genus, Some(genus));
        assert_eq!(r.components, components);
        assert!(m.report.bound_m <= 0.05);
        let stats = m.report.extraction.unwrap();
        assert!(stats.pruned > 0 && stats.verified_patches >= r.triangles);
        eprintln!(
            "{} triangles, {} evals, pitch {} retries {}",
            r.triangles, stats.evaluations, stats.pitch_m, stats.attempts
        );
        let again = f.extract(0.05).unwrap();
        assert_eq!(m.mesh.positions(), again.mesh.positions());
        assert_eq!(m.mesh.triangles(), again.mesh.triangles());
    }
}
#[test]
fn explicit_to_field_and_back() {
    let base = cuboid(V::splat(2.)).unwrap();
    let f = Field::from_mesh(&base).unwrap();
    close(f.sample(V::ZERO), -1.);
    close(f.sample(V::ONE), 0.);
    close(f.sample(V::ONE * 2.), 3f64.sqrt());
    let result = f.extract(0.08).unwrap();
    assert!((result.mesh.inspect().signed_volume - 8.).abs() < 0.01);
    let signed = DistanceIndex::new(&result.mesh).unwrap();
    assert!(signed.signed_distance(V::ZERO) < -0.99);
    assert!(Field::from_mesh(&base.select_faces([(0, false)]).unwrap()).is_err());
}
#[test]
fn blended_capsules_and_bounded_cut() {
    let a = Field::capsule(-V::X, V::X, 0.4).unwrap();
    let b = Field::capsule(-V::Y, V::Y, 0.4).unwrap();
    let c = a
        .combine(&b, Op::Union, 0.35)
        .unwrap()
        .combine(&Field::plane(-V::Y, 0.25).unwrap(), Op::Intersection, 0.)
        .unwrap();
    let result = c.extract(0.06).unwrap();
    assert!(result.mesh.inspect().passes_basic_checks);
    assert!(result.report.bound_m <= 0.06);
}
#[test]
fn patch_sizing_and_cubic_profile() {
    let flat = bezier_panel(1., 2., [0.1; 16], 0.001).unwrap();
    assert_eq!(flat.report.triangles, 12);
    close(flat.mesh.inspect().signed_volume, 0.2);
    let mut h = [0.1; 16];
    h[5] = 0.4;
    let a = bezier_panel(1., 1., h, 0.02).unwrap();
    let b = bezier_panel(1., 1., h, 0.005).unwrap();
    assert!(b.report.triangles > a.report.triangles && b.report.bound_m <= 0.005);
    let p = [P::ZERO, P::X, P::ONE, P::Y];
    let lathe = bezier_lathe(&p, 0.01).unwrap();
    assert!(lathe.report.bound_m <= 0.01 && lathe.mesh.inspect().watertight);
    assert!(bezier_lathe(&p[..3], 0.1).is_err());
}
#[test]
fn sampled_variation_obeys_domain_bound() {
    let f = Field::rounded_box(V::new(1.2, 2., 0.7), 0.16)
        .unwrap()
        .rotated(V::new(0.1, -0.3, 0.2))
        .unwrap()
        .scaled(0.7)
        .unwrap()
        .displaced(0.025, 0.3)
        .unwrap()
        .twisted(0.65, 1.)
        .unwrap()
        .repeated(2, 1.8 * V::X)
        .unwrap();
    let bounds = f.bounds().unwrap();
    let limit = f.lipschitz(bounds);
    assert!(limit > 1.);
    let mut n = 27u64;
    let mut sample = || {
        n = n.wrapping_mul(6364136223846793005).wrapping_add(1);
        (n >> 11) as f64 / (1u64 << 53) as f64
    };
    for _ in 0..4000 {
        let p = bounds.min + bounds.size() * V::new(sample(), sample(), sample());
        let q = (p + 0.001 * V::new(sample(), -sample(), sample())).clamp(bounds.min, bounds.max);
        assert!((f.sample(p) - f.sample(q)).abs() <= limit * p.distance(q) + 1e-12);
    }
    assert!(f.repeated(256, V::X).unwrap().repeated(256, V::X).is_err());
}
#[test]
fn mesh_queries_match_brute_parity_and_nested_cavities() {
    let shell = Field::sphere(1.)
        .unwrap()
        .shell(0.38)
        .unwrap()
        .extract(0.09)
        .unwrap()
        .mesh;
    let bvh = DistanceIndex::new(&shell).unwrap();
    for p in [V::ZERO, V::X, V::Y, V::Z, V::splat(-0.55), V::ONE] {
        assert_eq!(bvh.signed_distance(p) < 0., shell.contains_off_surface(p));
    }
    assert!(bvh.signed_distance(V::ZERO) > 0.);
    assert!(bvh.signed_distance(V::Y) < 0.);
}
