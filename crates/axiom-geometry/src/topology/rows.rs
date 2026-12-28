//! Verify a closed, connected triangle mesh one vertex at a time. No
//! half-edge sort or dense vertex-by-vertex matrix is needed.
use super::*;

const NONE: u16 = u16::MAX;
const LIMIT: usize = 16_384;

struct Corner {
    next: u16,
    b: u16,
    c: u16,
    face: u16,
}

#[derive(Clone, Copy)]
struct Neighbor {
    next: u16,
    outgoing: u16,
    incoming: u16,
}

pub(super) fn root(mesh: &Mesh) -> Option<usize> {
    let vertices = mesh.positions.len();
    let faces = mesh.triangles.len();
    // The small mask pass handles up to 64 vertices. A connected, closed
    // oriented triangulation has V = F/2 + 2 - 2g. Bound the three corner
    // records per face so even the last index is smaller than NONE.
    if vertices <= 64 || faces > LIMIT || !faces.is_multiple_of(2) || vertices > faces / 2 + 2 {
        return None;
    }
    let mut first = vec![NONE; vertices];
    let mut corners = Vec::with_capacity(3 * faces);
    for (face, &[a, b, c]) in mesh.triangles.iter().enumerate() {
        if a == b || b == c || c == a {
            return None;
        }
        for (i, j, k) in [(a, b, c), (b, c, a), (c, a, b)] {
            let head = &mut first[i as usize];
            let next = *head;
            *head = corners.len() as u16;
            corners.push(Corner {
                next,
                b: j as u16,
                c: k as u16,
                face: face as u16,
            });
        }
    }
    let mut shells = Sets::new(faces);
    let mut row = vec![
        Neighbor {
            next: NONE,
            outgoing: NONE,
            incoming: NONE
        };
        vertices
    ];
    let mut higher = Vec::new();
    for (i, mut h) in first.into_iter().enumerate() {
        let mut degree = 0;
        let mut start = NONE;
        while h != NONE {
            let Corner { next, b, c, face } = corners[h as usize];
            let neighbor = &mut row[b as usize];
            if neighbor.next != NONE {
                return None; // repeated direction
            }
            neighbor.next = c;
            neighbor.outgoing = face;
            row[c as usize].incoming = face;
            if b as usize > i {
                higher.push(b);
            }
            start = b;
            degree += 1;
            h = next;
        }
        // Every (i,b,c) connects b to c in the link of i. A single cycle
        // uses every neighbor once as both source and destination. Thus
        // the incoming face for each outgoing edge is unique and current.
        // Clearing the links while walking also resets this row for reuse.
        if degree < 3 {
            return None;
        }
        let mut j = start;
        for _ in 0..degree {
            j = std::mem::replace(&mut row[j as usize].next, NONE);
            if j == NONE {
                return None;
            }
        }
        if j != start {
            return None;
        }
        // Reproduce the full audit's lexicographic order of edge and face
        // IDs so its shell reference face and volume remain identical.
        higher.sort_unstable();
        for b in higher.drain(..) {
            let Neighbor {
                outgoing: f,
                incoming: g,
                ..
            } = row[b as usize];
            shells.join(f.min(g) as u32, f.max(g) as u32);
        }
    }
    let root = shells.root(0);
    (1..faces as u32)
        .all(|f| shells.root(f) == root)
        .then_some(root as usize)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn matches_full(mesh: &Mesh) {
        let reference = mesh.topology();
        let face = root(mesh).unwrap();
        assert_eq!(
            connected_report(mesh, face).as_ref(),
            Some(reference.report())
        );
        assert_eq!(mesh.inspect(), *reference.report());
    }

    #[test]
    fn rows_preserve_reference_across_order_genus_and_size_limit() {
        for m in [
            torus(2., 0.25, 13, 5).unwrap(),
            cylinder(1., 2., 360).unwrap(),
            torus(2., 0.25, 128, 64).unwrap(),
        ] {
            let p: Vec<_> = m
                .positions()
                .iter()
                .map(|v| *v + Point::new(-1e7, 1e6, 3.))
                .collect();
            let mut t = m.triangles().to_vec();
            for i in 0..4 {
                t.rotate_left(7);
                t.reverse();
                for (n, f) in t.iter_mut().enumerate() {
                    f.rotate_left(n % 3);
                    if i == 2 {
                        f.swap(1, 2);
                    }
                }
                matches_full(&Mesh::new(p.clone(), t.clone()).unwrap());
            }
        }
        let oversize = torus(2., 0.25, 129, 64).unwrap();
        assert!(root(&oversize).is_none());
        assert_eq!(oversize.inspect(), *oversize.topology().report());
    }

    #[test]
    fn damaged_neighbors_fall_back_with_identical_diagnostics() {
        let m = torus(2., 0.5, 9, 8).unwrap();
        let check = |t| {
            let q = Mesh::new(m.positions().to_vec(), t).unwrap();
            assert!(root(&q).is_none());
            assert_eq!(q.inspect(), *q.topology().report());
        };
        for i in 0..m.triangles().len() {
            let mut t = m.triangles().to_vec();
            t[i].swap(1, 2);
            check(t);
        }
        let mut t = m.triangles().to_vec();
        t[0][1] = t[0][2];
        check(t);
        check(m.triangles()[2..].to_vec());
        let mut t = m.triangles().to_vec();
        let [a, b, c] = t[0];
        t.extend([[a, b, c], [c, b, a]]);
        check(t);
        let mut positions = m.positions().to_vec();
        positions.push(Point::ONE);
        let unused = Mesh::new(positions, m.triangles().to_vec()).unwrap();
        assert!(root(&unused).is_none());
        assert_eq!(unused.inspect(), *unused.topology().report());
        let flat = m
            .with_positions(vec![Point::ONE; m.positions().len()])
            .unwrap();
        assert!(root(&flat).is_some());
        assert_eq!(flat.inspect(), *flat.topology().report());
    }

    #[test]
    fn closed_components_and_split_fans_need_the_full_path() {
        let m = torus(2., 0.5, 9, 8).unwrap();
        for shared in [false, true] {
            let mut p = m.positions().to_vec();
            let offset = p.len() as u32;
            p.extend(m.positions().iter().map(|v| *v + Point::splat(8.)));
            if shared {
                p.pop();
            }
            let mut t = m.triangles().to_vec();
            t.extend(m.triangles().iter().map(|f| {
                f.map(|v| {
                    if shared && v + 1 == offset {
                        0
                    } else {
                        v + offset
                    }
                })
            }));
            let q = Mesh::new(p, t).unwrap();
            assert!(root(&q).is_none());
            assert_eq!(q.inspect(), *q.topology().report());
        }
    }
}
