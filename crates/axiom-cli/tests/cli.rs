use serde_json::Value;

#[test]
fn measured_housing_oblique_camera_isolation_and_edits() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target")
        .join(format!("oblique-{}.ax", std::process::id()));
    let out = path.to_str().unwrap();
    let body = "artifacts/m10/oblique/offset-body.json";
    let side = "artifacts/m10/oblique/offset-side.json";
    let angles = "artifacts/m10/oblique/offset-oblique.json";
    let args = [
        "infer-housing",
        body,
        "--out",
        out,
        "--oblique-views",
        angles,
    ];
    for (opts, reason) in [
        (vec![], "USAGE"),
        (vec!["--side-views", angles], "INVERSE_SIDE"),
        (
            vec!["--side-views", side, "--check-views", angles],
            "INVERSE_CHECK",
        ),
        (vec!["--side-views", side, "--oblique-views", side], "USAGE"),
    ] {
        let mut all = args.to_vec();
        all.extend(opts);
        assert_eq!(cli(&all, 2)["diagnostic"]["code"], reason);
        assert!(!path.exists());
    }
    let mut all = args.to_vec();
    all.extend(["--side-views", side, "--expect-side-count", "4"]);
    let r = cli(&all, 0);
    assert!(
        r["fit"]["sides"]["cuts"][0]["oblique"]["wall"]["offset_m"]
            .as_f64()
            .unwrap()
            > 0.002
    );
    let source = fs::read_to_string(&path).unwrap();
    fs::remove_file(path).unwrap();
    let program = axiom_language::parse(&source).unwrap();
    let mut session = axiom_language::Session::new(&source).unwrap();
    let edits = [("drift0", "1mm"), ("reach0", "17mm"), ("shift1", "-1mm")];
    let check = |s: &axiom_language::Session, e: &[(&str, &str)]| {
        let fresh = program.evaluate_with(e).unwrap();
        let m = &s.current().parts[0].mesh;
        assert_eq!(m.inspect().genus, Some(0));
        assert_eq!(m.positions(), fresh.parts[0].mesh.positions());
        assert_eq!(m.triangles(), fresh.parts[0].mesh.triangles());
    };
    session.edit(&edits).unwrap();
    let rev = session.revision();
    assert!(
        session
            .edit(&[("drift0", "0mm"), ("reach1", "1mm")])
            .is_err()
    );
    assert_eq!(session.revision(), rev);
    check(&session, &edits);
    assert!(session.undo());
    check(&session, &[]);
    assert!(session.redo());
    check(&session, &edits);
}

#[test]
fn measured_housing_detail_parameters_and_history() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target")
        .join(format!("details-{}.ax", std::process::id()));
    let out = path.to_str().unwrap();
    let body = "artifacts/m10/details/fine-body.json";
    let sides = "artifacts/m10/details/fine-side.json";
    let base = ["infer-housing", body, "--details", "--out", out];
    for (opts, code) in [
        (vec![], "USAGE"),
        (vec!["--side-views", sides, "--details"], "USAGE"),
        (
            vec!["--side-views", sides, "--expect-side-count", "4"],
            "INVERSE_COUNT",
        ),
        (
            vec!["--side-views", sides, "--check-views", sides],
            "INVERSE_CHECK",
        ),
    ] {
        let mut args = base.to_vec();
        args.extend(opts);
        assert_eq!(cli(&args, 2)["diagnostic"]["code"], code);
        assert!(!path.exists());
    }
    let mut args = base.to_vec();
    args.extend(["--side-views", sides]);
    let report = cli(&args, 0);
    assert_eq!(report["fit"]["sides"]["cuts"][0]["kind"], "rounded_slot");
    let source = fs::read_to_string(&path).unwrap();
    fs::remove_file(path).unwrap();
    let program = axiom_language::parse(&source).unwrap();
    let mut session = axiom_language::Session::new(&source).unwrap();
    let changes = [
        ("corner0", "4mm"),
        ("ledge2", "10mm"),
        ("pilot2", "9mm"),
        ("fillet2", "3mm"),
        ("rise3", "11mm"),
    ];
    let check = |s: &axiom_language::Session, edits: &[(&str, &str)]| {
        let fresh = program.evaluate_with(edits).unwrap();
        let mesh = &s.current().parts[0].mesh;
        assert_eq!(mesh.inspect().genus, Some(0));
        assert_eq!(mesh.positions(), fresh.parts[0].mesh.positions());
        assert_eq!(mesh.triangles(), fresh.parts[0].mesh.triangles());
    };
    session.edit(&changes).unwrap();
    let revision = session.revision();
    assert!(
        session
            .edit(&[("reach0", "10mm"), ("pilot2", "-1mm")])
            .is_err()
    );
    assert_eq!(revision, session.revision());
    check(&session, &changes);
    assert!(session.undo());
    check(&session, &[]);
    assert!(session.redo());
    check(&session, &changes);
}
#[test]
fn measured_housing_side_count_edits_and_rollback() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target")
        .join(format!("lateral-{}.ax", std::process::id()));
    let out = path.to_str().unwrap();
    let body = "artifacts/m10/housings/05-00.json";
    let sides = "artifacts/m10/lateral/05-a.json";
    let base = ["infer-housing", body, "--side-views", sides, "--out", out];
    for (flag, value, code) in [
        ("--expect-side-count", "3", "INVERSE_COUNT"),
        ("--check-views", sides, "INVERSE_CHECK"),
        ("--side-views", sides, "USAGE"),
    ] {
        let mut args = base.to_vec();
        args.extend([flag, value]);
        assert_eq!(cli(&args, 2)["diagnostic"]["code"], code);
        assert!(!path.exists());
    }
    let r = cli(&base, 0);
    let fit = &r["fit"]["sides"];
    assert_eq!(fit["cuts"].as_array().unwrap().len(), 4);
    assert!(
        fit["cuts"]
            .as_array()
            .unwrap()
            .iter()
            .all(|cut| cut["views"].as_u64().unwrap() >= 2
                && cut["retained_backing"].as_u64().unwrap() >= 8)
    );
    assert_eq!(
        r["including_disputed"]["samples"].as_u64().unwrap(),
        r["mesh"]["samples"].as_u64().unwrap()
            + r["including_disputed"]["disputed"].as_u64().unwrap()
    );
    let source = fs::read_to_string(&path).unwrap();
    fs::remove_file(path).unwrap();
    let program = axiom_language::parse(&source).unwrap();
    let mut session = axiom_language::Session::new(&source).unwrap();
    let edits = [("reach0", "8mm"), ("slot1", "10mm"), ("level2", "-31mm")];
    let check = |s: &axiom_language::Session, changes: &[(&str, &str)]| {
        let fresh = program.evaluate_with(changes).unwrap();
        let mesh = &s.current().parts[0].mesh;
        assert_eq!(mesh.inspect().genus, Some(0));
        assert_eq!(fresh.parts[0].mesh.positions(), mesh.positions());
        assert_eq!(fresh.parts[0].mesh.triangles(), mesh.triangles());
    };
    session.edit(&edits).unwrap();
    let rev = session.revision();
    assert!(
        session
            .edit(&[("reach1", "10mm"), ("span0", "-1mm")])
            .is_err()
    );
    assert_eq!(rev, session.revision());
    check(&session, &edits);
    assert!(session.undo());
    check(&session, &[]);
    assert!(session.redo());
    check(&session, &edits);
}

#[test]
fn measured_housing_requires_both_sides_and_replays_edits() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target");
    let path = root.join(format!("housing-{}.ax", std::process::id()));
    let dest = path.to_str().unwrap();
    let fail = cli(
        &[
            "infer-housing",
            "artifacts/m10/real/05-fit.json",
            "--out",
            dest,
        ],
        2,
    );
    assert_eq!(fail["diagnostic"]["code"], "INVERSE_HOUSING");
    assert!(!path.exists());
    let out = cli(
        &[
            "infer-housing",
            "artifacts/m10/housings/05-00.json",
            "--out",
            dest,
        ],
        0,
    );
    assert_eq!(out["approximate"], true);
    assert_eq!(out["fit"]["sections"].as_array().unwrap().len(), 7);
    assert!(out["surface_support"]["upper_bound_m"].as_f64().unwrap() <= 0.013);
    assert!(out["mesh"]["p95_m"].as_f64().unwrap() < 0.004);
    let src = fs::read_to_string(&path).unwrap();
    fs::remove_file(path).unwrap();
    let program = axiom_language::parse(&src).unwrap();
    let mut session = axiom_language::Session::new(&src).unwrap();
    let edit = [("radius", "14mm"), ("depth", "24mm"), ("spread", "1.04")];
    let check = |s: &axiom_language::Session, changes: &[(&str, &str)]| {
        let fresh = program.evaluate_with(changes).unwrap();
        let actual = &s.current().parts[0].mesh;
        assert_eq!(actual.inspect().genus, Some(0));
        assert_eq!(actual.positions(), fresh.parts[0].mesh.positions());
        assert_eq!(actual.triangles(), fresh.parts[0].mesh.triangles());
    };
    session.edit(&edit).unwrap();
    let rev = session.revision();
    assert!(
        session
            .edit(&[("spread", "1.2"), ("radius", "-1mm")])
            .is_err()
    );
    assert_eq!(session.revision(), rev);
    check(&session, &edit);
    assert!(session.undo());
    check(&session, &[]);
    assert!(session.redo());
    check(&session, &edit);
}

#[test]
fn render_file_and_reject_bad_output() {
    let path = std::env::temp_dir().join(format!("axiom-frame-{}.png", std::process::id()));
    let args = [
        "render",
        "examples/chair.ax",
        "--out",
        path.to_str().unwrap(),
        "--width",
        "64",
        "--height",
        "48",
        "--samples",
        "2",
        "--pass",
        "albedo",
        "--view",
        "quad",
        "--set",
        "width=520mm",
    ];
    let report = cli(&args, 0);
    assert_eq!(report["render"]["settings"]["width"], 64);
    assert_eq!(report["render"]["settings"]["quad"], true);
    assert_eq!(&std::fs::read(&path).unwrap()[..8], b"\x89PNG\r\n\x1a\n");
    assert_eq!(cli(&args, 2)["diagnostic"]["code"], "IO");
    std::fs::remove_file(&path).unwrap();
    assert_eq!(
        cli(
            &["render", "examples/table.ax", "--out", "target/unused.glb"],
            2
        )["diagnostic"]["code"],
        "FORMAT"
    );
}
#[test]
fn semantic_workflows() {
    let out = cli(
        &[
            "solve",
            "examples/table.ax",
            "--set",
            "width=2m",
            "--contacts",
        ],
        0,
    );
    assert_eq!(out["solver"]["degrees_of_freedom"], 0);
    assert_eq!(out["contacts"]["pairs"].as_array().unwrap().len(), 10);
    assert_eq!(out["bindings"]["width"]["value"], 2.);
    assert_eq!(
        cli(&["solve", "examples/table.ax", "--set", "width=200mm"], 2)["diagnostic"]["code"],
        "CONFLICT"
    );
    assert_eq!(
        cli(&["validate", "examples/table.ax", "--budget", "1"], 1)["status"],
        "failed_screen"
    );
    assert!(
        cli(&["spec", "constraints"], 0)["spec"]
            .as_str()
            .unwrap()
            .contains("mate(")
    );
}
use std::{fs, path::Path, process::Command};

#[cfg(feature = "desktop")]
#[test]
fn delegated_stdin_preserves_program_and_diagnostics() {
    use std::{io::Write, process::Stdio};
    let run = |bin: &str, source: &str| {
        let mut child = Command::new(bin)
            .args(["eval", "--stdin", "--json"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(source.as_bytes())
            .unwrap();
        let output = child.wait_with_output().unwrap();
        (
            output.status.code(),
            serde_json::from_slice::<Value>(&output.stdout).unwrap(),
        )
    };
    let prefix = "a=box(1)\nb=box(2)\n#";
    let too_big = format!(
        "{prefix}{}",
        " ".repeat(axiom_language::MAX_BYTES + 1 - prefix.len())
    );
    for (src, status) in [
        ("# a=b\r\nx=box(1) # =\r\n", 0),
        ("param d=0.5m\r\na=box(d)\r\nb=box(1)\r\npin(a,3,0,0)", 0),
        ("a=box(1)\nb=missing(2)", 2),
        ("a=box(1)\nb=box(@)", 2),
        (too_big.as_str(), 2),
    ] {
        let direct = run(env!("CARGO_BIN_EXE_axiom"), src);
        assert_eq!(direct.0, Some(status));
        assert_eq!(run(env!("CARGO_BIN_EXE_axiom-model"), src), direct);
    }
}
fn cli(args: &[&str], exit: i32) -> Value {
    // A custom Cargo target directory need not create the source-local
    // output folder used by the example programs.
    fs::create_dir_all(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target")).unwrap();
    let result = Command::new(env!("CARGO_BIN_EXE_axiom"))
        .current_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."))
        .args(args)
        .arg("--json")
        .output()
        .unwrap();
    assert_eq!(result.status.code(), Some(exit), "{result:?}");
    serde_json::from_slice(&result.stdout).unwrap()
}
#[test]
fn standalone_matches_the_scene_path_including_exports_and_errors() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target");
    let temp = root.join(format!(
        "stream-{}-{:?}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir_all(&root).unwrap();
    fs::create_dir(&temp).unwrap();
    let source = temp.join("model.ax");
    let file = source.to_str().unwrap();
    let budget = axiom_geometry::DEFAULT_SCAN_BUDGET.to_string();
    for (i, (expr, code)) in [
        ("block = box(2,3,7)", 0),
        ("stairs = translate(box(3,0.3,1),0,0.15,0) | union(translate(box(2,0.3,1),0.5,0.45,0)) | union(translate(box(1,0.3,1),1,0.75,0))",0),
        (
            "wheel = translate(cylinder(8mm,4mm,24),2mm,3mm,4mm) | material(3)",
            0,
        ),
        ("cap = sphere(1,16,8) | difference(box(3,1,3))", 0),
        ("body = box(5) | difference(cylinder(1,8,16))", 0),
        ("root = box(1)", 2),
        ("a = box(-1)", 2),
        ("a = box(1) | difference(box(1))", 0),
        ("a = box(1)\nb = translate(a,0,2,0)", 0),
    ]
    .iter()
    .enumerate()
    {
        fs::write(&source, expr).unwrap();
        let fast = cli(&["eval", file], *code);
        let slow = cli(&["eval", file, "--budget", &budget], *code);
        assert_eq!(fast, slow, "{expr}");
        if fast["status"] != "passed_screen" {
            continue;
        }
        for ext in ["glb", "obj"] {
            let a = temp.join(format!("{i}-a.{ext}"));
            let b = temp.join(format!("{i}-b.{ext}"));
            let mut x = cli(&["export", file, "--out", a.to_str().unwrap()], 0);
            let y = cli(
                &[
                    "export",
                    file,
                    "--out",
                    b.to_str().unwrap(),
                    "--budget",
                    &budget,
                ],
                0,
            );
            x["output"]["path"] = y["output"]["path"].clone();
            assert_eq!(x, y);
            assert_eq!(fs::read(a).unwrap(), fs::read(b).unwrap());
        }
    }
}

#[test]
fn workflows() {
    assert_eq!(cli(&["eval", "benchmarks/empty.ax"], 0)["status"], "empty");
    assert_eq!(
        cli(&["validate", "benchmarks/empty.ax"], 1)["status"],
        "empty"
    );
    assert!(cli(&["capabilities"], 0)["formats"].is_array());
    assert!(cli(&["spec"], 0)["spec"].as_str().unwrap().contains("box"));
    assert_eq!(cli(&["eval", "examples/beacon.ax"], 0)["triangles"], 3404);
    assert_eq!(
        cli(&["validate", "examples/beacon.ax"], 0)["parts"][3]["genus"],
        1
    );
    assert_eq!(cli(&["eval", "absent.ax"], 2)["diagnostic"]["code"], "IO");
    let path = std::env::temp_dir().join(format!("axiom-test-{}.glb", std::process::id()));
    let args = [
        "export",
        "examples/beacon.ax",
        "--out",
        path.to_str().unwrap(),
    ];
    let info = cli(&args, 0);
    assert_eq!(info["output"]["bytes"], fs::metadata(&path).unwrap().len());
    assert_eq!(cli(&args, 2)["diagnostic"]["code"], "IO");
    fs::remove_file(path).unwrap();
}
#[test]
fn progressive_snapshots_keep_existing_files_and_match_one_batch() {
    let path = std::env::temp_dir().join(format!("axiom-batch-{}.png", std::process::id()));
    let other = path.with_extension("fixed.png");
    let batch = path.with_extension("s0008.png");
    let mut args = vec![
        "render",
        "examples/table.ax",
        "--width",
        "32",
        "--height",
        "20",
        "--samples",
        "16",
        "--adaptive",
        "0.1",
        "--min-samples",
        "8",
        "--out",
        path.to_str().unwrap(),
        "--progressive",
        "8",
    ];
    std::fs::write(&batch, b"existing").unwrap();
    assert_eq!(cli(&args, 2)["diagnostic"]["code"], "IO");
    assert_eq!(std::fs::read(&batch).unwrap(), b"existing");
    std::fs::remove_file(&batch).unwrap();
    let report = cli(&args, 0);
    assert_eq!(report["render"]["checkpoints"].as_array().unwrap().len(), 1);
    assert_eq!(report["render"]["sampling"]["active"], 0);
    assert_eq!(&std::fs::read(&batch).unwrap()[..8], b"\x89PNG\r\n\x1a\n");
    args.truncate(args.len() - 2);
    *args.last_mut().unwrap() = other.to_str().unwrap();
    cli(&args, 0);
    assert_eq!(
        std::fs::read(&path).unwrap(),
        std::fs::read(&other).unwrap()
    );
    for p in [path, batch, other] {
        std::fs::remove_file(p).unwrap();
    }
}

#[test]
fn world_source_reuse_and_game_cli() {
    let root = std::env::temp_dir().join(format!("axiom-world-{}", std::process::id()));
    std::fs::create_dir(&root).unwrap();
    let path = root.join("tiny.ax");
    let path = path.to_str().unwrap();
    let world = [
        "world", "--seed", "47", "--cabins", "1", "--trees", "3", "--out", path,
    ];
    let report = cli(&world, 0);
    assert_eq!(report["trees"], 3);
    assert_eq!(cli(&world, 2)["diagnostic"]["code"], "IO");
    let source = std::fs::read_to_string(path).unwrap();
    let mut s = axiom_language::Session::new(&source).unwrap();
    let before = s.current().parts.clone();
    let after = s.edit(&[("tree0__height", "4.7m")]).unwrap();
    let mut changed = 0;
    for (a, b) in before.iter().zip(&after.parts) {
        if a.mesh.positions() != b.mesh.positions() {
            assert!(a.name.starts_with("tree0__"));
            changed += 1;
        }
    }
    assert!(changed >= 2);
    let out = root.join("game.glb");
    let glb = out.to_str().unwrap();
    let args = [
        "build",
        "examples/chair.ax",
        "--target",
        "game",
        "--triangles",
        "800",
        "--lods",
        "1",
        "--textures",
        "256",
        "--collision",
        "box",
        "--ao",
        "0",
        "--instances",
        "--out",
        glb,
    ];
    let v = cli(&args, 0);
    assert!(v["game"]["levels"][0]["unique_meshes"].as_u64().unwrap() < 16);
    assert_eq!(cli(&args, 2)["diagnostic"]["code"], "IO");
    std::fs::remove_file(out).unwrap();
    std::fs::remove_file(path).unwrap();
    std::fs::remove_dir(root).unwrap();
}

#[test]
fn village_scoped_regeneration_and_edits() {
    let root = std::env::temp_dir().join(format!("axiom-village-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let file = root.join("village.ax");
    let revised = root.join("next.ax");
    let path = file.to_str().unwrap();
    let out = revised.to_str().unwrap();
    let args = [
        "world",
        "--preset",
        "village",
        "--rules",
        "crates/axiom-world/src/district.json",
        "--seed",
        "47",
        "--trees",
        "12",
        "--out",
        path,
    ];
    let first = cli(&args, 0);
    assert_eq!(first["generated_regions"].as_array().unwrap().len(), 4);
    for flags in [
        vec!["--trees", "1"],
        vec!["--district", "nw=33", "--district", "nw=59"],
        vec!["--district", "zz=1"],
        vec![],
    ] {
        let mut call = vec!["world", "--reroll", path, "--out", out];
        call.extend(flags);
        cli(&call, 2);
        assert!(!revised.exists());
    }
    let old = fs::read_to_string(path).unwrap();
    let source = old.replace(
        "place(cottage,nw_p00,root,-13m,2.3900m,-5m,14,19)",
        "place(cottage,nw_p00,root,-13m,2.3900m,-5m,15,19)",
    );
    assert_ne!(source, old);
    fs::write(path, &source).unwrap();
    let changed = cli(
        &[
            "world",
            "--reroll",
            path,
            "--district",
            "se=72",
            "--out",
            out,
        ],
        0,
    );
    assert_eq!(changed["generated_regions"].as_array().unwrap().len(), 1);
    let new = fs::read_to_string(out).unwrap();
    assert_eq!(
        source.split("# region se BEGIN").next(),
        new.split("# region se BEGIN").next()
    );
    assert_ne!(source, new);
    let mut session = axiom_language::Session::new(&new).unwrap();
    let before = session.current().parts.clone();
    let after = session
        .edit(&[("nw_p11__baker__table__length", "1.4m")])
        .unwrap();
    let changed: Vec<_> = before
        .iter()
        .zip(&after.parts)
        .filter(|(a, b)| a.mesh.positions() != b.mesh.positions())
        .collect();
    assert_eq!(changed.len(), 3);
    assert!(
        changed
            .iter()
            .all(|(a, _)| a.name.starts_with("nw_p11__baker__table__"))
    );
    fs::remove_file(file).unwrap();
    fs::remove_file(revised).unwrap();
    fs::remove_dir(root).unwrap();
}
#[test]
fn forest_is_instanced_at_export() {
    let root = std::env::temp_dir().join(format!("axiom-forest-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let file = root.join("forest.ax");
    let asset = root.join("forest.glb");
    let path = file.to_str().unwrap();
    assert_eq!(
        cli(
            &[
                "world", "--preset", "forest", "--trees", "64", "--out", path
            ],
            0
        )["parts"],
        66
    );
    let game = cli(
        &[
            "build",
            path,
            "--target",
            "game",
            "--instances",
            "--triangles",
            "30000",
            "--lods",
            "1",
            "--collision",
            "none",
            "--textures",
            "1024",
            "--ao",
            "0",
            "--out",
            asset.to_str().unwrap(),
        ],
        0,
    );
    assert!(game["game"]["levels"][0]["unique_meshes"].as_u64().unwrap() <= 11);
    fs::remove_file(file).unwrap();
    fs::remove_file(asset).unwrap();
    fs::remove_dir(root).unwrap();
}

#[test]
fn measured_strike_recovery_and_invalid_timeline() {
    let base = [
        "motion",
        "examples/shuttle.ax",
        "--motion",
        "examples/shuttle.json",
        "--check",
        "examples/shuttle.check.json",
    ];
    let bad = cli(&base, 1);
    assert_eq!(bad["status"], "violation");
    assert_eq!(bad["check"]["pairs"][0]["witness_time_s"], 1.);
    let mut lifted = base.to_vec();
    lifted.extend(["--set", "lift=50mm"]);
    let clear = cli(&lifted, 0);
    assert_eq!(clear["status"], "clear");
    assert!(
        (clear["check"]["pairs"][0]["closest"]["solid_distance_m"]
            .as_f64()
            .unwrap()
            - 0.024)
            .abs()
            < 1e-10
    );
    lifted.extend(["--budget", "5"]);
    assert_eq!(cli(&lifted, 2)["diagnostic"]["code"], "MOTION");
    let bad = cli(
        &[
            "validate",
            "examples/shuttle.ax",
            "--motion",
            "examples/shuttle.json",
            "--time",
            "4.5",
        ],
        2,
    );
    assert_eq!(bad["diagnostic"]["code"], "MOTION");
    let posed = cli(
        &[
            "validate",
            "examples/shuttle.ax",
            "--motion",
            "examples/shuttle.json",
            "--time",
            "1",
            "--contacts",
        ],
        0,
    );
    let pair = posed["contacts"]["pairs"]
        .as_array()
        .unwrap()
        .iter()
        .find(|x| x["a"] == "saddle" && x["b"] == "stop")
        .unwrap();
    assert_eq!(pair["query"]["solid_distance_m"], 0.);
}

#[test]
fn sweep_and_baked_output_contract() {
    let args = [
        "sweep",
        "examples/shuttle.ax",
        "--motion",
        "examples/shuttle.json",
        "--pair",
        "saddle:stop",
    ];
    let hit = cli(&args, 1);
    assert!((hit["sweep"]["first_contact_s"].as_f64().unwrap() - 76. / 115.).abs() < 1e-10);
    let mut raised = args.to_vec();
    raised.extend(["--set", "lift=50mm"]);
    assert_eq!(cli(&raised, 0)["status"], "clear");
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target");
    for (cmd, model, plan) in [
        ("ik", "sprig", "ik"),
        ("simulate", "shuttle", "physics"),
        ("flight", "carom", "flight"),
    ] {
        let dest = folder.join(format!("{}-{cmd}.json", std::process::id()));
        let path = dest.to_str().unwrap();
        let file = format!("examples/{model}.ax");
        let plan = format!("examples/{model}.{plan}.json");
        let args = [cmd, &file, "--plan", &plan, "--out", path];
        let result = cli(&args, 0);
        assert_eq!(result["status"], "baked");
        assert_eq!(cli(&args, 2)["diagnostic"]["code"], "IO");
        let report = cli(&["validate", &file, "--motion", path, "--time", "0.5"], 0);
        assert_eq!(report["status"], "passed_screen");
        fs::remove_file(dest).unwrap();
    }
}

#[test]
fn measured_plate_recovers_stock_and_distinguishes_through_from_blind() {
    let path = format!("target/plate-{}.ax", std::process::id());
    let file = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(&path);
    let run = |count: &str, exit| {
        cli(
            &[
                "infer-plate",
                "artifacts/m10/solids/mixed.json",
                "--expect-count",
                count,
                "--out",
                &path,
            ],
            exit,
        )
    };
    assert_eq!(run("2", 2)["diagnostic"]["code"], "INVERSE_COUNT");
    assert!(!file.exists());
    let report = run("3", 0);
    let registration = &report["scan"]["registration"];
    assert_eq!(registration["automatic_matching"], true);
    assert_eq!(registration["inliers"], 7);
    assert!((registration["scale"].as_f64().unwrap() - 1. / 1.05).abs() < 0.0001);
    assert_eq!(report["mesh"]["genus"], 1);
    assert_eq!(report["through_count"], 1);
    let fit = &report["fit"];
    assert!((fit["dimensions_m"][0].as_f64().unwrap() - 0.136).abs() < 0.0001);
    assert_eq!(fit["openings"][1]["kind"], "through");
    for n in fit["openings"][1]["background_rays"].as_array().unwrap() {
        assert!(n.as_u64().unwrap() > 50);
    }
    assert_eq!(fit["openings"][2]["kind"], "blind");
    let source = fs::read_to_string(&file).unwrap();
    let mut session = axiom_language::Session::new(&source).unwrap();
    let before = session.current().parts[0].mesh.positions().to_vec();
    let edits = [
        ("thickness", "41mm"),
        ("radius1", "11mm"),
        ("depth2", "19mm"),
    ];
    session.edit(&edits).unwrap();
    let fresh = axiom_language::parse(&source)
        .unwrap()
        .evaluate_with(&edits)
        .unwrap();
    let edited = &fresh.parts[0].mesh;
    assert_eq!(edited.inspect().genus, Some(1));
    assert_ne!(edited.positions(), before);
    assert_eq!(
        session.current().parts[0].mesh.positions(),
        edited.positions()
    );
    let revision = session.revision();
    assert!(
        session
            .edit(&[("width", "155mm"), ("radius0", "-3mm")])
            .is_err()
    );
    assert_eq!(session.revision(), revision);
    assert_eq!(
        session.current().parts[0].mesh.positions(),
        edited.positions()
    );
    assert!(session.undo());
    assert_eq!(session.current().parts[0].mesh.positions(), before);
    assert!(session.redo());
    assert_eq!(
        session.current().parts[0].mesh.positions(),
        edited.positions()
    );
    fs::remove_file(file).unwrap();
}

#[test]
fn multi_tool_gates_precede_publication_and_edits_are_independent() {
    let path = format!("target/four-recesses-{}.ax", std::process::id());
    let file = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(&path);
    let run = |option: &str, value: &str, exit| {
        cli(
            &[
                "infer-recess",
                "artifacts/m10/arrays/08-wide-00.json",
                "--multiple",
                option,
                value,
                "--out",
                &path,
            ],
            exit,
        )
    };
    assert_eq!(
        run("--min-confidence", "NaN", 2)["diagnostic"]["code"],
        "USAGE"
    );
    assert_eq!(
        run("--expect-count", "2", 2)["diagnostic"]["code"],
        "INVERSE_COUNT"
    );
    let rejected = run("--min-confidence", "1", 2);
    assert_eq!(rejected["diagnostic"]["code"], "INVERSE_CONFIDENCE");
    assert!(!file.exists());
    let report = run("--expect-count", "4", 0);
    assert_eq!(report["score"], rejected["diagnostic"]["score"]);
    assert_eq!(report["feature_count"], 4);
    let source = fs::read_to_string(&file).unwrap();
    let mut session = axiom_language::Session::new(&source).unwrap();
    let before: Vec<_> = session
        .current()
        .parts
        .iter()
        .map(|p| p.mesh.positions().to_vec())
        .collect();
    let changes = [("radius2", "11mm"), ("depth2", "25mm")];
    let fresh = axiom_language::parse(&source)
        .unwrap()
        .evaluate_with(&changes)
        .unwrap();
    session.edit(&changes).unwrap();
    let revision = session.revision();
    assert!(
        session
            .edit(&[("depth0", "22mm"), ("radius2", "-1mm")])
            .is_err()
    );
    assert_eq!(session.revision(), revision);
    for (i, part) in session.current().parts.iter().enumerate() {
        assert_eq!(part.mesh.positions(), fresh.parts[i].mesh.positions());
        assert_eq!(part.mesh.positions() != before[i], part.name == "tool2");
    }
    assert!(session.undo());
    for (i, part) in session.current().parts.iter().enumerate() {
        assert_eq!(part.mesh.positions(), before[i]);
    }
    assert!(session.redo());
    assert_eq!(
        session.current().parts[2].mesh.positions(),
        fresh.parts[2].mesh.positions()
    );
    fs::remove_file(file).unwrap();
}

#[test]
fn measured_recess_emits_only_a_tool_and_preserves_edits() {
    let path = format!("target/recess-{}.ax", std::process::id());
    let file = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(&path);
    let run = |id: &str, exit| {
        cli(
            &[
                "infer-recess",
                &format!("artifacts/m10/real/{id}-fit.json"),
                "--out",
                &path,
            ],
            exit,
        )
    };
    assert_eq!(run("14", 2)["diagnostic"]["code"], "INVERSE_RECESS");
    assert!(!file.exists());
    let report = run("05", 0);
    assert_eq!(report["scope"], "local_cylindrical_removal_volume");
    assert_eq!(report["wall_profile_verified"], false);
    let source = fs::read_to_string(&file).unwrap();
    let mut session = axiom_language::Session::new(&source).unwrap();
    let changes = [("radius", "13mm"), ("depth", "21mm")];
    let fresh = axiom_language::parse(&source)
        .unwrap()
        .evaluate_with(&changes)
        .unwrap();
    session.edit(&changes).unwrap();
    let rev = session.revision();
    assert!(
        session
            .edit(&[("radius", "10mm"), ("depth", "-1mm")])
            .is_err()
    );
    assert_eq!(session.revision(), rev);
    assert_eq!(
        session.current().parts[0].mesh.positions(),
        fresh.parts[0].mesh.positions()
    );
    assert!(session.undo() && session.redo());
    assert_eq!(
        session.current().parts[0].mesh.positions(),
        fresh.parts[0].mesh.positions()
    );
    assert_eq!(run("06", 2)["diagnostic"]["code"], "IO");
    assert_eq!(fs::read_to_string(&file).unwrap(), source);
    fs::remove_file(file).unwrap();
}

#[test]
fn calibrated_views_recover_counterbores_and_reject_unobserved_material() {
    let path = format!("target/calibrated-{}.ax", std::process::id());
    let output = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(&path);
    let run = |name: &str, status| {
        let input = format!("artifacts/m10/scans/{name}.views.json");
        cli(&["infer", &input, "--out", &path], status)
    };
    let masked = run("s0-31x10-shared", 2);
    assert_eq!(masked["diagnostic"]["code"], "INVERSE_COVERAGE");
    assert!(masked["diagnostic"]["gap_m"].as_f64().unwrap() > 0.013);
    assert!(!output.exists());
    let partial = run("s0-42x4-stock", 2);
    assert_eq!(partial["diagnostic"]["code"], "INVERSE");
    assert!(!output.exists());
    let recovered = run("s0-31x10-counter", 0);
    assert_eq!(recovered["scan"]["pixels"], 9610);
    assert_eq!(recovered["fit"]["point_count"], 1631);
    assert_eq!(recovered["surface_support"]["limit_m"], 0.013);
    let ev = &recovered["fit"]["fits"][0]["cut_evidence"][0];
    assert!(ev["entry"]["points"].as_u64().unwrap() < 4);
    assert!(ev["entry_transitions"]["points"].as_u64().unwrap() >= 4);
    let source = fs::read_to_string(&output).unwrap();
    let mut session = axiom_language::Session::new(&source).unwrap();
    let changes = [("cut_depth0", "11mm")];
    let fresh = axiom_language::parse(&source)
        .unwrap()
        .evaluate_with(&changes)
        .unwrap();
    session.edit(&changes).unwrap();
    let rev = session.revision();
    assert!(
        session
            .edit(&[("pilot0", "5mm"), ("cut_depth0", "-1mm")])
            .is_err()
    );
    assert_eq!(session.revision(), rev);
    assert!(session.undo() && session.redo());
    let part = &session.current().parts[0].mesh;
    assert_eq!(part.inspect().genus, Some(1));
    assert_eq!(part.positions(), fresh.parts[0].mesh.positions());
    assert_eq!(part.triangles(), fresh.parts[0].mesh.triangles());
    fs::remove_file(output).unwrap();
}

#[test]
fn optional_triangle_coverage_distinguishes_shared_exteriors() {
    let output = format!("target/support-{}.ax", std::process::id());
    let dest = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(&output);
    let bare = "artifacts/m10/planes/ambiguous.json";
    let complete = "artifacts/m10/planes/cassette.json";
    let args = ["infer", bare, "--max-gap-mm", "NaN", "--out", &output];
    assert_eq!(cli(&args, 2)["diagnostic"]["code"], "USAGE");
    let args = ["infer", bare, "--max-gap-mm", "6", "--out", &output];
    let d = &cli(&args, 2)["diagnostic"];
    assert_eq!(d["code"], "INVERSE_COVERAGE");
    assert!(d["gap_m"].as_f64().unwrap() > 0.006);
    assert!(!dest.exists());
    let args = ["infer", complete, "--out", &output, "--max-gap-mm", "6"];
    let v = cli(&args, 0);
    let s = &v["surface_support"];
    assert!(s["upper_bound_m"].as_f64().unwrap() <= 0.006);
    assert!(s["point_comparisons"].as_u64().unwrap() <= 32_000_000);
    let data = include_str!("../../../artifacts/m10/planes/cassette.json");
    let expected = axiom_inverse::Cloud::parse(data).unwrap().infer().unwrap();
    assert_eq!(fs::read_to_string(&dest).unwrap(), expected.source);
    fs::remove_file(dest).unwrap();
}

#[test]
fn incomplete_clouds_report_missing_surfaces_without_writing_source() {
    let dest = format!("target/unsupported-{}.ax", std::process::id());
    for id in ["crop", "corners"] {
        let path = format!("artifacts/m10/planes/{id}.json");
        let out = cli(&["infer", &path, "--out", &dest], 2);
        let d = &out["diagnostic"];
        assert_eq!(d["code"], "INVERSE");
        assert_eq!(d["component"], 1);
        assert!(d["best_forward_max_m"].as_f64().unwrap() < 1e-10);
        let c = &d["unsupported"];
        assert!(c["max_gap_m"].as_f64().unwrap() > c["limit_m"].as_f64().unwrap());
        assert!(
            !Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../..")
                .join(&dest)
                .exists()
        );
    }
}

#[test]
fn recovered_pockets_preserve_edits_topology_and_history() {
    let cases = [
        (include_str!("../../../artifacts/m10/depth/tray.json"), 3, 0),
        (
            include_str!("../../../artifacts/m10/depth/counter0.json"),
            1,
            1,
        ),
    ];
    for (data, count, genus) in cases {
        let r = axiom_inverse::Cloud::parse(data)
            .unwrap()
            .infer_detailed()
            .unwrap();
        assert_eq!(r.fits.len(), 1);
        assert_eq!(r.fits[0].cut_evidence.len(), count);
        let mut session = axiom_language::Session::new(&r.source).unwrap();
        let program = axiom_language::parse(&r.source).unwrap();
        let check = |s: &axiom_language::Session, edit: &[(&str, &str)]| {
            let fresh = program.evaluate_with(edit).unwrap();
            assert_eq!(fresh.parts.len(), count);
            assert_eq!(s.current().parts.len(), count);
            for (p, q) in s.current().parts.iter().zip(&fresh.parts) {
                assert_eq!(p.mesh.inspect().genus, Some(genus));
                assert_eq!(p.mesh.positions(), q.mesh.positions());
                assert_eq!(p.mesh.triangles(), q.mesh.triangles());
            }
        };
        let original = session.current().parts[0].mesh.inspect().signed_volume;
        let mut edit = vec![("cut_depth0", "10mm")];
        if genus == 1 {
            edit.push(("pilot0", "6mm"))
        }
        session.edit(&edit).unwrap();
        assert!(session.current().parts[0].mesh.inspect().signed_volume > original);
        let rev = session.revision();
        assert!(
            session
                .edit(&[("bore0", "11mm"), ("cut_depth0", "-2mm")])
                .is_err()
        );
        assert_eq!(session.revision(), rev);
        check(&session, &edit);
        assert!(session.undo());
        check(&session, &[]);
        assert!(session.redo());
        check(&session, &edit);
    }
}

#[test]
fn missing_exit_rim_refuses_both_possible_originals() {
    let dest = format!("target/no-exit-{}.ax", std::process::id());
    for id in ["floor-back", "through-exit"] {
        let file = format!("artifacts/m10/depth/{id}.json");
        let out = cli(&["infer", &file, "--out", &dest], 2);
        let d = &out["diagnostic"];
        assert_eq!(d["code"], "INVERSE");
        assert!(d["best_forward_max_m"].as_f64().unwrap() < 0.00025);
        assert!(
            d["insufficient_cut_evidence"]["exit"]["points"]
                .as_u64()
                .unwrap()
                < 4
        );
        assert!(
            !Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../..")
                .join(&dest)
                .exists()
        );
    }
}

#[test]
fn recovered_drilled_array_preserves_topology_and_edit_history() {
    let data = include_str!("../../../artifacts/m10/planes/cassette.json");
    let r = axiom_inverse::Cloud::parse(data)
        .unwrap()
        .infer_detailed()
        .unwrap();
    assert_eq!(
        (r.components, r.fits.len(), r.selected_parameters),
        (3, 1, 15)
    );
    let mut session = axiom_language::Session::new(&r.source).unwrap();
    let program = axiom_language::parse(&r.source).unwrap();
    let edit = [
        ("pitch0_x", "94mm"),
        ("origin0_x", "-94mm"),
        ("bore0", "13mm"),
    ];
    let check = |s: &axiom_language::Session, changes: &[(&str, &str)]| {
        let fresh = program.evaluate_with(changes).unwrap();
        assert_eq!(s.current().parts.len(), 3);
        for (a, b) in s.current().parts.iter().zip(&fresh.parts) {
            assert_eq!(a.mesh.inspect().genus, Some(1));
            assert_eq!(a.mesh.positions(), b.mesh.positions());
            assert_eq!(a.mesh.triangles(), b.mesh.triangles());
        }
    };
    session.edit(&edit).unwrap();
    let rev = session.revision();
    assert!(
        session
            .edit(&[("pitch0_x", "80mm"), ("bore0", "-1mm")])
            .is_err()
    );
    assert_eq!(session.revision(), rev);
    check(&session, &edit);
    assert!(session.undo());
    check(&session, &[]);
    assert!(session.redo());
    check(&session, &edit);
}

#[test]
fn recovered_program_edits_and_rollback() {
    let mut pts = vec![];
    for x in [0., 4., 8.] {
        for i in -1..=1 {
            for j in -1..=1 {
                for k in -1..=1 {
                    if (i, j, k) != (0, 0, 0) {
                        pts.push([x + i as f64, j as f64, k as f64])
                    }
                }
            }
        }
    }
    let input =
        serde_json::json!({"points":pts,"link_m":1.01,"tolerance_m":0.0001,"penalty_m2":0.00001});
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target")
        .join(format!("fit-{}", std::process::id()));
    fs::create_dir_all(root.parent().unwrap()).unwrap();
    fs::create_dir(&root).unwrap();
    let (file, ax) = (root.join("in.json"), root.join("recovered.ax"));
    fs::write(&file, input.to_string()).unwrap();
    let args = [
        "infer",
        file.to_str().unwrap(),
        "--out",
        ax.to_str().unwrap(),
    ];
    assert_eq!(cli(&args, 0)["fit"]["selected_parameters"], 9);
    assert_eq!(cli(&args, 2)["diagnostic"]["code"], "IO");
    let src = fs::read_to_string(&ax).unwrap();
    let mut session = axiom_language::Session::new(&src).unwrap();
    let edited = [("pitch0_x", "5m")];
    session.edit(&edited).unwrap();
    let fresh = axiom_language::parse(&src)
        .unwrap()
        .evaluate_with(&edited)
        .unwrap();
    assert!(
        session
            .edit(&[("pitch0_x", "9m"), ("width0", "-2m")])
            .is_err()
    );
    for (a, b) in session.current().parts.iter().zip(&fresh.parts) {
        assert_eq!(a.mesh.positions(), b.mesh.positions())
    }
    assert!(session.undo());
    assert_eq!(session.current().parts[2].mesh.bounds().unwrap().max.x, 9.);
    fs::remove_file(file).unwrap();
    fs::remove_file(ax).unwrap();
    fs::remove_dir(root).unwrap();
}
