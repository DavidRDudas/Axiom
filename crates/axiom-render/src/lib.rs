//! Deterministic native CPU path tracer for solved Axiom parts.
use axiom_geometry::{Bounds, MAX_TRIANGLES, Palette, Part, Point as V, Surface};
use bvh::Tree;
use camera::Camera;
use serde::Serialize;
use shading::{Bsdf, Lights, weight};
mod bvh;
mod camera;
mod dielectric;
mod filter;
pub mod packed;
mod progressive;
pub use progressive::{Progressive, Sampling};
mod shading;

const EPS: f64 = 1e-8;
#[derive(Copy, Clone)]
struct Ray {
    o: V,
    d: V,
}
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
        ((z ^ (z >> 31)) >> 11) as f64 * (1. / 9007199254740992.)
    }
}

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
#[repr(u32)]
pub enum Pass {
    Beauty,
    Normals,
    Albedo,
    Depth,
    Silhouette,
    Object,
    Material,
    Roughness,
    Position,
    Ao,
}
impl std::str::FromStr for Pass {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, String> {
        Ok(match s {
            "beauty" => Self::Beauty,
            "normals" => Self::Normals,
            "albedo" => Self::Albedo,
            "depth" => Self::Depth,
            "silhouette" => Self::Silhouette,
            "object" => Self::Object,
            "material" => Self::Material,
            "roughness" => Self::Roughness,
            "position" => Self::Position,
            "ao" => Self::Ao,
            _ => return Err(format!("unknown pass {s}")),
        })
    }
}
#[derive(Debug, Clone, Serialize)]
pub struct Settings {
    pub width: usize,
    pub height: usize,
    pub samples: u32,
    pub adaptive: f64,
    pub min_samples: u32,
    pub bounces: u32,
    pub seed: u64,
    pub azimuth: f64,
    pub elevation: f64,
    pub fov: f64,
    pub exposure: f64,
    pub aperture: f64,
    pub studio: f64,
    pub floor: bool,
    pub quad: bool,
    pub denoise: bool,
    pub pass: Pass,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            width: 640,
            height: 480,
            samples: 16,
            adaptive: 0.,
            min_samples: 16,
            bounces: 4,
            seed: 0,
            azimuth: 24.,
            elevation: 17.,
            fov: 30.,
            exposure: 0.,
            aperture: 0.,
            studio: 1.,
            floor: true,
            quad: false,
            denoise: false,
            pass: Pass::Beauty,
        }
    }
}
impl Settings {
    pub fn validate(&self) -> Result<(), String> {
        if !(0.0..=1.).contains(&self.adaptive)
            || self.adaptive > 0.
                && (self.pass != Pass::Beauty || !(4..=self.samples).contains(&self.min_samples))
        {
            return Err(
                "adaptive threshold must be in [0,1], with a beauty pass and 4..samples minimum"
                    .into(),
            );
        }
        if self.denoise && self.pass != Pass::Beauty {
            return Err("denoising is for beauty only".into());
        }
        if !(8..=4096).contains(&self.width)
            || !(8..=4096).contains(&self.height)
            || !(1..=4096).contains(&self.samples)
            || !(1..=32).contains(&self.bounces)
            || self.width * self.height > 4_194_304
            || self.width as u64 * self.height as u64 * self.samples as u64 * self.bounces as u64
                > 2_147_483_648
            || self.quad && (!self.width.is_multiple_of(2) || !self.height.is_multiple_of(2))
        {
            return Err("use 8..4096 px, even dimensions for quad, up to 4 MP, 1..4096 samples, 1..32 bounces and at most 2^31 pixel-sample-bounces".into());
        }
        if !self.azimuth.is_finite()
            || !(-90.0..=90.).contains(&self.elevation)
            || !(5.0..=120.).contains(&self.fov)
            || !(0.0..=0.15).contains(&self.aperture)
            || !(-12.0..=12.).contains(&self.exposure)
            || !(0.0..=100.).contains(&self.studio)
        {
            return Err("invalid camera or light range, see axiom spec render".into());
        }
        Ok(())
    }
}
pub struct Frame {
    pub rgb: Vec<V>,
    pub width: usize,
    pub height: usize,
    pub world_center: V,
    pub world_scale_m: f64,
    pub threads: usize,
    pass: Pass,
    exposure: f64,
}
impl Frame {
    /// Portable float map, bottom row first. Linear RGB, little-endian f32.
    pub fn pfm(&self) -> Result<Vec<u8>, String> {
        if self.pass != Pass::Beauty {
            return Err("HDR requires beauty pass".into());
        }
        let mut bytes = format!("PF\n{} {}\n-1.0\n", self.width, self.height).into_bytes();
        for row in self.rgb.chunks_exact(self.width).rev() {
            for p in row {
                if !p.as_vec3().is_finite() {
                    return Err("radiance exceeds f32".into());
                }
                for c in p.as_vec3().to_array() {
                    bytes.extend(c.to_le_bytes());
                }
            }
        }
        Ok(bytes)
    }
    pub fn png(&self) -> Result<Vec<u8>, String> {
        let mut pixels = Vec::with_capacity(self.rgb.len() * 3);
        for &color in &self.rgb {
            let c = match self.pass {
                Pass::Beauty => shading::display(color, self.exposure),
                Pass::Albedo => shading::srgb(color),
                _ => color,
            };
            pixels.extend(c.to_array().map(|x| (x * 255.).round() as u8));
        }
        let mut data = vec![];
        {
            let mut e = png::Encoder::new(&mut data, self.width as u32, self.height as u32);
            e.set_color(png::ColorType::Rgb);
            e.set_depth(png::BitDepth::Eight);
            let mut writer = e.write_header().map_err(|e| e.to_string())?;
            writer
                .write_image_data(&pixels)
                .map_err(|e| e.to_string())?;
            writer.finish().map_err(|e| e.to_string())?;
        }
        Ok(data)
    }
}

struct Studio<'a> {
    tree: Tree,
    lights: Lights,
    ground: f64,
    center: V,
    scale: f64,
    opts: &'a Settings,
}
impl Studio<'_> {
    fn floor(&self, ray: Ray) -> f64 {
        if self.opts.floor && ray.d.y < 0. && ray.o.y > self.ground {
            (self.ground - ray.o.y) / ray.d.y
        } else {
            f64::INFINITY
        }
    }
    fn diagnostic(&self, ray: Ray, rng: &mut Rng, cam: &Camera) -> V {
        let Some(hit) = self.tree.trace(ray, f64::INFINITY, false) else {
            return V::ZERO;
        };
        let p = ray.o + ray.d * hit.t;
        let t = &self.tree.tris[hit.id];
        let id = |i: u32| {
            V::new(
                (i & 255) as f64,
                ((i >> 8) & 255) as f64,
                ((i >> 16) & 255) as f64,
            ) / 255.
        };
        match self.opts.pass {
            Pass::Normals => 0.5 * (t.n + V::ONE),
            Pass::Albedo => t.surface.at(p * self.scale + self.center).color,
            Pass::Depth => V::splat(cam.depth(p)),
            Pass::Object => id(t.object),
            Pass::Material => id(t.slot),
            Pass::Silhouette => V::ONE,
            Pass::Position => p + V::splat(0.5),
            Pass::Roughness => V::splat(t.surface.roughness),
            Pass::Ao => {
                let r = Ray {
                    o: p + t.n * EPS,
                    d: shading::hemisphere(t.n, rng),
                };
                if self.tree.trace(r, 0.16, true).is_some() {
                    V::ZERO
                } else {
                    V::ONE
                }
            }
            Pass::Beauty => unreachable!(),
        }
    }
    fn beauty(&self, mut ray: Ray, rng: &mut Rng) -> V {
        let mut result = V::ZERO;
        let mut throughput = V::ONE;
        let mut last_pdf = 0.;
        let mut media: Vec<(u32, axiom_geometry::Glass)> = Vec::new();
        for depth in 0..self.opts.bounces {
            let floor = self.floor(ray);
            let hit = self.tree.trace(ray, floor, false);
            let t = hit.as_ref().map_or(floor, |h| h.t);
            if let Some((_, m)) = media.last()
                && t.is_finite()
            {
                throughput *= m.attenuation(t * self.scale);
            }
            if depth > 0
                && let Some((color, pdf)) = self.lights.visible(ray, t)
            {
                result += throughput
                    * color
                    * if last_pdf == 0. {
                        1.
                    } else {
                        weight(last_pdf, pdf)
                    };
                break;
            }
            if !t.is_finite() {
                let sky = V::new(0.56, 0.62, 0.73) * (0.64 + 0.34 * ray.d.y);
                result += throughput * sky * self.opts.studio;
                break;
            }
            let p = ray.o + ray.d * t;
            let (surface, gn, n) = if let Some(h) = hit {
                let tri = &self.tree.tris[h.id];
                let [a, b, c] = tri.normals;
                let n = (a * (1. - h.u - h.v) + b * h.u + c * h.v).normalize_or_zero();
                let gn = if tri.n.dot(ray.d) < 0. { tri.n } else { -tri.n };
                if let Some(glass) = tri.surface.glass {
                    let entering = tri.n.dot(ray.d) < 0.;
                    let ior = |m: &(u32, axiom_geometry::Glass)| m.1.ior;
                    let from = media.last().map_or(1., ior);
                    let to = if entering {
                        glass.ior
                    } else {
                        media.iter().rev().nth(1).map_or(1., ior)
                    };
                    let eta = from / to;
                    let mut normal = if entering { n } else { -n };
                    if normal.dot(ray.d) >= 0. {
                        normal = gn;
                    }
                    let mut pair = dielectric::interface(ray.d, normal, eta);
                    if ray.d.reflect(normal).dot(gn) <= 0.
                        || pair.1.is_some_and(|d| d.dot(gn) >= 0.)
                    {
                        normal = gn;
                        pair = dielectric::interface(ray.d, gn, eta);
                    }
                    if let Some(d) = pair.1
                        && rng.next() >= pair.0
                    {
                        if entering {
                            media.push((tri.object, glass))
                        } else if let Some(i) = media.iter().rposition(|m| m.0 == tri.object) {
                            media.remove(i);
                        }
                        throughput *= eta * eta;
                        ray = Ray { o: p - gn * EPS, d };
                    } else {
                        ray = Ray {
                            o: p + gn * EPS,
                            d: ray.d.reflect(normal),
                        };
                    }
                    last_pdf = 0.;
                    continue;
                }
                if tri.surface.emission > 0. && tri.n.dot(ray.d) < 0. {
                    let pdf = self.lights.emission_pdf(t, -tri.n.dot(ray.d));
                    let w = if last_pdf == 0. {
                        1.
                    } else {
                        weight(last_pdf, pdf)
                    };
                    result += throughput * tri.surface.color * (tri.surface.emission * w);
                }
                (
                    tri.surface.at(p * self.scale + self.center),
                    gn,
                    if n.dot(-ray.d) > 0. && n.dot(gn) > 0. {
                        n
                    } else {
                        gn
                    },
                )
            } else {
                (
                    Surface {
                        glass: None,
                        texture: None,
                        color: V::new(0.59, 0.55, 0.47),
                        roughness: 0.76,
                        metallic: 0.,
                        emission: 0.,
                    },
                    V::Y,
                    V::Y,
                )
            };
            let brdf = Bsdf::new(surface, n, -ray.d);
            let origin = p + gn * EPS;
            let (shadow, dist, li, pdf) = self.lights.sample(&self.tree, origin, rng);
            let last = depth + 1 == self.opts.bounces;
            if pdf > 0.
                && gn.dot(shadow.d) > 0.
                && n.dot(shadow.d) > 0.
                && self.floor(shadow) > dist
                && self.tree.trace(shadow, dist - 2. * EPS, true).is_none()
            {
                let (f, p) = brdf.evaluate(shadow.d);
                let mis = if last { 1. } else { weight(pdf, p) };
                result += throughput * f * li * (mis / pdf);
            }
            if last {
                break;
            }
            let wi = brdf.sample(rng);
            if wi.dot(gn) <= 0. {
                break;
            }
            let (f, pdf) = brdf.evaluate(wi);
            if pdf <= 0. {
                break;
            }
            last_pdf = pdf;
            throughput *= f / pdf;
            if depth >= 2 {
                let survive = throughput.max_element().clamp(0.05, 0.95);
                if rng.next() >= survive {
                    break;
                }
                throughput /= survive;
            }
            ray = Ray { o: origin, d: wi };
        }
        result
    }
}
fn prepare(
    parts: &[Part],
    palette: &Palette,
    opts: &Settings,
    framing: Option<Bounds>,
) -> Result<(Tree, V, f64, f64), String> {
    opts.validate()?;
    let count = parts
        .iter()
        .map(|p| p.mesh.triangles().len())
        .sum::<usize>();
    if count == 0 || count > MAX_TRIANGLES || !palette.values().all(Surface::valid) {
        return Err("invalid triangle count or surface".into());
    }
    if opts.pass == Pass::Material
        && parts
            .iter()
            .filter_map(|p| p.mesh.labels())
            .flatten()
            .any(|l| l.material >= 1 << 24)
    {
        return Err("PNG material IDs must fit in 24 bits".into());
    }
    let (lo, hi) = if let Some(b) = framing {
        if !b.min.is_finite()
            || !b.max.is_finite()
            || !b.min.cmple(b.max).all()
            || !b.size().is_finite()
        {
            return Err("invalid camera bounds".into());
        }
        (b.min, b.max)
    } else {
        parts
            .iter()
            .filter_map(|p| p.mesh.bounds())
            .map(|b| (b.min, b.max))
            .reduce(|(a, b), (c, d)| (a.min(c), b.max(d)))
            .ok_or("empty bounds")?
    };
    let scale = (hi - lo).max_element();
    if scale <= 0. {
        return Err("empty scene".into());
    }
    let center = lo + (hi - lo) * 0.5;
    let tree = Tree::build(parts, palette, center, scale)?;

    // Animated GPU vertices are reconstructed from f32 edge vectors.
    let clearance = if framing.is_some() { 2e-6 } else { 2. * EPS };
    Ok((tree, center, scale, (lo.y - center.y) / scale - clearance))
}
pub fn render(parts: &[Part], palette: &Palette, opts: &Settings) -> Result<Frame, String> {
    let mut job = Progressive::new(parts, palette, opts)?;
    job.advance(opts.samples)?;
    job.frame()
}
