//! Small repeatable end-to-end CPU frames and validated template edits.
use axiom_language::Session;
use axiom_render::{Pass, Settings, render};
use serde_json::{Value, json};
use std::{hint::black_box, time::Instant};

fn samples(n: usize, mut task: impl FnMut()) -> Value {
    for _ in 0..3 {
        task();
    }
    let mut times = Vec::with_capacity(n);
    for _ in 0..n {
        let start = Instant::now();
        task();
        times.push(start.elapsed().as_nanos() as u64);
    }
    times.sort_unstable();
    let q = |percent: usize| times[(n * percent).div_ceil(100) - 1];
    json!({"n":n,"median_ns":q(50),"p95_ns":q(95),"p99_ns":q(99),"operations_per_second":n as f64*1e9/times.iter().sum::<u64>() as f64})
}
fn main() {
    if cfg!(debug_assertions) {
        panic!("use --release");
    }
    let source = include_str!("../../../examples/atelier.ax");
    let mut s = Session::new(source).unwrap();
    let config = Settings {
        width: 240,
        height: 144,
        samples: 4,
        bounces: 4,
        seed: 27,
        ..Default::default()
    };
    let base = s.current();
    let mut result = json!({"source":"examples/atelier.ax","settings":config,"os":std::env::consts::OS,"arch":std::env::consts::ARCH,
        "threads":std::thread::available_parallelism().map_or(1,usize::from).min(24),
        "triangles":base.parts.iter().map(|p|p.mesh.triangles().len()).sum::<usize>()});
    let mut last = None;
    result["beauty"] = samples(100, || {
        let frame = render(&base.parts, &base.finishes, &config).unwrap();
        last = Some(black_box(frame));
    });
    result["encode_png"] = samples(100, || {
        black_box(last.as_ref().unwrap().png().unwrap());
    });
    let ids = Settings {
        pass: Pass::Object,
        ..config
    };
    result["object_ids"] = samples(100, || {
        black_box(render(&base.parts, &base.finishes, &ids).unwrap());
    });
    let mut i = 0;
    let angles = ["-96deg", "-74deg"];
    result["fresh_session"] = samples(25, || {
        i ^= 1;
        black_box(Session::with_settings(source, &[("sea__bend", angles[i])]).unwrap());
    });
    i = 0;
    result["elbow_edit"] = samples(25, || {
        i ^= 1;
        let out = s.edit(&[("sea__bend", angles[i])]).unwrap();
        assert_eq!(out.profile.generated_triangles, 0);
        black_box(out);
    });
    result["elbow_profile"] = json!(s.current().profile);
    result["emission_edit"] = samples(100, || {
        i ^= 1;
        let out = s.edit(&[("power", ["6", "9"][i])]).unwrap();
        assert_eq!(out.profile.reused_placements, 44);
        assert!(out.scene.clearances.iter().all(|c| c.reused));
        black_box(out);
    });
    println!("{}", serde_json::to_string_pretty(&result).unwrap());
}
