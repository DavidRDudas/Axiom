use super::*;
use std::f64::consts::{PI, TAU};

pub(super) fn hemisphere(n: V, rng: &mut Rng) -> V {
    let z = rng.next().sqrt();
    polar(n, z, TAU * rng.next())
}
fn polar(n: V, z: f64, phi: f64) -> V {
    let x = n.any_orthonormal_vector();
    let y = n.cross(x);
    let (s, c) = phi.sin_cos();
    n * z + (x * c + y * s) * (1. - z * z).max(0.).sqrt()
}

pub(super) struct Bsdf {
    n: V,
    wo: V,
    f0: V,
    diffuse: V,
    alpha2: f64,
    prob: f64,
}
impl Bsdf {
    pub fn new(s: Surface, n: V, wo: V) -> Self {
        Self {
            n,
            wo,
            f0: V::splat(0.04).lerp(s.color, s.metallic),
            diffuse: s.color * ((1. - s.metallic) / PI),
            alpha2: s.roughness.max(0.055).powi(4),
            prob: 0.28 + 0.72 * s.metallic,
        }
    }
    pub fn sample(&self, rng: &mut Rng) -> V {
        if rng.next() >= self.prob {
            return hemisphere(self.n, rng);
        }
        let u = rng.next();
        let z = ((1. - u) / (1. + (self.alpha2 - 1.) * u)).sqrt();
        let h = polar(self.n, z, TAU * rng.next());
        if self.wo.dot(h) <= 0. {
            return -self.n;
        }
        2. * self.wo.dot(h) * h - self.wo
    }
    /// Reflected radiance factor including cosine, and solid-angle mixture PDF.
    pub fn evaluate(&self, wi: V) -> (V, f64) {
        let nl = self.n.dot(wi);
        let nv = self.n.dot(self.wo);
        if nl <= 0. || nv <= 0. {
            return (V::ZERO, 0.);
        }
        let h = (self.wo + wi).normalize();
        let nh = self.n.dot(h).clamp(0., 1.);
        let vh = self.wo.dot(h).clamp(1e-12, 1.);
        let f = self.f0 + (V::ONE - self.f0) * (1. - vh).powi(5);
        let d = self.alpha2 / (PI * (1. + (self.alpha2 - 1.) * nh * nh).powi(2));
        let smith = |x: f64| 2. * x / (x + (self.alpha2 + (1. - self.alpha2) * x * x).sqrt());
        let spec = f * (d * smith(nl) * smith(nv) / (4. * nv));
        (
            self.diffuse * (V::ONE - f) * nl + spec,
            (1. - self.prob) * nl / PI + self.prob * d * nh / (4. * vh),
        )
    }
}
struct Disk {
    center: V,
    n: V,
    radius: f64,
    color: V,
}
impl Disk {
    fn new(center: V, radius: f64, color: V) -> Self {
        Self {
            center,
            n: -center.normalize(),
            radius,
            color,
        }
    }
    fn pdf(&self, dir: V, t: f64) -> f64 {
        t * t / (PI * self.radius * self.radius * (-self.n.dot(dir)).max(1e-15))
    }
    fn hit(&self, ray: Ray, limit: f64) -> Option<f64> {
        let cos = self.n.dot(ray.d);
        if cos >= 0. {
            return None;
        }
        let t = (self.center - ray.o).dot(self.n) / cos;
        (t > EPS
            && t < limit
            && (ray.o + ray.d * t).distance_squared(self.center) < self.radius * self.radius)
            .then_some(t)
    }
}
pub(super) struct Lights {
    disks: [Disk; 2],
    emitters: Vec<(f64, usize)>,
    area: f64,
}
impl Lights {
    pub fn studio(tree: &Tree, intensity: f64) -> Self {
        let mut area = 0.;
        let mut emitters = vec![];
        for (i, t) in tree.tris.iter().enumerate() {
            if t.surface.emission > 0. {
                area += t.area();
                emitters.push((area, i));
            }
        }
        let disks = [
            Disk::new(
                V::new(-0.78, 1.32, 0.85),
                0.72,
                V::new(6.6, 5.94, 5.18) * intensity,
            ),
            Disk::new(
                V::new(1.04, 0.89, -0.80),
                0.57,
                V::new(5.2, 5.9, 6.9) * intensity,
            ),
        ];
        Self {
            disks,
            emitters,
            area,
        }
    }
    fn disk_probability(&self) -> f64 {
        if self.emitters.is_empty() { 0.5 } else { 0.44 }
    }
    pub fn visible(&self, ray: Ray, limit: f64) -> Option<(V, f64)> {
        self.disks
            .iter()
            .filter_map(|l| l.hit(ray, limit).map(|t| (l, t)))
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(l, t)| (l.color, l.pdf(ray.d, t) * self.disk_probability()))
    }
    pub fn emission_pdf(&self, t: f64, cos: f64) -> f64 {
        if self.area > 0. && cos > 0. {
            0.12 * t * t / (self.area * cos)
        } else {
            0.
        }
    }
    pub fn sample(&self, tree: &Tree, from: V, rng: &mut Rng) -> (Ray, f64, V, f64) {
        let choice = rng.next();
        let prob = self.disk_probability();
        let (point, radiance, n, disk) = if choice < 2. * prob {
            let light = &self.disks[usize::from(choice >= prob)];
            let r = light.radius * rng.next().sqrt();
            (
                light.center + r * polar(light.n, 0., TAU * rng.next()),
                light.color,
                light.n,
                Some(light),
            )
        } else {
            let target = rng.next() * self.area;
            let i = self.emitters.partition_point(|p| p.0 < target);
            let t = &tree.tris[self.emitters[i].1];
            (
                t.point(rng),
                t.surface.color * t.surface.emission,
                t.n,
                None,
            )
        };
        let len = point.distance(from);
        let d = (point - from) / len.max(EPS);
        let cos = -n.dot(d);
        let pdf = if cos <= 0. || len <= 2. * EPS {
            0.
        } else if let Some(l) = disk {
            prob * l.pdf(d, len)
        } else {
            self.emission_pdf(len, cos)
        };
        (Ray { o: from, d }, len, radiance, pdf)
    }
}
pub(super) fn weight(a: f64, b: f64) -> f64 {
    a * a / (a * a + b * b).max(1e-40)
}
pub(super) fn display(rgb: V, exposure: f64) -> V {
    let x = rgb * exposure.exp2();
    let film =
        (x * (x * 2.51 + V::splat(0.03))) / (x * (x * 2.43 + V::splat(0.59)) + V::splat(0.14));
    srgb(film.clamp(V::ZERO, V::ONE))
}
pub(super) fn srgb(color: V) -> V {
    V::from_array(color.to_array().map(|x| {
        if x <= 0.0031308 {
            x * 12.92
        } else {
            1.055 * x.powf(1. / 2.4) - 0.055
        }
    }))
}
