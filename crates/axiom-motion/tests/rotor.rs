use axiom_motion::rotor::{Brief, Experiment, Layout, Variation, amplification, compliance};
fn brief() -> Brief {
    serde_json::from_str(include_str!("../../../examples/rotor.json")).unwrap()
}
#[test]
fn two_layouts_and_manufacturing_rejections() {
    let q = brief();
    let r = q.search().unwrap();
    assert!(r.complete);
    assert_eq!((r.possible, r.feasible, r.nominal_only), (704, 316, 32));
    assert_eq!(r.trace[0].design, q.start);
    for f in ["FATIGUE", "YIELD", "DYNAMIC_GAP"] {
        assert!(r.trace[0].envelope.failures.contains(&f));
    }
    let best = r.selected.as_ref().unwrap();
    assert_eq!(best.design.layout, Layout::Between);
    assert_eq!(best.design.diameter_mm, 10.);
    assert!(best.envelope.failures.is_empty());
    for w in r.trace.windows(2) {
        let (a, b) = (w[0].design, w[1].design);
        assert_eq!(w[1].parent, Some(w[0].step));
        assert_eq!(
            [
                a.layout != b.layout,
                a.span_mm != b.span_mm,
                a.diameter_mm != b.diameter_mm,
                a.gap_mm != b.gap_mm
            ]
            .into_iter()
            .filter(|x| *x)
            .count(),
            1
        );
        let mut fresh = q.clone();
        fresh.start = b;
        fresh.budget = 1;
        let p = fresh.search().unwrap();
        assert_eq!(w[1].envelope.damage, p.trace[0].envelope.damage);
    }
    assert_eq!(
        serde_json::to_string(&r).unwrap(),
        serde_json::to_string(&q.search().unwrap()).unwrap()
    );
}
#[test]
fn increased_load_rejects_and_repairs_both() {
    for layout in [Layout::Between, Layout::Overhung] {
        let mut q = brief();
        q.catalog.layouts = vec![layout];
        q.start.layout = layout;
        q.start = q.search().unwrap().selected.unwrap().design;
        for b in &mut q.duty {
            b.radial_n *= 1.25;
        }
        let r = q.search().unwrap();
        assert!(r.trace[0].envelope.failures.contains(&"DYNAMIC_GAP"));
        let w = r.selected.unwrap();
        if layout == Layout::Between {
            assert!(r.trace[0].envelope.failures.contains(&"FATIGUE"));
            assert!(w.design.diameter_mm > q.start.diameter_mm);
        } else {
            assert!(w.design.gap_mm > q.start.gap_mm);
        }
        assert!(w.envelope.damage.unwrap() < q.max_damage);
        assert!(w.envelope.remaining_gap_mm >= q.min_gap_mm);
    }
}
#[test]
fn resonance_inside_speed_interval_can_dominate() {
    let mut q = brief();
    q.budget = 1;
    q.variation = Variation::default();
    q.duty.truncate(1);
    q.duty[0].rpm = 20000.;
    q.duty[0].radial_n = 0.;
    let p = q.search().unwrap();
    let b = &p.trace[0].envelope;
    let ratio = q.duty[0].rpm / b.critical_rpm[0];
    assert!(ratio > 2.);
    let r = b.blocks[0].peak_ratio;
    assert!(
        r > 1. && r < ratio && amplification(r, q.damping) > 10. * amplification(ratio, q.damping)
    );
    assert!(b.failures.contains(&"DYNAMIC_GAP"));
    for i in 0..10001 {
        assert!(amplification(r, q.damping) >= amplification(i as f64 * ratio / 10000., q.damping));
    }
}
#[test]
fn envelopes_contain_interior_manufacturing_draws() {
    let mut q = brief();
    q.budget = 1;
    for layout in [Layout::Between, Layout::Overhung] {
        q.start.layout = layout;
        let p = q.search().unwrap();
        let v = &p.trace[0].envelope;
        let mut seed = 37u32;
        let mut rnd = || {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            2. * (seed as f64 / u32::MAX as f64) - 1.
        };
        for _ in 0..256 {
            let mut t = q.clone();
            t.variation = Variation::default();
            t.start.diameter_mm += rnd() * q.variation.diameter_mm;
            t.start.span_mm += rnd() * q.variation.span_mm;
            t.start.gap_mm += rnd() * q.variation.gap_mm;
            t.support_n_mm = t
                .support_n_mm
                .map(|k| k * (1. + rnd() * q.variation.support_pct / 100.));
            t.overhang_mm += rnd() * q.variation.overhang_mm;
            t.unbalance_gmm *= 1. + rnd() * q.variation.unbalance_pct / 100.;
            t.catalog.diameters_mm = vec![t.start.diameter_mm];
            t.catalog.gaps_mm = vec![t.start.gap_mm];
            t.catalog.spans_mm = vec![t.start.span_mm];
            let s = t.search().unwrap();
            let w = &s.trace[0].nominal;
            assert!(
                v.critical_rpm[0] <= w.critical_rpm[0] && v.critical_rpm[1] >= w.critical_rpm[1]
            );
            assert!(
                v.remaining_gap_mm <= w.remaining_gap_mm && v.peak_stress_mpa >= w.peak_stress_mpa
            );
            assert!(v.damage.unwrap() >= w.damage.unwrap());
        }
    }
}
#[test]
fn monotone_change_and_budget() {
    let mut q = brief();
    let a = compliance(Layout::Between, 10., 200., 60., 210000.);
    let b = compliance(Layout::Between, 20., 200., 60., 210000.);
    assert!((a - 16. * b).abs() < 1e-12);
    q.start = q.search().unwrap().selected.unwrap().design;
    q.budget = 1;
    let r = q.search().unwrap();
    assert!(!r.complete && r.selected.is_some());
    q.budget = 1024;
    q.min_gap_mm = 5.;
    let r = q.search().unwrap();
    assert!(r.complete && r.selected.is_none() && r.pareto.is_empty());
    q.variation.gap_mm = -1.;
    assert!(q.search().is_err());
    q.variation.gap_mm = 0.;
    q.damping = 0.;
    assert!(q.search().is_err());
}
#[test]
fn linear_damage_and_exhaustion() {
    let test = |cycles| {
        Experiment::Life {
            coefficient_mpa: 1000.,
            exponent: 0.1,
            prior: vec![[500., cycles]],
            final_mpa: 500.,
        }
        .predict()
        .unwrap()
    };
    assert_eq!(test(256.)["remaining_cycles"], 768.);
    assert_eq!(test(1100.)["remaining_cycles"], 0.);
    let mut q = brief();
    q.budget = 1;
    let a = q.search().unwrap().trace[0].envelope.damage.unwrap();
    q.duty.reverse();
    let b = q.search().unwrap().trace[0].envelope.damage.unwrap();
    assert_eq!(a, b);
}
#[test]
fn rig_compliance_and_modal_inertia() {
    let r = Experiment::Critical {
        shaft_n_mm: 96.908,
        support_n_mm: 135.72,
        disk_kg: 0.8,
        shaft_kg: 1. / 3.,
        shaft_fraction: 0.48,
    }
    .predict()
    .unwrap();
    assert!((r["supported_rpm"].as_f64().unwrap() - 2317.4294).abs() < 0.001);
    let mut q = brief();
    q.support_n_mm = None;
    assert!(q.search().is_err());
    q.variation.support_pct = 0.;
    q.shaft_fraction = 0.;
    let a = q.search().unwrap();
    assert_eq!((a.feasible, a.nominal_only), (334, 42));
}
#[test]
fn response_and_trim_are_outcome_free() {
    let q = Experiment::Balance {
        baseline: [5., 0.],
        opposed: [[8., 0.], [2., 0.]],
        angles_deg: vec![90., 175., 270.],
    };
    let p = q.predict().unwrap();
    assert_eq!(p["recommended_deg"], 175.);
    let bad = Experiment::Sweep {
        critical_rpm: 1500.,
        damping: 0.02,
        reference: vec![[100., 1.], [200., 2.]],
        rpm: vec![100.],
    };
    assert!(bad.predict().is_err());
    let mut v = serde_json::to_value(brief()).unwrap();
    v["duty"][0]["observed_life"] = serde_json::json!(5000);
    assert!(serde_json::from_value::<Brief>(v).is_err());
}
