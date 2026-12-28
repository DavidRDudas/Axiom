use super::*;

pub(super) struct Camera {
    eye: V,
    forward: V,
    right: V,
    up: V,
    half: f64,
    aspect: f64,
    distance: f64,
}
impl Camera {
    pub fn fit(
        tree: &Tree,
        azimuth: f64,
        elevation: f64,
        aspect: f64,
        fov: f64,
        half_extent: Option<V>,
    ) -> Self {
        let (s, c) = azimuth.to_radians().sin_cos();
        let (rise, run) = elevation.to_radians().sin_cos();
        let back = V::new(s * run, rise, c * run);
        let right = V::new(c, 0., -s);
        let up = back.cross(right);
        let half = (fov.to_radians() / 2.).tan();
        let mut distance = 0.01f64;
        let mut ext = V::ZERO;
        let mut include = |p: V| {
            let x = p.dot(right).abs() / aspect;
            let y = p.dot(up).abs();
            distance = distance.max(p.dot(back) + 1.18 * x.max(y) / half);
            ext = ext.max(p.abs());
        };
        if let Some(e) = half_extent {
            // Perspective side planes are linear inequalities. The eight
            // corners cover the entire box, including after orbit or resize.
            for x in [-e.x, e.x] {
                for y in [-e.y, e.y] {
                    for z in [-e.z, e.z] {
                        include(V::new(x, y, z));
                    }
                }
            }
        } else {
            for tri in &tree.tris {
                for p in [tri.p, tri.p + tri.u, tri.p + tri.v] {
                    include(p);
                }
            }
        }
        distance = distance.max(ext.length() * 1.18);
        Self {
            eye: back * distance,
            forward: -back,
            right,
            up,
            half,
            aspect,
            distance,
        }
    }
    pub fn basis(&self, zoom: f32, pan: [f32; 2]) -> [[f32; 4]; 4] {
        let eye = self.eye
            + (self.right * f64::from(pan[0]) + self.up * f64::from(pan[1]))
                * self.distance
                * self.half;
        let k = self.half / f64::from(zoom);
        [eye, self.forward, self.right * k * self.aspect, self.up * k]
            .map(|v| v.as_vec3().extend(0.).to_array())
    }
    pub fn ray(&self, x: f64, y: f64, aperture: f64, rng: &mut Rng) -> Ray {
        let dir = self.forward
            + self.half * (self.right * (2. * x - 1.) * self.aspect + self.up * (1. - 2. * y));
        let shift = if aperture > 0. {
            let (a, b) = (std::f64::consts::TAU * rng.next()).sin_cos();
            (self.right * a + self.up * b) * aperture * rng.next().sqrt()
        } else {
            V::ZERO
        };
        Ray {
            o: self.eye + shift,
            d: (dir * self.distance - shift).normalize(),
        }
    }
    pub fn depth(&self, p: V) -> f64 {
        (0.5 + (p.dot(self.forward) * -0.78)).clamp(0., 1.)
    }
}
