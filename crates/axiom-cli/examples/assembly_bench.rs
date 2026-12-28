//! Timed session edits with independent, fully validated fresh reconstructions.
use axiom_language::{Evaluation, Session};
use serde_json::json;
use std::fmt::Write;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::time::Instant;

fn rack(count: usize) -> String {
    // Each bay has one fixed mounting, a two-link arm and six shared fasteners.
    let mut src = String::from(
        "param tilt=68deg
bolt=cylinder(6mm,12mm,8)
assembly(bay,turn,reach)
base=box(250mm,20mm,180mm)
orient(base,0,0,0)
pin(base,0,0,0)
arm=box(20mm,reach,20mm)
hinge(arm,bottom,base,top,z,turn)
head=box(25mm,110mm,25mm)
hinge(head,bottom,arm,top,z,-47deg)
",
    );
    for (i, x) in [-100, 0, 100].iter().enumerate() {
        for (j, z) in [-70, 70].iter().enumerate() {
            writeln!(src, "fix{i}{j}=instance(bolt)|translate({x}mm,16mm,{z}mm)").unwrap();
        }
    }
    src.push_str("end()\n");
    for i in 0..count {
        writeln!(src, "place(bay,b{i},root,{i}m,0,0,tilt,240mm)").unwrap();
    }
    src
}

// Two paths through every diamond must put the same upper joint at the
// same pose. The next stage starts at that joint, keeping one connected graph.
fn linkage(count: usize) -> String {
    let mut src = String::from(
        "param tilt=38deg
param b0__turn=tilt
param b0__reach=240mm
joint=cylinder(9mm,34mm,12)|rotate(90deg,0,0)
j0=instance(joint)
orient(j0,0,0,0)
pin(j0,0,0,0)
",
    );
    for i in 0..count {
        let next = i + 1;
        let turn = if i == 0 { "b0__turn" } else { "tilt" };
        let reach = if i == 0 { "b0__reach" } else { "240mm" };
        writeln!(src, "j{next}=instance(joint)").unwrap();
        for (side, sign, back) in [("l", "", "-"), ("r", "-", "")] {
            writeln!(
                src,
                "{side}a{i}=box(10mm,{reach},12mm)
{side}b{i}=box(10mm,{reach},12mm)
hinge({side}a{i},bottom,j{i},origin,z,{sign}{turn})
hinge({side}b{i},bottom,{side}a{i},top,z,{back}({turn}+{turn}))
hinge(j{next},origin,{side}b{i},top,z,{sign}{turn})"
            )
            .unwrap();
        }
    }
    src
}

fn timing(e: &Evaluation) -> serde_json::Value {
    #[cfg(feature = "assembly-timing")]
    {
        json!(e.profile.timing)
    }
    #[cfg(not(feature = "assembly-timing"))]
    {
        let _ = e;
        serde_json::Value::Null
    }
}

fn check(edited: &Evaluation, fresh: &Evaluation) -> u64 {
    let mut hash = DefaultHasher::new();
    let mut scene = edited.scene.clone();
    scene.solve.reused_components = 0;
    let bytes = serde_json::to_vec(&scene).unwrap();
    assert!(bytes == serde_json::to_vec(&fresh.scene).unwrap());
    bytes.hash(&mut hash);
    assert_eq!(edited.parts.len(), fresh.parts.len());
    for (a, b) in edited.parts.iter().zip(&fresh.parts) {
        assert_eq!(a.name, b.name);
        assert_eq!(a.mesh.labels(), b.mesh.labels());
        assert_eq!(a.mesh.triangles(), b.mesh.triangles());
        assert_eq!(a.mesh.positions().len(), b.mesh.positions().len());
        for (p, q) in a.mesh.positions().iter().zip(b.mesh.positions()) {
            let bits = p.to_array().map(f64::to_bits);
            assert_eq!(bits, q.to_array().map(f64::to_bits));
            bits.hash(&mut hash);
        }
    }
    hash.finish()
}

// A freely translating chain with two competing placement preferences.
// Every edit changes the slack coefficient on all three axes.
fn weights(count: usize, rounds: usize, source_only: bool) {
    assert!((12..=440).contains(&count) && (24..=96).contains(&rounds));
    let mut src = String::from("param bias=1\ncell=box(8mm)\n");
    for i in 0..count {
        writeln!(src, "c{i}=instance(cell)").unwrap();
    }
    for i in (1..count).rev() {
        writeln!(src, "mate(c{i},origin,c{},origin,10mm,0,0)", i - 1).unwrap();
    }
    writeln!(
        src,
        "soft(1) pin(c0,0,0,0)\nsoft(bias) pin(c{},{}mm,0,0)",
        count - 1,
        10 * count
    )
    .unwrap();
    if source_only {
        print!("{src}");
        return;
    }
    let mut s = Session::new(&src).unwrap();
    let mut samples = Vec::new();
    let mut saved = Vec::new();
    for i in 0..rounds {
        if i % (rounds / 8) == 0 && saved.len() < 8 {
            let label = format!("weight{i}");
            s.save_checkpoint(&label).unwrap();
            saved.push((label, i + 1));
        }
        let weight = i + 2;
        let arg = weight.to_string();
        let change = [("bias", arg.as_str())];
        let start = Instant::now();
        let edit = s.edit(&change).unwrap();
        let us = start.elapsed().as_micros();
        let fresh = Session::with_settings(&src, &change).unwrap();
        let signature = check(edit, fresh.current());
        let x = edit.scene.entities["c0"].world.x;
        assert!((x - 0.01 * weight as f64 / (weight + 1) as f64).abs() < 1e-9);
        samples.push(json!({"weight":weight,"edit_us":us,"timing":timing(edit),
            "signature":format!("{signature:016x}"),"hard_m":edit.scene.solve.max_hard_error_m}));
    }
    let rev = s.revision();
    assert!(s.edit(&[("bias", "-1")]).is_err());
    assert_eq!(s.revision(), rev);
    for _ in 0..16 {
        assert!(s.undo());
    }
    assert!(!s.undo());
    for _ in 0..16 {
        assert!(s.redo());
    }
    for (label, weight) in &saved {
        let restored = s.restore_checkpoint(label).unwrap();
        let fresh = Session::with_settings(&src, &[("bias", &weight.to_string())]).unwrap();
        check(restored, fresh.current());
    }
    let next = s.edit(&[("bias", "2")]).unwrap();
    check(
        next,
        Session::with_settings(&src, &[("bias", "2")])
            .unwrap()
            .current(),
    );
    println!(
        "{}",
        json!({"parts":count,"checkpoints":saved.len(),"samples":samples})
    );
}

fn main() {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let count: usize = args.first().map_or(224, |s| s.parse().unwrap());
    let rounds: usize = args.get(1).map_or(8, |s| s.parse().unwrap());
    if args.iter().any(|s| s == "--weights") {
        return weights(count, rounds, args.iter().any(|s| s == "--source"));
    }
    assert!((1..=227).contains(&count) && (1..=100).contains(&rounds));
    let linked = args.iter().any(|s| s == "--linkage");
    if linked {
        assert!(count <= 80);
    }
    let mut src = if linked { linkage(count) } else { rack(count) };
    let reverse = args.iter().any(|s| s == "--reverse");
    let shuffle = args.iter().any(|s| s == "--shuffle");
    if reverse || shuffle {
        assert!(linked && !(reverse && shuffle));
        let mut lines: Vec<_> = src.lines().collect();
        let mut hinges: Vec<_> = lines
            .iter()
            .copied()
            .filter(|l| l.starts_with("hinge("))
            .collect();
        if reverse {
            hinges.reverse();
        } else {
            let mut state = 27_u32;
            for i in (1..hinges.len()).rev() {
                state = state.wrapping_mul(1664525).wrapping_add(1013904223);
                hinges.swap(i, state as usize % (i + 1));
            }
        }
        for (slot, hinge) in lines
            .iter_mut()
            .filter(|l| l.starts_with("hinge("))
            .zip(hinges)
        {
            *slot = hinge;
        }
        src = lines.join("\n") + "\n";
    }
    if args.iter().any(|s| s == "--source") {
        print!("{src}");
        return;
    }
    let start = Instant::now();
    let mut session = Session::new(&src).unwrap();
    let open_us = start.elapsed().as_micros();
    let parts = if linked { 5 * count + 1 } else { count * 9 };
    assert_eq!(session.current().parts.len(), parts);
    let initial = timing(session.current());
    let angles = if linked {
        ["52deg", "27deg"]
    } else {
        ["159deg", "32deg"]
    };
    let shared = if linked {
        ["48deg", "32deg"]
    } else {
        ["72deg", "48deg"]
    };
    session.save_checkpoint("start").unwrap();
    let mut samples = Vec::new();
    let mut settings = std::collections::BTreeMap::new();
    for round in 0..rounds {
        let i = round % 2;
        for (kind, name, value) in [
            ("angle", "b0__turn", angles[i]),
            ("length", "b0__reach", ["265mm", "210mm"][i]),
            ("shared", "tilt", shared[i]),
        ] {
            settings.insert(name, value);
            let all: Vec<_> = settings.iter().map(|(&k, &v)| (k, v)).collect();
            let start = Instant::now();
            let e = session.edit(&[(name, value)]).unwrap();
            let edit_us = start.elapsed().as_micros();
            let start = Instant::now();
            let fresh = Session::with_settings(&src, &all).unwrap();
            let fresh_us = start.elapsed().as_micros();
            let signature = check(e, fresh.current());
            if linked {
                assert_eq!(e.profile.rotation_components, 1);
                assert_eq!(e.scene.solve.components, 3);
                assert_eq!(e.scene.solve.redundant_equalities, 3 * count);
                assert_eq!(e.scene.rotation.rank, 15 * count);
                let theta = e.bindings["tilt"].value.unwrap();
                let turn = e.bindings["b0__turn"].value.unwrap();
                let reach = e.bindings["b0__reach"].value.unwrap();
                let height = 2. * (reach * turn.cos() + 0.24 * (count - 1) as f64 * theta.cos());
                let tip = e.scene.entities[&format!("j{count}")].world;
                assert!(tip.distance(axiom_geometry::Point::Y * height) < 1e-9);
            }
            let p = &e.profile;
            samples.push(json!({
                "round":round,"edit":kind,"edit_us":edit_us,"fresh_us":fresh_us,
                "timing":timing(e),"fresh_timing":timing(fresh.current()),
                "signature":format!("{signature:016x}"), "reused_placements":p.reused_placements,
                "reused_validations":p.reused_validations,"rebuilt":p.rebuilt.len(),
                "translation_hits":p.reused_solver_components,
                "rotation_components":p.rotation_components,
                "rotation_hits":p.reused_rotation_components, "rotation_steps":p.reused_rotation_steps,
                "max_m":e.scene.solve.max_hard_error_m,"max_rad":e.scene.rotation.max_error_rad,
                "iterations":e.scene.rotation.iterations
            }));
        }
    }
    let rev = session.revision();
    assert!(
        session
            .edit(&[("tilt", "10deg"), ("b0__reach", "-5mm")])
            .is_err()
    );
    assert_eq!(rev, session.revision());
    assert!(session.undo() && session.redo());
    let last: Vec<_> = settings.into_iter().collect();
    check(
        session.current(),
        Session::with_settings(&src, &last).unwrap().current(),
    );
    let restored = session.restore_checkpoint("start").unwrap();
    check(restored, Session::new(&src).unwrap().current());
    println!(
        "{}",
        json!({"bays":count,"linkage":linked,"parts":parts,"open_us":open_us,"initial":initial,"samples":samples})
    );
}
