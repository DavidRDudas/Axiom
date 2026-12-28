//! Edge-only Garland–Heckbert quadrics. Operate before splitting UV seams.
use super::*;
use glam::DMat3;

/// Preserve marker meshes and nearby bore surfaces through every collapse.
/// Guards are fixed in rest coordinates, independent of the LOD centering.
pub(super) struct Guard {
    name: String,
    center: V,
    axis: V,
    half: f64,
    radius: f64,
    shaft_half: f64,
}
impl Guard {
    pub(super) fn contains(&self, p: V) -> bool {
        let r = p - self.center;
        r.dot(self.axis).abs() <= self.half
            && r.cross(self.axis).length_squared() <= self.radius * self.radius
    }
}

pub(super) fn guards(parts: &[Part], clip: &motion::Clip) -> Vec<Guard> {
    let mut pins = std::collections::BTreeMap::new();
    let track = |name: &str| clip.tracks.iter().find(|t| t.name == name).unwrap();
    // The clip has already passed binding. A slider's stationary pivot_part
    // identifies its guide, not a bearing on the revolute axis.
    for l in &clip.linkages {
        let a = track(&l.input);
        let b = track(&l.coupler);
        let c = track(&l.output);
        for id in [&a.pivot_part, &b.pivot_part] {
            pins.insert(id, a.axis);
        }
        if !l.scotch_yoke {
            pins.insert(&l.pin, a.axis);
        }
        if c.kind == motion::Kind::Hinge {
            pins.insert(&c.pivot_part, a.axis);
        }
    }
    pins.into_iter()
        .map(|(name, axis)| {
            let p = parts.iter().find(|p| p.name == *name).unwrap();
            let center = center(p);
            let axis = V::from(axis).normalize();
            let mut half = 0_f64;
            let mut radius = 0_f64;
            for &v in p.mesh.positions() {
                let d = v - center;
                half = half.max(d.dot(axis).abs());
                radius = radius.max(d.cross(axis).length());
            }
            // Infer a headed shaft only when the nearest non-axis ring
            // occurs on both sides of the centre. Keep through its shoulders.
            let radial = |p: V| (p - center).cross(axis).length();
            let shaft = p
                .mesh
                .positions()
                .iter()
                .map(|&v| radial(v))
                .filter(|&r| r > 1e-9)
                .fold(f64::INFINITY, f64::min);
            let mut ends = [0_f64; 2];
            for &v in p.mesh.positions() {
                if (radial(v) - shaft).abs() <= 1e-10 {
                    let z = (v - center).dot(axis);
                    let k = usize::from(z > 0.);
                    ends[k] = ends[k].max(z.abs());
                }
            }
            let shaft_half = if ends[0].min(ends[1]) > half * 0.5 && shaft < 0.9 * radius {
                ends[0].max(ends[1])
            } else {
                half
            };
            Guard {
                name: name.clone(),
                shaft_half: shaft_half + 1e-9,
                center,
                axis,
                half: half + 1e-9,
                radius: 1.2 * radius + 1e-9,
            }
        })
        .collect()
}
#[derive(Clone, Copy, Default)]
struct Quad {
    // Sum of outer products (A, linear term, constant) in centered coordinates.
    a: [f64; 6],
    b: V,
    c: f64,
}
impl std::ops::Add for Quad {
    type Output = Self;
    fn add(self, r: Self) -> Self {
        Self {
            a: std::array::from_fn(|i| self.a[i] + r.a[i]),
            b: self.b + r.b,
            c: self.c + r.c,
        }
    }
}
impl Quad {
    fn plane(n: V, p: V) -> Self {
        let d = -n.dot(p);
        let [x, y, z] = n.to_array();
        Self {
            a: [x * x, x * y, x * z, y * y, y * z, z * z],
            b: n * d,
            c: d * d,
        }
    }
    fn choose(self, a: V, b: V, pin: Option<V>) -> (f64, V) {
        let [x, y, z, u, v, w] = self.a;
        let m = DMat3::from_cols(V::new(x, y, z), V::new(y, u, v), V::new(z, v, w));
        let mid = (a + b) * 0.5;
        let err =
            |p: V| (p.dot(m * p + 2. * self.b) + self.c).max(0.) + a.distance_squared(b) * 1e-8;
        if let Some(p) = pin {
            return (err(p), p);
        }
        let mut best = (err(mid), mid);
        for p in [a, b] {
            if err(p) < best.0 {
                best = (err(p), p);
            }
        }
        if m.determinant().abs() > 1e-10 {
            let p = m.inverse() * (-self.b);
            if p.distance_squared(mid) <= 0.35 * a.distance_squared(b) && err(p) < best.0 {
                best = (err(p), p);
            }
        }
        best
    }
}

#[derive(Clone, Copy)]
struct Face {
    t: Tri,
    src: usize,
}
struct Work {
    head_axis: Option<V>,
    protected: Vec<bool>,
    plane_eps: f64,
    p: Vec<V>,
    q: Vec<Quad>,
    f: Vec<Face>,
    origin: V,
}
impl Work {
    fn new(mesh: &Mesh, guards: &[Guard], name: &str) -> Self {
        let b = mesh.bounds().unwrap();
        let origin = (b.min + b.max) * 0.5;
        let p: Vec<_> = mesh.positions().iter().map(|v| *v - origin).collect();
        let mut q = vec![Quad::default(); p.len()];
        let mut f = Vec::new();
        for (src, &t) in mesh.triangles().iter().enumerate() {
            let tri = t.map(|i| p[i as usize]);
            let plane = Quad::plane(normal(tri), tri[0]);
            for i in t {
                q[i as usize] = q[i as usize] + plane;
            }
            f.push(Face { t, src });
        }
        let mut protected: Vec<_> = mesh
            .positions()
            .iter()
            .map(|&p| guards.iter().any(|g| g.contains(p)))
            .collect();
        let head_axis = guards.iter().find(|g| g.name == name);
        if let Some(g) = head_axis {
            for (&v, lock) in mesh.positions().iter().zip(&mut protected) {
                let r = v - g.center;
                *lock = r.dot(g.axis).abs() <= g.shaft_half || r.cross(g.axis).length() < 1e-9;
            }
        } else if protected.iter().any(|&v| v) {
            protected.fill(true);
        }
        Self {
            p,
            q,
            f,
            origin,
            head_axis: head_axis.map(|g| g.axis),
            protected,
            plane_eps: (128. * f64::EPSILON * b.size().max_element()).min(1e-12),
        }
    }
    fn pass(&mut self, m: &Mesh, goal: usize, strict: bool) -> usize {
        let n = self.p.len();
        let mut around = vec![Vec::<usize>::new(); n];
        let mut first: HashMap<(u32, u32), (V, u32)> = HashMap::with_capacity(2 * self.f.len());
        let mut links = Vec::with_capacity(self.f.len() * 3 / 2);
        let mut ridges = vec![Vec::new(); n];
        let mut locked = vec![false; n];
        for (id, face) in self.f.iter().enumerate() {
            let norm = normal(face.t.map(|i| self.p[i as usize]));
            for (a, b) in edges(face.t) {
                around[a as usize].push(id);
                if let Some((other, s)) = first.remove(&key(a, b)) {
                    let (a, b) = (a as usize, b as usize);
                    let crease = norm.dot(other) < 0.55;
                    if s != slot(m, face.src) {
                        locked[a] = true;
                        locked[b] = true;
                    }
                    if crease {
                        ridges[a].push(b);
                        ridges[b].push(a);
                    }
                    links.push((a, b, crease));
                } else {
                    first.insert(key(a, b), (norm, slot(m, face.src)));
                }
            }
        }
        for (i, r) in ridges.iter().enumerate() {
            if r.is_empty() {
                continue;
            }
            if r.len() != 2
                || (self.p[r[0]] - self.p[i])
                    .normalize()
                    .dot((self.p[r[1]] - self.p[i]).normalize())
                    > -0.88
            {
                locked[i] = true;
            }
        }
        let mut queue = Vec::with_capacity(links.len());
        for (a, b, crease) in links {
            if self.protected[a] || self.protected[b] {
                // A split along a straight crease, or within a planar patch,
                // may be redundant. Keep the original endpoint if it lies in
                // every incident plane of the removed endpoint. Never move
                // an interface point to a different plane or across the mask.
                if self.protected[a] && self.protected[b] {
                    for (keep, remove) in [(a, b), (b, a)] {
                        let delta = self.p[keep] - self.p[remove];
                        if !locked[remove]
                            && around[remove].len() <= 256
                            && around[remove].iter().all(|&i| {
                                let tri = self.f[i].t.map(|j| self.p[j as usize]);
                                normal(tri).dot(delta).abs() <= self.plane_eps
                            })
                        {
                            queue.push((0., keep, remove, self.p[keep]));
                        }
                    }
                }
                continue;
            }
            if let Some(axis) = self.head_axis {
                // Only remove a ring vertex into an adjacent one on that
                // same circle. Keep every coordinate extremum and limit the
                // angle of the resulting chord to 30 degrees.
                for (keep, remove) in [(a, b), (b, a)] {
                    let x = self.p[remove];
                    let y = self.p[keep];
                    let radius = x.cross(axis).length();
                    let same = |v: V| {
                        (x - v).dot(axis).abs() <= self.plane_eps
                            && (v.cross(axis).length() - radius).abs() <= self.plane_eps
                    };
                    if locked[remove] || !same(y) || around[remove].len() > 256 {
                        continue;
                    }
                    let mut allowed = true;
                    let mut greater = glam::BVec3::FALSE;
                    let mut less = glam::BVec3::FALSE;
                    for &f in &around[remove] {
                        for j in self.f[f].t {
                            let v = self.p[j as usize];
                            if !same(v) {
                                continue;
                            }
                            if v.distance(y) > radius * 0.517639 {
                                allowed = false;
                            }
                            greater |= v.cmpgt(x + V::splat(self.plane_eps));
                            less |= v.cmplt(x - V::splat(self.plane_eps));
                        }
                    }
                    if allowed && greater == less {
                        queue.push((x.distance_squared(y), keep, remove, y));
                    }
                }
                continue;
            }
            let (ra, rb) = (!ridges[a].is_empty(), !ridges[b].is_empty());
            if locked[a] && locked[b] || (ra && rb && !crease) {
                continue;
            }
            let pin = if locked[a] || ra && !rb {
                Some(self.p[a])
            } else if locked[b] || rb && !ra {
                Some(self.p[b])
            } else if crease || strict {
                Some((self.p[a] + self.p[b]) * 0.5)
            } else {
                None
            };
            if locked[a] && rb && !crease || locked[b] && ra && !crease {
                continue;
            }
            let (cost, p) = (self.q[a] + self.q[b]).choose(self.p[a], self.p[b], pin);
            queue.push((cost, a, b, p));
        }
        queue.sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)).then(a.2.cmp(&b.2)));
        let mut dirty = vec![false; n];
        let mut adjacent = vec![0usize; n];
        let mut deleted = 0usize;

        'edge: for (time, (_, a, b, p)) in queue.into_iter().enumerate() {
            if self.f.len() - deleted <= goal {
                break;
            }
            if dirty[a] || dirty[b] || around[a].len() > 256 || around[b].len() > 256 {
                continue;
            }
            // Require exactly the two opposite vertices in the link intersection.
            for &i in &around[a] {
                for j in self.f[i].t {
                    adjacent[j as usize] = time + 1;
                }
            }
            let mut common = 0;
            for &i in &around[b] {
                for j in self.f[i].t {
                    let j = j as usize;
                    if j != a && j != b && adjacent[j] == time + 1 {
                        common += 1;
                        adjacent[j] = 0;
                    }
                }
            }
            if common != 2 || around[a].len() + around[b].len() <= 6 {
                continue;
            }

            for &i in around[a].iter().chain(around[b].iter()) {
                let t = self.f[i].t;
                if t.contains(&(a as u32)) && t.contains(&(b as u32)) {
                    continue;
                }
                let old = t.map(|v| self.p[v as usize]);
                let pts = t.map(|v| {
                    if v as usize == a || v as usize == b {
                        p
                    } else {
                        self.p[v as usize]
                    }
                });
                let [x, y, z] = pts;
                let cross = (y - x).cross(z - x);
                if normal(old).dot(cross.normalize_or_zero()) < if strict { 0.85 } else { 0.45 }
                    || cross.length_squared()
                        <= 1e-12
                            * (x.distance_squared(y)
                                + y.distance_squared(z)
                                + z.distance_squared(x))
                            .powi(2)
                {
                    continue 'edge;
                }
            }
            for &i in around[a].iter().chain(around[b].iter()) {
                for v in self.f[i].t {
                    dirty[v as usize] = true;
                }
            }
            for &i in &around[b] {
                self.f[i].t = self.f[i]
                    .t
                    .map(|v| if v as usize == b { a as u32 } else { v });
            }
            self.p[a] = p;
            self.q[a] = self.q[a] + self.q[b];
            deleted += 2;
        }
        self.f.retain(|f| {
            let [x, y, z] = f.t;
            x != y && x != z && y != z
        });
        deleted
    }

    fn finish(&self, m: &Mesh) -> Result<Mesh> {
        let mut map = vec![u32::MAX; self.p.len()];
        let mut points = vec![];
        let mut faces = vec![];
        for f in &self.f {
            faces.push(f.t.map(|id| {
                let i = id as usize;
                if map[i] == u32::MAX {
                    map[i] = points.len() as u32;
                    points.push(if self.protected[i] || self.head_axis.is_some() {
                        m.positions()[i]
                    } else {
                        self.p[i] + self.origin
                    });
                }
                map[i]
            }));
        }
        let mut result = Mesh::new(points, faces)?;
        if let Some(l) = m.labels() {
            result = result.with_labels(self.f.iter().map(|f| l[f.src].clone()).collect())?;
        }
        let (a, b) = (m.inspect(), result.inspect());
        if !b.passes_basic_checks || a.components != b.components || a.euler != b.euler {
            return Err("simplified topology changed".into());
        }
        result.check_intersections()?;
        Ok(result)
    }
}
fn reduce(m: &Mesh, goal: usize, guards: &[Guard], name: &str) -> Result<Mesh> {
    if m.triangles().len() <= goal {
        return Ok(m.clone());
    }
    for strict in [false, true] {
        let mut w = Work::new(m, guards, name);
        for _ in 0..64 {
            if w.f.len() <= goal || w.pass(m, goal, strict) == 0 {
                break;
            }
        }
        if let Ok(mesh) = w.finish(m) {
            return Ok(mesh);
        }
    }
    // Thin shells can fold against the opposite wall despite local normal checks.
    // Salvage only fully screened batches. Remaining work goes to other parts.
    let mut w = Work::new(m, guards, name);
    let mut last = m.clone();
    for _ in 0..64 {
        if w.f.len() <= goal || w.pass(m, goal, true) == 0 {
            break;
        }
        let Ok(mesh) = w.finish(m) else { break };
        last = mesh;
    }
    Ok(last)
}

pub(super) fn level(
    parts: &[Part],
    original: &[Part],
    goal: usize,
    limit: Option<f64>,
    guards: &[Guard],
) -> Result<Vec<Part>> {
    let mut next = parts.to_vec();
    let total = |p: &[Part]| p.iter().map(|p| p.mesh.triangles().len()).sum::<usize>();
    let start = total(parts);
    if start <= goal {
        return Ok(next);
    }
    // Leave four faces per closed part, redistribute any shortfall to reducible parts.
    // Prefer reductions on dense parts before spending any of the low-poly silhouettes.
    let mut free: Vec<_> = original
        .iter()
        .map(|p| p.mesh.triangles().len() > 96)
        .collect();
    let mut relaxed = false;
    let mut left = start;
    for _ in 0..8 {
        let active: usize = next
            .iter()
            .zip(&free)
            .filter(|x| *x.1)
            .map(|x| x.0.mesh.triangles().len().saturating_sub(4))
            .sum();
        if active == 0 && !relaxed && left > goal {
            relaxed = true;
            free.fill(true);
            continue;
        }
        if active == 0 || left <= goal {
            break;
        }
        let delta = left - goal;
        for ((part, eligible), source) in next.iter_mut().zip(&mut free).zip(original) {
            if !*eligible || left <= goal {
                continue;
            }
            let n = part.mesh.triangles().len();
            let remove = (((n.saturating_sub(4) as u64 * delta as u64).div_ceil(active as u64))
                as usize)
                .min(left - goal);
            if remove == 0 {
                continue;
            }
            // Back off one part at a time when a distant surface shortcut is too costly.
            // Re-evaluate against the original so a long LOD chain cannot accumulate drift.
            let mut drop = remove;
            let mut accepted = None;
            for _ in 0..6 {
                if drop == 0 {
                    break;
                }
                let m = reduce(
                    &part.mesh,
                    n.saturating_sub(drop).max(4),
                    guards,
                    &part.name,
                )
                .map_err(|e| format!("{}: {e}", part.name))?;
                // Keep legacy compacted vertex order for uncapped builds, even at a plateau.
                if limit.is_some() && m.triangles().len() == n {
                    break;
                }
                if limit.is_some_and(|max| {
                    probes(&source.mesh, &m).0 > max || probes(&m, &source.mesh).0 > max
                }) {
                    drop /= 2;
                    continue;
                }
                accepted = Some(m);
                break;
            }
            let Some(m) = accepted else {
                *eligible = false;
                continue;
            };
            let count = m.triangles().len();
            left -= n - count;
            *eligible = count < n && n - count >= remove;
            part.mesh = m;
        }
    }
    Ok(next)
}

#[test]
fn protect_box_and_simplify_torus() {
    let m = axiom_geometry::cuboid(V::ONE).unwrap();
    assert_eq!(reduce(&m, 6, &[], "").unwrap().triangles().len(), 12);
    let ring = axiom_geometry::torus(1., 0.27, 72, 32).unwrap();
    for goal in [1600, 500, 160] {
        let a = reduce(&ring, goal, &[], "").unwrap();
        assert_eq!(a.inspect().genus, Some(1));
        assert!(a.triangles().len() <= goal, "{}", a.triangles().len());
        assert_eq!(
            a.positions(),
            reduce(&ring, goal, &[], "").unwrap().positions()
        );
    }
}
