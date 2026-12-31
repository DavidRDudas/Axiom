//! Recover section curves directly from a bounded, triangulated flank.
//! Vertex valences, diagonals and the number of samples may vary by section.
use super::*;

const TOPOLOGY: &str = "expected one smooth support between the crease and a single outer rail";
const CROSSING: &str = "ambiguous, folded or disconnected transverse section";
const BUDGET: &str = "irregular support exceeds the section tracing budget";
const MAX_CUTS: usize = 128;
const ON_PLANE: f64 = 1e-11;

pub(super) struct Patch {
    pub(super) faces: BTreeSet<usize>,
    pub(super) profiles: Vec<Vec<Point>>,
    normals: Vec<Point>,
    rail: Vec<u32>,
    distance: Vec<f64>,
    // Arc length along the outer rail at each source section, unwrapped.
    anchors: Vec<f64>,
}

// A vertex uses [v,v]. Otherwise the ordered endpoints identify a crossing
// exactly, including when the two incident faces see opposite orientations.
fn hit(
    s: &Surface<'_>,
    origin: Point,
    normal: Point,
    mut edge: Edge,
) -> Result<Option<(Edge, Point)>> {
    edge.sort_unstable();
    let [a, b] = edge.map(|v| s.pt(v));
    let (x, y) = ((a - origin).dot(normal), (b - origin).dot(normal));
    let on = |d: f64| d.abs() <= ON_PLANE;
    Ok(match (on(x), on(y)) {
        (true, true) => return Err(CROSSING.into()),
        (true, false) => Some(([edge[0]; 2], a)),
        (false, true) => Some(([edge[1]; 2], b)),
        _ if x.signum() != y.signum() => Some((edge, a.lerp(b, x / (x - y)))),
        _ => None,
    })
}

fn trace(
    s: &Surface<'_>,
    faces: &BTreeSet<usize>,
    origin: u32,
    normal: Point,
    boundary: &BTreeMap<u32, usize>,
    rail: &[u32],
    work: &mut usize,
) -> Result<(Profile, usize)> {
    let p = s.pt(origin);
    let mut samples = vec![p];
    let mut last = None;
    let mut current = [origin; 2];
    let mut seen = BTreeSet::new();
    for _ in 0..MAX_CUTS {
        if !seen.insert(current) {
            return Err(CROSSING.into());
        }
        let [a, b] = current;
        let pair;
        let incident = if a == b {
            &s.incident[a as usize][..]
        } else {
            pair = [s.faces[&[a, b]], s.faces[&[b, a]]];
            &pair[..]
        };
        *work = work.checked_sub(incident.len()).ok_or(BUDGET)?;
        let mut next = None;
        for &face in incident {
            if !faces.contains(&face) {
                continue;
            }
            for e in edges(s.mesh.triangles()[face]) {
                if (a == b && e.contains(&a)) || (e.contains(&a) && e.contains(&b)) {
                    continue;
                }
                if let Some((id, q)) = hit(s, p, normal, e)? {
                    if Some(id) == last {
                        continue;
                    }
                    if next.is_some_and(|(prev, _)| prev != id) {
                        return Err(CROSSING.into());
                    }
                    next = Some((id, q));
                }
            }
        }
        let (id, q) = next.ok_or(CROSSING)?;
        last = Some(current);
        current = id;
        let [x, y] = current;
        let end = if x == y {
            boundary.get(&x).copied()
        } else {
            [(x, y), (y, x)].into_iter().find_map(|(u, v)| {
                let i = *boundary.get(&u)?;
                (rail.get(i + 1) == Some(&v)).then_some(i)
            })
        };
        // A nearly coincident diagonal crossing must not create a tiny
        // Hermite span. The walk still visits both topological edges.
        if samples.last().unwrap().distance(q) >= EPS {
            samples.push(q)
        } else if end.is_some() {
            *samples.last_mut().unwrap() = q;
        }
        if let Some(i) = end {
            if samples.len() < 2 {
                return Err(CROSSING.into());
            }
            return Ok((Profile::new(samples)?, i));
        }
    }
    Err(BUDGET.into())
}

struct Region {
    faces: BTreeSet<usize>,
    rail: Vec<u32>,
    distance: Vec<f64>,
}

impl Region {
    fn read(s: &Surface<'_>, path: &Spine, k: usize) -> Result<Self> {
        let labels = s.mesh.labels().unwrap();
        let first = path.segments[0];
        let seed = s.faces[&if k == 0 { first } else { [first[1], first[0]] }];
        let mut faces = BTreeSet::new();
        let mut todo = vec![seed];
        let mut next = BTreeMap::new();
        let mut incoming = BTreeSet::new();
        let mut crease = 0;
        while let Some(f) = todo.pop() {
            if !faces.insert(f) {
                continue;
            }
            if faces.len() > 100_000 {
                return Err(BUDGET.into());
            }
            if labels[f].material != labels[seed].material {
                return Err("material changes across the support".into());
            }
            if path.side[f].is_some_and(|side| side != k) {
                return Err(TOPOLOGY.into());
            }
            for [a, b] in edges(s.mesh.triangles()[f]) {
                let adjacent = s.faces[&[b, a]];
                if s.sharp([a, b]).is_none() {
                    todo.push(adjacent);
                    continue;
                }
                if path.side[adjacent].is_some_and(|p| p >= 2) {
                    continue;
                }
                if path.index.contains_key(&a) && path.index.contains_key(&b) {
                    crease += 1;
                    continue;
                }
                // The far boundary runs in the opposite direction to the
                // selected edge on support 0.
                let (u, v) = if k == 0 { (b, a) } else { (a, b) };
                if !incoming.insert(v) || next.insert(u, v).is_some() {
                    return Err(TOPOLOGY.into());
                }
            }
        }
        if crease != path.segments.len() || next.is_empty() || next.len() > MAX_PATCH {
            return Err(TOPOLOGY.into());
        }
        let first = if path.closed {
            *next.keys().next().unwrap()
        } else {
            *next
                .keys()
                .find(|a| !incoming.contains(a))
                .ok_or(TOPOLOGY)?
        };
        let mut rail = vec![first];
        let mut distance = vec![0.];
        while let Some(b) = next.remove(rail.last().unwrap()) {
            let a = *rail.last().unwrap();
            distance.push(distance.last().unwrap() + s.pt(a).distance(s.pt(b)));
            rail.push(b);
        }
        if !next.is_empty() || path.closed != (rail.last() == Some(&first)) {
            return Err(TOPOLOGY.into());
        }
        Ok(Self {
            faces,
            rail,
            distance,
        })
    }

    fn slice(self, s: &Surface<'_>, path: &Spine, normals: Vec<Point>) -> Result<Patch> {
        let Self {
            faces,
            rail,
            distance,
        } = self;
        let mut indices = BTreeMap::new();
        for (i, &v) in rail.iter().enumerate() {
            indices.entry(v).or_insert(i);
        }
        let mut anchors = vec![];
        let mut columns = vec![];
        let length = *distance.last().unwrap();
        let mut work = 4_000_000;
        for (i, &v) in path.nodes.iter().enumerate() {
            let (curve, j) = trace(s, &faces, v, normals[i], &indices, &rail, &mut work)
                .map_err(|e| format!("{e} at source section {}", i + 1))?;
            let mut at = distance[j] + s.pt(rail[j]).distance(*curve.p.last().unwrap());
            if path.closed && i > 0 && at < anchors[0] {
                at += length
            }
            if i > 0 && at - anchors[i - 1] < EPS {
                return Err("surface sections reverse along the outer rail".into());
            }
            anchors.push(at);
            columns.push(curve);
        }
        if path.closed {
            let seam = anchors[0] + length;
            if seam - anchors.last().unwrap() < EPS {
                return Err(CROSSING.into());
            }
            anchors.push(seam)
        } else if anchors[0] > EPS || (length - anchors.last().unwrap()).abs() > EPS {
            return Err(ENDS.into());
        }
        let count = columns
            .iter()
            .map(|c| c.p.len() - 1)
            .max()
            .unwrap()
            .clamp(8, MAX_ROWS);
        let profiles = columns
            .into_iter()
            .map(|curve| {
                let mut p = vec![curve.p[0]];
                for j in 1..count {
                    p.push(curve.at(curve.length() * j as f64 / count as f64).p)
                }
                p.push(*curve.p.last().unwrap());
                p
            })
            .collect();
        Ok(Patch {
            faces,
            profiles,
            normals,
            rail,
            distance,
            anchors,
        })
    }
}

pub(super) fn recover(s: &Surface<'_>, path: &Spine, bands: &mut [Band; 2]) -> Result<()> {
    let mut regions = [None, None];
    for (k, region) in regions.iter_mut().enumerate() {
        if path.planes[k].is_none() {
            *region = Some(Region::read(s, path, k)?);
        }
    }
    let mut normals = (0..path.nodes.len())
        .map(|i| path.tangent(s, i))
        .collect::<Result<Vec<_>>>()?;
    // On an open loft the two outer rails can identify corresponding
    // section planes even when the intermediate triangulation cannot.
    // Accept this frame only as a whole and only near the local bisector.
    if let [Some(a), Some(b)] = &regions
        && !path.closed
        && [a, b].iter().all(|r| r.rail.len() == path.nodes.len())
    {
        let candidate: Option<Vec<_>> = normals
            .iter()
            .enumerate()
            .map(|(i, &n)| {
                if i == 0 || i + 1 == normals.len() {
                    return Some(n);
                }
                let p = s.pt(path.nodes[i]);
                let m = (s.pt(a.rail[i]) - p)
                    .cross(s.pt(b.rail[i]) - p)
                    .try_normalize()?;
                let alignment = m.dot(n);
                (alignment.abs() >= SHARP).then_some(m * alignment.signum())
            })
            .collect();
        if let Some(candidate) = candidate {
            normals = candidate;
        }
    }
    for (band, region) in bands.iter_mut().zip(regions) {
        if let Some(region) = region {
            band.patch = Some(region.slice(s, path, normals.clone())?);
        }
    }
    Ok(())
}

impl Patch {
    pub(super) fn profile(
        &self,
        s: &Surface<'_>,
        path: &Spine,
        i: usize,
        t: f64,
    ) -> Result<Profile> {
        let n = interp(path, s, i, t, |j| self.normals[j])
            .try_normalize()
            .ok_or(SKEW)?;
        let p = interp(path, s, i, t, |j| self.profiles[j][0]);
        let mut points = vec![p];
        // Corresponding samples follow the turning section plane. Correct
        // only the axial interpolation drift, never a source row by fiat.
        for (v, _) in self.profiles[i].iter().enumerate().skip(1) {
            let q = interp(path, s, i, t, |j| self.profiles[j][v]);
            let drift = (q - p).dot(n);
            if drift.abs() > 0.08 * q.distance(p) + EPS {
                return Err(SKEW.into());
            }
            points.push(q - drift * n);
        }
        Profile::new(points)
    }

    pub(super) fn end(&self, start: bool) -> u32 {
        if start {
            self.rail[0]
        } else {
            *self.rail.last().unwrap()
        }
    }

    fn parameter(&self, i: usize, t: f64) -> f64 {
        self.anchors[i] + t * (self.anchors[i + 1] - self.anchors[i])
    }

    pub(super) fn boundary_point(&self, s: &Surface<'_>, i: usize, t: f64) -> Point {
        let length = *self.distance.last().unwrap();
        let mut u = self.parameter(i, t);
        if u > length {
            u -= length
        }
        let j = self
            .distance
            .partition_point(|x| *x < u)
            .clamp(1, self.rail.len() - 1);
        s.pt(self.rail[j - 1]).lerp(
            s.pt(self.rail[j]),
            (u - self.distance[j - 1]) / (self.distance[j] - self.distance[j - 1]),
        )
    }
    // Merge the two ordered edge streams by their arc-length midpoints.
    // Every retained edge occurs once, even across the cyclic seam.
    pub(super) fn bridge(
        &self,
        out: &mut Skin,
        s: &Surface<'_>,
        path: &Spine,
        k: usize,
        stations: &Stations,
        ribs: &[Rib],
    ) {
        let m = self.rail.len() - 1;
        let length = self.distance[m];
        let start = (0..m)
            .take_while(|&i| (self.distance[i] + self.distance[i + 1]) * 0.5 < self.anchors[0])
            .count();
        let mut edge = start;
        let outer = |j: usize| *ribs[j % ribs.len()].sides[k].last().unwrap();
        let mut join =
            |x, y, z, tag: &FaceLabel| out.face(if k == 0 { [x, y, z] } else { [y, x, z] }, tag);
        for (i, &[a, b]) in path.segments.iter().enumerate() {
            let tag = &s.mesh.labels().unwrap()[s.faces[&if k == 0 { [a, b] } else { [b, a] }]];
            let range = stations.range(i);
            let end = range.end;
            for j in range {
                let t = stations.fractions[j];
                let next = if j + 1 == end {
                    1.
                } else {
                    stations.fractions[j + 1]
                };
                let midpoint = self.parameter(i, 0.5 * (t + next));
                while edge < start + m {
                    let e = edge % m;
                    if (self.distance[e] + self.distance[e + 1]) * 0.5 + length * (edge / m) as f64
                        >= midpoint
                    {
                        break;
                    }
                    join(outer(j), self.rail[e + 1], self.rail[e], tag);
                    edge += 1;
                }
                let v = if path.closed { edge % m } else { edge };
                join(outer(j), outer(j + 1), self.rail[v], tag);
            }
        }
        let [a, b] = *path.segments.last().unwrap();
        let tag = &s.mesh.labels().unwrap()[s.faces[&if k == 0 { [a, b] } else { [b, a] }]];
        let id = if path.closed { 0 } else { ribs.len() - 1 };
        for j in edge..start + m {
            let e = j % m;
            join(outer(id), self.rail[e + 1], self.rail[e], tag);
        }
    }
}
