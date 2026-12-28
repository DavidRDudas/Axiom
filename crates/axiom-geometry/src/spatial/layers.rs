//! Closed stacks of convex polygonal prisms with isolated through holes.
//! Verify the submitted triangles, including rounded coordinates, afresh.
//! A successful proof needs neither a history of primitives nor a tolerance.
use super::*;
use predicate::turn;

const NONE: usize = usize::MAX;
const MAX_EDGES: usize = 4096;
const MAX_RINGS: usize = 128;

struct Wall {
    lo: f64,
    hi: f64,
    rim: Vec<Point2>,
    min: Point2,
    max: Point2,
    outer: bool,
    base: usize,
}
impl Wall {
    fn edges(&self) -> impl Iterator<Item = (Point2, Point2)> + '_ {
        self.rim
            .iter()
            .copied()
            .zip(self.rim.iter().copied().cycle().skip(1))
    }
    fn encloses(&self, other: &Self, work: &mut usize) -> bool {
        self.min.cmplt(other.min).all()
            && self.max.cmpgt(other.max).all()
            && self.edges().all(|(a, b)| {
                other.rim.iter().all(|&p| {
                    *work += 1;
                    turn(a, b, p) > 0.
                })
            })
    }
    fn separate(&self, other: &Self, work: &mut usize) -> bool {
        // Inward-facing walls run clockwise. A strictly exterior supporting
        // line of either one separates the two convex openings.
        self.max.cmplt(other.min).any()
            || other.max.cmplt(self.min).any()
            || [(self, other), (other, self)].into_iter().any(|(a, b)| {
                a.edges().any(|(x, y)| {
                    b.rim.iter().all(|&p| {
                        *work += 1;
                        turn(x, y, p) > 0.
                    })
                })
            })
    }
}

#[derive(Clone, Copy)]
struct Corner {
    mate: usize,
    next: usize,
    diagonal: bool,
}

// A strictly convex polygon turns in one direction and completes exactly
// one rotation. Checking turns alone would admit star polygons.
pub(super) fn winding(rim: &[Point2]) -> Option<bool> {
    let n = rim.len();
    if n < 3 {
        return None;
    }
    let outer = turn(rim[0], rim[1], rim[2]) > 0.;
    let mut wraps = 0;
    for i in 0..n {
        let (x, y, z) = (rim[i], rim[(i + 1) % n], rim[(i + 2) % n]);
        let s = turn(x, y, z);
        if s == 0. || (s > 0.) != outer {
            return None;
        }
        wraps += usize::from(x.y >= y.y && y.y < z.y);
    }
    (wraps == 1).then_some(outer)
}

fn check(mesh: &Mesh, k: usize, sections: Option<&mut Vec<Vec<[u32; 2]>>>) -> Option<usize> {
    let p = mesh.positions();
    let uv = |i: usize| Point2::new(p[i][(k + 1) % 3], p[i][(k + 2) % 3]);
    let h = |i: usize| p[i][k];
    let mut corners = vec![
        Corner {
            mate: NONE,
            next: NONE,
            diagonal: false
        };
        p.len()
    ];
    let mut caps: Vec<(f64, bool)> = Vec::new();
    let mut remaining = 0;
    for tri in mesh.triangles() {
        let t = tri.map(|v| v as usize);
        let [a, b, c] = t;
        if h(a) == h(b) && h(a) == h(c) {
            let s = turn(uv(a), uv(b), uv(c));
            if s == 0. {
                return None;
            }
            if let Some(&(_, sign)) = caps.iter().find(|v| v.0 == h(a)) {
                if sign != (s > 0.) {
                    return None;
                }
            } else {
                if caps.len() > MAX_RINGS {
                    return None;
                }
                caps.push((h(a), s > 0.));
            }
            continue;
        }
        let i = (0..3).find(|&i| h(t[i]) == h(t[(i + 1) % 3]))?;
        let (mut a, mut b, c) = (t[i], t[(i + 1) % 3], t[(i + 2) % 3]);
        if h(a) > h(c) {
            std::mem::swap(&mut a, &mut b);
        }
        let v = if uv(a) == uv(c) {
            a
        } else if uv(b) == uv(c) {
            b
        } else {
            return None;
        };
        if corners[a].next != NONE
            || ![NONE, c].contains(&corners[v].mate)
            || ![NONE, v].contains(&corners[c].mate)
        {
            return None;
        }
        corners[v].mate = c;
        corners[c].mate = v;
        corners[a].next = b;
        corners[a].diagonal = v == a;
        remaining += 1;
    }
    if remaining == 0 || remaining > 2 * MAX_EDGES {
        return None;
    }
    let mut walls = Vec::new();
    for start in 0..p.len() {
        let top = corners[start].mate;
        if top == NONE || h(start) > h(top) || corners[top].next == NONE {
            continue;
        }
        if walls.len() >= MAX_RINGS {
            return None;
        }
        let (lo, hi) = (h(start), h(top));
        let mut rim = Vec::new();
        let mut v = start;
        let (mut min, mut max) = (uv(start), uv(start));
        loop {
            let Corner {
                mate: u,
                next: w,
                diagonal,
            } = corners[v];
            if u == NONE
                || w == NONE
                || h(v) != lo
                || h(u) != hi
                || corners[u].next == NONE
                || corners[u].next != corners[w].mate
                || corners[u].diagonal == diagonal
            {
                return None;
            }
            // Leave the lower links available to return verified rims.
            corners[u].next = NONE;
            remaining = remaining.checked_sub(2)?;
            let q = uv(v);
            min = min.min(q);
            max = max.max(q);
            rim.push(q);
            v = w;
            if v == start {
                break;
            }
        }
        let outer = winding(&rim)?;
        walls.push(Wall {
            base: start,
            lo,
            hi,
            rim,
            min,
            max,
            outer,
        });
    }
    if remaining != 0 {
        return None;
    }
    walls.sort_unstable_by(|a, b| b.outer.cmp(&a.outer).then(a.lo.total_cmp(&b.lo)));
    let (outer, holes) = walls.split_at(walls.partition_point(|w| w.outer));
    let lo = outer.first()?.lo;
    let hi = outer.last()?.hi;
    if caps.len() != outer.len() + 1 || !caps.contains(&(lo, false)) || !caps.contains(&(hi, true))
    {
        return None;
    }
    let mut work = mesh.triangles().len();
    for pair in outer.windows(2) {
        let (a, b) = (&pair[0], &pair[1]);
        if a.hi != b.lo {
            return None;
        }
        let upward = a.encloses(b, &mut work);
        if !(upward || b.encloses(a, &mut work)) || !caps.contains(&(a.hi, upward)) {
            return None;
        }
    }
    for (i, hole) in holes.iter().enumerate() {
        if hole.lo != lo || hole.hi != hi {
            return None;
        }
        for a in outer {
            if !a.encloses(hole, &mut work) {
                return None;
            }
        }
        for b in &holes[..i] {
            if !hole.separate(b, &mut work) {
                return None;
            }
        }
    }
    // All upright panels form embedded cylinders. Between consecutive
    // layers the section has winding zero or one. At a cap, interior edges
    // cancel, so the signed coverage is exactly the jump of this winding.
    // Same-sign triangles thus tile the difference without folds or overlaps.
    if let Some(out) = sections {
        if !holes.is_empty() {
            return None;
        }
        for wall in outer {
            let mut v = wall.base;
            out.push(
                (0..wall.rim.len())
                    .map(|_| {
                        let ids = [v as u32, corners[v].mate as u32];
                        v = corners[v].next;
                        ids
                    })
                    .collect(),
            );
        }
    }
    Some(work)
}

fn eligible(mesh: &Mesh) -> bool {
    let r = &mesh.component_report().0;
    !(!r.passes_basic_checks
        || r.components != 1
        || r.vertices > MAX_EDGES * 2 + 2
        || mesh
            .positions
            .iter()
            .any(|p| p.to_array().iter().any(|v| *v != 0. && v.abs() < 1e-60)))
}

impl Mesh {
    /// Convex sections in increasing axial order for a closed, unperforated
    /// stack. Each rim gives paired lower and upper vertex indices.
    pub fn prism_sections(&self, axis: usize) -> Option<Vec<Vec<[u32; 2]>>> {
        if axis >= 3 || !eligible(self) || self.component_report().0.genus != Some(0) {
            return None;
        }
        let mut out = Vec::new();
        check(self, axis, Some(&mut out))?;
        Some(out)
    }
}

pub(super) fn certify(mesh: &Mesh) -> Option<IntersectionScan> {
    if !eligible(mesh) {
        return None;
    }
    let work = [1, 0, 2].into_iter().find_map(|k| check(mesh, k, None))?;
    Some(IntersectionScan {
        budget: DEFAULT_SCAN_BUDGET,
        complete: true,
        work,
        certificate: Some("prism_layers"),
        ..Default::default()
    })
}
