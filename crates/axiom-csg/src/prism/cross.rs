//! Intersect fully spanning perpendicular convex prisms. Between shared
//! break planes each section is a rectangle with linearly varying sides.
use super::*;
use axiom_geometry::Bounds;

struct Profile {
    levels: Vec<f64>,
    ranges: Vec<[f64; 2]>,
    panels: Vec<[FaceLabel; 2]>,
}

fn profile(m: &Mesh, axis: usize, height: usize, span: [f64; 2]) -> Option<Profile> {
    if m.inspect().genus != Some(0) || m.inspect().components != 1 {
        return None;
    }
    let mut loops = rings(m, axis, span, true)?;
    if loops.len() != 1 {
        return None;
    }
    let rim = loops.pop()?;
    let n = rim.len();
    let point = |i: usize| m.positions()[rim[i].ends[0]];
    let h = |i: usize| point(i)[height];
    let x = |i: usize| point(i)[3 - axis - height];
    let mut ids: Vec<_> = (0..n).collect();
    ids.sort_unstable_by(|&a, &b| h(a).total_cmp(&h(b)).then(x(a).total_cmp(&x(b))));
    let mut levels = vec![];
    let mut ranges = vec![];
    let mut panels = vec![];
    let mut previous: Option<[usize; 2]> = None;
    let mut scratch = Vec::new();
    let tags = m.labels()?;
    for group in ids.chunk_by(|&a, &b| h(a) == h(b)) {
        let &[first, ..] = group else { return None };
        let last = *group.last()?;
        if h(first) == h(ids[0]) || h(first) == h(ids[n - 1]) {
            if group.len() != 1 {
                return None;
            }
        } else if group.len() != 2 || x(first) >= x(last) {
            return None;
        }
        let current = [first, last];
        if let Some(old) = previous {
            let mut panel = |i: usize| {
                let (u, v) = (old[i], current[i]);
                let k = if (u + 1) % n == v {
                    u
                } else if (v + 1) % n == u {
                    v
                } else {
                    return None;
                };
                let [a, b] = rim[k].walls;
                Some(crate::attributed(&tags[a], [&tags[b]], &mut scratch))
            };
            panels.push([panel(0)?, panel(1)?]);
        }
        levels.push(h(first));
        ranges.push([x(first), x(last)]);
        previous = Some(current);
    }
    if levels.len() < 3 {
        return None;
    }
    Some(Profile {
        levels,
        ranges,
        panels,
    })
}

pub(crate) fn intersection(a: &Mesh, b: &Mesh, p: Bounds, q: Bounds) -> Option<Mesh> {
    if a.positions().len() + b.positions().len() > MAX_CORNERS * 2 {
        return None;
    }
    let k = (0..3).find(|&k| p.min[k] == q.min[k] && p.max[k] == q.max[k])?;
    let (i, j) = ((k + 1) % 3, (k + 2) % 3);
    let (a, b, p, q) = if p.min[i] < q.min[i] {
        (a, b, p, q)
    } else {
        (b, a, q, p)
    };
    if !(p.min[i] < q.min[i] && p.max[i] > q.max[i] && q.min[j] < p.min[j] && q.max[j] > p.max[j]) {
        return None;
    }
    let x = profile(b, j, k, [q.min[j], q.max[j]])?;
    let y = profile(a, i, k, [p.min[i], p.max[i]])?;
    if x.levels != y.levels {
        return None;
    }
    let mut positions = Vec::new();
    let mut faces = Vec::new();
    let mut labels = Vec::new();
    let mut prev = [0; 4];
    for (l, &h) in x.levels.iter().enumerate() {
        let first = positions.len() as u32;
        let cur = [(0, 0), (1, 0), (1, 1), (0, 1)].map(|(u, v)| {
            if (l == 0 || l + 1 == x.levels.len()) && (u != 0 || v != 0) {
                return first;
            }
            let mut p = Point::ZERO;
            p[i] = x.ranges[l][u];
            p[j] = y.ranges[l][v];
            p[k] = h;
            positions.push(p);
            positions.len() as u32 - 1
        });
        if l != 0 {
            let [left, right] = &x.panels[l - 1];
            let [front, back] = &y.panels[l - 1];
            for (u, label) in [front, right, back, left].into_iter().enumerate() {
                let v = (u + 1) % 4;
                if prev[u] != prev[v] {
                    faces.push([prev[u], prev[v], cur[v]]);
                    labels.push(label.clone());
                }
                if cur[u] != cur[v] {
                    faces.push([prev[u], cur[v], cur[u]]);
                    labels.push(label.clone());
                }
            }
        }
        prev = cur;
    }
    let out = Mesh::new(positions, faces).ok()?.with_labels(labels).ok()?;
    let r = out.inspect();
    if !r.passes_basic_checks || r.components != 1 || r.genus != Some(0) {
        return None;
    }
    out.check_intersections().ok()?;
    Some(out)
}
