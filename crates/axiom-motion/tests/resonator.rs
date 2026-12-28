use axiom_motion::resonator::{Brief, Design};
fn example() -> Brief {
    serde_json::from_str(include_str!("../../../examples/resonator.json")).unwrap()
}
#[test]
fn complete_search_reproduces_catalog_and_edits() {
    let q = example();
    let p = q.search().unwrap();
    assert!(p.complete && p.calibrated);
    assert_eq!((p.evaluated, p.feasible, p.pareto.len()), (1008, 80, 3));
    assert_eq!(p.trace[0].design, q.start);
    assert!(p.baseline.failures.iter().any(|f| f.code == "HIGH_HZ"));
    assert!(p.baseline.failures.iter().any(|f| f.code == "STACK_GAP"));
    for w in p.trace.windows(2) {
        let (a, b) = (w[0].design, w[1].design);
        assert_eq!(w[1].parent, Some(w[0].step));
        assert_eq!(
            [
                a.span_mm != b.span_mm,
                a.station_mm != b.station_mm,
                a.pairs != b.pairs,
                a.spacer_mm != b.spacer_mm
            ]
            .into_iter()
            .filter(|v| *v)
            .count(),
            1
        );
        let mut fresh = q.clone();
        fresh.start = b;
        fresh.budget = 1;
        let replay = fresh.search().unwrap().baseline;
        assert_eq!(replay.frequency_hz, w[1].frequency_hz);
        assert_eq!(replay.failures.len(), w[1].failures.len());
    }
    assert_eq!(
        p.trace.last().unwrap().design,
        p.selected.as_ref().unwrap().design
    );
    assert_eq!(
        p.selected.as_ref().unwrap().design,
        Design {
            span_mm: 140.,
            station_mm: 120.,
            pairs: 1,
            spacer_mm: 2.5
        }
    );
    assert_eq!(
        serde_json::to_string(&p).unwrap(),
        serde_json::to_string(&q.search().unwrap()).unwrap()
    );
}
#[test]
fn objectives_and_feasibility_are_separate() {
    let mut q = example();
    q.grams_per_hz = 0.;
    let p = q.search().unwrap();
    q.grams_per_hz = 10000.;
    let v = q.search().unwrap();
    assert_eq!(p.feasible, v.feasible);
    let a = p.selected.unwrap();
    let b = v.selected.unwrap();
    assert!(a.error_hz > b.error_hz && a.mass_g < b.mass_g);
    for w in v.pareto.windows(2) {
        assert!(w[0].mass_g < w[1].mass_g && w[0].error_hz > w[1].error_hz);
    }
    q.limits.max_height_mm = 8.;
    q.limits.clamp_capacity_nmm = 0.1;
    let u = q.search().unwrap();
    assert!(u.complete && u.selected.is_none() && u.pareto.is_empty());
    assert_eq!(u.rejected["CLAMP_MOMENT"], u.possible);
    assert_eq!(u.rejected["HEIGHT"], u.possible);
}
#[test]
fn incomplete_diagnosis_guides_next_trial() {
    let mut q = example();
    // Isolate the tuning failure. A shallow spacer can make the first edit worse.
    q.start.spacer_mm = 3.;
    q.budget = 2;
    let p = q.search().unwrap();
    assert!(!p.complete && p.selected.is_none());
    assert_eq!(p.evaluated, 2);
    assert_eq!(p.trace[1].edit, "lengthen blade");
    q.budget = 1;
    q.start = Design {
        span_mm: 140.,
        station_mm: 120.,
        pairs: 1,
        spacer_mm: 2.5,
    };
    let v = q.search().unwrap();
    assert!(!v.complete && v.selected.is_some());
}
#[test]
fn static_load_response_is_independent_of_modal_shift() {
    let mut q = example();
    q.budget = 1;
    q.blade.bare_hz = None;
    let a = q.search().unwrap();
    q.limits.tip_load_n += 1.;
    let b = q.search().unwrap();
    let l = q.start.span_mm;
    assert!(!a.calibrated);
    assert!(
        (b.baseline.tip_mm - a.baseline.tip_mm - l.powi(3) / (3. * a.effective_ei_nmm2)).abs()
            < 1e-10
    );
    assert!((b.baseline.root_moment_nmm - a.baseline.root_moment_nmm - l).abs() < 1e-9);
    assert_eq!(a.baseline.frequency_hz, b.baseline.frequency_hz);
    assert!(b.baseline.failures.iter().any(|f| f.code == "ROOT_STRESS"));
}
#[test]
fn outboard_and_larger_stacks_lower_frequency() {
    let mut q = example();
    q.budget = 1;
    let a = q.search().unwrap().baseline;
    q.start.station_mm = 110.;
    let b = q.search().unwrap().baseline;
    q.start.pairs = 3;
    let c = q.search().unwrap().baseline;
    assert!(a.frequency_hz > b.frequency_hz && b.frequency_hz > c.frequency_hz);
    assert!(c.stack_gap_mm < 0.);
    q.start.station_mm = 138.;
    assert!(
        q.search()
            .unwrap()
            .baseline
            .failures
            .iter()
            .any(|f| f.code == "TIP_OVERHANG")
    );
}
#[test]
fn reject_bad_catalogs_units_and_observations() {
    for k in 0..8 {
        let mut q = example();
        match k {
            0 => q.budget = 0,
            1 => q.catalog.pair_counts.clear(),
            2 => q.catalog.spans_mm.reverse(),
            3 => q.catalog.stations_mm.push(138.),
            4 => q.start.spacer_mm = 12.,
            5 => q.blade.bare_hz = Some(0.),
            6 => q.grams_per_hz = f64::NAN,
            _ => q.catalog.spans_mm.extend([144., 145., 146., 147., 148.]),
        }
        assert!(q.search().is_err());
    }
    let mut v = serde_json::to_value(example()).unwrap();
    v["blade"]["measured_loaded_hz"] = serde_json::json!(55.);
    assert!(serde_json::from_value::<Brief>(v).is_err());
}
