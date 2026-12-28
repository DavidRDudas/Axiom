use axiom_geometry::{Palette, Part, Point, Surface, cuboid};
use axiom_render::*;
use std::io::Cursor;

fn model() -> Vec<Part> {
    vec![Part {
        name: "cube".into(),
        mesh: cuboid(Point::ONE).unwrap().with_material(0x123456),
    }]
}
fn config() -> Settings {
    Settings {
        width: 40,
        height: 32,
        samples: 5,
        azimuth: 0.,
        elevation: 0.,
        floor: false,
        ..Default::default()
    }
}
fn read_png(frame: &Frame) -> Vec<u8> {
    let mut decoder = png::Decoder::new(Cursor::new(frame.png().unwrap()))
        .read_info()
        .unwrap();
    let mut buf = vec![0; decoder.output_buffer_size().unwrap()];
    let info = decoder.next_frame(&mut buf).unwrap();
    assert_eq!(
        (info.width as usize, info.height as usize),
        (frame.width, frame.height)
    );
    buf
}
#[test]
fn reproducible_parallel_beauty_and_hdr() {
    let obj = model();
    let mut c = config();
    let palette = Palette::default();
    let a = render(&obj, &palette, &c).unwrap();
    assert_eq!(
        a.png().unwrap(),
        render(&obj, &palette, &c).unwrap().png().unwrap()
    );
    assert!(a.pfm().unwrap().starts_with(b"PF\n40 32\n-1.0\n"));
    assert_eq!(
        a.pfm().unwrap().len(),
        b"PF\n40 32\n-1.0\n".len() + 40 * 32 * 12
    );
    c.seed += 1;
    assert_ne!(read_png(&a), read_png(&render(&obj, &palette, &c).unwrap()));
    c.denoise = true;
    c.quad = true;
    c.aperture = 0.003;
    let b = render(&obj, &palette, &c).unwrap();
    assert!(b.rgb.iter().all(|x| x.is_finite() && x.min_element() >= 0.));
}
#[test]
fn numeric_and_id_passes() {
    let obj = model();
    let mut c = config();
    for (p, color) in [
        (Pass::Object, [1, 0, 0]),
        (Pass::Material, [0x56, 0x34, 0x12]),
        (Pass::Silhouette, [255; 3]),
        (Pass::Normals, [128, 128, 255]),
    ] {
        c.pass = p;
        let f = render(&obj, &Palette::default(), &c).unwrap();
        let bytes = read_png(&f);
        let center = 3 * (16 * 40 + 20);
        assert_eq!(&bytes[center..center + 3], &color);
        assert_eq!(&bytes[..3], &[0; 3]);
        assert!(f.pfm().is_err());
    }
    for p in [
        Pass::Depth,
        Pass::Position,
        Pass::Roughness,
        Pass::Ao,
        Pass::Albedo,
    ] {
        c.pass = p;
        let f = render(&obj, &Palette::default(), &c).unwrap();
        assert!(f.rgb[16 * 40 + 20].max_element() > 0.);
    }
}
#[test]
fn emissive_radiance_and_limits() {
    let obj = model();
    let mut c = Settings {
        studio: 0.,
        ..config()
    };
    let surface = Surface {
        color: Point::new(1., 0.5, 0.2),
        emission: 4.,
        ..Surface::swatch(0)
    };
    let palette = Palette::from([(0x123456, surface)]);
    let f = render(&obj, &palette, &c).unwrap();
    assert!(f.rgb[16 * 40 + 20].distance(surface.color * 4.) < 1e-12);
    c.samples = 0;
    assert!(render(&obj, &palette, &c).is_err());
    c.samples = u32::MAX;
    assert!(render(&obj, &palette, &c).is_err());
    c = config();
    c.fov = f64::NAN;
    assert!(render(&obj, &palette, &c).is_err());
    assert!(render(&[], &palette, &config()).is_err());
}
#[test]
fn progressive_prefix_and_stopping_are_batch_invariant() {
    let parts = model();
    let palette = Palette::default();
    for adaptive in [0., 0.12] {
        let c = Settings {
            samples: 32,
            min_samples: 8,
            adaptive,
            quad: true,
            ..config()
        };
        let mut job = Progressive::new(&parts, &palette, &c).unwrap();
        assert!(job.frame().is_err());
        assert!(job.advance(0).is_err());
        job.advance(5).unwrap();
        assert_eq!(
            job.frame().unwrap().rgb,
            render(
                &parts,
                &palette,
                &Settings {
                    samples: 5,
                    adaptive: 0.,
                    ..c.clone()
                }
            )
            .unwrap()
            .rgb
        );
        let stats = loop {
            let state = job.advance(7).unwrap();
            if state.active == 0 {
                break state;
            }
        };
        assert_eq!(stats.paths < stats.budget, adaptive > 0.);
        assert!(stats.min_spp >= 12);
        assert_eq!(
            job.frame().unwrap().rgb,
            render(&parts, &palette, &c).unwrap().rgb
        );
        assert_eq!(job.advance(100).unwrap().paths, stats.paths);
    }
}
#[test]
fn matched_index_slab_has_metric_transmission() {
    let tint = Point::new(0.9, 0.7, 0.5);
    let glass = Surface {
        color: Point::ONE,
        metallic: 0.,
        roughness: 0.,
        emission: 0.,
        texture: None,
        glass: Some(axiom_geometry::Glass {
            ior: 1.,
            tint,
            distance_m: 0.5,
        }),
    };
    let o = Settings {
        width: 31,
        height: 31,
        samples: 1,
        bounces: 3,
        ..config()
    };
    let frame = render(&model(), &Palette::from([(0x123456, glass)]), &o).unwrap();
    let expected = Point::new(0.56, 0.62, 0.73) * 0.64 * tint * tint;
    assert!((frame.rgb[15 * 31 + 15] - expected).length() < 1e-7);
}
#[test]
fn rejects_invalid_adaptive_modes() {
    for setting in [
        Settings {
            adaptive: f64::NAN,
            ..config()
        },
        Settings {
            adaptive: 0.05,
            min_samples: 6,
            ..config()
        },
        Settings {
            adaptive: 0.05,
            min_samples: 4,
            pass: Pass::Depth,
            ..config()
        },
    ] {
        assert!(setting.validate().is_err());
    }
}
#[test]
fn cancellation_leaves_a_resumable_job() {
    use std::sync::atomic::{AtomicBool, Ordering};
    let (parts, c, palette) = (model(), config(), Palette::default());
    let flag = AtomicBool::new(true);
    let mut job = Progressive::new(&parts, &palette, &c).unwrap();
    assert!(job.advance_cancellable(4, &flag).is_err());
    assert!(job.frame().is_err());
    flag.store(false, Ordering::Relaxed);
    job.advance_cancellable(c.samples, &flag).unwrap();
    assert_eq!(
        job.frame().unwrap().rgb,
        render(&parts, &palette, &c).unwrap().rgb
    );
}
