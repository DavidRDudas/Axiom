//! Live adapter check. This stays outside ordinary unit tests so CPU-only CI can run.
use axiom_language::Session;
use axiom_render::{Pass, Progressive, Settings};
use serde_json::json;
use std::time::Instant;
fn decode(bytes: &[u8]) -> Vec<u8> {
    let mut r = png::Decoder::new(std::io::Cursor::new(bytes))
        .read_info()
        .unwrap();
    let mut rgb = vec![0; r.output_buffer_size().unwrap()];
    let data = r.next_frame(&mut rgb).unwrap();
    assert_eq!(data.color_type, png::ColorType::Rgb);
    rgb
}
fn linear(x: u8) -> f64 {
    let c = f64::from(x) / 255.;
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}
fn main() {
    let session = Session::new(include_str!("../../../examples/tide.ax")).unwrap();
    let e = session.current();
    let base = Settings {
        width: 386,
        height: 254,
        azimuth: 4.,
        elevation: 19.,
        fov: 28.,
        exposure: -0.55,
        studio: 0.9,
        samples: 1,
        quad: true,
        seed: 27,
        bounces: 14,
        ..Default::default()
    };
    let mut checks = vec![];
    let mut valid = true;
    for pass in [
        Pass::Object,
        Pass::Material,
        Pass::Silhouette,
        Pass::Depth,
        Pass::Albedo,
        Pass::Normals,
        Pass::Position,
        Pass::Roughness,
    ] {
        let o = Settings {
            pass,
            ..base.clone()
        };
        let frame = axiom_render::render(&e.parts, &e.finishes, &o).unwrap();
        let a = decode(&frame.png().unwrap());
        let (png, report) = axiom_gpu::preview(&e.parts, &e.finishes, &o).unwrap();
        let b = decode(&png);
        assert_eq!(a.len(), b.len());
        let mismatches = a
            .as_chunks::<3>()
            .0
            .iter()
            .zip(b.as_chunks::<3>().0)
            .filter(|(a, b)| a != b)
            .count();
        let mae = a
            .iter()
            .zip(&b)
            .map(|(a, b)| f64::from(a.abs_diff(*b)))
            .sum::<f64>()
            / (a.len() as f64);
        let mut row = json!({"pass":pass,"gpu":report,"different_pixels":mismatches,"pixels":frame.rgb.len(),"mae_8bit":mae});
        if pass == Pass::Albedo {
            let mae = frame
                .rgb
                .iter()
                .flat_map(|p| p.to_array())
                .zip(&b)
                .map(|(x, &y)| (x - linear(y)).abs())
                .sum::<f64>()
                / b.len() as f64;
            row["linear_albedo_mae_vs_decoded_gpu"] = json!(mae);
        }
        if mae > 0.3
            || (matches!(pass, Pass::Silhouette | Pass::Object | Pass::Material)
                && mismatches > frame.rgb.len() / 1000)
        {
            valid = false
        }
        checks.push(row);
    }
    let fixed = Settings {
        width: 224,
        height: 152,
        quad: false,
        samples: 96,
        min_samples: 16,
        ..base.clone()
    };
    let path = |adaptive| {
        let o = Settings {
            adaptive,
            ..fixed.clone()
        };
        let start = Instant::now();
        let mut job = Progressive::new(&e.parts, &e.finishes, &o).unwrap();
        let stats = job.advance(o.samples).unwrap();
        let f = job.frame().unwrap();
        (
            f.rgb,
            json!({"settings":o,"seconds":start.elapsed().as_secs_f64(),"sampling":stats}),
        )
    };
    let (a, fixed_report) = path(0.);
    let (b, adaptive_report) = path(0.065);
    let rmse = (a
        .iter()
        .zip(&b)
        .map(|(a, b)| (*a - *b).length_squared())
        .sum::<f64>()
        / (3 * a.len()) as f64)
        .sqrt();
    let mean = |v: &[axiom_geometry::Point]| {
        v.iter().copied().sum::<axiom_geometry::Point>() / (v.len() as f64)
    };
    println!("{}",serde_json::to_string_pretty(&json!({"scene":"examples/tide.ax","diagnostics":checks,"settings":base,"within_tolerance":valid,
        "sampling":{"linear_rgb_rmse":rmse,"fixed_mean_rgb":mean(&a),"adaptive_mean_rgb":mean(&b),"fixed":fixed_report,"adaptive":adaptive_report}})).unwrap());
    assert!(valid, "GPU diagnostics exceeded tolerance");
}
