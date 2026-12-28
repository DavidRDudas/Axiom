use super::*;
use robust::{Coord, Coord3D, orient2d, orient3d};
pub(crate) fn side(a: Point, b: Point, c: Point, d: Point) -> f64 {
    // An identically zero coordinate difference column makes the determinant
    // exactly zero. This is common on planar cuts and triangulated caps.
    if (a.y == b.y && a.y == c.y && a.y == d.y)
        || (a.x == b.x && a.x == c.x && a.x == d.x)
        || (a.z == b.z && a.z == c.z && a.z == d.z)
    {
        return 0.;
    }
    let f = |p: Point| Coord3D {
        x: p.x,
        y: p.y,
        z: p.z,
    };
    orient3d(f(a), f(b), f(c), f(d))
}
pub(crate) fn turn(a: Point2, b: Point2, c: Point2) -> f64 {
    let f = |p: Point2| Coord { x: p.x, y: p.y };
    orient2d(f(a), f(b), f(c))
}
fn same(x: f64, y: f64) -> bool {
    (x > 0. && y > 0.) || (x < 0. && y < 0.)
}
fn one_side(a: f64, b: f64, c: f64) -> bool {
    a.min(b).min(c) >= 0. || a.max(b).max(c) <= 0.
}
fn segment2(a: Point2, b: Point2, c: Point2, d: Point2) -> bool {
    a.max(b).cmpge(c.min(d)).all()
        && c.max(d).cmpge(a.min(b)).all()
        && !same(turn(a, b, c), turn(a, b, d))
        && !same(turn(c, d, a), turn(c, d, b))
}
fn project([x, y, z]: [Point; 3]) -> impl Fn(Point) -> Point2 {
    let k = (y - x).cross(z - x).abs().max_position();
    move |p| Point2::new(p[(k + 1) % 3], p[(k + 2) % 3])
}
fn segment(a: Point, b: Point, [x, y, z]: [Point; 3]) -> bool {
    // This edge can miss the opposite triangle's box even when the two face
    // boxes meet at a shared vertex, especially on triangulated caps.
    if a.min(b).cmpgt(x.max(y).max(z)).any() || a.max(b).cmplt(x.min(y).min(z)).any() {
        return false;
    }
    let (s, t) = (side(x, y, z, a), side(x, y, z, b));
    if same(s, t) {
        return false;
    }
    if s == 0. && t == 0. {
        let [x, y, z, a, b] = [x, y, z, a, b].map(project([x, y, z]));
        return one_side(turn(x, y, a), turn(y, z, a), turn(z, x, a))
            || segment2(a, b, x, y)
            || segment2(a, b, y, z)
            || segment2(a, b, z, x);
    }
    one_side(side(a, b, x, y), side(a, b, y, z), side(a, b, z, x))
}
pub(crate) fn intersect(a: [Point; 3], b: [Point; 3]) -> bool {
    // A face on a coordinate plane can meet a triangle in a closed
    // half-space only on that plane. Test the point, edge or full face there.
    for k in [1, 0, 2] {
        if a[0][k] == a[1][k]
            && a[0][k] == a[2][k]
            && let Some(hit) = plane_contact(a, b, k)
        {
            return hit;
        }
        if b[0][k] == b[1][k]
            && b[0][k] == b[2][k]
            && let Some(hit) = plane_contact(b, a, k)
        {
            return hit;
        }
    }
    edge_intersection(a, b)
}
fn plane_contact(a: [Point; 3], b: [Point; 3], k: usize) -> Option<bool> {
    let h = a[0][k];
    if b.iter().any(|p| p[k] < h) && b.iter().any(|p| p[k] > h) {
        return None;
    }
    let xy = |p: Point| Point2::new(p[(k + 1) % 3], p[(k + 2) % 3]);
    let p = a.map(xy);
    let s = turn(p[0], p[1], p[2]);
    if s == 0. {
        return None;
    }
    let mut q = [Point2::ZERO; 3];
    let mut count = 0;
    for v in b {
        if v[k] == h {
            q[count] = xy(v);
            count += 1;
        }
    }
    // A strict separating axis of either polygon excludes contact.
    if separated(p, &q[..count], s) {
        return Some(false);
    }
    match count {
        1 => Some(true),
        2 => {
            let [a, b, c] = p.map(|v| turn(q[0], q[1], v));
            Some(!(same(a, b) && same(a, c)))
        }
        3 => {
            let t = turn(q[0], q[1], q[2]);
            (t != 0.).then(|| !separated(q, &p, t))
        }
        _ => Some(false),
    }
}
fn separated(a: [Point2; 3], b: &[Point2], sign: f64) -> bool {
    (0..3).any(|i| {
        b.iter()
            .all(|&v| same(-sign, turn(a[i], a[(i + 1) % 3], v)))
    })
}
fn edge_intersection(a: [Point; 3], b: [Point; 3]) -> bool {
    (0..3).any(|i| segment(a[i], a[(i + 1) % 3], b) || segment(b[i], b[(i + 1) % 3], a))
}

#[test]
fn planar_screen_agrees_with_edge_tests() {
    // Both windings, point and edge touches, nested and separated triangles.
    for axis in 0..3 {
        let p = |x: i32, y: i32| {
            let mut v = Point::splat(1.25);
            v[(axis + 1) % 3] = f64::from(x);
            v[(axis + 2) % 3] = f64::from(y);
            v
        };
        let a = [p(0, 0), p(4, 0), p(0, 4)];
        for x in -3..=6 {
            for y in -3..=6 {
                for h in [-3, 1, 4] {
                    for (dy, dz) in [(0., 0.), (0., 1.), (-1., 0.), (1., 1.), (-1., 1.)] {
                        let mut b = [p(x, y), p(x + 2, y), p(x, y + h)];
                        b[1][axis] += dy;
                        b[2][axis] += dz;
                        for (l, r) in [(a, b), (b, a)] {
                            assert_eq!(intersect(l, r), edge_intersection(l, r));
                        }
                    }
                }
            }
        }
    }
}
pub(crate) fn adjacent_overlap(mesh: &Mesh, a: Triangle, b: Triangle) -> bool {
    let p = |v: u32| mesh.positions[v as usize];
    let mut common = a.into_iter().filter(|v| b.contains(v));
    let x = common.next().unwrap();
    if let Some(y) = common.next() {
        if common.next().is_some() {
            return true;
        }
        let outside = |t: Triangle| p(t.into_iter().find(|&i| i != x && i != y).unwrap());
        let (u, v) = (outside(a), outside(b));
        let (x, y) = (p(x), p(y));
        if side(x, y, u, v) != 0. {
            return false;
        }
        let [x, y, u, v] = [x, y, u, v].map(project([x, y, u]));
        return same(turn(x, y, u), turn(x, y, v));
    }
    // Any overlap beyond the common vertex reaches an opposite edge.
    let hit = |f: Triangle, g: Triangle| {
        let k = f.iter().position(|&v| v == x).unwrap();
        segment(p(f[(k + 1) % 3]), p(f[(k + 2) % 3]), g.map(p))
    };
    hit(a, b) || hit(b, a)
}

// Half-open top-left convention in the YZ projection, ray toward +X.
// The caller first establishes that the point is off the queried surface.
pub(crate) fn ray_crossing(p: Point, tri: [Point; 3]) -> bool {
    let yz = |q: Point| Point2::new(q.y, q.z);
    let [a, b, c] = tri;
    let sign = turn(yz(a), yz(b), yz(c));
    if sign == 0. || !same(sign, side(a, b, c, p)) {
        return false;
    }
    let ring = if sign > 0. { [a, b, c] } else { [a, c, b] };
    (0..3).all(|i| {
        let (u, v) = (yz(ring[i]), yz(ring[(i + 1) % 3]));
        let d = turn(u, v, yz(p));
        d > 0. || (d == 0. && (u.y < v.y || (u.y == v.y && u.x > v.x)))
    })
}
