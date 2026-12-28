//! Deterministic CPU raster and high-to-low projection.
use super::*;
use uv::Atlas;
pub(super) struct Maps {
    pub pngs: [Vec<u8>; 3],
    pub frames: Vec<Vec<Frame>>,
    pub report: Value,
}
pub(super) struct Frame {
    pub n: [V; 3],
    pub t: [V; 3],
}

fn smooth(m: &Mesh) -> Vec<[V; 3]> {
    let mut at = vec![Vec::new(); m.positions().len()];
    let mut ns = Vec::new();
    for (i, t) in m.triangles().iter().enumerate() {
        let p = m.triangle_points(i);
        let n = normal(p);
        ns.push(n);
        for k in 0..3 {
            let a = p[(k + 1) % 3] - p[k];
            let b = p[(k + 2) % 3] - p[k];
            at[t[k] as usize].push((i, a.cross(b).length().atan2(a.dot(b))));
        }
    }
    m.triangles()
        .iter()
        .enumerate()
        .map(|(i, t)| {
            t.map(|v| {
                let mut n = V::ZERO;
                for &(j, w) in &at[v as usize] {
                    if ns[i].dot(ns[j]) >= 0.55 && slot(m, i) == slot(m, j) {
                        n += ns[j] * w;
                    }
                }
                n.try_normalize().unwrap_or(ns[i])
            })
        })
        .collect()
}

#[derive(Clone, Copy)]
struct Pixel {
    part: u32,
    face: u32,
    bary: [f32; 2],
    err: f32,
}
fn raster(atlas: &Atlas, side: usize) -> Result<Vec<Pixel>> {
    let mut pix = vec![
        Pixel {
            part: 0,
            face: 0,
            bary: [0.; 2],
            err: f32::INFINITY
        };
        side * side
    ];
    let mut visits = 0;
    for (part, faces) in atlas.faces.iter().enumerate() {
        for (face, f) in faces.iter().enumerate() {
            let [a, b, c] = f.uv.map(|u| u * side as f64);
            let lo = a.min(b).min(c).floor();
            let hi = a.max(b).max(c).ceil();
            let det = (b - a).perp_dot(c - a);
            for y in lo.y as usize..hi.y as usize {
                for x in lo.x as usize..hi.x as usize {
                    visits += 1;
                    if visits > 180_000_000 {
                        return Err("texture raster budget exhausted".into());
                    }
                    let p = U::new(x as f64 + 0.5, y as f64 + 0.5);
                    let mut v = (p - a).perp_dot(c - a) / det;
                    let mut w = (b - a).perp_dot(p - a) / det;
                    let mut d = 0.;
                    if v.min(w) < 0. || v + w > 1. {
                        d = 0.50000001;
                        for (i, (s, e)) in [(a, b), (b, c), (c, a)].into_iter().enumerate() {
                            let edge = e - s;
                            let t = ((p - s).dot(edge) / edge.length_squared()).clamp(0., 1.);
                            let err = p.distance_squared(s + edge * t);
                            if err < d {
                                d = err;
                                (v, w) = match i {
                                    0 => (t, 0.),
                                    1 => (1. - t, t),
                                    _ => (0., 1. - t),
                                };
                            }
                        }
                        if d > 0.5 {
                            continue;
                        }
                    }
                    let target = &mut pix[y * side + x];
                    if d < target.err as f64 {
                        *target = Pixel {
                            part: part as u32,
                            face: face as u32,
                            bary: [v as f32, w as f32],
                            err: d as f32,
                        };
                    }
                }
            }
        }
    }
    Ok(pix)
}
fn interpolate([a, b, c]: [V; 3], v: f64, w: f64) -> V {
    a + (b - a) * v + (c - a) * w
}
fn srgb(x: f64) -> f64 {
    if x <= 0.0031308 {
        12.92 * x
    } else {
        1.055 * x.powf(1. / 2.4) - 0.055
    }
}
fn byte(x: f64) -> u8 {
    (255. * x.clamp(0., 1.)).round() as u8
}
fn encode(side: usize, data: &[u8]) -> Result<Vec<u8>> {
    let mut out = vec![];
    let mut enc = png::Encoder::new(&mut out, side as u32, side as u32);
    enc.set_color(png::ColorType::Rgb);
    enc.set_depth(png::BitDepth::Eight);
    enc.set_compression(png::Compression::Fast);
    let mut writer = enc.write_header().map_err(|e| e.to_string())?;
    writer.write_image_data(data).map_err(|e| e.to_string())?;
    writer.finish().map_err(|e| e.to_string())?;
    Ok(out)
}
fn pad(samples: &mut [[[u8; 3]; 3]], mut mask: Vec<bool>, side: usize) {
    for _ in 0..3 {
        let mut next = mask.clone();
        for (i, &on) in mask.iter().enumerate() {
            if !on {
                continue;
            }
            let (x, y) = (i % side, i / side);
            for row in y.saturating_sub(1)..=(y + 1).min(side - 1) {
                for col in x.saturating_sub(1)..=(x + 1).min(side - 1) {
                    let j = row * side + col;
                    if !next[j] {
                        samples[j] = samples[i];
                        next[j] = true;
                    }
                }
            }
        }
        mask = next;
    }
}

pub(super) fn bake(
    low: &[Part],
    high: &[Part],
    palette: &Palette,
    atlas: &Atlas,
    side: usize,
    rays: usize,
) -> Result<Maps> {
    let mut frames = vec![];
    for (p, part) in low.iter().enumerate() {
        let mut list = Vec::new();
        for (i, n) in smooth(&part.mesh).into_iter().enumerate() {
            let y = atlas.faces[p][i].v_axis;
            let t = n.map(|z| y.cross(z).normalize());
            list.push(Frame { n, t });
        }
        frames.push(list);
    }
    let source: Vec<_> = high
        .iter()
        .map(|p| (Bvh::new(&p.mesh), smooth(&p.mesh)))
        .collect();
    let mesh = Mesh::compose(high.iter().map(|p| &p.mesh))?;
    let scene = Bvh::new(&mesh);
    let span = mesh.bounds().unwrap().size().length();
    let pixels = raster(atlas, side)?;
    let mut samples = vec![[[0; 3], [128, 128, 255], [255, 255, 0]]; side * side];
    let workers = std::thread::available_parallelism().map_or(1, |n| n.get().min(24));
    let count = samples.len().div_ceil(workers * 4);
    let shade = |idx: usize, px: Pixel| {
        let (i, j) = (px.part as usize, px.face as usize);
        let [v, w] = px.bary.map(f64::from);
        let p = interpolate(low[i].mesh.triangle_points(j), v, w);
        let f = &frames[i][j];
        let n = interpolate(f.n, v, w).normalize();
        let tang = interpolate(f.t, v, w);
        let bit = n.cross(tang).normalize();
        let t = bit.cross(n);
        let (q, id) = source[i].0.nearest_surface(p).unwrap();
        let [a, b, c] = high[i].mesh.triangle_points(id);
        let h = (b - a).cross(c - a);
        let u = (q - a).cross(c - a).dot(h) / h.length_squared();
        let z = (b - a).cross(q - a).dot(h) / h.length_squared();
        let mut surf = interpolate(source[i].1[id], u, z).normalize();
        if surf.dot(n) <= 0. {
            surf = n;
        }
        let map = V::new(t.dot(surf), bit.dot(surf), n.dot(surf)) * 0.5 + V::splat(0.5);
        let material = slot(&low[i].mesh, j);
        let s = palette
            .get(&material)
            .copied()
            .unwrap_or_else(|| Surface::swatch(material))
            .at(q);
        let axis = surf.any_orthonormal_vector();
        let other = surf.cross(axis);
        let origin = q + h.normalize() * span * 1e-6;
        let mut hits = 0;
        let offset = (idx as u32).wrapping_mul(2654435761) as f64 / 4294967296.;
        for k in 0..rays {
            let r2 = (k as f64 + 0.5) / rays as f64;
            let (sin, cos) =
                ((offset + k as f64 * 0.618033988749895) * std::f64::consts::TAU).sin_cos();
            let dir = surf * (1. - r2).sqrt() + (axis * cos + other * sin) * r2.sqrt();
            hits += usize::from(scene.occluded(origin, dir, span * 0.25));
        }
        [
            s.color.to_array().map(|x| byte(srgb(x))),
            map.to_array().map(byte),
            [
                byte(1. - hits as f64 / rays.max(1) as f64),
                byte(s.roughness),
                byte(s.metallic),
            ],
        ]
    };

    std::thread::scope(|scope| {
        for (k, chunk) in samples.chunks_mut(count).enumerate() {
            let (pixels, shade) = (&pixels, &shade);
            scope.spawn(move || {
                for (i, p) in chunk.iter_mut().enumerate() {
                    let idx = k * count + i;
                    if pixels[idx].err.is_finite() {
                        *p = shade(idx, pixels[idx]);
                    }
                }
            });
        }
    });
    let mask: Vec<_> = pixels.iter().map(|p| p.err.is_finite()).collect();
    let covered = mask.iter().filter(|x| **x).count();
    let occluded = pixels
        .iter()
        .zip(&samples)
        .filter(|(p, s)| p.err.is_finite() && s[2][0] < 255)
        .count();
    let perturbed = pixels
        .iter()
        .zip(&samples)
        .filter(|(p, s)| p.err.is_finite() && s[1][2] < 254)
        .count();
    pad(&mut samples, mask, side);
    let image = |k: usize| encode(side, &samples.iter().flat_map(|p| p[k]).collect::<Vec<_>>());
    Ok(Maps {
        pngs: [image(0)?, image(1)?, image(2)?],
        frames,
        report: json!({
            "baked_texels":covered,"occluded_texels":occluded,"normal_detail_texels":perturbed,"ao_samples":rays,"ao_radius_m":span*0.25
        }),
    })
}
