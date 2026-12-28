//! District-local grids with immutable shared seams and a central river.
use super::Stream;
use std::fmt::Write;
pub const W: usize = 32;
pub const D: usize = 24;
const N: usize = (W + 1) * (D + 1);
pub const WATER: f64 = 1.48;
pub const ROAD: u32 = 7;
pub const GRADE: f64 = 0.34;
pub type Cell = (usize, usize);

pub struct Tile {
    pub sign: [i32; 2],
    pub h: Vec<f64>,
    pub slots: Vec<u32>,
    pub moved: f64,
    pub drift: f64,
}
fn smooth(x: f64) -> f64 {
    let a = x.clamp(0., 1.);
    a * a * (3. - 2. * a)
}
fn river(z: f64) -> f64 {
    1.06 * (z * 0.26).sin() * smooth(z.abs() / 7.)
}
fn height(seed: &Stream, detail: &Stream, x: f64, z: f64) -> f64 {
    let u = x.abs();
    let v = z.abs();
    let d = (x - river(z)).abs();
    let bank = smooth((d - 1.78) / 2.34);
    let outer = ((u - 20.) / 12.).max((v - 15.) / 9.).clamp(0., 1.);
    let ridge = outer.powi(2)
        * (1.5 + 0.62 * (x * 0.23 + z * 0.17).cos())
        * (if z < 0. { 1.65 } else { 0.68 });
    let phase = seed.child(291, 0).uniform(0., std::f64::consts::TAU);
    let waves = 0.34 * (x * 0.19 + phase).sin() + 0.22 * (z * 0.31 - x * 0.09).sin();
    let lift = smooth((d - 4.5) / 6.) * smooth(v / 5.);
    let noise = detail
        .child(13, (u as usize) + (W + 1) * v as usize)
        .uniform(-1., 1.);
    let micro = noise * (0.085 + outer * 0.38) * smooth(u / 3.) * smooth(v / 3.);
    0.76 + bank * (1.35 + lift * (0.57 + waves + ridge + micro))
}
fn k(x: usize, z: usize) -> usize {
    z * (W + 1) + x
}
pub fn id((x, z): Cell) -> usize {
    z * W + x
}
fn flux(a: f64, b: f64) -> f64 {
    let delta = a - b;
    0.16 * delta.signum() * (delta.abs() - 0.255).max(0.)
}
impl Tile {
    pub fn new(seed: u64, detail: &Stream, index: usize, iterations: usize) -> Self {
        let sign = [
            if index.is_multiple_of(2) { -1 } else { 1 },
            if index < 2 { -1 } else { 1 },
        ];
        let mut h = vec![0.; N];
        for z in 0..=D {
            for x in 0..=W {
                h[k(x, z)] = height(
                    &Stream(seed),
                    detail,
                    sign[0] as f64 * x as f64,
                    sign[1] as f64 * z as f64,
                );
            }
        }
        let before = h.iter().sum::<f64>();
        let mut moved = 0.;
        for _ in 0..iterations {
            let mut delta = vec![0.; N];
            // Only transfer material within the erodible interior. Never move river or seam vertices.
            for z in 1..D {
                for x in 6..W {
                    for (a, b) in [(x + 1, z), (x, z + 1)] {
                        if a >= W || b >= D {
                            continue;
                        }
                        let (i, j) = (k(x, z), k(a, b));
                        let q = flux(h[i], h[j]);
                        moved += q.abs();
                        delta[i] -= q;
                        delta[j] += q;
                    }
                }
            }
            for (a, b) in h.iter_mut().zip(delta) {
                *a += b;
            }
        }
        let drift = h.iter().sum::<f64>() - before;
        for y in &mut h {
            *y = (*y * 10000.).round() / 10000.;
        }
        let mut tile = Self {
            sign,
            h,
            slots: vec![0; D * W],
            moved,
            drift,
        };
        let sites: Vec<_> = (0..19)
            .map(|i| {
                let mut stream = detail.child(14, i);
                (
                    stream.uniform(0., W as f64),
                    stream.uniform(0., D as f64),
                    2 + (stream.next() % 3) as u32,
                )
            })
            .collect();
        for z in 0..D {
            for x in 0..W {
                let v = tile.center((x, z));
                let dist = |(a, b, _): &(f64, f64, u32)| {
                    (x as f64 + 0.5 - a).powi(2) + (z as f64 + 0.5 - b).powi(2)
                };
                let color = if v < 1.93 {
                    5
                } else if tile.slope((x, z)) > 0.60 {
                    6
                } else {
                    sites
                        .iter()
                        .min_by(|a, b| dist(a).total_cmp(&dist(b)))
                        .unwrap()
                        .2
                };
                tile.slots[id((x, z))] = color;
            }
        }
        tile
    }
    pub fn vertex(&self, x: usize, z: usize) -> f64 {
        self.h[k(x, z)]
    }
    fn corners(&self, (x, z): Cell) -> [f64; 4] {
        let a = x + usize::from(self.sign[0] < 0);
        let b = z + usize::from(self.sign[1] < 0);
        let c = 2 * x + 1 - a;
        let d = 2 * z + 1 - b;
        [
            self.vertex(a, b),
            self.vertex(c, b),
            self.vertex(c, d),
            self.vertex(a, d),
        ]
    }
    pub fn center(&self, cell: Cell) -> f64 {
        let [a, _, c, _] = self.corners(cell);
        (a + c) * 0.5
    }
    pub fn slope(&self, cell: Cell) -> f64 {
        let [a, b, c, d] = self.corners(cell);
        (a - b).hypot(b - c).max((a - d).hypot(d - c))
    }
    pub fn sample(&self, x: f64, z: f64) -> f64 {
        let (i, j) = (x.floor() as usize, z.floor() as usize);
        let [a, b, c, d] = self.corners((i, j));
        let flip = |t: f64, s: i32| if s < 0 { 1. - t.fract() } else { t.fract() };
        let (u, v) = (flip(x, self.sign[0]), flip(z, self.sign[1]));
        if u >= v {
            (1. - u) * a + (u - v) * b + v * c
        } else {
            (1. - v) * a + (v - u) * d + u * c
        }
    }
    pub fn world(&self, x: f64, z: f64) -> [f64; 2] {
        [x * self.sign[0] as f64, z * self.sign[1] as f64]
    }
    pub fn emit(&self, name: &str, out: &mut String) {
        let offset = |s: i32, n: usize| if s < 0 { -(n as i32) } else { 0 };
        let orient = |u: usize, n: usize, s: i32| if s < 0 { n - u } else { u };
        write!(out, "{name}_land = height_grid({W},{D},1m,1").unwrap();
        for z in 0..=D {
            out.push_str(",\n  ");
            for x in 0..=W {
                if x > 0 {
                    out.push(',');
                }
                write!(
                    out,
                    "{:.4}",
                    self.vertex(orient(x, W, self.sign[0]), orient(z, D, self.sign[1]))
                )
                .unwrap();
            }
        }
        for z in 0..D {
            out.push_str(",\n  ");
            for x in 0..W {
                if x > 0 {
                    out.push(',');
                }
                write!(
                    out,
                    "{}",
                    self.slots[id((
                        orient(x, W - 1, self.sign[0]),
                        orient(z, D - 1, self.sign[1])
                    ))]
                )
                .unwrap();
            }
        }
        writeln!(
            out,
            ") | translate({},0,{})",
            offset(self.sign[0], W),
            offset(self.sign[1], D)
        )
        .unwrap();
    }
}

#[test]
fn seams_erosion_and_diagonal() {
    let a = Tile::new(37, &Stream(11), 0, 5);
    let b = Tile::new(37, &Stream(849), 1, 2);
    let c = Tile::new(37, &Stream(2), 2, 7);
    assert!(a.moved > 0. && a.drift.abs() < 1e-9);
    for z in 0..=D {
        assert_eq!(a.vertex(0, z), b.vertex(0, z));
    }
    for x in 0..=W {
        assert_eq!(a.vertex(x, 0), c.vertex(x, 0));
    }
    for t in [&a, &b, &c] {
        let [p, q, r, _] = t.corners((12, 8));
        let x = if t.sign[0] < 0 { 12.25 } else { 12.75 };
        let z = if t.sign[1] < 0 { 8.75 } else { 8.25 };
        assert!((t.sample(x, z) - (p * 0.25 + q * 0.5 + r * 0.25)).abs() < 1e-12);
    }
}
