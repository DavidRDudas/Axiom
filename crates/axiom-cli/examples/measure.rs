//! Release-only, single-threaded, wall time benchmark driver.
use axiom_geometry::{Point, Transform};
use serde_json::{Value, json};
use std::{hint::black_box, process::Command, time::Instant};

fn measure<T>(n: usize, mut task: impl FnMut() -> T) -> Value {
    for _ in 0..5 {
        black_box(task());
    }
    let mut times = Vec::with_capacity(n);
    for _ in 0..n {
        let start = Instant::now();
        black_box(task());
        times.push(start.elapsed().as_nanos() as u64);
    }
    times.sort_unstable();
    let pct = |k: usize| times[(k * n).div_ceil(100) - 1];
    json!({"n":n,"median_ns":pct(50),"p95_ns":pct(95),"p99_ns":pct(99),
        "operations_per_second":1e9*n as f64/times.iter().sum::<u64>() as f64})
}

fn main() {
    if cfg!(debug_assertions) {
        panic!("use --release")
    }
    let input = std::env::args().nth(1).expect("source path");
    let src = std::fs::read_to_string(&input).unwrap();
    let ir = axiom_language::parse(&src).unwrap();
    let parts = ir.evaluate().unwrap();
    let exe = std::env::current_exe()
        .unwrap()
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .join(format!("axiom{}", std::env::consts::EXE_SUFFIX));
    let execute = |args: &[&str]| {
        let out = Command::new(&exe)
            .args(args)
            .output()
            .expect("run cargo build --release first");
        assert!(out.status.success());
        out
    };
    let t = Instant::now();
    execute(&["eval", &input, "--json"]);
    let first = t.elapsed().as_nanos();
    let glb = axiom_export::glb(&parts).unwrap();
    let mut samples = json!({
        "source":input,"source_bytes":src.len(),"seed":0,"triangles":parts.iter().map(|p|p.mesh.triangles().len()).sum::<usize>(),
        "os":std::env::consts::OS,"arch":std::env::consts::ARCH,"executable_bytes":exe.metadata().unwrap().len(),
        "glb_bytes":glb.bytes.len(),"glb_max_error_m":glb.max_position_error_m,
        "first_child_eval_ns":first,
        "child_version":measure(100,||execute(&["--version"])),
        "child_eval":measure(100,||execute(&["eval",&input,"--json"])),
        "parse":measure(1000,||axiom_language::parse(black_box(&src)).unwrap()),
        "evaluate_ir":measure(100,||ir.evaluate().unwrap()),
        "transform":measure(100,||parts.iter().map(|p|p.mesh.transformed(Transform::from_translation(Point::ONE)).unwrap()).collect::<Vec<_>>()),
        "topology":measure(100,||parts.iter().map(|p|p.mesh.topology().report().clone()).collect::<Vec<_>>()),
        "bvh_and_scan":measure(100,||parts.iter().map(|p|axiom_geometry::Bvh::new(&p.mesh).scan_all(axiom_geometry::DEFAULT_SCAN_BUDGET)).collect::<Vec<_>>()),
        "encode_glb":measure(100,||axiom_export::glb(&parts).unwrap()),
        "encode_obj":measure(100,||axiom_export::obj(&parts).unwrap())
    });
    let widths = match std::path::Path::new(&input)
        .file_name()
        .and_then(|s| s.to_str())
    {
        Some("chair.ax") => Some(["468mm", "560mm"]),
        Some("table.ax") => Some(["1.4m", "2m"]),
        _ => None,
    };
    if let Some(widths) = widths {
        let mut session = axiom_language::Session::new(&src).unwrap();
        let mut next = 0;
        samples["width_variants"] = json!(widths);
        samples["new_session_with_validation"] = measure(100, || {
            next ^= 1;
            axiom_language::Session::with_settings(&src, &[("width", widths[next])]).unwrap()
        });
        next = 0;
        samples["edit_width_with_validation"] = measure(100, || {
            next ^= 1;
            let edit = session.edit(&[("width", widths[next])]).unwrap();
            assert!(edit.scene.solve.converged);
            edit.profile.generated_triangles
        });
        samples["last_edit"] = json!(session.current().profile);
        samples["last_solve"] = json!(session.current().scene.solve);
        if input.ends_with("chair.ax") {
            samples["edit_finish_with_validation"] = measure(100, || {
                next ^= 1;
                let edit = session.edit(&[("wood", ["1", "2"][next])]).unwrap();
                assert_eq!(edit.profile.generated_triangles, 0);
                edit.profile.reused_placements
            });
        }
    }
    println!("{}", serde_json::to_string_pretty(&samples).unwrap())
}
