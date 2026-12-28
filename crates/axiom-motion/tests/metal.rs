use axiom_motion::{
    breakaway::{Loading, Support},
    fitplan::{Friction, Plan},
    preload::{Forecast, History},
};

fn fasteners() -> Forecast {
    serde_json::from_str(include_str!("../../../examples/preload.json")).unwrap()
}
fn plan() -> Plan {
    serde_json::from_str(include_str!("../../../examples/fitplan.json")).unwrap()
}
fn close(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-8 * (1. + b.abs()), "{a} vs {b}");
}

#[test]
fn known_decay_and_flat_constraint() {
    let mut f = fasteners();
    for [t, v] in &mut f.history {
        *v = 50. * (-0.07 * *t).exp();
    }
    let p = f.predict().unwrap();
    close(p.log_slope_per_week, -0.07);
    close(p.intercept_kn, 50.);
    for v in p.estimates {
        close(v.preload_kn, v.interpolated_kn);
    }
    f.history = vec![[0., 3.], [1., 6.], [8., 12.]];
    let p = f.predict().unwrap();
    close(p.log_slope_per_week, 0.);
    close(p.estimates[1].preload_kn, 6.);
    assert!(p.warnings.contains(&"POSITIVE_TREND_CLAMPED"));
}
#[test]
fn distinct_lots_use_same_grid() {
    let mut f = fasteners();
    let p = f.predict().unwrap();
    f.other_lots.push(History {
        id: "prior".into(),
        history: f.history.iter().map(|[x, y]| [*x, 4. * y]).collect(),
    });
    let q = f.predict().unwrap();
    close(q.intercept_kn, p.intercept_kn * 2.);
    for v in &q.estimates {
        close(v.lot_span_kn[1], 4. * v.lot_span_kn[0]);
    }
    f.other_lots[0].history[2][0] += 0.5;
    assert!(f.predict().is_err());
    f.other_lots.clear();
    f.target_lot = f.reference_lot.to_lowercase();
    assert!(f.predict().is_err());
    f.target_lot = "target".into();
    f.weeks.push(8.01);
    assert!(f.predict().is_err());
    let mut value = serde_json::to_value(fasteners()).unwrap();
    value["target_force"] = serde_json::json!(47.);
    assert!(serde_json::from_value::<Forecast>(value).is_err());
}
#[test]
fn plan_returns_feasible_minimum_and_no_false_escape() {
    let mut f = plan();
    let r = f.run().unwrap();
    assert_eq!(r.evaluated, 1089);
    assert!(r.baseline.issues.contains(&"LOW_RELEASE"));
    let c = r.selected.unwrap();
    assert!(c.issues.is_empty());
    assert!(c.release_range_n[0] >= 12000. && c.release_range_n[1] <= 24000.);
    assert!(c.max_rest_mpa <= 105.);
    let g = f.search.as_mut().unwrap();
    if c.length_mm > 8. {
        g.lengths_mm[1] = c.length_mm as u32 - 1;
        assert!(f.run().unwrap().selected.is_none());
    }
    let mut f = plan();
    f.hub.yield_mpa = Some(1.);
    let r = f.run().unwrap();
    assert!(r.selected.is_none() && r.feasible == 0);
    assert_eq!(r.rejected["HUB_STRESS_SCREEN"], r.evaluated);
}
#[test]
fn no_contact_and_excessive_grid_are_explicit() {
    let mut p = plan();
    p.overlap_um = 1.;
    let r = p.run().unwrap();
    assert_eq!(r.baseline.release_range_n[0], 0.);
    assert!(r.baseline.issues.contains(&"LOSS_OF_FIT"));
    p.search.as_mut().unwrap().lengths_mm = [1, 200];
    assert!(p.run().is_err());
    p = plan();
    p.shaft.yield_mpa = None;
    assert!(p.run().is_err());
    p.search = None;
    assert!(
        p.run()
            .unwrap()
            .warnings
            .contains(&"INCOMPLETE_STRESS_SCREEN")
    );
}
#[test]
fn inverse_reference_recovers_known_friction_on_all_fixtures() {
    for load in [Loading::Push, Loading::Pull] {
        for support in [Support::SameEnd, Support::OppositeEnd] {
            let mut p = plan();
            p.search = None;
            p.loading = load;
            p.support = support;
            let exact = p.run().unwrap().baseline.release_n;
            p.friction = Friction::Prior {
                source: "ref".into(),
                target: "new".into(),
                length_mm: p.length_mm,
                pairs: vec![[10., exact]; 3],
            };
            let r = p.run().unwrap();
            close(r.nominal_friction, 0.16);
            close(r.baseline.release_n, exact);
            if let Friction::Prior { target, .. } = &mut p.friction {
                *target = "Ref".into();
            }
            assert!(p.run().is_err());
        }
    }
}
#[test]
fn interval_and_stress_screen_cover_interior_samples() {
    for load in [Loading::Push, Loading::Pull] {
        for support in [Support::SameEnd, Support::OppositeEnd] {
            let mut p = plan();
            p.search = None;
            p.loading = load;
            p.support = support;
            let r = p.run().unwrap().baseline;
            let [lo, hi] = r.release_range_n;
            for i in 0..=8 {
                for j in 0..=8 {
                    let b = axiom_motion::breakaway::Breakaway {
                        diameter_mm: p.diameter_mm,
                        outer_mm: p.outer_mm,
                        length_mm: p.length_mm,
                        shaft: p.shaft,
                        hub: p.hub,
                        effective_um: 7. + 6. * i as f64 / 8.,
                        friction: 0.14 + 0.04 * j as f64 / 8.,
                        loading: load,
                        support,
                        ranges: None,
                    };
                    let q = b.predict().unwrap();
                    assert!(q.force_n >= lo - 1e-8 && q.force_n <= hi + 1e-8);
                    assert!(
                        r.shaft_stress_bound_mpa >= q.shaft_vm_mpa
                            && r.hub_stress_bound_mpa >= q.hub_vm_mpa
                    );
                }
            }
        }
    }
}
