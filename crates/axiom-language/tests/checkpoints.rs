use axiom_language::Session;

const TABLE: &str = include_str!("../../../examples/table.ax");

#[test]
fn previous_revision_tracks_both_history_directions_and_branching() {
    let mut s = Session::new("param width=1m\na=box(width)").unwrap();
    let previous = |s: &Session| s.previous().unwrap().bindings["width"].value.unwrap();
    assert!(s.previous().is_none());
    s.save_checkpoint("start").unwrap();
    for i in 2..=20 {
        s.edit(&[("width", &format!("{i}m"))]).unwrap();
        assert_eq!(previous(&s), f64::from(i - 1));
    }
    assert!(s.undo() && s.undo());
    assert_eq!(previous(&s), 19.);
    assert!(s.redo());
    assert_eq!(previous(&s), 18.);
    assert!(s.edit(&[("width", "-2m")]).is_err());
    assert_eq!(previous(&s), 18.);
    s.restore_checkpoint("start").unwrap();
    assert_eq!(previous(&s), 19.);
    assert!(!s.redo());
    assert_eq!(previous(&s), 19.);
    assert!(s.undo());
    assert_eq!(previous(&s), 1.);
    s.edit(&[("width", "2m")]).unwrap();
    assert!(!s.redo());
    assert_eq!(previous(&s), 19.);
}

#[test]
fn snapshot_survives_history_and_restores_actual_overrides() {
    let mut s = Session::with_settings(TABLE, &[("width", "2m")]).unwrap();
    s.save_checkpoint("wide").unwrap();
    for i in 0..18 {
        s.edit(&[("width", &format!("{}mm", 1300 + i)), ("inset", "101mm")])
            .unwrap();
    }
    let before = s.current().bindings["width"].value;
    assert!(s.restore_checkpoint("none").is_err());
    assert_eq!(s.revision(), 18);
    assert!(s.save_checkpoint("wide").is_err());
    s.restore_checkpoint("wide").unwrap();
    assert_eq!(s.checkpoint("wide").unwrap().0, 0);
    assert_eq!(s.current().bindings["width"].value, Some(2.));
    assert_eq!(s.current().bindings["inset"].value, Some(0.095));
    assert!(s.undo());
    assert_eq!(s.current().bindings["width"].value, before);
    assert!(s.redo());
    assert_eq!(s.revision(), 21);
    let restored = s.edit(&[("width", "1.7m")]).unwrap();
    let fresh = Session::with_settings(TABLE, &[("width", "1.7m")]).unwrap();
    for (a, b) in restored.parts.iter().zip(&fresh.current().parts) {
        assert_eq!(a.mesh.positions(), b.mesh.positions());
        assert_eq!(a.mesh.labels(), b.mesh.labels());
    }
    assert_eq!(
        restored.scene.solve.max_hard_error_m,
        fresh.current().scene.solve.max_hard_error_m
    );
    assert!(s.undo());
    s.restore_checkpoint("wide").unwrap();
    assert!(!s.redo());
}
#[test]
fn checkpoint_limits_never_silently_evict() {
    let mut s = Session::new(TABLE).unwrap();
    for name in ["", "\n", "  ", "a\tb", &"x".repeat(65)] {
        assert!(s.save_checkpoint(name).is_err())
    }
    for i in 0..8 {
        s.save_checkpoint(&i.to_string()).unwrap();
    }
    assert_eq!(
        s.save_checkpoint("full").unwrap_err().code,
        "CHECKPOINT_LIMIT"
    );
    assert!(s.remove_checkpoint("2"));
    s.save_checkpoint("new").unwrap();
    assert_eq!(s.checkpoints().count(), 8);
    assert_eq!(s.revision(), 0);
    assert!(s.checkpoint("0").is_some());
}
