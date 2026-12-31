//! Rebuild only the incident planar patches. A branch ends at the first
//! break in its directed wall-to-wall seam, never on the far side of a void.
use super::*;

const STOP: &str = "branch needs a flat shelf or opening roof wide enough for its foot";
const LIMIT: &str = "interrupted rim exceeded the boundary walk budget";
type Edge = [u32; 2];

struct Patch {
    normal: Point,
    origin: Point,
    boundary: BTreeSet<Edge>,
    label: FaceLabel,
}
struct Patches<'a> {
    mesh: &'a Mesh,
    faces: BTreeMap<Edge, usize>,
    owner: Vec<Option<usize>>,
    planes: Vec<Patch>,
    remaining: usize,
}
impl<'a> Patches<'a> {
    fn new(mesh: &'a Mesh) -> Self {
        let mut faces = BTreeMap::new();
        for (i, &t) in mesh.triangles().iter().enumerate() {
            for e in edges(t) {
                faces.insert(e, i);
            }
        }
        Self {
            mesh,
            faces,
            owner: vec![None; mesh.triangles().len()],
            planes: Vec::new(),
            remaining: 8_000_000,
        }
    }
    fn normal(&self, i: usize) -> Point {
        let [a, b, c] = self.mesh.triangles()[i].map(|j| self.mesh.positions()[j as usize]);
        (b - a).cross(c - a).normalize()
    }
    fn patch(&mut self, first: usize) -> Result<usize> {
        if let Some(k) = self.owner[first] {
            return Ok(k);
        }
        let k = self.planes.len();
        let origin = self.mesh.positions()[self.mesh.triangles()[first][0] as usize];
        let normal = self.normal(first);
        let tags = self.mesh.labels().unwrap();
        let label = tags[first].clone();
        let mut boundary = BTreeSet::new();
        let mut todo = vec![first];
        while let Some(id) = todo.pop() {
            if self.owner[id] == Some(k) {
                continue;
            }
            if self.owner[id].is_some() || tags[id].material != label.material {
                return Err("ambiguous rim patch or mixed materials".into());
            }
            self.owner[id] = Some(k);
            for [a, b] in edges(self.mesh.triangles()[id]) {
                let other = *self.faces.get(&[b, a]).ok_or(WALL)?;
                if self.owner[other] == Some(k) {
                    continue;
                }
                if self.normal(other).distance(normal) < 1e-6
                    && self.mesh.triangles()[other].iter().all(|&j| {
                        (self.mesh.positions()[j as usize] - origin)
                            .dot(normal)
                            .abs()
                            < EPS
                    })
                {
                    todo.push(other);
                } else {
                    boundary.insert([a, b]);
                }
            }
        }
        if boundary.len() > MAX_PATCH {
            return Err(LIMIT.into());
        }
        self.planes.push(Patch {
            normal,
            origin,
            boundary,
            label,
        });
        Ok(k)
    }
    fn erase(&mut self, id: usize, [a, b]: Edge) -> Result<usize> {
        if !self.planes[id].boundary.remove(&[a, b]) {
            return Err(STOP.into());
        }
        let mate = if let Some(&face) = self.faces.get(&[b, a]) {
            self.patch(face)?
        } else {
            self.planes
                .iter()
                .position(|p| p.boundary.contains(&[b, a]))
                .ok_or(STOP)?
        };
        if !self.planes[mate].boundary.remove(&[b, a]) {
            return Err(STOP.into());
        }
        Ok(mate)
    }
    fn next(&mut self, id: usize, at: u32, forward: bool) -> Result<Option<u32>> {
        let boundary = &self.planes[id].boundary;
        self.remaining = self.remaining.checked_sub(boundary.len()).ok_or(LIMIT)?;
        let k = usize::from(!forward);
        let mut ids = boundary.iter().filter(|e| e[k] == at).map(|e| e[1 - k]);
        let result = ids.next();
        if ids.next().is_some() {
            return Err(WALL.into());
        }
        Ok(result)
    }
    // Collapse collinear subdivisions along the foot support, then trim
    // both incident patches to precisely the same new endpoint.
    fn trim(
        &mut self,
        pts: &[Point],
        wall: usize,
        mut at: u32,
        target: u32,
        forward: bool,
    ) -> Result<usize> {
        let dir = (pts[target as usize] - pts[at as usize])
            .try_normalize()
            .ok_or(STOP)?;
        let mut terminal = None;
        loop {
            let next = self.next(wall, at, forward)?.ok_or(STOP)?;
            let q = pts[next as usize];
            if (q - pts[at as usize]).normalize().distance(dir) > 1e-5 {
                return Err(STOP.into());
            }
            let plane = self.erase(wall, if forward { [at, next] } else { [next, at] })?;
            if terminal.replace(plane).is_some_and(|id| id != plane) {
                return Err(STOP.into());
            }
            let advance = dir.dot(q - pts[target as usize]);
            if advance > EPS {
                let [a, b] = if forward {
                    [target, next]
                } else {
                    [next, target]
                };
                self.planes[wall].boundary.insert([a, b]);
                self.planes[plane].boundary.insert([b, a]);
                return Ok(plane);
            }
            at = next;
        }
    }
}
impl Frame<'_> {
    pub(super) fn interrupted(&self, mesh: &Mesh) -> Result<Mesh> {
        let mut patches = Patches::new(mesh);
        let n = self.points.len();
        let pts = mesh.positions();
        let ids = self
            .points
            .iter()
            .map(|p| {
                pts.iter()
                    .position(|v| p.distance(*v) < EPS)
                    .map(|i| i as u32)
                    .ok_or(WALL)
            })
            .collect::<std::result::Result<Vec<_>, _>>()?;
        let first = mesh
            .triangles()
            .iter()
            .enumerate()
            .position(|(i, t)| {
                t.contains(&ids[0]) && patches.normal(i).distance(self.normal) < 1e-6
            })
            .ok_or(WALL)?;
        let cap = patches.patch(first)?;
        let mut walls = Vec::new();
        for (i, &start) in ids.iter().enumerate() {
            let mut j = start;
            let mut side = None;
            while j != ids[(i + 1) % n] {
                let end = patches.next(cap, j, true)?.ok_or(WALL)?;
                if (pts[end as usize] - pts[j as usize])
                    .normalize()
                    .distance(self.dirs[i])
                    > 1e-5
                {
                    return Err(WALL.into());
                }
                let k = patches.erase(cap, [j, end])?;
                if side.replace(k).is_some_and(|a| a != k)
                    || patches.planes[k]
                        .normal
                        .distance(self.dirs[i].cross(self.normal))
                        > 1e-6
                {
                    return Err(WALL.into());
                }
                j = end;
            }
            let k = side.ok_or(WALL)?;
            if walls.contains(&k) {
                return Err(WALL.into());
            }
            walls.push(k);
        }
        let mut out = Skin {
            points: pts.to_vec(),
            ..Skin::default()
        };
        let mut corners = Vec::new();
        let mut stops = Vec::new();
        for (i, &start) in ids.iter().enumerate() {
            let incoming = walls[(i + n - 1) % n];
            let wall = walls[i];
            let mut end = start;
            while let Some(q) = patches.next(wall, end, true)? {
                if !patches.planes[incoming].boundary.contains(&[q, end]) {
                    break;
                }
                if (pts[end as usize] - pts[q as usize])
                    .normalize()
                    .distance(self.normal)
                    > 1e-5
                {
                    return Err(WALL.into());
                }
                patches.erase(wall, [end, q])?;
                end = q;
            }
            if end == start {
                return Err(WALL.into());
            }
            stops.push(end);
            let depth = pts[end as usize].distance(pts[start as usize]);
            let mut c = self.corner(i, depth, &mut out, &patches.planes[wall].label)?;
            if c.rows[0].len() == 1 {
                c.rows[0][0] = end;
            }
            corners.push(c);
        }
        for (i, c) in corners.iter().enumerate() {
            let foot = &c.rows[0];
            if foot.len() == 1 {
                continue;
            }
            let p = patches.trim(
                &out.points,
                walls[(i + n - 1) % n],
                stops[i],
                foot[0],
                false,
            )?;
            let q = patches.trim(&out.points, walls[i], stops[i], *foot.last().unwrap(), true)?;
            if p != q || patches.planes[p].normal.dot(self.normal).abs() < 1. - 1e-8 {
                return Err(STOP.into());
            }
            patches.planes[p]
                .boundary
                .extend(chain(foot).map(|[a, b]| [b, a]));
        }
        for (i, &w) in walls.iter().enumerate() {
            let plane = &mut patches.planes[w];
            let boundary = std::mem::take(&mut plane.boundary).into_iter().collect();
            let top = self.side(i, &corners, &mut out, &plane.label, Some(boundary))?;
            let boundary = &mut patches.planes[cap].boundary;
            boundary.extend(chain(corners[i].rows.last().unwrap()));
            boundary.extend(chain(&top));
            if out.points.len() - pts.len() > 250_000 {
                return Err(LIMIT.into());
            }
        }
        for (i, p) in patches.planes.iter().enumerate() {
            if walls.contains(&i) {
                continue;
            }
            let u = p.normal.any_orthonormal_vector();
            out.patch(
                &p.boundary.iter().copied().collect::<Vec<_>>(),
                p.origin,
                u,
                p.normal.cross(u),
                &p.label,
            )?;
        }
        for (i, &tri) in mesh.triangles().iter().enumerate() {
            if patches.owner[i].is_none() {
                out.face(tri, &mesh.labels().unwrap()[i]);
            }
        }
        out.compact()
    }
}
impl Skin {
    pub(super) fn compact(mut self) -> Result<Mesh> {
        let mut remap = vec![None; self.points.len()];
        let mut positions = Vec::new();
        for tri in &mut self.triangles {
            for id in tri {
                *id = *remap[*id as usize].get_or_insert_with(|| {
                    positions.push(self.points[*id as usize]);
                    (positions.len() - 1) as u32
                });
            }
        }
        Mesh::new(positions, self.triangles)?.with_labels(self.labels)
    }
}
