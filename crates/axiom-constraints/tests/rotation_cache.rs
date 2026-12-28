use axiom_constraints::rotation::{Cache, Rule, Target, solve_frames_cached};
use glam::{DQuat as Q, DVec3 as V};

fn hinge(i: usize, j: usize, angle: f64) -> Rule {
    Rule {
        id: format!("joint{i}"),
        a: i,
        b: j,
        target: Target::Frame(Q::from_rotation_z(angle)),
    }
}

fn compare(initial: [Q; 4], fixed: [bool; 4], rules: &[Rule], old: Option<&Cache>) -> Cache {
    let mut a = initial;
    let mut b = initial;
    let (warm, next) = solve_frames_cached(&mut a, &fixed, rules, old).unwrap();
    let (fresh, _) = solve_frames_cached(&mut b, &fixed, rules, None).unwrap();
    assert_eq!(
        a.map(|q| q.to_array().map(f64::to_bits)),
        b.map(|q| q.to_array().map(f64::to_bits))
    );
    assert_eq!(warm.converged, fresh.converged);
    assert_eq!(warm.iterations, fresh.iterations);
    assert_eq!(warm.rank, fresh.rank);
    assert_eq!(warm.degrees_of_freedom, fresh.degrees_of_freedom);
    assert_eq!(warm.residuals_rad, fresh.residuals_rad);
    assert_eq!(warm.max_error_rad, fresh.max_error_rad);
    next
}

#[test]
fn shared_fixed_frame_and_interleaved_rules_keep_global_stop_and_order() {
    let mut rules = [hinge(1, 0, 0.2), hinge(3, 0, 0.5), hinge(2, 1, 0.3)];
    let run = |r: &[Rule], old: Option<&Cache>| {
        compare([Q::IDENTITY; 4], [true, false, false, false], r, old)
    };
    let first = run(&rules, None);
    assert_eq!(first.components(), 2);
    rules[1] = hinge(3, 0, 2.7);
    let long = run(&rules, Some(&first));
    assert_eq!((long.reused_components, long.reused_steps), (0, 2));
    // Extending a trace must leave all previous snapshots intact.
    let again = run(&rules, Some(&first));
    assert_eq!(again.reused_steps, 2);
    rules[1] = hinge(3, 0, 0.4);
    let short = run(&rules, Some(&long));
    assert_eq!((short.reused_components, short.reused_steps), (1, 2));
    rules[0].id = "new source label".to_owned();
    let renamed = run(&rules, Some(&short));
    assert_eq!(renamed.reused_components, 2);
    rules[1] = hinge(3, 2, 0.4);
    let merged = run(&rules, Some(&renamed));
    assert_eq!((merged.components(), merged.reused_steps), (1, 0));
    let split = run(&rules[0..1], Some(&merged));
    assert_eq!(split.reused_steps, 0);
}

#[test]
fn changing_locks_axes_initial_frames_or_fixed_only_rules_invalidates_steps() {
    let mut q = [Q::IDENTITY; 4];
    let mut fixed = [true, false, true, true];
    let mut rules = [
        Rule {
            id: "spin".into(),
            a: 1,
            b: 0,
            target: Target::Angle(V::X, V::Y, 0.),
        },
        hinge(3, 2, 0.),
    ];
    let first = compare(q, fixed, &rules, None);
    rules[0].target = Target::Angle(V::Z, V::Y, 0.);
    let axis = compare(q, fixed, &rules, Some(&first));
    assert_eq!(axis.reused_components, 1);
    q[0] = Q::from_rotation_y(0.1);
    let boundary = compare(q, fixed, &rules, Some(&axis));
    assert_eq!(boundary.reused_components, 1);
    q[1] = Q::from_rotation_x(0.3);
    let start = compare(q, fixed, &rules, Some(&boundary));
    assert_eq!(start.reused_components, 1);
    fixed[1] = true;
    let locked = compare(q, fixed, &rules, Some(&start));
    assert_eq!(locked.reused_steps, 0);
    rules[1] = hinge(3, 2, 0.2);
    let failed = compare(q, fixed, &rules, Some(&locked));
    assert_eq!(failed.reused_steps, 0);
}

#[test]
fn global_limits_apply_across_disconnected_components_and_replay() {
    let rules: Vec<_> = (1..=683).map(|i| hinge(i, 0, 0.)).collect();
    let mut fixed = [false; 684];
    fixed[0] = true;
    let mut q = [Q::IDENTITY; 684];
    let (_, old) = solve_frames_cached(&mut q, &fixed, &rules[..682], None).unwrap();
    let error = solve_frames_cached(&mut q, &fixed, &rules, Some(&old))
        .err()
        .unwrap();
    assert_eq!(error, "constraint graph budget exceeded");
    assert!(
        solve_frames_cached(&mut [Q::IDENTITY; 2049], &[false; 2049], &[], Some(&old)).is_err()
    );
    assert!(solve_frames_cached(&mut q, &fixed, &[hinge(684, 0, 0.)], Some(&old)).is_err());
}

#[test]
fn reverse_chain_reuses_axes_and_steps_without_replaying_stale_angles() {
    let mut fixed = [false; 25];
    fixed[0] = true;
    let mut rules: Vec<_> = (1..25).rev().map(|i| hinge(i, i - 1, 0.07)).collect();
    let run = |rules: &[Rule], previous| {
        let mut frames = [Q::IDENTITY; 25];
        let (report, cache) = solve_frames_cached(&mut frames, &fixed, rules, previous).unwrap();
        assert!(report.converged);
        assert_eq!(report.rank, 72);
        (
            frames.map(|q| q.to_array().map(f64::to_bits)),
            report,
            cache,
        )
    };
    let (_, start, first) = run(&rules, None);
    assert_eq!(first.projection_stats().0, 3 * (start.iterations + 1) - 1);
    rules[8] = hinge(16, 15, 0.45);
    let (changed, report, next) = run(&rules, Some(&first));
    let (fresh, reference, _) = run(&rules, None);
    assert_eq!(changed, fresh);
    assert_eq!(report.residuals_rad, reference.residuals_rad);
    assert_eq!(next.reused_steps, 0);
    assert_eq!(next.projection_stats().0, 3 * (report.iterations + 1));
    let (_, _, replay) = run(&rules, Some(&next));
    assert_eq!(replay.projection_stats().0, 0);
    assert_eq!(replay.reused_components, 1);
}
