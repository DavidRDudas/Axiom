use super::*;

pub(super) struct Triangle {
    pub p: V,
    pub u: V,
    pub v: V,
    pub n: V,
    pub normals: [V; 3],
    pub object: u32,
    pub slot: u32,
    pub surface: Surface,
}
impl Triangle {
    fn bounds(&self) -> (V, V) {
        let (a, b, c) = (self.p, self.p + self.u, self.p + self.v);
        (a.min(b).min(c), a.max(b).max(c))
    }
    pub fn area(&self) -> f64 {
        0.5 * self.u.cross(self.v).length()
    }
    pub fn point(&self, rng: &mut Rng) -> V {
        let u = rng.next().sqrt();
        let v = rng.next() * u;
        self.p + self.u * (u - v) + self.v * v
    }
}
pub(super) struct Node {
    pub min: V,
    pub max: V,
    pub start: usize,
    pub end: usize,
    pub right: usize,
    pub axis: usize,
}
impl Node {
    #[inline]
    fn hit(&self, p: V, inv: V, far: f64) -> bool {
        let a = (self.min - p) * inv;
        let b = (self.max - p) * inv;
        let entry = a.min(b).max_element().max(0.);
        let exit = a.max(b).min_element().min(far);
        entry <= exit
    }
}
pub(super) struct Hit {
    pub id: usize,
    pub t: f64,
    pub u: f64,
    pub v: f64,
}

pub(super) struct Tree {
    pub tris: Vec<Triangle>,
    pub nodes: Vec<Node>,
}
impl Tree {
    pub fn build(parts: &[Part], palette: &Palette, center: V, scale: f64) -> Result<Self, String> {
        let mut tris = vec![];
        for (idx, p) in parts.iter().enumerate() {
            let m = &p.mesh;
            let local: Vec<_> = m
                .positions()
                .iter()
                .map(|&v| (v - center) / scale)
                .collect();
            let mut sum = vec![V::ZERO; local.len()];
            let mut normals = Vec::with_capacity(m.triangles().len());
            for t in m.triangles() {
                let [a, b, c] = t.map(|i| local[i as usize]);
                let face = (b - a)
                    .cross(c - a)
                    .try_normalize()
                    .ok_or_else(|| format!("degenerate render face in {}", p.name))?;
                normals.push(face);
                for k in 0..3 {
                    let [x, y, z] = [k, (k + 1) % 3, (k + 2) % 3].map(|i| local[t[i] as usize]);
                    let (e, f) = (y - x, z - x);
                    sum[t[k] as usize] += face * e.cross(f).length().atan2(e.dot(f));
                }
            }
            for (j, t) in m.triangles().iter().enumerate() {
                let [a, b, c] = t.map(|i| local[i as usize]);
                let n = normals[j];
                let slot = m.labels().map_or(0, |l| l[j].material);
                let surface = palette
                    .get(&slot)
                    .copied()
                    .unwrap_or_else(|| Surface::swatch(slot));
                let smooth = t.map(|i| {
                    let v = sum[i as usize].normalize_or_zero();
                    if v.dot(n) > 0.955 { v } else { n }
                });
                tris.push(Triangle {
                    p: a,
                    u: b - a,
                    v: c - a,
                    n,
                    normals: smooth,
                    object: idx as u32 + 1,
                    slot,
                    surface,
                });
            }
        }
        let mut tree = Tree {
            tris,
            nodes: vec![],
        };
        tree.split(0, tree.tris.len());
        Ok(tree)
    }
    fn split(&mut self, start: usize, end: usize) {
        let id = self.nodes.len();
        let tr = &mut self.tris[start..end];
        let (min, max) = tr
            .iter()
            .map(Triangle::bounds)
            .reduce(|(a, b), (c, d)| (a.min(c), b.max(d)))
            .unwrap();
        let axis = (max - min).max_position();
        self.nodes.push(Node {
            min: min - V::splat(1e-12),
            max: max + V::splat(1e-12),
            start,
            end,
            right: 0,
            axis,
        });
        if end - start > 5 {
            let mid = (end - start) / 2;
            tr.select_nth_unstable_by(mid, |a, b| {
                let key = |t: &Triangle| t.p[axis] * 3. + t.u[axis] + t.v[axis];
                key(a).total_cmp(&key(b))
            });
            self.split(start, start + mid);
            self.nodes[id].right = self.nodes.len();
            self.split(start + mid, end);
        }
    }
    #[inline]
    pub fn trace(&self, ray: Ray, limit: f64, any: bool) -> Option<Hit> {
        let mut nearest = None;
        let mut far = limit;
        let inv = V::from_array(ray.d.to_array().map(|x| {
            if x.abs() < 1e-100 {
                1e100_f64.copysign(x)
            } else {
                x.recip()
            }
        }));
        // Balanced median splits. One deferred sibling per level for <= 1M triangles.
        let mut stack = [0usize; 32];
        let mut sp = 1;
        while sp > 0 {
            sp -= 1;
            let id = stack[sp];
            let n = &self.nodes[id];
            if !n.hit(ray.o, inv, far) {
                continue;
            }
            if n.right != 0 {
                let (near, far) = if ray.d[n.axis] >= 0. {
                    (id + 1, n.right)
                } else {
                    (n.right, id + 1)
                };
                stack[sp] = far;
                stack[sp + 1] = near;
                sp += 2;
                continue;
            }
            for (i, tri) in self.tris.iter().enumerate().take(n.end).skip(n.start) {
                let h = ray.d.cross(tri.v);
                let det = tri.u.dot(h);
                if det == 0. {
                    continue;
                }
                let q = ray.o - tri.p;
                let u = q.dot(h) / det;
                if !(0.0..=1.).contains(&u) {
                    continue;
                }
                let r = q.cross(tri.u);
                let v = ray.d.dot(r) / det;
                if v < 0. || u + v > 1. {
                    continue;
                }
                let t = tri.v.dot(r) / det;
                if t > EPS && t < far {
                    nearest = Some(Hit { id: i, t, u, v });
                    far = t;
                    if any {
                        return nearest;
                    }
                }
            }
        }
        nearest
    }
}
