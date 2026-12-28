//! Recognize independent straight bores in elementary rectilinear cells.
//! The proof is rerun on rounded positions. Nothing relies on CSG labels,
//! face order or an earlier unrounded result.
use super::*;
use predicate::turn;

const NONE: usize = usize::MAX;
#[derive(Clone, Copy)]
struct Vertex {
    axis: usize,
    mate: usize,
    next: usize,
    flip: bool,
    bore: usize,
}

fn flat([p, q, r]: [Point; 3]) -> Option<usize> {
    (0..3).find(|&k| p[k] == q[k] && p[k] == r[k])
}
fn uv(p: Point, k: usize) -> Point2 {
    Point2::new(p[(k + 1) % 3], p[(k + 2) % 3])
}

// Every non-grid triangle must be one half of a straight panel. A panel
// with an axis-aligned footprint edge deliberately falls back.
fn record(p: &[Point], v: &mut [Vertex], t: [usize; 3]) -> Option<()> {
    let (i, k) = (0..3).find_map(|i| {
        let a = p[t[i]];
        let b = p[t[(i + 1) % 3]];
        (0..3).find(|&k| uv(a, k) == uv(b, k)).map(|k| (i, k))
    })?;
    for u in t {
        if ![NONE, k].contains(&v[u].axis) {
            return None;
        }
        v[u].axis = k;
    }
    let (u, w) = (t[i], t[(i + 1) % 3]);
    if ![NONE, w].contains(&v[u].mate) || ![NONE, u].contains(&v[w].mate) {
        return None;
    }
    v[u].mate = w;
    v[w].mate = u;
    let j = (0..3).find(|&i| p[t[i]][k] == p[t[(i + 1) % 3]][k])?;
    let (mut a, mut b, c) = (t[j], t[(j + 1) % 3], t[(j + 2) % 3]);
    if p[a][k] > p[c][k] {
        std::mem::swap(&mut a, &mut b);
    }
    if v[a].next != NONE {
        return None;
    }
    v[a].next = b;
    v[a].flip = a == u || a == w;
    Some(())
}

struct Bore {
    axis: usize,
    ends: [f64; 2],
    lo: Point2,
    hi: Point2,
    perimeter: [u8; 2],
}

impl Bore {
    // Positive coverage on top, negative on the bottom. The outer
    // boundary must use all four elementary edges, each exactly once.
    fn cap(&mut self, xyz: [Point; 3], is_rim: [bool; 3]) -> Option<()> {
        let k = self.axis;
        let h = self.ends.iter().position(|&y| y == xyz[0][k])?;
        let q = xyz.map(|p| uv(p, k));
        let sign = turn(q[0], q[1], q[2]);
        if sign == 0. || (sign > 0.) != (h == 1) {
            return None;
        }
        let mut corners = [NONE; 3];
        let (a, b) = (self.lo, self.hi);
        let rect = [a, Point2::new(b.x, a.y), b, Point2::new(a.x, b.y)];
        for i in 0..3 {
            if !is_rim[i] {
                corners[i] = rect.iter().position(|&x| x == q[i])?;
            }
        }
        for i in 0..3 {
            let (mut u, mut w) = (corners[i], corners[(i + 1) % 3]);
            if u == NONE || w == NONE {
                continue;
            }
            if h == 0 {
                std::mem::swap(&mut u, &mut w);
            }
            if (u + 1) % 4 != w || self.perimeter[h] & (1 << u) != 0 {
                return None;
            }
            self.perimeter[h] |= 1 << u;
        }
        Some(())
    }
}

pub(super) fn certify(mesh: &Mesh) -> Option<IntersectionScan> {
    let r = &mesh.component_report().0;
    if !r.passes_basic_checks || r.components != 1 || r.genus? <= 0 || r.vertices > 4096 {
        return None;
    }
    let p = mesh.positions();
    if p.iter()
        .any(|q| q.to_array().iter().any(|x| *x != 0. && x.abs() < 1e-60))
    {
        return None;
    }
    let mut v = vec![
        Vertex {
            axis: NONE,
            mate: NONE,
            next: NONE,
            flip: false,
            bore: NONE
        };
        p.len()
    ];
    let mut planar = Vec::new();
    for &t in mesh.triangles() {
        let t = t.map(|x| x as usize);
        if let Some(k) = flat(t.map(|u| p[u])) {
            planar.push((t, k));
        } else {
            record(p, &mut v, t)?;
        }
    }
    let mut axes = [vec![], vec![], vec![]];
    for (u, info) in v.iter().enumerate() {
        if info.axis != NONE {
            if info.mate == NONE || info.next == NONE {
                return None;
            }
            continue;
        }
        for k in 0..3 {
            if !axes[k].contains(&p[u][k]) {
                if axes[k].len() == 64 {
                    return None;
                }
                axes[k].push(p[u][k]);
            }
        }
    }
    let dims = axes.each_ref().map(Vec::len);
    let n = dims.iter().product::<usize>();
    if n > 512 || dims.iter().any(|&d| d < 2) {
        return None;
    }
    for a in &mut axes {
        a.sort_unstable_by(f64::total_cmp);
    }
    let idx = |[i, j, k]: [usize; 3]| (k * dims[1] + j) * dims[0] + i;
    let mut used = vec![false; n];
    let mut grid = vec![[0; 3]; p.len()];
    for (u, info) in v.iter().enumerate() {
        if info.axis != NONE {
            continue;
        }
        let pos = [0, 1, 2].map(|k| axes[k].iter().position(|&x| x == p[u][k]).unwrap());
        if std::mem::replace(&mut used[idx(pos)], true) {
            return None;
        }
        grid[u] = pos;
    }
    used.fill(false);
    let mut faces = vec![[0u8; 3]; n];
    let mut bores = vec![];
    let mut rim = vec![];
    for start in 0..p.len() {
        let s = v[start];
        let k = s.axis;
        if k == NONE || s.bore != NONE || p[start][k] > p[s.mate][k] {
            continue;
        }
        let ends = [p[start][k], p[s.mate][k]];
        let mut cell = [0; 3];
        for j in 0..3 {
            cell[j] = axes[j].windows(2).position(|a| {
                if j == k {
                    a == ends
                } else {
                    a[0] < p[start][j] && p[start][j] < a[1]
                }
            })?;
        }
        if std::mem::replace(&mut used[idx(cell)], true) {
            return None;
        }
        let corners = [0, 1].map(|h| Point::from_array([0, 1, 2].map(|j| axes[j][cell[j] + h])));
        let [lo, hi] = corners.map(|q| uv(q, k));
        let mut top = cell;
        top[k] += 1;
        for c in [cell, top] {
            let face = &mut faces[idx(c)][k];
            if *face != 0 {
                return None;
            }
            *face = u8::MAX;
        }
        rim.clear();
        let mut u = start;
        loop {
            let a = v[u];
            let b = v[a.mate];
            if a.bore != NONE
                || b.bore != NONE
                || a.flip == b.flip
                || b.next != v[a.next].mate
                || ends != [p[u][k], p[a.mate][k]]
            {
                return None;
            }
            let q = uv(p[u], k);
            if !lo.cmplt(q).all() || !q.cmplt(hi).all() {
                return None;
            }
            rim.push(q);
            v[u].bore = bores.len();
            v[a.mate].bore = bores.len();
            u = a.next;
            if u == start {
                break;
            }
        }
        if layers::winding(&rim)? {
            return None;
        }
        bores.push(Bore {
            axis: k,
            ends,
            lo,
            hi,
            perimeter: [0; 2],
        });
    }
    if bores.is_empty() || v.iter().any(|x| x.axis != NONE && x.bore == NONE) {
        return None;
    }
    for (t, k) in planar {
        if let Some(u) = t.into_iter().find(|&i| v[i].axis != NONE) {
            let id = v[u].bore;
            let bore = &mut bores[id];
            if k != bore.axis || t.iter().any(|&i| ![id, NONE].contains(&v[i].bore)) {
                return None;
            }
            bore.cap(t.map(|i| p[i]), t.map(|i| v[i].axis != NONE))?;
        } else {
            let [a, b, c] = t.map(|i| grid[i]);
            let lo = [0, 1, 2].map(|j| a[j].min(b[j]).min(c[j]));
            for j in [(k + 1) % 3, (k + 2) % 3] {
                if a[j].max(b[j]).max(c[j]) != lo[j] + 1 {
                    return None;
                }
            }
            let count = &mut faces[idx(lo)][k];
            if *count >= 2 {
                return None;
            }
            *count += 1;
        }
    }
    // Opposite internal edges cancel. Each cap therefore covers exactly
    // the rectangle minus its clockwise rim. No two walls share a cell.
    if bores.iter().any(|b| b.perimeter != [15; 2]) {
        return None;
    }
    Some(IntersectionScan {
        complete: true,
        budget: DEFAULT_SCAN_BUDGET,
        work: r.triangles,
        certificate: Some("drilled_cells"),
        ..Default::default()
    })
}
