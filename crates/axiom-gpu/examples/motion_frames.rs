//! Live comparison of fixed-camera GPU refits with independently posed, rebuilt frames.
use axiom_language::Session;
use axiom_motion::Clip;
use axiom_render::{Pass, Settings};
use serde_json::json;

fn pixels(bytes: &[u8]) -> Vec<u8> {
    let mut r = png::Decoder::new(std::io::Cursor::new(bytes))
        .read_info()
        .unwrap();
    let mut out = vec![0; r.output_buffer_size().unwrap()];
    r.next_frame(&mut out).unwrap();
    out
}
fn main() {
    let (source, clip) = match std::env::args().nth(1).as_deref() {
        Some("--press") => (
            include_str!("../../../examples/press.ax"),
            include_str!("../../../examples/press.json"),
        ),
        Some("--relay") => (
            include_str!("../../../examples/relay.ax"),
            include_str!("../../../examples/relay.json"),
        ),
        None => (
            include_str!("../../../examples/meridian.ax"),
            include_str!("../../../examples/meridian.json"),
        ),
        _ => panic!("expected --press, --relay or no argument"),
    };
    let session = Session::new(source).unwrap();
    let e = session.current();
    let tl = Clip::parse(clip).unwrap().bind(&e.parts).unwrap();
    let opts = Settings {
        width: 384,
        height: 432,
        azimuth: 14.,
        elevation: 10.,
        fov: 17.,
        samples: 1,
        pass: Pass::Object,
        ..Default::default()
    };
    let count = if tl.linkage_count() > 0 { 96 } else { 8 };
    let mut frames = vec![];
    let gpu = axiom_gpu::sequence(&tl, &e.finishes, &opts, count, |_, png| {
        frames.push(pixels(png));
        Ok(())
    })
    .unwrap();
    let mut audit = vec![];
    let fit = gpu.framing.unwrap();
    let reference_frame = |parts: &[_]| {
        let mut job =
            axiom_render::Progressive::with_framing(parts, &e.finishes, &opts, Some(fit.bounds))
                .unwrap();
        job.advance(opts.samples).unwrap();
        job.frame().unwrap()
    };
    for i in if tl.linkage_count() > 0 {
        [0usize, 17, 41, 95]
    } else {
        [0usize, 1, 2, 7]
    } {
        let t = tl.duration() * (i as f64 / f64::from(count));
        let posed = tl.pose(t).unwrap();
        let cpu = reference_frame(&posed);
        let encoded = cpu.png().unwrap();
        let fresh = reference_frame(&tl.pose(t).unwrap());
        assert_eq!(cpu.rgb, fresh.rgb);
        assert_eq!(encoded, fresh.png().unwrap());
        let (snap, _) = axiom_gpu::preview_framed(&posed, &e.finishes, &opts, Some(fit)).unwrap();
        let difference = |v: &[u8]| -> usize {
            assert_eq!(frames[i].len(), v.len());
            frames[i]
                .as_chunks::<3>()
                .0
                .iter()
                .zip(v.as_chunks::<3>().0)
                .filter(|(a, b)| a != b)
                .count()
        };
        let rebuilt = difference(&pixels(&snap));
        let reference = difference(&pixels(&encoded));
        let changed = difference(&frames[0]);
        assert!(
            rebuilt < 32 && reference < 32,
            "refit and rebuild differ by {rebuilt}, CPU {reference}"
        );
        if i != 0 {
            assert!(changed > 30);
        }
        audit.push(json!({"time_s":t,"refit_vs_rebuilt_gpu_pixels":rebuilt,"refit_vs_cpu_pixels":reference,"changed_from_first":changed,"repeat_cpu_raw_equal":true,"repeat_cpu_png_equal":true}));
    }
    println!("{}", json!({"settings":opts,"gpu":gpu,"audit":audit}));
}
