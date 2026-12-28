use super::*;

#[derive(Default, Clone)]
struct Pixel {
    mean: V,
    m2: V,
    count: u32,
    consistent: bool,
    done: bool,
}
#[derive(Clone, Debug, Serialize)]
pub struct Sampling {
    pub paths: u64,
    pub budget: u64,
    pub active: usize,
    pub min_spp: u32,
    pub max_spp: u32,
    pub mean_spp: f64,
}

fn radical_inverse_3(mut i: u32) -> f64 {
    let mut value = 0.;
    let mut factor = 1. / 3.;
    while i > 0 {
        value += f64::from(i % 3) * factor;
        i /= 3;
        factor /= 3.;
    }
    value
}
impl Pixel {
    fn sample(&mut self, s: &Studio, cams: &[Camera], id: usize, batch: u32, limit: u32) {
        if self.done {
            return;
        }
        let o = s.opts;
        let (w, h) = if o.quad {
            (o.width / 2, o.height / 2)
        } else {
            (o.width, o.height)
        };
        let (x, y) = (id % o.width, id / o.width);
        let cam = &cams[2 * (y / h) + x / w];
        let seed = o.seed ^ (id as u64).wrapping_mul(0xd6e8feb86659fd93);
        let mut shift = Rng(seed);
        let (ox, oy) = (shift.next(), shift.next());
        for i in self.count..limit.min(self.count.saturating_add(batch)) {
            let (jx, jy) = if limit == 1 {
                (0.5, 0.5)
            } else {
                (
                    (ox + f64::from(i.reverse_bits()) / 4294967296.).fract(),
                    (oy + radical_inverse_3(i)).fract(),
                )
            };
            let mut rng = Rng(seed ^ (u64::from(i) + 1).wrapping_mul(0xa0761d6478bd642f));
            let r = cam.ray(
                ((x % w) as f64 + jx) / w as f64,
                ((y % h) as f64 + jy) / h as f64,
                if o.pass == Pass::Beauty {
                    o.aperture
                } else {
                    0.
                },
                &mut rng,
            );
            let value = if o.pass == Pass::Beauty {
                s.beauty(r, &mut rng)
            } else {
                s.diagnostic(r, &mut rng, cam)
            };
            self.count += 1;
            let n = f64::from(self.count);
            let delta = value - self.mean;
            self.mean += delta / n;
            if o.adaptive > 0. {
                self.m2 += delta * (value - self.mean);
                if self.count >= o.min_samples && self.count.is_multiple_of(4) {
                    let tolerance = (self.mean.abs() + V::splat(0.02)) * o.adaptive;
                    let ok = self.m2.cmple(tolerance * tolerance * (n * (n - 1.))).all();
                    if ok && self.consistent {
                        self.done = true;
                        break;
                    }
                    self.consistent = ok;
                }
            }
        }
        self.done |= self.count == limit;
    }
}

/// Retains the scene, cameras and unfiltered linear statistics across passes.
pub struct Progressive<'a> {
    studio: Studio<'a>,
    cameras: Vec<Camera>,
    pixels: Vec<Pixel>,
    limit: u32,
    threads: usize,
    w: usize,
    h: usize,
}
impl<'a> Progressive<'a> {
    pub fn new(parts: &[Part], palette: &Palette, opts: &'a Settings) -> Result<Self, String> {
        Self::with_framing(parts, palette, opts, None)
    }
    pub fn with_framing(
        parts: &[Part],
        palette: &Palette,
        opts: &'a Settings,
        framing: Option<Bounds>,
    ) -> Result<Self, String> {
        let (tree, center, scale, ground) = prepare(parts, palette, opts, framing)?;
        let lights = Lights::studio(&tree, opts.studio);
        let (width, height) = (opts.width, opts.height);
        let (w, h) = if opts.quad {
            (width / 2, height / 2)
        } else {
            (width, height)
        };
        let mut views = vec![(opts.azimuth, opts.elevation)];
        if opts.quad {
            views.extend([(0., 0.), (90., 0.), (0., 90.)]);
        }
        let cameras = views
            .iter()
            .map(|&(a, e)| {
                Camera::fit(
                    &tree,
                    a,
                    e,
                    w as f64 / h as f64,
                    opts.fov,
                    framing.map(|b| b.size() * (0.5 / scale)),
                )
            })
            .collect();
        Ok(Self {
            studio: Studio {
                tree,
                lights,
                ground,
                center,
                scale,
                opts,
            },
            cameras,
            pixels: vec![Pixel::default(); width * height],
            limit: if matches!(opts.pass, Pass::Object | Pass::Material) {
                1
            } else {
                opts.samples
            },
            threads: std::thread::available_parallelism()
                .map_or(1, usize::from)
                .min(24)
                .min(height),
            w,
            h,
        })
    }

    pub fn advance(&mut self, batch: u32) -> Result<Sampling, String> {
        self.advance_cancellable(batch, &std::sync::atomic::AtomicBool::new(false))
    }
    /// Cancel between small runs of pixels. A cancelled job has a partial
    /// batch. Advance to the cap before asking for a complete frame.
    pub fn advance_cancellable(
        &mut self,
        batch: u32,
        cancel: &std::sync::atomic::AtomicBool,
    ) -> Result<Sampling, String> {
        use std::sync::atomic::Ordering;
        if batch == 0 {
            return Err("positive batch required".into());
        }
        let (s, cams, limit) = (&self.studio, &self.cameras, self.limit);
        // Assign small tiles dynamically since settled pixels are cheap.
        let chunk = s.opts.width * 4;
        let queue = std::sync::Mutex::new(self.pixels.chunks_mut(chunk).enumerate());
        std::thread::scope(|scope| {
            for _ in 0..self.threads {
                scope.spawn(|| {
                    loop {
                        let block = queue.lock().unwrap().next();
                        let Some((idx, row)) = block else { break };
                        for (i, p) in row.iter_mut().enumerate() {
                            if i.is_multiple_of(32) && cancel.load(Ordering::Relaxed) {
                                return;
                            }
                            p.sample(s, cams, idx * chunk + i, batch, limit);
                        }
                    }
                });
            }
        });
        if cancel.load(Ordering::Relaxed) {
            return Err("render cancelled".into());
        }
        let mut stats = Sampling {
            paths: 0,
            budget: self.pixels.len() as u64 * u64::from(limit),
            active: 0,
            min_spp: limit,
            max_spp: 0,
            mean_spp: 0.,
        };
        for p in &self.pixels {
            if !p.mean.is_finite() {
                return Err("non-finite path radiance".into());
            }
            stats.paths += u64::from(p.count);
            stats.active += usize::from(!p.done);
            stats.min_spp = stats.min_spp.min(p.count);
            stats.max_spp = stats.max_spp.max(p.count);
        }
        stats.mean_spp = stats.paths as f64 / self.pixels.len() as f64;
        Ok(stats)
    }
    pub fn frame(&self) -> Result<Frame, String> {
        if self.pixels.iter().any(|p| p.count == 0) {
            return Err("advance before requesting a frame".into());
        }
        let s = &self.studio;
        let opts = s.opts;
        let mut rgb = self.pixels.iter().map(|p| p.mean).collect::<Vec<_>>();
        if opts.denoise {
            filter::apply(s, &self.cameras, &mut rgb, self.w, self.h);
        }
        if rgb.iter().any(|v| !v.is_finite()) {
            return Err("non-finite output".into());
        }
        Ok(Frame {
            rgb,
            width: opts.width,
            height: opts.height,
            world_center: s.center,
            world_scale_m: s.scale,
            threads: self.threads,
            pass: opts.pass,
            exposure: opts.exposure,
        })
    }
}
