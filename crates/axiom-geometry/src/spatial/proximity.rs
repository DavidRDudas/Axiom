use super::*;

#[derive(Clone, Debug, Serialize)]
pub struct Proximity {
    pub surface_distance_m: f64,
    pub solid_distance_m: f64,
    pub closest_points: Option<[Point; 2]>,
    pub faces: [u32; 2],
    pub surfaces_meet: bool,
    pub containment: bool,
    pub work: usize,
}

fn gap2(a: Bounds, b: Bounds) -> f64 {
    (a.min - b.max)
        .max(b.min - a.max)
        .max(Point::ZERO)
        .length_squared()
}
fn point_segment(p: Point, a: Point, b: Point) -> Point {
    let d = b - a;
    a + d * ((p - a).dot(d) / d.length_squared()).clamp(0., 1.)
}
fn point_face(p: Point, [a, b, c]: [Point; 3]) -> Point {
    let n = (b - a).cross(c - a);
    let edges = [(a, b), (b, c), (c, a)];
    if edges
        .iter()
        .all(|&(x, y)| (y - x).cross(p - x).dot(n) >= 0.)
    {
        return p - n * ((p - a).dot(n) / n.length_squared());
    }
    edges
        .map(|(x, y)| point_segment(p, x, y))
        .into_iter()
        .min_by(|a, b| p.distance_squared(*a).total_cmp(&p.distance_squared(*b)))
        .unwrap()
}
fn distance2(a: [Point; 3], b: [Point; 3]) -> (f64, Option<[Point; 2]>) {
    if predicate::intersect(a, b) {
        return (0., None);
    }
    let mut best = (f64::INFINITY, None);
    let mut consider = |p: Point, q: Point| {
        let d = p.distance_squared(q);
        if d < best.0 {
            best = (d, Some([p, q]));
        }
    };
    for i in 0..3 {
        consider(a[i], point_face(a[i], b));
        consider(point_face(b[i], a), b[i]);
        let u = a[(i + 1) % 3] - a[i];
        for j in 0..3 {
            let v = b[(j + 1) % 3] - b[j];
            let n = u.cross(v);
            let k = n.length_squared();
            if k == 0. {
                continue;
            }
            let delta = b[j] - a[i];
            let s = delta.cross(v).dot(n) / k;
            let t = delta.cross(u).dot(n) / k;
            if (0.0..=1.).contains(&s) && (0.0..=1.).contains(&t) {
                consider(a[i] + s * u, b[j] + t * v);
            }
        }
    }
    best
}

impl Bvh<'_> {
    /// Closed validated meshes only. Budget exhaustion is an error, never a partial distance.
    pub fn proximity(&self, other: &Bvh<'_>, budget: usize) -> Result<Proximity> {
        if self.ids.is_empty() || other.ids.is_empty() {
            return Err("empty mesh has no distance".into());
        }
        let mut stack = vec![(0, 0)];
        let mut best = f64::INFINITY;
        let mut report = Proximity {
            surface_distance_m: 0.,
            solid_distance_m: 0.,
            closest_points: None,
            faces: [0; 2],
            surfaces_meet: false,
            containment: false,
            work: 0,
        };
        while let Some((i, j)) = stack.pop() {
            report.work += 1;
            if report.work > budget {
                return Err("proximity budget exhausted".into());
            }
            let (a, b) = (&self.nodes[i], &other.nodes[j]);
            if gap2(a.bounds, b.bounds) > best {
                continue;
            }
            if let Some([x, y]) = a.children
                && (b.children.is_none() || a.end - a.start >= b.end - b.start)
            {
                stack.extend([(x, j), (y, j)]);
            } else if let Some([x, y]) = b.children {
                stack.extend([(i, x), (i, y)]);
            } else {
                for &f in &self.ids[a.start..a.end] {
                    for &g in &other.ids[b.start..b.end] {
                        report.work += 1;
                        if report.work > budget {
                            return Err("proximity budget exhausted".into());
                        }
                        if gap2(self.boxes[f as usize], other.boxes[g as usize]) > best {
                            continue;
                        }
                        let (d, points) = distance2(
                            self.mesh.triangle_points(f as usize),
                            other.mesh.triangle_points(g as usize),
                        );
                        if d < best {
                            best = d;
                            report.closest_points = points;
                            report.faces = [f, g];
                            if d == 0. {
                                report.surfaces_meet = true;
                                return Ok(report);
                            }
                        }
                    }
                }
            }
        }
        if !best.is_finite() {
            return Err("unrepresentable separation".into());
        }
        report.surface_distance_m = best.sqrt();
        report.solid_distance_m = best.sqrt();
        if !self.nodes[0].bounds.overlaps(other.nodes[0].bounds) {
            return Ok(report);
        }
        // Disjoint surfaces mean one point per connected shell suffices.
        // There is no need to reclassify nesting within either validated solid.
        for (a, b) in [(self, other), (other, self)] {
            report.work += a.ids.len();
            if report.work > budget {
                return Err("shell traversal budget exhausted".into());
            }
            let topology = a.mesh.topology();
            for (i, &root) in topology.roots.iter().enumerate() {
                if i != root as usize {
                    continue;
                }
                let p = a.mesh.triangle_points(i)[0];
                if !b.nodes[0].bounds.contains(p) {
                    continue;
                }
                report.work += b.ids.len();
                if report.work > budget {
                    return Err("containment budget exhausted".into());
                }
                if b.mesh.contains_off_surface(p) {
                    report.containment = true;
                    report.solid_distance_m = 0.;
                    return Ok(report);
                }
            }
        }
        Ok(report)
    }
    /// True only when no face of one mesh intersects or touches a face of the other.
    pub fn surfaces_disjoint(&self, other: &Bvh<'_>, mut budget: usize) -> Result<bool> {
        let mut stack = vec![];
        for (f, bounds) in self.boxes.iter().enumerate() {
            if other.nodes.is_empty() {
                break;
            }
            stack.push(0);
            while let Some(k) = stack.pop() {
                budget = budget
                    .checked_sub(1)
                    .ok_or("surface pair budget exhausted")?;
                let node = &other.nodes[k];
                if !node.bounds.overlaps(*bounds) {
                    continue;
                }
                if let Some(children) = node.children {
                    stack.extend(children);
                    continue;
                }
                for &g in &other.ids[node.start..node.end] {
                    budget = budget
                        .checked_sub(1)
                        .ok_or("surface pair budget exhausted")?;
                    if other.boxes[g as usize].overlaps(*bounds)
                        && predicate::intersect(
                            self.mesh.triangle_points(f),
                            other.mesh.triangle_points(g as usize),
                        )
                    {
                        return Ok(false);
                    }
                }
            }
        }
        Ok(true)
    }
}

#[test]
fn skew_edges() {
    let a = [Point::NEG_X, Point::X, Point::NEG_Z];
    let b = [Point::Y + Point::Z, Point::NEG_Y + Point::Z, Point::Z * 2.];
    assert_eq!(distance2(a, b).0, 1.);
}
/// Owned, screened mesh and median tree for repeated signed point queries.
/// A triangle can affect the nearest distance, +X parity, or both.
pub struct DistanceIndex {
    mesh: Mesh,
    nodes: Vec<Node>,
    ids: Vec<u32>,
}
impl DistanceIndex {
    pub fn new(mesh: &Mesh) -> Result<Self> {
        if !mesh.inspect().passes_basic_checks {
            return Err("distance input must be a closed nonempty solid".into());
        }
        mesh.check_intersections()?;
        let tree = Bvh::new(mesh);
        Ok(Self {
            mesh: mesh.clone(),
            nodes: tree.nodes,
            ids: tree.ids,
        })
    }
    pub fn bounds(&self) -> Bounds {
        self.nodes[0].bounds
    }
    pub fn signed_distance(&self, p: Point) -> f64 {
        let mut best = f64::INFINITY;
        let mut inside = false;
        let mut stack = [0usize; 32];
        let mut n = 1;
        let ray = |b: Bounds| {
            p.x <= b.max.x && p.y >= b.min.y && p.y <= b.max.y && p.z >= b.min.z && p.z <= b.max.z
        };
        let lower = |b: Bounds| p.distance_squared(p.clamp(b.min, b.max));
        while n > 0 {
            n -= 1;
            let node = &self.nodes[stack[n]];
            let parity = ray(node.bounds);
            let near = lower(node.bounds) <= best;
            if !parity && !near {
                continue;
            }
            if let Some([a, b]) = node.children {
                // Median splits require at most 18 deferred siblings at the mesh cap.
                let first = lower(self.nodes[a].bounds) < lower(self.nodes[b].bounds);
                [stack[n], stack[n + 1]] = if first { [b, a] } else { [a, b] };
                n += 2;
            } else {
                for id in &self.ids[node.start..node.end] {
                    let tri = self.mesh.triangle_points(*id as usize);
                    if near {
                        best = best.min(p.distance_squared(point_face(p, tri)));
                    }
                    if parity {
                        inside ^= predicate::ray_crossing(p, tri);
                    }
                }
            }
        }
        if inside { -best.sqrt() } else { best.sqrt() }
    }
}

impl Bvh<'_> {
    /// Closest surface sample (point, triangle index). Empty trees return None.
    pub fn nearest_surface(&self, p: Point) -> Option<(Point, usize)> {
        if self.nodes.is_empty() {
            return None;
        }
        let mut best = f64::INFINITY;
        let mut hit = None;
        let mut stack = [0usize; 32];
        let mut n = 1;
        let lower = |b: Bounds| p.distance_squared(p.clamp(b.min, b.max));
        while n > 0 {
            n -= 1;
            let node = &self.nodes[stack[n]];
            if lower(node.bounds) > best {
                continue;
            }
            if let Some([a, b]) = node.children {
                let first = lower(self.nodes[a].bounds) < lower(self.nodes[b].bounds);
                [stack[n], stack[n + 1]] = if first { [b, a] } else { [a, b] };
                n += 2;
            } else {
                for &id in &self.ids[node.start..node.end] {
                    let q = point_face(p, self.mesh.triangle_points(id as usize));
                    let d = p.distance_squared(q);
                    if d < best {
                        best = d;
                        hit = Some((q, id as usize));
                    }
                }
            }
        }
        hit
    }

    /// Two-sided occlusion along an open segment. For shading only.
    pub fn occluded(&self, p: Point, dir: Point, limit: f64) -> bool {
        if self.nodes.is_empty() || limit <= 0. {
            return false;
        }
        let mut stack = [0usize; 32];
        let mut n = 1;
        let inv = dir.recip();
        while n > 0 {
            n -= 1;
            let node = &self.nodes[stack[n]];
            let b = node.bounds;
            let a = (b.min - p) * inv;
            let z = (b.max - p) * inv;
            let mut lo = a.min(z);
            let mut hi = a.max(z);
            for k in 0..3 {
                if dir[k] == 0. && p[k] >= b.min[k] && p[k] <= b.max[k] {
                    lo[k] = f64::NEG_INFINITY;
                    hi[k] = f64::INFINITY;
                }
            }
            if lo.max_element().max(0.) > hi.min_element().min(limit) {
                continue;
            }
            if let Some([a, b]) = node.children {
                [stack[n], stack[n + 1]] = [a, b];
                n += 2;
            } else {
                for &id in &self.ids[node.start..node.end] {
                    let [a, b, c] = self.mesh.triangle_points(id as usize);
                    let (x, y) = (b - a, c - a);
                    let h = dir.cross(y);
                    let det = x.dot(h);
                    if det == 0. {
                        continue;
                    }
                    let s = p - a;
                    let u = s.dot(h) / det;
                    if !(0.0..=1.).contains(&u) {
                        continue;
                    }
                    let q = s.cross(x);
                    let v = dir.dot(q) / det;
                    if v < 0. || u + v > 1. {
                        continue;
                    }
                    let t = y.dot(q) / det;
                    if t > 0. && t < limit {
                        return true;
                    }
                }
            }
        }
        false
    }
}
