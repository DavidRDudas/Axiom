use axiom_constraints::*;
fn row(id: &str, terms: Vec<(usize, f64)>, target: f64) -> Row {
    Row {
        id: id.into(),
        terms,
        target,
        relation: Relation::Equal,
        weight: None,
    }
}
#[test]
fn cycles_conflicts_and_rank() {
    let mut rows = vec![
        row("ab", vec![(0, 1.), (1, -1.)], 2.),
        row("bc", vec![(1, 1.), (2, -1.)], 3.),
        row("ca", vec![(2, 1.), (0, -1.)], -5.),
    ];
    let r = solve(3, &rows, &[], 1e-9).unwrap().report;
    assert!(r.converged);
    assert_eq!((r.degrees_of_freedom, r.redundant_equalities), (1, 1));
    rows[2].target = -4.;
    let r = solve(3, &rows, &[], 1e-9).unwrap().report;
    assert!(!r.converged);
    assert_eq!(r.conflicts, ["ca"]);
}
#[test]
fn weighted_and_bounded() {
    let mut r = row("target", vec![(0, 1.)], 2.);
    r.weight = Some(3.);
    let mut r2 = r.clone();
    r2.target = 6.;
    r2.weight = Some(1.);
    let mut rows = vec![r, r2];
    let x = solve(1, &rows, &[], 1e-9).unwrap().coordinates[0];
    assert!((x - 3.).abs() < 1e-8, "{x}");
    let mut bound = row("floor", vec![(0, 1.)], 4.);
    bound.relation = Relation::AtLeast;
    rows.push(bound);
    let r = solve(1, &rows, &[], 1e-9).unwrap();
    assert!(r.report.converged && (r.coordinates[0] - 4.).abs() < 1e-9);
    rows.push(row("lock", vec![(0, 1.)], 1.));
    assert!(!solve(1, &rows, &[], 1e-9).unwrap().report.converged);
}
#[test]
fn distance_and_invalid_data() {
    let d = Distance {
        id: "span".into(),
        axes: [vec![(0, 1.)], vec![(1, 1.)], vec![]],
        offset: [1., 0., 0.],
        target: 5.,
    };
    let sol = solve(2, &[row("x", vec![(1, 1.)], 3.)], &[d], 1e-9).unwrap();
    assert!(sol.report.converged && (sol.coordinates[0] - 3.).abs() < 1e-8);
    assert!(solve(2, &[row("bad", vec![(2, 1.)], 4.)], &[], 1e-9).is_err());
}

#[test]
fn escape_stationary_short_distance_along_pinned_axis() {
    let d = Distance {
        id: "span".into(),
        axes: [vec![(0, 1.)], vec![(1, 1.)], vec![]],
        offset: [0.; 3],
        target: 5.,
    };
    let x = row("pinned_x", vec![(0, 1.)], 3.);
    let sol = solve(2, &[x], &[d], 1e-9).unwrap();
    assert!(sol.report.converged);
    assert!((sol.coordinates[1].abs() - 4.).abs() < 1e-9);
    assert_eq!(sol.report.degrees_of_freedom, 0);
}

#[test]
fn incremental_partitioning_and_constant_conflicts() {
    let mut rows: Vec<_> = (0..900)
        .rev()
        .map(|i| row(&i.to_string(), vec![(i, 1.)], i as f64))
        .collect();
    let (a, cache) = solve_cached(902, &rows, &[], 1e-9, None).unwrap();
    assert_eq!((a.report.components, a.report.degrees_of_freedom), (900, 2));
    assert_eq!(a.report.residuals[0].id, "899");
    rows[0].target = 12.;
    let (b, _) = solve_cached(902, &rows, &[], 1e-9, Some(&cache)).unwrap();
    assert_eq!(b.report.reused_components, 899);
    assert_eq!(b.coordinates[899], 12.);
    rows.push(row("impossible", vec![], 1.));
    let (bad, _) = solve_cached(902, &rows, &[], 1e-10, Some(&cache)).unwrap();
    assert_eq!(bad.report.reused_components, 0);
    assert_eq!(bad.report.conflicts, ["impossible"]);
    assert!(solve(usize::MAX, &[], &[], 1e-9).is_err());
}
