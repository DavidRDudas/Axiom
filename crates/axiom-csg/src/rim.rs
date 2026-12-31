//! Replace the outer walls of a prismatic solid. Interior triangles and
//! hole boundaries are retained by index, including blind pocket floors.
use axiom_geometry::{FaceLabel, Mesh, Point, Result, Triangle};
use spade::{ConstrainedDelaunayTriangulation, Point2, Triangulation};
use std::collections::{BTreeMap, BTreeSet};
use std::f64::consts::FRAC_PI_2;

mod interrupted;
mod path;
pub use path::blend_path;

const ARC: usize = 24;
const EPS: f64 = 1e-8;
const MAX_PATCH: usize = 8192;
const OVERLAP: &str = "rim setbacks overlap or reach an opening";
const WALL: &str = "rim requires one prismatic outer loop with uninterrupted perpendicular walls";

/// Radii in metres. The first 'count' directed sides of the cap are active.
#[derive(Clone, Copy)]
pub struct RimBlend {
    pub count: usize,
    pub radii: [f64; 3],
    /// Top and bottom upright radii. Both zero selects a miter.
    pub upright: [f64; 2],
}

fn smooth(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t * t * (3. - 2. * t)
}

// Cubic interpolation has |r''| <= 6 |b-a| in local coordinates.
// Limit linear station interpolation error to 5 micrometres.
fn steps(a: f64, b: f64) -> Result<usize> {
    let n = ((0.75 * (a - b).abs() / 5e-6).sqrt().ceil() as usize).max(1);
    if n > 128 {
        return Err("rim radius change needs more than 128 intervals per span".into());
    }
    Ok(if a == b {
        1
    } else {
        n.max(8).next_power_of_two()
    })
}

impl RimBlend {
    fn radius(&self, i: usize) -> f64 {
        let [a, b, c] = self.radii;
        let t = 2. * i as f64 / self.count as f64;
        if t <= 1. {
            a + (b - a) * t
        } else {
            b + (c - b) * (t - 1.)
        }
    }
    fn stations(&self, i: usize) -> Result<Vec<(f64, f64)>> {
        let (a, b) = (self.radius(i), self.radius(i + 1));
        let mut stations = Vec::new();
        let mut add = |u: f64, v: f64, x: f64, y: f64| -> Result<()> {
            let n = steps(x, y)?;
            for j in 0..n {
                let t = j as f64 / n as f64;
                stations.push((u + (v - u) * t, smooth(x, y, t)));
            }
            Ok(())
        };
        if 2 * i + 1 == self.count {
            let mid = self.radii[1];
            add(0., 0.5, a, mid)?;
            add(0.5, 1., mid, b)?;
        } else {
            add(0., 1., a, b)?;
        }
        Ok(stations)
    }
}

#[derive(Default)]
struct Skin {
    points: Vec<Point>,
    triangles: Vec<Triangle>,
    labels: Vec<FaceLabel>,
}
fn edges([a, b, c]: Triangle) -> [[u32; 2]; 3] {
    [[a, b], [b, c], [c, a]]
}
fn chain(line: &[u32]) -> impl Iterator<Item = [u32; 2]> + '_ {
    line.windows(2).map(|a| [a[0], a[1]])
}

impl Skin {
    fn vertex(&mut self, p: Point) -> u32 {
        let i = self.points.len() as u32;
        self.points.push(p);
        i
    }
    fn face(&mut self, t: Triangle, label: &FaceLabel) {
        self.triangles.push(t);
        self.labels.push(label.clone());
    }
    fn strip(&mut self, a: &[u32], b: &[u32], label: &FaceLabel) {
        for ([p, q], [r, s]) in chain(a).zip(chain(b)) {
            self.face([p, q, s], label);
            self.face([p, s, r], label);
        }
    }

    // Material is always left of each directed constraint. Flood the
    // constrained triangulation from that side only, leaving holes empty.
    fn patch(
        &mut self,
        boundary: &[[u32; 2]],
        origin: Point,
        u: Point,
        v: Point,
        label: &FaceLabel,
    ) -> Result<()> {
        let n = boundary.len();
        if !(3..=MAX_PATCH).contains(&n) {
            return Err("rim patch needs 3..8192 boundary points".into());
        }
        let mut ids = BTreeMap::new();
        let mut points = Vec::with_capacity(n);
        let mut positions = Vec::with_capacity(n);
        let mut constraints = Vec::with_capacity(n);
        let mut walls = BTreeSet::new();
        for &[a, b] in boundary {
            if a == b || !walls.insert([a, b]) || walls.contains(&[b, a]) {
                return Err(OVERLAP.into());
            }
            constraints.push([a, b].map(|i| {
                *ids.entry(i).or_insert_with(|| {
                    let p = self.points[i as usize] - origin;
                    positions.push(i);
                    points.push(Point2::new(p.dot(u), p.dot(v)));
                    points.len() - 1
                })
            }));
        }
        if positions.len() != n {
            return Err(OVERLAP.into());
        }
        let mut conflict = false;
        let cdt = ConstrainedDelaunayTriangulation::<Point2<f64>>::try_bulk_load_cdt(
            points,
            constraints,
            |_| conflict = true,
        )
        .map_err(|_| OVERLAP)?;
        if conflict || cdt.num_constraints() != n || cdt.num_vertices() != n {
            return Err(OVERLAP.into());
        }
        let mut map = BTreeMap::new();
        for face in cdt.inner_faces() {
            let tri = face.vertices().map(|p| positions[p.index()]);
            for e in edges(tri) {
                map.insert(e, tri);
            }
        }
        let mut todo = boundary.to_vec();
        let mut seen = BTreeSet::new();
        while let Some(edge) = todo.pop() {
            let tri = *map.get(&edge).ok_or(OVERLAP)?;
            if !seen.insert(tri) {
                continue;
            }
            for [a, b] in edges(tri) {
                if walls.contains(&[b, a]) {
                    return Err(OVERLAP.into());
                }
                if !walls.contains(&[a, b]) {
                    todo.push([b, a]);
                }
            }
            self.face(tri, label);
        }
        Ok(())
    }
}

// A column on either end of a corner patch belongs to both that patch
// and a neighboring straight side. Never weld independently sampled rims.
struct Corner {
    rows: Vec<Vec<u32>>,
    shoulder: usize,
}
impl Corner {
    fn side(&self, outgoing: bool, whole: bool) -> Vec<u32> {
        let top = if whole {
            self.rows.len()
        } else {
            self.shoulder + 1
        };
        self.rows[..top]
            .iter()
            .map(|r| r[if outgoing { r.len() - 1 } else { 0 }])
            .collect()
    }
}

struct Frame<'a> {
    points: &'a [Point],
    normal: Point,
    depth: f64,
    dirs: Vec<Point>,
    spec: RimBlend,
}
impl<'a> Frame<'a> {
    fn new(mesh: &Mesh, points: &'a [Point], spec: RimBlend) -> Result<Self> {
        let n = points.len();
        if !(3..=32).contains(&n)
            || !(2..=n).contains(&spec.count)
            || points
                .iter()
                .any(|p| !p.is_finite() || p.abs().max_element() > 1e3)
        {
            return Err("select 2..32 consecutive cap edges in range".into());
        }
        let origin = points[0];
        let mut area = Point::ZERO;
        let mut dirs = Vec::with_capacity(n);
        for (i, &p) in points.iter().enumerate() {
            let q = points[(i + 1) % n];
            area += (p - origin).cross(q - origin);
            if p.distance(q) < 1e-6 {
                return Err("short rim segment".into());
            }
            dirs.push((q - p).normalize());
        }
        let normal = area.try_normalize().ok_or(WALL)?;
        if points.iter().any(|p| (*p - origin).dot(normal).abs() > EPS) {
            return Err(WALL.into());
        }
        let mut depth = 0f64;
        for p in mesh.positions() {
            let h = (origin - *p).dot(normal);
            if h < -EPS {
                return Err("rim must be a supporting cap".into());
            }
            depth = depth.max(h);
        }
        let [c, b] = spec.upright;
        let peak = spec.radii.into_iter().fold(0f64, f64::max);
        if spec.radii.iter().any(|r| !(1e-5..=10.).contains(r)) || peak + 1e-6 >= depth {
            return Err("rim radii must be 0.01..10000 mm and smaller than the depth".into());
        }
        if spec.count == n && spec.radii[0] != spec.radii[2] {
            return Err("closed rim needs equal start and end radii".into());
        }
        if (c != 0. || b != 0.) && (!(1e-5..=10.).contains(&b) || !(1e-5..=10.).contains(&c)) {
            return Err("use two positive branch radii or two zeros for a miter".into());
        }
        Ok(Self {
            points,
            normal,
            depth,
            dirs,
            spec,
        })
    }
    fn corner(&self, i: usize, depth: f64, out: &mut Skin, label: &FaceLabel) -> Result<Corner> {
        let n = self.points.len();
        let prev = (i + n - 1) % n;
        let a = self.normal.cross(self.dirs[prev]);
        let b = self.normal.cross(self.dirs[i]);
        let sin = self.dirs[prev].cross(self.dirs[i]).dot(self.normal);
        let cos = a.dot(b);
        if sin.abs() < 1e-4 {
            return Err("remove collinear or folded rim edges".into());
        }
        let angle = sin.atan2(cos);
        let left = prev < self.spec.count;
        let right = i < self.spec.count;
        let shared = left && right;
        let [c, base] = if shared { self.spec.upright } else { [0., 0.] };
        let p = self.points[i];
        let r = if left || right {
            self.spec.radius(i)
        } else {
            0.
        };
        if c != 0. && sin > 0. && c < r * 1.01 {
            return Err(
                "convex branch needs a junction radius at least 1% above its rim radius".into(),
            );
        }
        let steps_arc = if c == 0. {
            0
        } else {
            (angle.abs() * ARC as f64 / FRAC_PI_2).ceil() as usize
        };
        let mut rows: Vec<Vec<u32>> = Vec::new();
        let mut row = |branch: f64, d: f64, h: f64| {
            let q = p + self.normal * h;
            let mut ring = Vec::with_capacity(steps_arc + 1);
            if steps_arc == 0 {
                let da = if left { d } else { 0. };
                let db = if right { d } else { 0. };
                ring.push(out.vertex(q + a * da + self.dirs[prev] * ((cos * da - db) / sin)));
            } else {
                let signed = sin.signum() * branch;
                let center = q + (a + b) * (signed / (1. + cos));
                for j in 0..=steps_arc {
                    let t = angle * j as f64 / steps_arc as f64;
                    let inward = if j == steps_arc {
                        b
                    } else {
                        a * t.cos() - self.dirs[prev] * t.sin()
                    };
                    ring.push(out.vertex(center + inward * (d - signed)));
                }
            }
            if let Some(last) = rows.last() {
                out.strip(last, &ring, label);
            }
            rows.push(ring);
        };
        if depth <= r + EPS {
            return Err("a shelf or opening reaches the rim shoulder".into());
        }
        let shoulder = steps(base, c)?;
        for k in 0..=shoulder {
            let t = k as f64 / shoulder as f64;
            row(smooth(base, c, t), 0., -(depth * (1. - t) + r * t));
        }
        if r > 0. {
            for k in 1..=ARC {
                let t = FRAC_PI_2 * k as f64 / ARC as f64;
                row(c, r * (1. - t.cos()), r * (t.sin() - 1.));
            }
        }
        Ok(Corner { rows, shoulder })
    }

    // Classify the original cap, base and full-height walls before replacing
    // anything. Keep every other triangle, including its original label.
    fn split(
        &self,
        mesh: &Mesh,
        out: &mut Skin,
        openings: &mut [Vec<[u32; 2]>; 2],
    ) -> Result<Vec<FaceLabel>> {
        let n = self.points.len();
        let mut labels = vec![None; n + 2];
        let mut areas = vec![0.; n];
        let mut remap = vec![None; mesh.positions().len()];
        let levels = [0., -self.depth];
        let height = |p: Point| (p - self.points[0]).dot(self.normal);
        for (&tri, tag) in mesh.triangles().iter().zip(mesh.labels().unwrap()) {
            let pts = tri.map(|i| mesh.positions()[i as usize]);
            let [p, q, r] = pts;
            let cross = (q - p).cross(r - p);
            let plane = levels
                .iter()
                .position(|&h| pts.iter().all(|&x| (height(x) - h).abs() < EPS));
            let which = if let Some(h) = plane {
                if cross.dot(self.normal) * (if h == 0 { 1. } else { -1. }) <= 0. {
                    return Err(WALL.into());
                }
                Some(n + h)
            } else {
                (0..n).find(|&i| {
                    let a = self.points[i];
                    let d = self.dirs[i];
                    let outward = d.cross(self.normal);
                    let end = self.points[(i + 1) % n].distance(a);
                    if cross.dot(outward) > 0.
                        && pts.iter().all(|&x| {
                            (x - a).dot(outward).abs() < EPS
                                && (-EPS..=end + EPS).contains(&(x - a).dot(d))
                        })
                    {
                        areas[i] += cross.dot(outward) * 0.5;
                        true
                    } else {
                        false
                    }
                })
            };
            if let Some(k) = which {
                let current = labels[k].get_or_insert_with(|| tag.clone());
                if current.material != tag.material {
                    return Err("a rebuilt rim face has mixed materials".into());
                }
            } else {
                let ids = tri.map(|i| {
                    *remap[i as usize]
                        .get_or_insert_with(|| out.vertex(mesh.positions()[i as usize]))
                });
                for [a, b] in edges(ids) {
                    for (j, &h) in levels.iter().enumerate() {
                        if [a, b]
                            .iter()
                            .all(|&i| (height(out.points[i as usize]) - h).abs() < EPS)
                        {
                            openings[j].push([b, a]);
                        }
                    }
                }
                out.face(ids, tag);
            }
        }
        for (i, &a) in areas.iter().enumerate() {
            let target = self.depth * self.points[i].distance(self.points[(i + 1) % n]);
            if (target - a).abs() > target * 1e-7 {
                return Err(WALL.into());
            }
        }
        labels
            .into_iter()
            .collect::<Option<Vec<_>>>()
            .ok_or_else(|| WALL.into())
    }

    fn side(
        &self,
        i: usize,
        corners: &[Corner],
        out: &mut Skin,
        label: &FaceLabel,
        boundary: Option<Vec<[u32; 2]>>,
    ) -> Result<Vec<u32>> {
        let n = self.points.len();
        let a = &corners[i];
        let b = &corners[(i + 1) % n];
        let active = i < self.spec.count;
        let dir = self.dirs[i];
        let ax = a.side(true, !active);
        let bx = b.side(false, !active);
        let mut wall = boundary.unwrap_or_else(|| vec![[ax[0], bx[0]]]);
        wall.extend(chain(&bx));
        wall.extend(chain(&ax).map(|[x, y]| [y, x]));
        let mut top = Vec::new();
        let pos = |k: usize| {
            let x = a.rows[a.shoulder + k].last().copied().unwrap();
            let y = b.rows[b.shoulder + k][0];
            (x, y)
        };
        let width = |x: u32, y: u32| (out.points[y as usize] - out.points[x as usize]).dot(dir);
        if width(ax[0], bx[0]) < EPS || width(*ax.last().unwrap(), *bx.last().unwrap()) < EPS {
            return Err(OVERLAP.into());
        }
        if active {
            for k in 0..=ARC {
                let (x, y) = pos(k);
                if width(x, y) < EPS {
                    return Err(OVERLAP.into());
                }
            }
            let stations = self.spec.stations(i)?;
            let mut previous = Vec::new();
            for k in 0..=ARC {
                let (x, y) = pos(k);
                let angle = FRAC_PI_2 * k as f64 / ARC as f64;
                let normal =
                    self.normal.cross(dir) * (1. - angle.cos()) + self.normal * (angle.sin() - 1.);
                let mut row = vec![x];
                for &(t, r) in &stations[1..] {
                    // Miter endpoints move along the side as well as inward.
                    // Keep their axial interpolation but impose the radius law.
                    let linear = (1. - t) * self.spec.radius(i) + t * self.spec.radius(i + 1);
                    let pt = out.points[x as usize].lerp(out.points[y as usize], t)
                        + normal * (r - linear);
                    row.push(out.vertex(pt));
                }
                row.push(y);
                if k == 0 {
                    wall.extend(chain(&row).map(|[x, y]| [y, x]));
                } else {
                    out.strip(&previous, &row, label);
                }
                previous = row;
            }
            top = previous;
        } else {
            top.extend([*ax.last().unwrap(), *bx.last().unwrap()]);
            wall.push([top[1], top[0]]);
        }
        out.patch(&wall, self.points[i], dir, self.normal, label)?;
        Ok(top)
    }

    fn build(&self, mesh: &Mesh) -> Result<Mesh> {
        let n = self.points.len();
        let mut out = Skin::default();
        let mut ends = [vec![], vec![]];
        let labels = self.split(mesh, &mut out, &mut ends)?;
        let mut corners = Vec::with_capacity(n);
        for (i, label) in labels.iter().take(n).enumerate() {
            corners.push(self.corner(i, self.depth, &mut out, label)?);
            if out.points.len() > 250_000 {
                return Err("rim exceeds 250000 vertices".into());
            }
        }
        for (i, c) in corners.iter().enumerate() {
            let top = self.side(i, &corners, &mut out, &labels[i], None)?;
            ends[0].extend(chain(c.rows.last().unwrap()));
            ends[0].extend(chain(&top));
            ends[1].extend(chain(&c.rows[0]).map(|[x, y]| [y, x]));
            ends[1].push([corners[(i + 1) % n].rows[0][0], *c.rows[0].last().unwrap()]);
            if out.points.len() > 250_000 {
                return Err("rim exceeds 250000 vertices".into());
            }
        }
        let u = self.dirs[0];
        let v = self.normal.cross(u);
        out.patch(&ends[0], self.points[0], u, v, &labels[n])?;
        out.patch(&ends[1], self.points[0], u, -v, &labels[n + 1])?;
        Mesh::new(out.points, out.triangles)?.with_labels(out.labels)
    }
}

/// Rebuild one oriented boundary down to the first wall interruptions. Specify the complete
/// top loop counterclockwise as seen from outside, starting at the picked edge.
pub fn blend_rim(input: &Mesh, points: &[Point], spec: RimBlend) -> Result<Mesh> {
    if input.triangles().len() > 250_000 {
        return Err("rim input exceeds 250000 triangles".into());
    }
    let before = input.inspect();
    if !before.passes_basic_checks || before.components != 1 {
        return Err(WALL.into());
    }
    input.check_intersections()?;
    let frame = Frame::new(input, points, spec)?;
    let mesh = input.clone().labeled("rim");
    let out = match frame.build(&mesh) {
        Err(e) if e == WALL => frame.interrupted(&mesh)?,
        other => other?,
    };
    let after = out.inspect();
    if !after.passes_basic_checks || after.components != 1 || after.genus != before.genus {
        return Err(OVERLAP.into());
    }
    out.check_intersections()?;
    Ok(out)
}
