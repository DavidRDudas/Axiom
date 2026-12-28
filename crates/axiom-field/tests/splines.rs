use axiom_field::{bspline_lathe, catmull_lathe, nurbs_lathe};
use axiom_geometry::{DistanceIndex, Point as V, Point2 as P};

#[test]
fn rational_two_quadrants_make_a_sphere() {
    let w = std::f64::consts::FRAC_1_SQRT_2;
    let cp = [
        (P::NEG_Y, 1.),
        (P::new(1., -1.), w),
        (P::X, 1.),
        (P::ONE, w),
        (P::Y, 1.),
    ];
    let knots = [0., 0., 0., 0.5, 0.5, 1., 1., 1.];
    let ball = nurbs_lathe(&cp, 2, &knots, 0.006).unwrap();
    assert!(ball.report.bound_m <= 0.006);
    assert_eq!(ball.mesh.inspect().genus, Some(0));
    for x in ball.mesh.positions() {
        assert!((x.length() - 1.).abs() < 1e-12);
    }
    let index = DistanceIndex::new(&ball.mesh).unwrap();
    for i in 0..500 {
        let (s, c) = (i as f64 * 0.134).sin_cos();
        let (a, b) = (i as f64 * 0.091).sin_cos();
        assert!(index.signed_distance(V::new(c * a, s, c * b)).abs() <= ball.report.bound_m);
    }
}

// Independent Cox-de Boor basis sum, on a half-open parameter interval.
fn basis(i: usize, p: usize, k: &[f64], x: f64) -> f64 {
    if p == 0 {
        return f64::from(k[i] <= x && x < k[i + 1]);
    }
    let mut value = 0.;
    if k[i + p] > k[i] {
        value += (x - k[i]) / (k[i + p] - k[i]) * basis(i, p - 1, k, x);
    }
    if k[i + p + 1] > k[i + 1] {
        value += (k[i + p + 1] - x) / (k[i + p + 1] - k[i + 1]) * basis(i + 1, p - 1, k, x);
    }
    value
}
#[test]
fn interior_knots_match_independent_basis_sum() {
    let pts = [
        P::ZERO,
        P::new(0.5, 0.),
        P::new(0.7, 0.1),
        P::new(0.8, 0.5),
        P::new(0.5, 1.),
        P::new(0.45, 1.4),
        P::new(0.6, 2.),
        P::new(0., 2.),
    ];
    let controls: Vec<_> = pts
        .iter()
        .enumerate()
        .map(|(i, &p)| (p, 1. + (i % 3) as f64))
        .collect();
    let knots = [-1., -1., -1., -1., 0., 0.35, 0.35, 0.75, 1., 1., 1., 1.];
    let lathe = nurbs_lathe(&controls, 3, &knots, 0.005).unwrap();
    let index = DistanceIndex::new(&lathe.mesh).unwrap();
    for i in 0..1000 {
        let t = 2. * i as f64 / 1000. - 1.;
        let mut w = 0.;
        let mut q = P::ZERO;
        for (j, &(p, b)) in controls.iter().enumerate() {
            let weight = b * basis(j, 3, &knots, t);
            q += p * weight;
            w += weight;
        }
        let p = q / w;
        let (s, c) = (i as f64 * 0.024).sin_cos();
        let d = index.signed_distance(V::new(p.x * s, p.y, p.x * c)).abs();
        assert!(d <= lathe.report.bound_m, "{i}: {d}");
    }
    for p in 1..=5 {
        let m = bspline_lathe(&pts, p, 0.01).unwrap();
        assert!(m.mesh.inspect().passes_basic_checks && m.report.bound_m <= 0.01);
    }
}

#[test]
fn interpolation_and_invalid_controls() {
    let pts = [
        P::ZERO,
        P::new(0.5, 0.1),
        P::new(0.4, 0.3),
        P::new(0.6, 0.7),
        P::Y,
    ];
    let m = catmull_lathe(&pts, 0.02).unwrap();
    for p in pts {
        assert!(
            m.mesh
                .positions()
                .iter()
                .any(|q| (q.x.hypot(q.z) - p.x).abs() < 1e-12 && (q.y - p.y).abs() < 1e-12)
        );
    }
    let mut cp = pts.map(|p| (p, 1.));
    for k in [
        [0., 0., 0., 0.2, 0.1, 1., 1., 1.],
        [0., 0., 0., 0.2, 1., 1., 1., 1.],
        [0., 0., 0., 0., 0., 1., 1., 1.],
    ] {
        assert!(nurbs_lathe(&cp, 2, &k, 0.02).is_err());
    }
    assert!(nurbs_lathe(&cp, 1, &[0., 0., 0.2, 0.2, 0.5, 1., 1.], 0.02).is_err());
    cp[1].1 = 0.;
    assert!(nurbs_lathe(&cp, 2, &[0., 0., 0., 0.2, 0.3, 1., 1., 1.], 0.02).is_err());
    assert!(bspline_lathe(&pts, 5, 0.02).is_err());
    assert!(bspline_lathe(&pts, 0, 0.02).is_err());
}
