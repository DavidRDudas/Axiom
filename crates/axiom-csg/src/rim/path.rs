//! Variable-radius normal sections along a connected crease of a triangle mesh.
//! The two surface fans can be non-planar and the crease can wind in 3D.
use super::*;
use std::collections::VecDeque;
mod bands;

const SHARP: f64 = 0.9063077870366499; // cos(25 degrees)
const CONTINUE: f64 = 0.7880107536067219; // cos(38 degrees)
const BAD: &str = "select a connected sharp curve with two distinct adjacent surface fans";
const FOLD: &str = "the surface strip folds at this radius, reduce the radius or split the feature";
const ENDS: &str = "open curve must end on two transverse planar faces";
const MAX_SPINE: usize = 2048;
const MAX_STATIONS: usize = 4096;
type Edge = [u32; 2];

struct Surface<'a> {
    mesh: &'a Mesh,
    faces: BTreeMap<Edge, usize>,
    normals: Vec<Point>,
    incident: Vec<Vec<usize>>,
}
impl<'a> Surface<'a> {
    fn read(mesh: &'a Mesh) -> Self {
        let mut faces = BTreeMap::new();
        let mut incident = vec![vec![]; mesh.positions().len()];
        let mut normals = vec![];
        for (i, &tri) in mesh.triangles().iter().enumerate() {
            let [a, b, c] = tri.map(|j| mesh.positions()[j as usize]);
            normals.push((b - a).cross(c - a).normalize());
            for edge in edges(tri) {
                incident[edge[0] as usize].push(i);
                faces.insert(edge, i);
            }
        }
        Self {
            mesh,
            faces,
            normals,
            incident,
        }
    }
    fn pt(&self, i: u32) -> Point {
        self.mesh.positions()[i as usize]
    }
    fn axis(&self, a: u32, b: u32) -> Point {
        (self.pt(b) - self.pt(a)).normalize()
    }
    fn sharp(&self, [a, b]: Edge) -> Option<bool> {
        let x = self.normals[self.faces[&[a, b]]];
        let y = self.normals[self.faces[&[b, a]]];
        (x.dot(y) < SHARP).then(|| x.cross(y).dot(self.axis(a, b)) > 0.)
    }
    fn continuation(&self, [a, b]: Edge, sign: bool) -> Result<Option<u32>> {
        let mut next = None;
        for &id in &self.incident[b as usize] {
            let e = edges(self.mesh.triangles()[id])
                .into_iter()
                .find(|e| e[0] == b)
                .unwrap();
            let c = e[1];
            if c != a
                && self.axis(a, b).dot(self.axis(b, c)) >= CONTINUE
                && self.sharp(e) == Some(sign)
                && next.replace(c).is_some()
            {
                return Err("ambiguous branch on a curved crease".into());
            }
        }
        Ok(next)
    }
    fn trace(&self, seed: [Point; 2]) -> Result<(Vec<u32>, bool)> {
        let mut ids = [0u32; 2];
        for (dst, p) in ids.iter_mut().zip(seed) {
            *dst = self
                .mesh
                .positions()
                .iter()
                .position(|q| p.distance(*q) < EPS)
                .ok_or(BAD)? as u32;
        }
        let [a, b] = ids;
        if !self.faces.contains_key(&ids) {
            return Err(BAD.into());
        }
        let sign = self.sharp(ids).ok_or(BAD)?;
        let mut line = VecDeque::from([a, b]);
        let mut visited = BTreeSet::from([a, b]);
        for pass in 0..2 {
            if pass == 1 {
                line.make_contiguous().reverse();
            }
            let mut pair = if pass == 0 { [a, b] } else { [b, a] };
            while let Some(c) = self.continuation(pair, sign)? {
                if pass == 0 && c == a {
                    if self.continuation([pair[1], a], sign)? != Some(b) {
                        return Err(BAD.into());
                    }
                    return Ok((line.into(), true));
                }
                if !visited.insert(c) || line.len() >= MAX_SPINE {
                    return Err("crease repeats or exceeds 2048 points".into());
                }
                line.push_back(c);
                pair = [pair[1], c];
            }
        }
        line.make_contiguous().reverse();
        if line.len() < 3 {
            return Err("no curved continuation, choose a single edge finish".into());
        }
        Ok((line.into(), false))
    }
}

struct Spine {
    nodes: Vec<u32>,
    index: BTreeMap<u32, usize>,
    segments: Vec<Edge>,
    closed: bool,
    // 0 and 1 are the two surfaces. 2 and 3 close an open end.
    side: Vec<Option<usize>>,
    planes: [Option<usize>; 4],
}
impl Spine {
    fn find(s: &Surface<'_>, seed: [Point; 2]) -> Result<Self> {
        let (nodes, closed) = s.trace(seed)?;
        let index: BTreeMap<_, _> = nodes.iter().enumerate().map(|(i, &v)| (v, i)).collect();
        let mut segments: Vec<_> = chain(&nodes).collect();
        if closed {
            segments.push([*nodes.last().unwrap(), nodes[0]]);
        }
        let mut side = vec![None; s.normals.len()];
        let mut work = Vec::new();
        for &[a, b] in &segments {
            work.push((s.faces[&[a, b]], 0));
            work.push((s.faces[&[b, a]], 1));
        }
        while let Some((i, k)) = work.pop() {
            if let Some(prev) = side[i] {
                if prev != k {
                    return Err(BAD.into());
                }
                continue;
            }
            side[i] = Some(k);
            for [a, b] in edges(s.mesh.triangles()[i]) {
                if (index.contains_key(&a) || index.contains_key(&b)) && s.sharp([a, b]).is_none() {
                    work.push((s.faces[&[b, a]], k));
                }
            }
        }
        let mut planes = [None; 4];
        for (i, &a) in nodes.iter().enumerate() {
            for &face in &s.incident[a as usize] {
                if side[face].is_none() {
                    if closed || (i != 0 && i + 1 != nodes.len()) {
                        return Err(BAD.into());
                    }
                    side[face] = Some(if i == 0 { 2 } else { 3 });
                }
            }
        }
        // A planar side can have long triangles crossing an entire cap.
        // Retriangulate its boundary instead of deforming a fan of slivers.
        for (k, plane) in planes.iter_mut().enumerate() {
            let Some(first) = side.iter().position(|&v| v == Some(k)) else {
                if k < 2 || !closed {
                    return Err(ENDS.into());
                }
                continue;
            };
            let normal = s.normals[first];
            let origin = s.pt(s.mesh.triangles()[first][0]);
            let planar = |i: usize| {
                s.normals[i].distance(normal) < 1e-6
                    && s.mesh.triangles()[i]
                        .iter()
                        .all(|&j| (s.pt(j) - origin).dot(normal).abs() < EPS)
            };
            if !side
                .iter()
                .enumerate()
                .all(|(i, &v)| v != Some(k) || planar(i))
            {
                if k >= 2 {
                    return Err(ENDS.into());
                }
                continue;
            }
            *plane = Some(first);
            let mut todo: Vec<usize> = side
                .iter()
                .enumerate()
                .filter_map(|(i, &v)| (v == Some(k)).then_some(i))
                .collect();
            while let Some(i) = todo.pop() {
                if s.mesh.labels().unwrap()[i].material != s.mesh.labels().unwrap()[first].material
                {
                    return Err("mixed materials on the curve's planar support".into());
                }
                for [a, b] in edges(s.mesh.triangles()[i]) {
                    let j = s.faces[&[b, a]];
                    if side[j].is_none() && planar(j) {
                        side[j] = Some(k);
                        todo.push(j);
                    }
                }
            }
        }
        Ok(Self {
            nodes,
            index,
            segments,
            closed,
            side,
            planes,
        })
    }

    // Intersect each incident fan with the section plane. At an open end
    // that plane coincides with the actual end face, including sloped ends.
    fn tangent(&self, s: &Surface<'_>, i: usize) -> Result<Point> {
        let a = self.nodes[i];
        let n = self.nodes.len();
        Ok(if !self.closed && i == 0 {
            -s.normals[self.planes[2].ok_or(ENDS)?]
        } else if !self.closed && i + 1 == n {
            s.normals[self.planes[3].ok_or(ENDS)?]
        } else {
            (s.axis(self.nodes[(i + n - 1) % n], a) + s.axis(a, self.nodes[(i + 1) % n]))
                .normalize()
        })
    }

    fn directions(&self, s: &Surface<'_>, i: usize) -> Result<[Point; 2]> {
        let a = self.nodes[i];
        let p = s.pt(a);
        let tangent = self.tangent(s, i)?;
        let mut rays = [None; 2];
        for &face in &s.incident[a as usize] {
            let k = self.side[face].ok_or(BAD)?;
            if k >= 2 {
                continue;
            }
            let [b, c] = edges(s.mesh.triangles()[face])
                .into_iter()
                .find(|e| !e.contains(&a))
                .unwrap();
            let (u, v) = (s.pt(b) - p, s.pt(c) - p);
            let (h, l) = (u.dot(tangent), v.dot(tangent));
            if h.min(l) > 1e-11 || h.max(l) < -1e-11 {
                continue;
            }
            if (h - l).abs() < 1e-12 {
                return Err(FOLD.into());
            }
            let d = u
                .lerp(v, (h / (h - l)).clamp(0., 1.))
                .try_normalize()
                .ok_or(FOLD)?;
            if rays[k]
                .replace(d)
                .is_some_and(|prev: Point| prev.distance(d) > 1e-5)
            {
                return Err(FOLD.into());
            }
        }
        Ok([rays[0].ok_or(FOLD)?, rays[1].ok_or(FOLD)?])
    }
}

struct Sections {
    arcs: Vec<Vec<u32>>,
    // Segment rails are ordered from the first vertex of a segment to the second.
    rails: Vec<[Vec<u32>; 2]>,
}

fn section(p: Point, [a, b]: [Point; 2], r: f64, out: &mut Skin) -> Result<Vec<u32>> {
    let sin = a.cross(b).length();
    if sin < 1e-4 || a.dot(b) > 0.97 {
        return Err(FOLD.into());
    }
    let half = 0.5 * (-a.dot(b)).clamp(-1., 1.).acos();
    let center = p + (a + b) * (r / sin);
    let m = (a + b).normalize();
    let lateral = (a - b).normalize();
    Ok((0..=ARC)
        .map(|j| {
            let t = half * (1. - 2. * j as f64 / ARC as f64);
            out.vertex(center + r * (lateral * t.sin() - m * t.cos()))
        })
        .collect())
}

impl Sections {
    fn sample(s: &Surface<'_>, path: &Spine, law: [f64; 3], out: &mut Skin) -> Result<Self> {
        if law.iter().any(|x| !(1e-5..=10.).contains(x)) {
            return Err("curve radii must be within 0.01..10000 mm".into());
        }
        if path.closed && law[0] != law[2] {
            return Err("closed curve needs matching start and end radii".into());
        }
        let dirs = (0..path.nodes.len())
            .map(|i| path.directions(s, i))
            .collect::<Result<Vec<_>>>()?;
        let mut distance = vec![0.];
        for &[a, b] in &path.segments {
            distance.push(distance.last().unwrap() + s.pt(a).distance(s.pt(b)));
        }
        let total = *distance.last().unwrap();
        let radius = |t: f64| {
            if t < 0.5 {
                smooth(law[0], law[1], t * 2.)
            } else {
                smooth(law[1], law[2], 2. * t - 1.)
            }
        };
        let mut arcs = vec![];
        for (i, &v) in path.nodes.iter().enumerate() {
            arcs.push(section(s.pt(v), dirs[i], radius(distance[i] / total), out)?);
        }
        let mut rails = vec![];
        let count = steps(law[0], law[1])?.max(steps(law[1], law[2])?);
        let mut samples = 0;
        for (i, &[a, b]) in path.segments.iter().enumerate() {
            let next = (i + 1) % arcs.len();
            let lo = distance[i] / total;
            let hi = distance[i + 1] / total;
            let intervals = ((hi - lo) * 2. * count as f64 - 1e-10).ceil().max(1.) as usize;
            let mut fractions = (1..intervals)
                .map(|j| j as f64 / intervals as f64)
                .collect::<Vec<_>>();
            let mid = (0.5 - lo) / (hi - lo);
            if mid > 1e-6 && mid < 1. - 1e-6 && !fractions.iter().any(|f| (mid - *f).abs() < 1e-6) {
                fractions.push(mid);
                fractions.sort_by(f64::total_cmp);
            }
            samples += fractions.len() + 1;
            if samples > MAX_STATIONS {
                return Err("curve needs more than 4096 sections".into());
            }
            let mut last = arcs[i].clone();
            let mut pair = [vec![last[0]], vec![last[ARC]]];
            for t in fractions.into_iter().chain([1.]) {
                let row = if t == 1. {
                    arcs[next].clone()
                } else {
                    let d = std::array::from_fn(|k| dirs[i][k].lerp(dirs[next][k], t).normalize());
                    section(s.pt(a).lerp(s.pt(b), t), d, radius(lo + t * (hi - lo)), out)?
                };
                pair[0].push(row[0]);
                pair[1].push(row[ARC]);
                out.strip(&last, &row, &s.mesh.labels().unwrap()[s.faces[&[a, b]]]);
                last = row;
            }
            rails.push(pair);
        }
        Ok(Self { arcs, rails })
    }

    fn attach(&self, s: &Surface<'_>, path: &Spine, out: &mut Skin) -> Result<()> {
        let rails: BTreeMap<_, _> = path
            .segments
            .iter()
            .enumerate()
            .flat_map(|(i, &[a, b])| [([a, b], i), ([b, a], i)])
            .collect();
        let mut planes: [Vec<Edge>; 4] = std::array::from_fn(|_| vec![]);
        let labels = s.mesh.labels().unwrap();
        for (face, &tri) in s.mesh.triangles().iter().enumerate() {
            let Some(k) = path.side[face] else {
                out.face(tri, &labels[face]);
                continue;
            };
            let replace = |v: u32, side: usize| -> Result<u32> {
                if let Some(&id) = path.index.get(&v) {
                    if side >= 2 {
                        return Err(ENDS.into());
                    }
                    Ok(self.arcs[id][side * ARC])
                } else {
                    Ok(v)
                }
            };
            if path.planes[k].is_some() {
                for [a, b] in edges(tri) {
                    let other = path.side[s.faces[&[b, a]]];
                    if other == Some(k) {
                        continue;
                    }
                    if let Some(&j) = rails.get(&[a, b]) {
                        if k >= 2 {
                            return Err(ENDS.into());
                        }
                        planes[k].extend(
                            chain(&self.rails[j][k])
                                .map(|[x, y]| if k == 0 { [x, y] } else { [y, x] }),
                        );
                    } else {
                        let parent = if k < 2 { k } else { other.unwrap_or(k) };
                        planes[k].push([replace(a, parent)?, replace(b, parent)?]);
                    }
                }
                continue;
            }
            let mut emit = |t: Triangle| -> Result<()> {
                let [a, b, c] = t.map(|v| out.points[v as usize]);
                if (b - a).cross(c - a).dot(s.normals[face]) <= 0. {
                    return Err(FOLD.into());
                }
                out.face(t, &labels[face]);
                Ok(())
            };
            let [a, b, c] = tri;
            if let Some((j, third)) = [([a, b], c), ([b, c], a), ([c, a], b)]
                .into_iter()
                .find_map(|(e, v)| rails.get(&e).map(|&j| (j, v)))
            {
                if path.index.contains_key(&third) {
                    return Err(FOLD.into());
                }
                for [x, y] in chain(&self.rails[j][k]) {
                    emit(if k == 0 { [x, y, third] } else { [y, x, third] })?;
                }
            } else {
                emit([replace(a, k)?, replace(b, k)?, replace(c, k)?])?;
            }
        }
        if !path.closed {
            planes[2].extend(chain(&self.arcs[0]).map(|[a, b]| [b, a]));
            planes[3].extend(chain(self.arcs.last().unwrap()));
        }
        for (k, edges) in planes.iter().enumerate() {
            if let Some(i) = path.planes[k] {
                let n = s.normals[i];
                let u = n.any_orthonormal_vector();
                out.patch(
                    edges,
                    s.pt(s.mesh.triangles()[i][0]),
                    u,
                    n.cross(u),
                    &labels[i],
                )?;
            }
        }
        Ok(())
    }
}

/// Follow a sharp crease in either direction from one ordered seed segment.
/// Preserve the single-strip construction where it fits. When the contact
/// crosses a row, solve against the connected curved support profiles.
pub fn blend_path(input: &Mesh, seed: [Point; 2], law: [f64; 3]) -> Result<Mesh> {
    if input.triangles().len() > 250_000 {
        return Err("curve input exceeds 250000 triangles".into());
    }
    let before = input.inspect();
    if !before.passes_basic_checks || before.components != 1 {
        return Err(BAD.into());
    }
    input.check_intersections()?;
    let mesh = input.clone().labeled("curve");
    let s = Surface::read(&mesh);
    let path = Spine::find(&s, seed)?;
    let mut out = Skin {
        points: mesh.positions().to_vec(),
        ..Skin::default()
    };
    let sections = Sections::sample(&s, &path, law, &mut out)?;
    match sections.attach(&s, &path, &mut out) {
        Err(e) if e == FOLD => out = bands::build(&s, &path, law)?,
        other => other?,
    }
    let solid = out.compact()?;
    let report = solid.inspect();
    if !report.passes_basic_checks || report.components != 1 || report.genus != before.genus {
        return Err(FOLD.into());
    }
    solid.check_intersections()?;
    Ok(solid)
}
