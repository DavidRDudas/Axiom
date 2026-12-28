//! Direct adjacency for small closed meshes. Any ambiguity falls through to
//! the general diagnostic path. Coordinates still undergo the usual screens.
use super::*;

const SIDE: usize = u64::BITS as usize;

pub(super) fn root(mesh: &Mesh) -> Option<usize> {
    let nv = mesh.positions.len();
    let nf = mesh.triangles.len();
    if !(4..=SIDE).contains(&nv) || !(4..=256).contains(&nf) || !nf.is_multiple_of(2) {
        return None;
    }
    prove(mesh, nv, nf)
}

// Keep the fixed scratch storage off the stack for larger meshes.
#[inline(never)]
fn prove(mesh: &Mesh, nv: usize, nf: usize) -> Option<usize> {
    // Each row maps a destination vertex to the face owning that directed
    // edge. Mesh construction has already checked every vertex index.
    let mut owner = [[0u8; SIDE]; SIDE];
    let mut outgoing = [0u64; SIDE];
    let mut incoming = [0u64; SIDE];
    let mut corners = [0u8; 256];
    for (f, &[a, b, c]) in mesh.triangles.iter().enumerate() {
        if a == b || b == c || c == a {
            return None;
        }
        corners[f] = (a ^ b ^ c) as u8;
        for (u, v) in [(a, b), (b, c), (c, a)] {
            let row = &mut outgoing[u as usize];
            if *row & (1u64 << v) != 0 {
                return None;
            }
            *row |= 1u64 << v;
            incoming[v as usize] |= 1u64 << u;
            owner[u as usize][v as usize] = f as u8;
        }
    }
    if outgoing[..nv] != incoming[..nv] {
        return None;
    }
    let mut shells = Sets::new(nf);
    for i in 0..nv {
        let row = outgoing[i];
        // A manifold fan is one cycle of at least three distinct neighbours.
        // For the face (i,j,k), the next neighbour is k. The XOR recovers
        // the third index exactly. Opposite duplicate faces form a 2-cycle.
        if row.count_ones() < 3 {
            return None;
        }
        let first = row.trailing_zeros() as usize;
        let mut j = first;
        let mut remaining = row;
        while remaining & (1u64 << j) != 0 {
            remaining &= !(1u64 << j);
            j ^= i ^ corners[owner[i][j] as usize] as usize;
        }
        if j != first || remaining != 0 {
            return None;
        }
        // Reproduce the sorted audit's (low vertex, high vertex, face)
        // join order. This also preserves its volume summation origin.
        let mut higher = row & (u64::MAX << i);
        while higher != 0 {
            let j = higher.trailing_zeros() as usize;
            higher &= higher - 1;
            let f = owner[i][j] as u32;
            let g = owner[j][i] as u32;
            shells.join(f.min(g), f.max(g));
        }
    }
    let root = shells.root(0);
    (1..nf as u32)
        .all(|f| shells.root(f) == root)
        .then_some(root as usize)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn equivalent(mesh: &Mesh) {
        assert_eq!(mesh.inspect(), *mesh.topology().report());
    }

    #[test]
    fn direct_edges_preserve_sorted_volume_and_genus() {
        for m in [
            cuboid(Point::new(0.3, 0.5, 7.0)).unwrap(),
            cylinder(1., 2., 31).unwrap(),
            torus(2., 0.25, 8, 8).unwrap(),
        ] {
            let shifted = m
                .positions()
                .iter()
                .map(|p| *p + Point::new(1e6, 1e5, -50.))
                .collect::<Vec<_>>();
            let mut triangles = m.triangles().to_vec();
            for i in 0..triangles.len() {
                triangles.rotate_left(1);
                triangles[i].rotate_left(1);
                let mesh = Mesh::new(shifted.clone(), triangles.clone()).unwrap();
                let face = root(&mesh).unwrap();
                assert_eq!(
                    connected_report(&mesh, face).unwrap(),
                    *mesh.topology().report()
                );
                equivalent(&mesh);
            }
        }
    }

    #[test]
    fn damaged_surfaces_keep_full_diagnostics() {
        let source = cuboid(Point::ONE).unwrap();
        let positions = source.positions().to_vec();
        let faces = source.triangles().to_vec();
        for h in 0..3 * faces.len() {
            for replacement in 0..positions.len() as u32 {
                let mut changed = faces.clone();
                changed[h / 3][h % 3] = replacement;
                equivalent(&Mesh::new(positions.clone(), changed).unwrap());
            }
        }
        for i in 0..faces.len() {
            let mut changed = faces.clone();
            changed[i].swap(1, 2);
            let m = Mesh::new(positions.clone(), changed).unwrap();
            assert!(root(&m).is_none());
            equivalent(&m);
        }
        let mut p = positions.clone();
        p.push(Point::ZERO);
        let unused = Mesh::new(p, faces.clone()).unwrap();
        assert!(root(&unused).is_none());
        equivalent(&unused);
        let collapsed = source
            .with_positions(vec![Point::ZERO; positions.len()])
            .unwrap();
        equivalent(&collapsed);
        let mut repeated = faces.clone();
        repeated.extend([[0, 1, 2], [2, 1, 0]]);
        let duplicate = Mesh::new(positions, repeated).unwrap();
        assert!(root(&duplicate).is_none());
        equivalent(&duplicate);
    }

    #[test]
    fn disconnected_shells_and_pinches_require_detailed_checks() {
        let m = cuboid(Point::ONE).unwrap();
        let mut p = m.positions().to_vec();
        p.extend(m.positions().iter().map(|p| *p + Point::splat(3.)));
        for shared in [false, true] {
            let mut f = m.triangles().to_vec();
            f.extend(
                m.triangles()
                    .iter()
                    .map(|t| t.map(|i| if shared && i == 7 { 0 } else { i + 8 })),
            );
            let mesh = Mesh::new(p[..p.len() - usize::from(shared)].to_vec(), f).unwrap();
            assert!(root(&mesh).is_none());
            equivalent(&mesh);
        }
        let large = torus(2., 0.5, 9, 8).unwrap();
        assert!(root(&large).is_none());
        equivalent(&large);
    }
}
