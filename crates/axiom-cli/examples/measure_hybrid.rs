//! Probe the actual returned triangles and independently sample the analytic zero set.
use axiom_geometry::{DistanceIndex, Point as V};
use axiom_language::Session;
use serde_json::json;
use std::f64::consts::TAU;
use std::time::Instant;
fn main() {
    let mut rows = vec![];
    for (name, formula) in [
        ("sphere", "sdf_sphere(50mm)"),
        ("torus", "sdf_torus(45mm,15mm)"),
    ] {
        for mm in [4., 2., 1.] {
            let source = format!("field={formula}\nsolid=to_mesh(field,{mm}mm)");
            let t = Instant::now();
            let scene = Session::new(&source).unwrap();
            let seconds = t.elapsed().as_secs_f64();
            let e = scene.current();
            let mesh = &e.parts[0].mesh;
            let report = &e.conversions["solid"][0];
            let index = DistanceIndex::new(mesh).unwrap();
            let residual = |p: V| {
                if name == "sphere" {
                    (p.length() - 0.05).abs()
                } else {
                    ((p.x.hypot(p.z) - 0.045).hypot(p.y) - 0.015).abs()
                }
            };
            let mut max_forward = 0f64;
            for id in 0..mesh.triangles().len() {
                let [a, b, c] = mesh.triangle_points(id);
                for x in [
                    a,
                    b,
                    c,
                    (a + b) / 2.,
                    (b + c) / 2.,
                    (c + a) / 2.,
                    (a + b + c) / 3.,
                ] {
                    max_forward = max_forward.max(residual(x));
                }
            }
            let mut max_reverse = 0f64;
            let mut squared = 0.;
            let n = 8192;
            for i in 0..n {
                let theta = TAU * i as f64 * 0.6180339887498949;
                let (s, c) = theta.sin_cos();
                let v = (i as f64 + 0.5) / n as f64;
                let (r, y) = if name == "sphere" {
                    let y = 2. * v - 1.;
                    (0.05 * (1. - y * y).sqrt(), 0.05 * y)
                } else {
                    let (a, b) = (TAU * v).sin_cos();
                    (0.045 + 0.015 * b, 0.015 * a)
                };
                let d = index.signed_distance(V::new(r * c, y, r * s)).abs();
                max_reverse = max_reverse.max(d);
                squared += d * d;
            }
            assert!(max_forward <= report.bound_m + 1e-12 && report.bound_m <= mm / 1000.);
            assert!(max_reverse <= mm / 1000.);
            let exact = if name == "sphere" {
                2. * TAU * 0.05f64.powi(3) / 3.
            } else {
                0.5 * TAU * TAU * 0.045 * 0.015 * 0.015
            };
            rows.push(json!({"model":name,"source":source,"validated_session_s":seconds,"report":report,
                "max_mesh_to_analytic_sample_m":max_forward,"max_analytic_to_mesh_sample_m":max_reverse,
                "rms_analytic_to_mesh_sample_m":(squared/n as f64).sqrt(),"surface_samples":n,
                "volume_relative_error":(mesh.inspect().signed_volume/exact-1.).abs()}));
        }
    }
    let start = Instant::now();
    let scene = Session::new(include_str!("../../../examples/halo.ax")).unwrap();
    let seconds = start.elapsed().as_secs_f64();
    let frame = &scene.current().parts[0].mesh;
    let index = DistanceIndex::new(frame).unwrap();
    let mut radial = f64::INFINITY;
    let mut seat = f64::INFINITY;
    for j in 0..=48 {
        for i in 0..128 {
            let (s, c) = (TAU * i as f64 / 128.).sin_cos();
            let r = 0.010 * j as f64 / 48.;
            let y = 0.066 + 0.025 * j as f64 / 48.;
            radial = radial.min(index.signed_distance(V::new(0.010 * c, y, 0.010 * s)));
            seat = seat.min(index.signed_distance(V::new(r * c, 0.064, r * s)));
        }
    }
    let halo = json!({"source":"examples/halo.ax","validated_session_s":seconds,
        "seat_probes_per_region":49*128,"min_side_signed_distance_to_frame_m":radial,
        "min_seat_signed_distance_to_frame_m":seat,"frame_min_y_m":index.bounds().min.y,
        "conversions":scene.current().conversions});
    println!(
        "{}",
        serde_json::to_string_pretty(&json!({"probes":rows,"halo":halo})).unwrap()
    );
}
