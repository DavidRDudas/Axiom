//! Single-threaded Windows/Linux kernel microbenchmark. No process startup or file IO.
use axiom_csg::{Operation, boolean};
use axiom_geometry::{Bvh, DEFAULT_SCAN_BUDGET, Mesh, Point, Transform, cuboid, cylinder};
use std::{hint::black_box, time::Instant};

fn median_ns<T>(mut f: impl FnMut() -> T) -> u128 {
    let mut elapsed = [0; 21];
    for _ in 0..2 {
        black_box(f());
    }
    for t in &mut elapsed {
        let start = Instant::now();
        let result = black_box(f());
        *t = start.elapsed().as_nanos();
        drop(result);
    }
    elapsed.sort_unstable();
    elapsed[10]
}

fn profile(name: &str, mut stock: Mesh, tools: Vec<Mesh>) {
    for (index, cutter) in tools.iter().enumerate() {
        stock.check_intersections().unwrap();
        cutter.check_intersections().unwrap();
        let cut = || boolean(&stock, cutter, Operation::Difference).unwrap();
        let ns = median_ns(cut);
        let out = cut();
        let result = out.mesh;
        let fresh = median_ns(|| {
            let m = Mesh::new(result.positions().to_vec(), result.triangles().to_vec()).unwrap();
            m.check_intersections().unwrap();
            m.inspect()
        });
        let report = result.inspect();
        assert_eq!(result.topology().report(), &report);
        let topology_ns = median_ns(|| result.topology());
        let build_ns = median_ns(|| Bvh::new(&result));
        assert_eq!(report.genus, Some(index as i64 + 1));
        let delta = result.intersection_scan(DEFAULT_SCAN_BUDGET);
        let full = Bvh::new(&result).scan_all(DEFAULT_SCAN_BUDGET);
        assert!(delta.complete && full.complete && full.suspect_pairs == 0);
        assert_eq!(delta.suspect_pairs, full.suspect_pairs);
        assert!(delta.tested_pairs <= full.tested_pairs && delta.work <= full.work);
        println!(
            "{name},{},{},{},{},{ns},{fresh},{},{},{},{},{},{topology_ns},{build_ns},{},{},{},{},{}",
            index + 1,
            out.info.algorithm,
            stock.triangles().len(),
            report.triangles,
            delta.reused_faces,
            delta.tested_pairs,
            full.tested_pairs,
            delta.work,
            full.work,
            report.edges,
            delta.reused_edges,
            delta.reused_nodes,
            delta.refit_nodes,
            delta.built_nodes
        );
        stock = result;
    }
}
fn main() {
    if cfg!(debug_assertions) {
        eprintln!("Use --release for comparable timings.");
    }
    let moved = |m: Mesh, x, z| {
        m.transformed(Transform::from_translation(Point::new(x, 0., z)))
            .unwrap()
    };
    println!(
        "case,cut,algorithm,input_triangles,output_triangles,boolean_ns,fresh_copy_and_screen_ns,reused_faces,tested_pairs,full_pairs,work,full_work,fresh_topology_ns,fresh_bvh_ns,edges,reused_edges,reused_nodes,refit_nodes,built_nodes"
    );
    profile(
        "vent_panel",
        cuboid(Point::new(3., 0.1, 1.6)).unwrap(),
        (0..10)
            .map(|i| {
                moved(
                    cuboid(Point::new(0.1, 0.4, 1.2)).unwrap(),
                    i as f64 * 0.25 - 1.125,
                    0.,
                )
            })
            .collect(),
    );
    let mut cutters = vec![cylinder(0.5, 0.6, 48).unwrap()];
    for (x, z) in [(1.4, -0.5), (-1.4, -0.5), (1.4, 0.5), (-1.4, 0.5)] {
        cutters.push(moved(cylinder(0.25, 0.6, 32).unwrap(), x, z));
    }
    profile(
        "flange_plate",
        cuboid(Point::new(4., 0.4, 2.)).unwrap(),
        cutters,
    );
    if std::env::args().any(|arg| arg == "--stress") {
        profile(
            "drilled_grid",
            cuboid(Point::new(5., 0.25, 4.)).unwrap(),
            (0..20)
                .map(|i| {
                    moved(
                        cylinder(0.16, 0.5, 20).unwrap(),
                        (i % 5) as f64 - 2.,
                        1.5 - (i / 5) as f64,
                    )
                })
                .collect(),
        );
        profile(
            "long_vent",
            cuboid(Point::new(9., 0.1, 1.6)).unwrap(),
            (0..32)
                .map(|i| {
                    moved(
                        cuboid(Point::new(0.1, 0.4, 1.2)).unwrap(),
                        i as f64 * 0.25 - 3.875,
                        0.,
                    )
                })
                .collect(),
        );
    }
}
