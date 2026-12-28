use axiom_motion::rotor::{
    Layout, Variation, amplification,
    lifecycle::{Experiment, Request, RunUp},
};

fn request() -> Request {
    serde_json::from_str(include_str!("../../../examples/lifecycle.json")).unwrap()
}

#[test]
fn sequence_transfer_and_irreversible_failure() {
    let predict = |prior, final_mpa| {
        Experiment::Sequence {
            coefficient_mpa: 600.,
            exponent: 0.1,
            prior,
            final_mpa,
        }
        .predict()
        .unwrap()
    };
    let x = predict(vec![[300., 256.]], 200.);
    let exact = 0.25_f64.powf((2_f64 / 3.).powi(4));
    assert!((x["prior_damage"].as_f64().unwrap() - exact).abs() < 1e-13);
    assert!(
        x["remaining_cycles"].as_f64().unwrap() < x["miner"]["remaining_cycles"].as_f64().unwrap()
    );
    let y = predict(vec![[200., 1000.]], 300.);
    assert!(
        y["remaining_cycles"].as_f64().unwrap() > y["miner"]["remaining_cycles"].as_f64().unwrap()
    );
    assert_eq!(
        x,
        predict(vec![[300., 16.], [110., 0.], [300., 240.]], 200.)
    );
    let z = predict(vec![[300., 1024.], [150., 1.]], 500.);
    assert_eq!(z["remaining_cycles"], 0.);
    assert_eq!(z["already_exhausted"], true);
}
#[test]
fn ramp_hold_convergence_and_budget() {
    let mut rig = RunUp {
        critical_rpm: [3000.; 2],
        damping: [0.03; 2],
        eccentricity_mm: 0.04,
        end_rpm: 4200.,
        ramp_s: 1.2,
        hold_s: 2.,
    };
    let coarse = rig.integrate(48, &mut 1_000_000).unwrap();
    let fine = rig.integrate(192, &mut 1_000_000).unwrap();
    assert!(fine.speed_rpm > 3000. && fine.speed_rpm < 4200.);
    assert!((coarse.radius_mm / fine.radius_mm - 1.).abs() < 0.0002);
    assert!((fine.end_mm - 0.04 * amplification(1.4, 0.03)).abs() < 1e-7);
    rig.end_rpm = 3100.;
    let late = rig.integrate(96, &mut 50000).unwrap();
    assert!(late.time_s > rig.ramp_s);
    rig.eccentricity_mm = 0.;
    let mut budget = late.steps;
    assert_eq!(rig.integrate(96, &mut budget).unwrap().radius_mm, 0.);
    assert_eq!(budget, 0);
    assert!(rig.integrate(96, &mut budget).is_err());
    assert!(rig.integrate(1, &mut 1_000_000).is_err());
}
#[test]
fn wear_and_order_reversal() {
    let mut q = request();
    q.rotor.start.layout = Layout::Overhung;
    q.rotor.budget = 1;
    let x = q.search().unwrap().trace.remove(0).lifecycle.unwrap();
    assert!(x.nominal.wear_mm[1] > x.nominal.wear_mm[0]);
    q.rotor.duty.reverse();
    q.service.rate_mm3_nm *= 2.;
    let y = q.search().unwrap().trace.remove(0).lifecycle.unwrap();
    assert_eq!(y.adverse.sequence, x.adverse.reversed);
    assert_eq!(y.nominal.sequence, x.nominal.reversed);
    assert_eq!(y.nominal.drift_mm, x.nominal.drift_mm * 2.);
    q.service.wear_limit_mm = 0.001;
    let r = q.search().unwrap();
    assert!(!r.complete && r.trace[0].envelope.failures.contains(&"BEARING_WEAR"));
    q.service.rate_mm3_nm = -1.;
    assert!(q.search().is_err());
}
#[test]
fn uncertainty_and_catalog_reuse() {
    let mut q = request();
    // A reduced grid keeps debug runs small. Compare shared sweeps to fresh runs.
    q.rotor.catalog.layouts = vec![Layout::Between];
    q.rotor.catalog.diameters_mm = vec![10., 11., 12., 13.];
    q.rotor.catalog.spans_mm = vec![160.];
    q.rotor.catalog.gaps_mm = vec![0.7, 0.9, 1.2];
    let r = q.search().unwrap();
    assert!(r.complete && r.nominal_only > 0);
    let first = &r.trace[0];
    assert!(first.lifecycle.as_ref().unwrap().steady_passed);
    assert!(first.envelope.failures.contains(&"SEQUENCE"));
    let chosen = r.selected.unwrap();
    assert_eq!(chosen.design.diameter_mm, 12.);
    assert_eq!(chosen.design.gap_mm, 0.9);
    assert!(chosen.envelope.failures.is_empty());
    for t in r.trace {
        q.rotor.start = t.design;
        q.rotor.budget = 1;
        let u = q.search().unwrap().trace.remove(0);
        assert_eq!(
            serde_json::to_value(t.lifecycle).unwrap(),
            serde_json::to_value(u.lifecycle).unwrap()
        );
    }
    q.rotor.variation = Variation::default();
    q.service.load_pct = 0.;
    q.service.damping_pct = 0.;
    q.service.wear_pct = 0.;
    q.service.coefficient_pct = 0.;
    q.service.ramp_pct = 0.;
    let x = q.search().unwrap().trace.remove(0).lifecycle.unwrap();
    assert_eq!(x.nominal.drift_mm, x.adverse.drift_mm);
    assert_eq!(x.nominal.peak.radius_mm, x.adverse.peak.radius_mm);
    // Zero geometric spread still permits variation over steady speed.
    assert!(x.adverse.sequence.unwrap() >= x.nominal.sequence.unwrap());
    q.service.ramp_s = 300.;
    assert!(q.search().is_err());
}
