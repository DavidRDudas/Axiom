use super::*;
#[derive(Clone, Copy, Debug, Serialize)]
pub struct Glass {
    pub ior: f64,
    pub tint: Point,
    pub distance_m: f64,
}
impl Glass {
    pub fn valid(self) -> bool {
        (1.0..=4.).contains(&self.ior)
            && self.tint.is_finite()
            && self.tint.min_element() > 0.
            && self.tint.max_element() <= 1.
            && (1e-8..=1e8).contains(&self.distance_m)
    }
    pub fn attenuation(self, length_m: f64) -> Point {
        self.tint.powf(length_m / self.distance_m)
    }
}
#[derive(Clone, Copy, Debug, Serialize)]
#[repr(u32)]
pub enum Pattern {
    Wood = 1,
    Marble,
    Stone,
    Checker,
}
#[derive(Clone, Copy, Debug, Serialize)]
pub struct Texture {
    pub kind: Pattern,
    pub scale_m: f64,
    pub second: Point,
}
impl Texture {
    pub fn valid(self) -> bool {
        (1e-8..=1e8).contains(&self.scale_m)
            && self.second.is_finite()
            && self.second.min_element() >= 0.
            && self.second.max_element() <= 1.
    }
}
fn hash(x: i32, y: i32, z: i32) -> f64 {
    let mut v = (x as u32).wrapping_mul(1597334677)
        ^ (y as u32).wrapping_mul(3812015801)
        ^ (z as u32).wrapping_mul(2798796415);
    v = (v ^ (v >> 16)).wrapping_mul(2246822519);
    ((v ^ (v >> 13)) & 65535) as f64 / 65535.
}
pub fn noise(p: Point) -> f64 {
    let base = p.floor();
    let f = p - base;
    let t = f * f * (Point::splat(3.) - 2. * f);
    let [x, y, z] = base
        .to_array()
        .map(|a| a.rem_euclid(4294967296.) as u32 as i32);
    let lerp = |a: f64, b: f64, u: f64| a + u * (b - a);
    let layer = |k| {
        let line = |j| lerp(hash(x, j, k), hash(x.wrapping_add(1), j, k), t.x);
        lerp(line(y), line(y.wrapping_add(1)), t.y)
    };
    lerp(layer(z), layer(z.wrapping_add(1)), t.z)
}
fn fbm(p: Point) -> f64 {
    0.57 * noise(p) + 0.26 * noise(p * 2.07) + 0.12 * noise(p * 4.17) + 0.05 * noise(p * 8.39)
}
impl Surface {
    pub fn at(mut self, world: Point) -> Self {
        if let Some(t) = self.texture {
            let p = world / t.scale_m;
            let blend = match t.kind {
                Pattern::Checker => p.floor().element_sum().rem_euclid(2.),
                Pattern::Wood => {
                    let warp = fbm(p * Point::new(0.13, 1., 1.));
                    let grain = (p.y * 0.62 + p.z + 0.72 * warp).abs();
                    0.18 + 0.54 * (grain * std::f64::consts::TAU).sin().abs()
                        + 0.26 * noise(p * Point::new(0.8, 12., 12.))
                }
                Pattern::Marble => (p.x * 1.6 + p.z + 5.2 * fbm(p)).sin().abs().powi(8),
                Pattern::Stone => (fbm(p) * 1.45 - 0.22).clamp(0., 1.),
            };
            self.color = self.color.lerp(t.second, blend);
        }
        self
    }
}
