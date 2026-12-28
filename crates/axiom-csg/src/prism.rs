//! Regularized difference of two validated, axis-aligned polygonal prisms.
//! A non-applicable or uncertified construction goes back to general CSG.
use axiom_geometry::{FaceLabel, Mesh, Point};
pub(super) mod cross;
pub(super) mod local;
pub(super) mod stack;
use robust::{Coord, orient2d};
use spade::{ConstrainedDelaunayTriangulation, Point2, Triangulation};

type UV = Point2<f64>;
const NONE: usize = usize::MAX;
const MAX_CORNERS: usize = 2048;
const MAX_PAIRS: usize = 2_000_000;

fn side(a: UV, b: UV, c: UV) -> f64 {
    let coord = |p: UV| Coord { x: p.x, y: p.y };
    orient2d(coord(a), coord(b), coord(c))
}
fn project(p: Point, k: usize) -> UV {
    UV::new(p[(k + 1) % 3], p[(k + 2) % 3])
}

#[derive(Clone, Copy)]
struct Corner {
    uv: UV,
    // Original vertex IDs at the two ends of the same upright edge.
    ends: [usize; 2],
    caps: [usize; 2],
    walls: [usize; 2],
}
type Ring = Vec<Corner>;
fn edges(r: &Ring) -> impl Iterator<Item = (&Corner, &Corner)> {
    r.iter().zip(r.iter().cycle().skip(1))
}
fn compatible(a: &FaceLabel, b: &FaceLabel) -> bool {
    a.source == b.source && a.material == b.material
}

// Follow lower rim half-edges, verifying an identical upper rim in reverse.
// Only two parallel cap planes and unsplit rectangular side panels qualify.
fn rings(m: &Mesh, k: usize, planes: [f64; 2], tool: bool) -> Option<Vec<Ring>> {
    let pos = m.positions();
    let tags = m.labels()?;
    let mut next = vec![NONE; pos.len()];
    let mut mate = vec![NONE; pos.len()];
    let mut wall = vec![NONE; pos.len()];
    let mut cap = vec![NONE; pos.len()];
    let mut first = [NONE; 2];
    let layer = |i: usize| usize::from(pos[i][k] == planes[1]);
    if pos.iter().any(|p| !planes.contains(&p[k])) {
        return None;
    }
    let mut count = 0usize;
    for (f, tri) in m.triangles().iter().enumerate() {
        let t = tri.map(|v| v as usize);
        let l = t.map(layer);
        if l[0] == l[1] && l[1] == l[2] {
            if !tool {
                let id = &mut first[l[0]];
                if *id == NONE {
                    *id = f;
                }
                if !compatible(&tags[*id], &tags[f]) {
                    return None;
                }
            }
            for v in t {
                if cap[v] == NONE {
                    cap[v] = f;
                }
            }
            continue;
        }
        let i = (0..3).find(|&i| l[i] == l[(i + 1) % 3])?;
        let (mut a, mut b, c) = (t[i], t[(i + 1) % 3], t[(i + 2) % 3]);
        if l[i] == 1 {
            std::mem::swap(&mut a, &mut b);
        }
        if next[a] != NONE {
            return None;
        }
        next[a] = b;
        wall[a] = f;
        count += 1;
        let d = [a, b]
            .into_iter()
            .find(|&v| project(pos[v], k) == project(pos[c], k))?;
        if (mate[d] != NONE && mate[d] != c) || (mate[c] != NONE && mate[c] != d) {
            return None;
        }
        mate[d] = c;
        mate[c] = d;
    }
    let mut loops = vec![];
    let mut outer = None;
    for start in 0..pos.len() {
        if layer(start) != 0 || next[start] == NONE {
            continue;
        }
        let mut v = start;
        let mut ring = vec![];
        loop {
            let top = mate[v];
            let to = next[v];
            if top == NONE
                || to == NONE
                || next[top] == NONE
                || next[top] != mate[to]
                || cap[v] == NONE
                || cap[top] == NONE
            {
                return None;
            }
            if tool && !compatible(&tags[wall[v]], &tags[wall[top]]) {
                return None;
            }
            let uv = project(pos[v], k);
            ring.push(Corner {
                uv,
                ends: [v, top],
                caps: [cap[v], cap[top]],
                walls: [wall[v], wall[top]],
            });
            next[v] = NONE;
            count = count.checked_sub(2)?;
            v = to;
            if v == start {
                break;
            }
        }
        let n = ring.len();
        if n < 3 {
            return None;
        }
        let turns = |i: usize| side(ring[i].uv, ring[(i + 1) % n].uv, ring[(i + 2) % n].uv);
        let positive = turns(0) > 0.;
        if !(0..n).all(|i| {
            if positive {
                turns(i) > 0.
            } else {
                turns(i) < 0.
            }
        }) {
            return None;
        }
        if positive {
            if outer.is_some() {
                return None;
            }
            outer = Some(loops.len());
        }
        loops.push(ring);
    }
    if count != 0 {
        return None;
    }
    loops.swap(0, outer?);
    Some(loops)
}

// Separating axes of the convex rings. Strict tests exclude any contact.
fn separated(a: &Ring, b: &Ring, positive: bool) -> bool {
    edges(a).any(|(x, y)| {
        b.iter().all(|v| {
            let d = side(x.uv, y.uv, v.uv);
            if positive { d < 0. } else { d > 0. }
        })
    })
}

// Project each cap triangle once for all queries. Preserve the first
// matching source triangle on both layers, including boundary ties.
fn locate(
    m: &Mesh,
    k: usize,
    planes: [f64; 2],
    points: impl Iterator<Item = UV>,
) -> Option<Vec<[usize; 2]>> {
    let mut pending: Vec<_> = points.enumerate().collect();
    let mut result = vec![[NONE; 2]; pending.len()];
    for (f, tri) in m.triangles().iter().enumerate() {
        let xyz = tri.map(|v| m.positions()[v as usize]);
        let layer = usize::from(xyz[0][k] == planes[1]);
        if xyz.iter().any(|p| p[k] != planes[layer]) {
            continue;
        }
        let [a, b, c] = xyz.map(|p| project(p, k));
        let lo = UV::new(a.x.min(b.x).min(c.x), a.y.min(b.y).min(c.y));
        let hi = UV::new(a.x.max(b.x).max(c.x), a.y.max(b.y).max(c.y));
        let mut j = 0;
        while j < pending.len() {
            let (id, p) = pending[j];
            if result[id][layer] == NONE && p.x >= lo.x && p.x <= hi.x && p.y >= lo.y && p.y <= hi.y
            {
                let d = [side(a, b, p), side(b, c, p), side(c, a, p)];
                if d.iter().all(|&x| x >= 0.) || d.iter().all(|&x| x <= 0.) {
                    result[id][layer] = f;
                    if result[id][1 - layer] != NONE {
                        pending.swap_remove(j);
                        continue;
                    }
                }
            }
            j += 1;
        }
        if pending.is_empty() {
            return Some(result);
        }
    }
    None
}

// Interleave nested rims, starting at corresponding extrema. Every
// internal edge cancels. Strictly positive turns make the annulus a
// single cover, otherwise use the general triangulator.
fn strip(n: usize, m: usize, point: impl Fn(usize) -> UV) -> Option<Vec<[usize; 3]>> {
    let anchor = |range: std::ops::Range<usize>| {
        range.max_by(|&a, &b| {
            let (p, q) = (point(a), point(b));
            p.y.total_cmp(&q.y).then(p.x.total_cmp(&q.x))
        })
    };
    let (u, v) = (anchor(0..n)?, anchor(n..n + m)? - n);
    let (mut i, mut j) = (0, 0);
    let mut faces = Vec::with_capacity(n + m);
    while i < n || j < m {
        let (a, b) = ((u + i) % n, n + (v + j) % m);
        let t = if (i + 1) * m <= (j + 1) * n {
            i += 1;
            [a, (u + i) % n, b]
        } else {
            j += 1;
            [a, n + (v + j) % m, b]
        };
        let [x, y, z] = t.map(&point);
        if side(x, y, z) <= 0. {
            return None;
        }
        faces.push(t);
    }
    Some(faces)
}

pub(super) fn difference(a: &Mesh, b: &Mesh, k: usize) -> Option<Mesh> {
    if a.positions().len() + b.positions().len() > 2 * MAX_CORNERS
        || a.triangles().len().saturating_mul(b.positions().len()) > MAX_PAIRS
        || a.inspect().components != 1
        || b.inspect().genus != Some(0)
        || b.inspect().components != 1
    {
        return None;
    }
    let planes = |m: &Mesh| m.bounds().map(|bounds| [bounds.min[k], bounds.max[k]]);
    let levels = planes(a)?;
    let mut stock = rings(a, k, levels, false)?;
    let mut cutter = rings(b, k, planes(b)?, true)?;
    if cutter.len() != 1 {
        return None;
    }
    let mut cut = cutter.pop()?;
    if !edges(&stock[0]).all(|(x, y)| cut.iter().all(|v| side(x.uv, y.uv, v.uv) > 0.))
        || stock[1..]
            .iter()
            .any(|hole| !separated(hole, &cut, false) && !separated(&cut, hole, true))
    {
        return None;
    }
    let locations = locate(a, k, levels, cut.iter().map(|v| v.uv))?;
    for (v, ids) in cut.iter_mut().zip(locations) {
        v.caps = ids;
    }
    stock.push(cut);

    let n: usize = stock.iter().map(Vec::len).sum();
    let holes = stock.len() - 1;
    let mut points = Vec::with_capacity(n);
    let mut caps = Vec::with_capacity(n);
    let mut constraints = Vec::with_capacity(n);
    let mut owners = Vec::with_capacity(n);
    let mut positions = Vec::with_capacity(n * 2);
    let mut faces = Vec::with_capacity(4 * (n + stock.len() - 2));
    let mut labels = Vec::with_capacity(faces.capacity());
    let mut scratch = Vec::new();
    for (r, ring) in stock.iter().enumerate() {
        let tool = r + 1 == stock.len();
        let src = if tool { b } else { a };
        let tags = src.labels()?;
        let start = points.len();
        for (i, (u, v)) in edges(ring).enumerate() {
            let j = start + i;
            let to = start + (i + 1) % ring.len();
            constraints.push([j, to]);
            points.push(u.uv);
            caps.push(u.caps);
            owners.push(r);
            positions.extend(levels.map(|level| {
                let mut p = src.positions()[u.ends[0]];
                p[k] = level;
                p
            }));
            for (layer, &f) in u.walls.iter().enumerate() {
                let mut t = [0; 3];
                for (out, &id) in t.iter_mut().zip(&src.triangles()[f]) {
                    let id = id as usize;
                    *out = if let Some(h) = u.ends.iter().position(|&v| v == id) {
                        2 * j + h
                    } else {
                        2 * to + v.ends.iter().position(|&v| v == id)?
                    } as u32;
                }
                let tag = if tool {
                    t.swap(1, 2);
                    super::attributed(&tags[f], [&tags[u.walls[1 - layer]]], &mut scratch)
                } else {
                    tags[f].clone()
                };
                faces.push(t);
                labels.push(tag);
            }
        }
    }
    let outer = stock[0].len();
    drop(stock);
    let tags = a.labels()?;
    let mut emit = |ids: [usize; 3]| {
        for h in 0..2 {
            let mut t = ids.map(|i| (2 * i + h) as u32);
            if h == 0 {
                t.swap(1, 2);
            }
            faces.push(t);
            let [p, q, r] = ids.map(|i| &tags[caps[i][h]]);
            labels.push(super::attributed(p, [q, r], &mut scratch));
        }
    };
    if holes == 1
        && let Some(tris) = strip(outer, n - outer, |i| points[i])
    {
        for t in tris {
            emit(t);
        }
    } else {
        let mut conflict = false;
        let cdt =
            ConstrainedDelaunayTriangulation::<UV>::try_bulk_load_cdt(points, constraints, |_| {
                conflict = true
            })
            .ok()?;
        if conflict || cdt.num_vertices() != n || cdt.num_constraints() != n {
            return None;
        }
        for face in cdt.inner_faces() {
            let ids = face.vertices().map(|v| v.index());
            let [x, y, z] = ids.map(|i| owners[i]);
            // A constrained face is inside a convex hole iff all its vertices are on that rim.
            if x == 0 || x != y || x != z {
                emit(ids);
            }
        }
    }
    drop((caps, owners));
    let out = Mesh::new(positions, faces).ok()?.with_labels(labels).ok()?;
    out.check_intersections_from(a).ok()?;
    let report = out.inspect();
    if !report.passes_basic_checks || report.components != 1 || report.genus != Some(holes as i64) {
        return None;
    }
    Some(out)
}
