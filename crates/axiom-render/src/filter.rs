//! Optional two-scale edge-aware filter. Linear radiance guides supplement
//! center-ray object, material, face normal and depth discontinuities.
use super::*;

#[derive(Copy, Clone)]
struct Guide {
    object: u32,
    slot: u32,
    n: V,
    z: f64,
}

pub(super) fn apply(studio: &Studio<'_>, cameras: &[Camera], rgb: &mut [V], w: usize, h: usize) {
    let width = studio.opts.width;
    let sigma = (1.5 / (studio.opts.samples as f64).sqrt()).clamp(0.058, 0.40);
    // Keep the four viewports independent, including at the center seams.
    for (view, cam) in cameras.iter().enumerate() {
        let offset = (view / 2) * width * h + (view % 2) * w;
        let mut guides = Vec::with_capacity(w * h);
        let mut a = Vec::with_capacity(w * h);
        let mut b = vec![V::ZERO; w * h];
        for y in 0..h {
            for x in 0..w {
                let ray = cam.ray(
                    (x as f64 + 0.5) / w as f64,
                    (y as f64 + 0.5) / h as f64,
                    0.,
                    &mut Rng(0),
                );
                let guide = if let Some(hit) = studio.tree.trace(ray, studio.floor(ray), false) {
                    let tri = &studio.tree.tris[hit.id];
                    Guide {
                        object: tri.object,
                        slot: tri.slot,
                        n: tri.n,
                        z: hit.t,
                    }
                } else {
                    Guide {
                        object: 0,
                        slot: 0,
                        n: V::Y,
                        z: 0.,
                    }
                };
                guides.push(guide);
                a.push(rgb[offset + y * width + x]);
            }
        }
        for step in [1isize, 2] {
            let kernel = [1., 4., 6., 4., 1.];
            for y in 0..h {
                for x in 0..w {
                    let i = y * w + x;
                    let g = guides[i];
                    let mut sum = V::ZERO;
                    let mut total = 0.;
                    for (j, &ky) in kernel.iter().enumerate() {
                        let yy = y.wrapping_add_signed((j as isize - 2) * step);
                        if yy >= h {
                            continue;
                        }
                        for (k, &kx) in kernel.iter().enumerate() {
                            let xx = x.wrapping_add_signed((k as isize - 2) * step);
                            if xx >= w {
                                continue;
                            }
                            let r = yy * w + xx;
                            let f = guides[r];
                            if g.object != f.object
                                || g.slot != f.slot
                                || (g.z - f.z).abs() > 0.025 * step as f64
                            {
                                continue;
                            }
                            let cos = g.n.dot(f.n).clamp(0., 1.);
                            let delta = (a[i] - a[r]).length_squared()
                                / ((a[i].length_squared() + a[r].length_squared() + 0.01)
                                    * sigma
                                    * sigma);
                            let weight = kx * ky * cos.powi(32) / (1. + delta * delta);
                            sum += a[r] * weight;
                            total += weight;
                        }
                    }
                    b[i] = sum / total;
                }
            }
            std::mem::swap(&mut a, &mut b);
        }
        for y in 0..h {
            rgb[offset + y * width..offset + y * width + w].copy_from_slice(&a[y * w..(y + 1) * w]);
        }
    }
}
