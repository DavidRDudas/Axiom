//! Recognize complete closed index templates without sorting half-edges.
//! This proves connectivity only. Positions still undergo the regular
//! degeneracy, volume, shell orientation and intersection screens.
use super::*;

pub(crate) fn matches(t: &[Triangle], nv: usize) -> bool {
    if nv < 5 || t.len() != 2 * (nv - 2) {
        return false;
    }
    if nv == 8 && t == primitive::BOX_FACES {
        return true;
    }
    // Two pole fans joined by zero or more complete annular strips.
    let n = t.iter().take_while(|f| f[0] == 0).count();
    if n < 3 || !(nv - 2).is_multiple_of(n) {
        return false;
    }
    let rings = (nv - 2) / n;
    let top = (nv - 1) as u32;
    let last = top - n as u32;
    for j in 0..n {
        let i = j as u32;
        let k = if j + 1 == n { 0 } else { i + 1 };
        if t[j] != [0, k + 1, i + 1] || t[t.len() - n + j] != [last + i, last + k, top] {
            return false;
        }
    }
    for strip in 0..rings - 1 {
        let base = (1 + strip * n) as u32;
        let offset = n + 2 * strip * n;
        for j in 0..n {
            let a = base + j as u32;
            let b = if j + 1 == n { base } else { a + 1 };
            let c = b + n as u32;
            if t[offset + 2 * j] != [a, b, c] || t[offset + 2 * j + 1] != [a, c, a + n as u32] {
                return false;
            }
        }
    }
    true
}

pub(super) fn inspect(mesh: &Mesh) -> Option<Report> {
    let triangles = mesh.triangles.len();
    let vertices = mesh.positions.len();
    if !matches(&mesh.triangles, vertices) {
        return None;
    }
    // The generic sorted join pass roots both templates at face F-2.
    // The wraparound fan triangle joins at the first edge of the last
    // ring. The last unconnected fan triangle then joins at (V-3,V-2).
    connected_report(mesh, triangles - 2)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn templates_match_sorted_topology_including_volume_reference() {
        let verify = |m: Mesh| {
            assert!(inspect(&m).is_some());
            assert_eq!(m.inspect(), *m.topology().report());
            let shifted = m
                .transformed(Transform::from_translation(Point::new(1e5, -7., 9.)))
                .unwrap();
            assert_eq!(shifted.inspect(), *shifted.topology().report());
        };
        verify(cuboid(Point::new(0.43, 2., 11.)).unwrap());
        for n in [3, 4, 5, 6, 11, 32, 64, 127] {
            verify(cone(1., 2., n).unwrap());
            verify(cylinder(0.3, 1., n).unwrap());
            for r in [3, 4, 7, 13] {
                verify(sphere(0.93, n, r).unwrap());
            }
        }
    }
    #[test]
    fn corrupt_face_or_position_returns_to_full_diagnostics() {
        for m in [cuboid(Point::ONE).unwrap(), sphere(1., 7, 4).unwrap()] {
            let mut t = m.triangles().to_vec();
            for i in 0..t.len() {
                t[i].swap(1, 2);
                let bad = Mesh::new(m.positions().to_vec(), t.clone()).unwrap();
                assert!(inspect(&bad).is_none());
                assert_eq!(bad.inspect(), *bad.topology().report());
                t[i].swap(1, 2);
            }
            let flat = m
                .with_positions(vec![Point::ZERO; m.positions.len()])
                .unwrap();
            assert!(inspect(&flat).is_none());
            assert_eq!(flat.inspect(), *flat.topology().report());
        }
    }
}
