use axiom_geometry::{Part, Point, Transform, cuboid};
use axiom_motion::{Clip, Plan, Verdict};
fn block(name: &str, x: f64, y: f64) -> Part {
    Part {
        name: name.into(),
        mesh: cuboid(Point::splat(0.2))
            .unwrap()
            .transformed(Transform::from_translation(Point::new(x, y, 0.)))
            .unwrap(),
    }
}
fn slide() -> Clip {
    Clip::parse(r#"{"name":"slide","tracks":[{"kind":"slider","name":"drive","pivot_part":"ram","axis":[2,0,0],"members":["ram"],"keys":[[0,0],[1,4]],"limits":[0,4]}]}"#).unwrap()
}
fn plan() -> Plan {
    Plan::parse(r#"{"start_s":0,"end_s":1,"steps":1,"groups":[{"left":["ram"],"right":["stop"],"minimum_m":0.02}]}"#).unwrap()
}
#[test]
fn clear_endpoints_do_not_hide_strike() {
    let parts = [block("ram", -2., 0.), block("stop", 0., 0.)];
    let tl = slide().bind(&parts).unwrap();
    let mut p = plan();
    let r = tl.check(&p, 1000000).unwrap();
    assert_eq!(r.verdict, Verdict::Unresolved);
    assert!(r.pairs[0].closest.solid_distance_m > 1.79);
    p.max_depth = 1;
    let r = tl.check(&p, 1000000).unwrap();
    assert_eq!(r.verdict, Verdict::Violation);
    assert!(r.pairs[0].closest.surfaces_meet);
    assert_eq!(r.pairs[0].witness_time_s, 0.5);
    assert_eq!(r.pair_samples, 3);
    assert!(tl.check(&p, 1).is_err());
    p.groups[0].right.push("stop".into());
    assert!(tl.check(&p, 10000).is_err());
}
#[test]
fn moving_parallel_clearance_and_limits() {
    let parts = [block("ram", -2., 0.), block("stop", 0., 0.4)];
    let mut c = slide();
    let tl = c.bind(&parts).unwrap();
    let mut p = plan();
    p.max_depth = 6;
    let r = tl.check(&p, 1000000).unwrap();
    assert_eq!(r.verdict, Verdict::Clear);
    assert!(r.pairs[0].interval_lower_bound_m >= 0.02);
    assert!((r.pairs[0].closest.solid_distance_m - 0.2).abs() < 1e-12);
    assert!(tl.pose(1.1).is_err());
    assert!(tl.pose(f64::NAN).is_err());
    c.tracks[0].limits = Some([0., 3.9]);
    assert!(c.bind(&parts).is_err());
}
#[test]
fn nested_frames_reuse_original_geometry() {
    let parts = [
        block("pivot", 1., 0.),
        block("ram", 2., 0.),
        block("stop", 4., 0.),
    ];
    let mut c = slide();
    let t = &mut c.tracks[0];
    t.parent = Some("arm".into());
    let parent=Clip::parse(r#"{"name":"spin","tracks":[{"name":"arm","pivot_part":"pivot","members":["pivot"],"axis":[0,0,1],"keys":[[0,0],[0.5,90]]}]}"#).unwrap();
    c.tracks.insert(0, parent.tracks[0].clone());
    let tl = c.bind(&parts).unwrap();
    let end = tl.pose(1.).unwrap();
    let b = end[1].mesh.bounds().unwrap();
    assert!(((b.max + b.min) * 0.5).distance(Point::new(1., 5., 0.)) < 1e-12);
    assert_eq!(end[2].mesh.positions(), parts[2].mesh.positions());
    assert_eq!(
        tl.pose(0.).unwrap()[1].mesh.positions(),
        parts[1].mesh.positions()
    );
    assert_eq!(
        tl.pose(1.).unwrap()[1].mesh.positions(),
        end[1].mesh.positions()
    );
}

#[test]
fn containment_and_midpoint_reversal() {
    let mut parts = [block("ram", -2., 0.), block("stop", 0., 0.)];
    parts[1].mesh = cuboid(Point::splat(0.4)).unwrap();
    let mut c = slide();
    c.tracks[0].keys = vec![[0., 0.], [0.25, 2.], [0.5, 0.], [1., 0.]];
    let mut p = plan();
    p.max_depth = 5;
    let report = c.bind(&parts).unwrap().check(&p, 1000000).unwrap();
    let hit = &report.pairs[0];
    assert_eq!(hit.verdict, Verdict::Violation);
    assert_eq!(hit.witness_time_s, 0.25);
    assert!(hit.closest.containment);
    assert!(!hit.closest.surfaces_meet);
    assert_eq!(hit.closest.solid_distance_m, 0.);
}

#[test]
fn interactive_fit_covers_a_fast_reversal_between_grid_samples() {
    let mut clip = slide();
    let parts = [block("ram", 0., 0.), block("fixed", -1., 0.)];
    clip.tracks[0].keys = vec![[0., 0.], [0.5, 0.], [0.5008, 4.], [0.5019, 0.], [1., 0.]];
    let tl = clip.bind(&parts).unwrap();
    assert!(tl.framing(Some(1)).is_err());
    let live = tl.framing(None).unwrap();
    let seq = tl.framing(Some(2)).unwrap();
    assert!(live.max_padding_m > 4. && live.bounds.max.x >= 4.1);
    assert!(seq.sampled_frames_only && seq.max_padding_m == 0.);
    assert_eq!(seq.bounds.max.x, 0.1);
    assert_eq!(seq.bounds.min.x, -1.1);
    let at_peak = tl.pose(0.5008).unwrap();
    assert!(at_peak[0].mesh.bounds().unwrap().max.x <= live.bounds.max.x);
}
