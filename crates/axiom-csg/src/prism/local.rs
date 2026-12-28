//! Through a local wall of a larger solid. Require exactly two matching
//! rectangular panels and no other surface in the closed cutter bounds.
use super::*;
use axiom_geometry::Bounds;

// Join each supporting extremum to its rectangle edge, then fill the
// intervening arc with a fan at the next corner. A strict orientation
// check on every triangle makes the strip a single cover of the annulus.
fn fans(points: &[UV]) -> Option<Vec<[usize; 3]>> {
    let ring = &points[4..];
    let n = ring.len();
    let mut ends = [0; 4];
    for (i, p) in ring.iter().enumerate() {
        if p.y < ring[ends[0]].y {
            ends[0] = i;
        }
        if p.x > ring[ends[1]].x {
            ends[1] = i;
        }
        if p.y > ring[ends[2]].y {
            ends[2] = i;
        }
        if p.x < ring[ends[3]].x {
            ends[3] = i;
        }
    }
    let mut faces = Vec::with_capacity(n + 4);
    for i in 0..4 {
        let j = (i + 1) % 4;
        let mut a = ends[i];
        faces.push([i, j, 4 + a]);
        while a != ends[j] {
            let b = (a + 1) % n;
            faces.push([j, 4 + b, 4 + a]);
            if faces.len() > n + 4 {
                return None;
            }
            a = b;
        }
    }
    (faces.len() == n + 4
        && faces
            .iter()
            .all(|&[a, b, c]| side(points[a], points[b], points[c]) > 0.))
    .then_some(faces)
}

pub(crate) fn bore(a: &Mesh, b: &Mesh, q: Bounds) -> Option<Mesh> {
    if a.inspect().components != 1
        || b.inspect().components != 1
        || b.inspect().genus != Some(0)
        || b.positions().len() > 2 * MAX_CORNERS
    {
        return None;
    }
    let mut hits = Vec::new();
    for f in 0..a.triangles().len() {
        let rect = Bounds::of(&a.triangle_points(f))?;
        if rect.overlaps(q) {
            if hits.len() == 4 {
                return None;
            }
            hits.push((f, rect));
        }
    }
    if hits.len() != 4 {
        return None;
    }
    let first = hits[0].1;
    let k = (0..3).find(|&k| first.min[k] == first.max[k])?;
    let (i, j) = ((k + 1) % 3, (k + 2) % 3);
    if ![i, j]
        .into_iter()
        .all(|u| first.min[u] < q.min[u] && q.max[u] < first.max[u])
    {
        return None;
    }
    hits.sort_by(|a, b| a.1.min[k].total_cmp(&b.1.min[k]));
    let levels = [hits[0].1.min[k], hits[2].1.min[k]];
    if !(q.min[k] < levels[0] && levels[0] < levels[1] && levels[1] < q.max[k]) {
        return None;
    }
    let tags = a.labels()?;
    let mut ids = [[u32::MAX; 2]; 4];
    let mut caps = Vec::new();
    let mut scratch = Vec::new();
    for (h, pair) in hits.as_chunks::<2>().0.iter().enumerate() {
        let (f, g) = (pair[0].0, pair[1].0);
        if !compatible(&tags[f], &tags[g]) {
            return None;
        }
        caps.push(crate::attributed(&tags[f], [&tags[g]], &mut scratch));
        for &(face, r) in pair {
            if r.min[k] != levels[h]
                || r.max[k] != levels[h]
                || ![i, j]
                    .into_iter()
                    .all(|u| r.min[u] == first.min[u] && r.max[u] == first.max[u])
            {
                return None;
            }
            let [x, y, z] = a.triangle_points(face).map(|p| project(p, k));
            if (side(x, y, z) > 0.) != (h == 1) {
                return None;
            }
            for &v in &a.triangles()[face] {
                let p = a.positions()[v as usize];
                let u = [(false, false), (true, false), (true, true), (false, true)]
                    .iter()
                    .position(|&(x, y)| {
                        p[i] == if x { r.max[i] } else { r.min[i] }
                            && p[j] == if y { r.max[j] } else { r.min[j] }
                    })?;
                if ids[u][h] != u32::MAX && ids[u][h] != v {
                    return None;
                }
                ids[u][h] = v;
            }
        }
    }
    if ids.iter().flatten().any(|&v| v == u32::MAX) {
        return None;
    }
    let mut rings = rings(b, k, [q.min[k], q.max[k]], true)?;
    if rings.len() != 1 {
        return None;
    }
    let cut = rings.pop()?;
    let mut positions = a.positions().to_vec();
    let mut faces = Vec::new();
    let mut labels = Vec::new();
    for (f, &t) in a.triangles().iter().enumerate() {
        if !hits.iter().any(|&(id, _)| id == f) {
            faces.push(t);
            labels.push(tags[f].clone());
        }
    }
    let mut points: Vec<_> = ids
        .iter()
        .map(|id| project(positions[id[0] as usize], k))
        .collect();
    let mut map = ids.to_vec();
    let stock = points.len();
    for v in &cut {
        points.push(v.uv);
        map.push(levels.map(|y| {
            let mut p = b.positions()[v.ends[0]];
            p[k] = y;
            positions.push(p);
            positions.len() as u32 - 1
        }));
    }
    let triangles = fans(&points).or_else(|| {
        let mut links = Vec::new();
        for (start, n) in [(0, stock), (stock, cut.len())] {
            links.extend((0..n).map(|u| [start + u, start + (u + 1) % n]));
        }
        let mut conflict = false;
        let cdt = ConstrainedDelaunayTriangulation::<UV>::try_bulk_load_cdt(points, links, |_| {
            conflict = true
        })
        .ok()?;
        if conflict || cdt.num_vertices() != map.len() || cdt.num_constraints() != map.len() {
            return None;
        }
        Some(
            cdt.inner_faces()
                .filter_map(|face| {
                    let t = face.vertices().map(|v| v.index());
                    t.iter().any(|&v| v < stock).then_some(t)
                })
                .collect(),
        )
    })?;
    for t in triangles {
        for h in 0..2 {
            let mut indices = t.map(|v| map[v][h]);
            if h == 0 {
                indices.swap(1, 2);
            }
            faces.push(indices);
            labels.push(caps[h].clone());
        }
    }
    let tags = b.labels()?;
    for (u, v) in cut.iter().enumerate() {
        let [a, b] = map[stock + u];
        let [c, d] = map[stock + (u + 1) % cut.len()];
        let [f, g] = v.walls;
        faces.extend([[a, d, c], [a, b, d]]);
        labels.push(crate::attributed(&tags[f], [&tags[g]], &mut scratch));
        labels.push(crate::attributed(&tags[g], [&tags[f]], &mut scratch));
    }
    let mesh = Mesh::new(positions, faces).ok()?.with_labels(labels).ok()?;
    mesh.check_intersections_from(a).ok()?;
    let r = mesh.inspect();
    if !r.passes_basic_checks || r.components != 1 || r.genus != Some(a.inspect().genus? + 1) {
        return None;
    }
    Some(mesh)
}
