//! Sparse octree traversal with one conforming lattice in the active band.
use super::*;
use glam::DMat3;
use std::collections::HashMap;
const MAX_WORK: usize = 600_000_000;
const MAX_NODES: usize = 3_000_000;
const MAX_CELLS: usize = 300_000;
const MAX_SAMPLES: usize = 1_600_000;
type Key = [u32; 3];
#[derive(Clone, Copy, Hash, PartialEq, Eq)]
struct Edge(Key, usize);
#[derive(Clone, Copy)]
struct Hermite {
    p: V,
    n: V,
}
#[derive(Clone, Debug, Serialize)]
pub struct Stats {
    pub metric: Metric,
    pub lipschitz: f64,
    pub pitch_m: f64,
    pub depth: u32,
    pub attempts: usize,
    pub retries: Vec<String>,
    #[serde(skip)]
    pub(super) missed_probe: Option<V>,
    pub lattice_phase: [f64; 3],
    pub nodes: usize,
    pub pruned: usize,
    pub uncut_band_cells: usize,
    pub active_cells: usize,
    pub evaluations: usize,
    pub sampled_max_abs_field_m: f64,
    pub verified_patches: usize,
    pub qef_fallbacks: usize,
}
pub(super) struct Sampler<'a> {
    field: &'a Field,
    pub stats: Stats,
}
impl Sampler<'_> {
    #[inline]
    pub fn eval(&mut self, p: V) -> Result<f64> {
        self.stats.evaluations += 1;
        if self.stats.evaluations > MAX_WORK / self.field.0.cost {
            return Err("field evaluation budget exhausted, increase tolerance".into());
        }
        let d = self.field.sample(p);
        if !d.is_finite() {
            return Err("non-finite field evaluation".into());
        }
        Ok(d)
    }
    pub fn normal(&mut self, p: V, eps: f64) -> Result<V> {
        let mut n = V::ZERO;
        for j in 0..3 {
            let delta = V::AXES[j] * eps;
            n[j] = self.eval(p + delta)? - self.eval(p - delta)?;
        }
        Ok(n.normalize_or_zero())
    }
}

struct Band<'a, 'f> {
    eval: &'a mut Sampler<'f>,
    h: f64,
    origin: V,
    corners: HashMap<Key, f64>,
    samples: HashMap<Edge, Hermite>,
    edges: Vec<(Edge, bool)>,
    cells: HashMap<Key, u32>,
    vertices: Vec<V>,
}
fn corner(key: Key, i: usize) -> Key {
    std::array::from_fn(|j| key[j] + ((i >> j) & 1) as u32)
}
impl Band<'_, '_> {
    fn position(&self, key: Key) -> V {
        self.origin + V::from_array(key.map(f64::from)) * self.h
    }
    fn visit(&mut self, key: Key, size: u32) -> Result<()> {
        self.eval.stats.nodes += 1;
        if self.eval.stats.nodes > MAX_NODES {
            return Err("octree node budget exhausted, increase tolerance".into());
        }
        let half = self.h * f64::from(size) * 0.5;
        let center = self.position(key) + V::splat(half);
        let d = self.eval.eval(center)?;
        if d.abs() > self.eval.stats.lipschitz * half * 3f64.sqrt() + self.h * 1e-9 {
            self.eval.stats.pruned += 1;
            return Ok(());
        }
        if size == 1 {
            return self.cell(key);
        }
        for i in 0..8 {
            let child = std::array::from_fn(|j| key[j] + ((i >> j) & 1_u32) * (size / 2));
            self.visit(child, size / 2)?;
        }
        Ok(())
    }
    fn crossing(&mut self, e: Edge, fa: f64, fb: f64) -> Result<Hermite> {
        if let Some(s) = self.samples.get(&e) {
            return Ok(*s);
        }
        let start = self.position(e.0);
        let v = V::AXES[e.1] * self.h;
        let (mut a, mut b, mut x, mut y) = (0., 1., fa, fb);
        let mut p = start;
        // Bracketed linear interpolation, with a bisection every other step.
        for i in 0..14 {
            let t = if i % 2 == 0 {
                a + (b - a) * (x / (x - y))
            } else {
                (a + b) * 0.5
            };
            p = start + v * t;
            let f = self.eval.eval(p)?;
            if f.abs() <= self.h * 1e-10 {
                break;
            }
            if (f < 0.) == (fa < 0.) {
                a = t;
                x = f;
            } else {
                b = t;
                y = f;
            }
        }
        let n = self.eval.normal(p, self.h * 1e-4)?;
        let sample = Hermite { p, n };
        self.samples.insert(e, sample);
        self.edges.push((e, fa < 0.));
        Ok(sample)
    }
    fn cell(&mut self, key: Key) -> Result<()> {
        let mut values = [0.; 8];
        for (i, d) in values.iter_mut().enumerate() {
            let k = corner(key, i);
            if let Some(x) = self.corners.get(&k) {
                *d = *x
            } else {
                if self.corners.len() >= MAX_SAMPLES {
                    return Err("field grid cache exhausted, increase tolerance".into());
                }
                *d = self.eval.eval(self.position(k))?;
                self.corners.insert(k, *d);
            }
        }
        if values.iter().all(|x| (*x < 0.) == (values[0] < 0.)) {
            self.eval.stats.uncut_band_cells += 1;
            return Ok(());
        }
        if self.vertices.len() >= MAX_CELLS {
            return Err("active cell budget exceeded, increase tolerance".into());
        }
        let low = self.position(key);
        let mut sum = V::ZERO;
        let mut count = 0.;
        let mut ata = DMat3::ZERO;
        let mut atb = V::ZERO;
        for axis in 0..3 {
            for i in 0..8 {
                let j = i | (1 << axis);
                if (values[i] < 0.) == (values[j] < 0.) {
                    continue;
                }
                let Hermite { p, n } =
                    self.crossing(Edge(corner(key, i), axis), values[i], values[j])?;
                let local = (p - low) / self.h;
                sum += local;
                count += 1.;
                ata += DMat3::from_cols(n * n.x, n * n.y, n * n.z);
                atb += n * n.dot(local);
            }
        }
        let mean = sum / count;
        // Keep the least squares system well conditioned in planar cells.
        let reg = 1e-4;
        let mut x = (ata + DMat3::IDENTITY * reg).inverse() * (atb + mean * reg);
        if !x.is_finite() || x.min_element() < 0. || x.max_element() > 1. {
            x = mean;
            self.eval.stats.qef_fallbacks += 1;
        }
        x = x.clamp(V::splat(1e-5), V::splat(1. - 1e-5));
        self.cells.insert(key, self.vertices.len() as u32);
        self.vertices.push(low + x * self.h);
        Ok(())
    }
    fn finish(self) -> Result<Mesh> {
        let mut faces = Vec::with_capacity(self.edges.len() * 2);
        for (Edge(k, axis), out) in self.edges {
            let mut quad = [0; 4];
            for (i, offset) in [[1, 1], [0, 1], [0, 0], [1, 0]].iter().enumerate() {
                let mut q = k;
                for (j, &amount) in offset.iter().enumerate() {
                    let d = (axis + j + 1) % 3;
                    q[d] = q[d]
                        .checked_sub(amount)
                        .ok_or("surface touches domain boundary")?;
                }
                quad[i] = *self
                    .cells
                    .get(&q)
                    .ok_or("incomplete ring of active cells")?;
            }
            if !out {
                quad.swap(1, 3)
            }
            let [a, b, c, d] = quad.map(|i| self.vertices[i as usize]);
            if a.distance_squared(c) > b.distance_squared(d) {
                quad.rotate_left(1)
            }
            let [a, b, c, d] = quad;
            faces.extend([[a, b, c], [a, c, d]]);
        }
        self.eval.stats.active_cells = self.vertices.len();
        Mesh::new(self.vertices, faces)
    }
}
impl Field {
    /// Adaptive empty-space pruning with conforming surface cells and tighter retries.
    pub fn extract(&self, tolerance: f64) -> Result<Converted> {
        positive(tolerance)?;
        let b = self
            .bounds()
            .ok_or("unbounded field, intersect it with a finite solid first")?;
        let extent = b.size().max_element();
        if b.size().min_element() <= 0. {
            return Err("empty or zero-thickness domain".into());
        }
        let center = (b.min + b.max) * 0.5;
        let magnitude = center.abs().max_element() + extent;
        let mut h = (extent / 12.).min(tolerance * 3.);
        let mut total = 0;
        let mut reason = String::from("no crossing at this resolution");
        let mut retries = vec![];
        let mut phase = 0;
        let phases = [
            V::new(0.21317, 0.36451, 0.45731),
            V::new(-0.43763, 0.14281, -0.19391),
            V::new(0.01631, -0.32659, 0.20983),
        ];
        for attempt in 1..=12 {
            if h < 1e-12 || magnitude * f64::EPSILON > h * 1e-8 {
                return Err(
                    "field lattice exceeds f64 precision, recenter or increase tolerance".into(),
                );
            }
            let count = (extent / h).ceil();
            if count > 2043. {
                return Err(format!(
                    "field resolution exceeds 2048 cells per axis, increase tolerance ({reason})"
                ));
            }
            let side = (count as u32 + 5).next_power_of_two();
            // Fixed fractional shift avoids grid alignment for centered axis-aligned solids.
            let origin = center + (phases[phase] - V::splat(f64::from(side) * 0.5)) * h;
            let domain = Bounds {
                min: origin,
                max: origin + V::splat(f64::from(side) * h),
            };
            let lip = self.lipschitz(domain);
            if !lip.is_finite() || lip > 1e6 {
                return Err("field variation outside subdivision budget".into());
            }
            let mut eval = Sampler {
                field: self,
                stats: Stats {
                    metric: self.metric(),
                    lipschitz: lip,
                    pitch_m: h,
                    depth: side.ilog2(),
                    attempts: attempt,
                    retries: retries.clone(),
                    missed_probe: None,
                    lattice_phase: phases[phase].to_array(),
                    nodes: 0,
                    pruned: 0,
                    uncut_band_cells: 0,
                    active_cells: 0,
                    evaluations: total,
                    sampled_max_abs_field_m: 0.,
                    verified_patches: 0,
                    qef_fallbacks: 0,
                },
            };
            let mut band = Band {
                eval: &mut eval,
                h,
                origin,
                corners: HashMap::new(),
                samples: HashMap::new(),
                edges: vec![],
                cells: HashMap::new(),
                vertices: vec![],
            };
            band.visit([0; 3], side)
                .map_err(|e| format!("{e}, prior attempts {retries:?}"))?;
            let mesh = band.finish()?;
            let mut retry_phase = false;
            if mesh.triangles().is_empty() {
                reason = "no zero crossing sampled, check dimensions or decrease tolerance".into();
                if attempt >= 3 {
                    break;
                }
            } else if let Err(e) = screen(&mesh) {
                reason = e;
                retry_phase = true;
            } else if let Some(bound) = certify::check(&mesh, &mut eval, tolerance)? {
                let report = Conversion {
                    method: "sparse_dual_contouring",
                    tolerance_m: tolerance,
                    bound_m: bound,
                    bound_scope: "mesh_to_zero_set_local",
                    triangles: mesh.triangles().len(),
                    extraction: Some(eval.stats),
                };
                return Ok(Converted { mesh, report });
            } else {
                reason = eval.stats.missed_probe.map_or_else(
                    || "triangle distance check failed".to_string(),
                    |p| format!("triangle distance check failed near {:?} m", p.to_array()),
                )
            }
            retries.push(format!("pitch {h} m phase {phase}, {reason}"));
            if retry_phase && phase + 1 < phases.len() {
                phase += 1;
            } else {
                phase = 0;
                h *= 0.5;
            }
            total = eval.stats.evaluations;
        }
        Err(format!(
            "cannot produce a screened surface within tolerance: {reason}"
        ))
    }
}
