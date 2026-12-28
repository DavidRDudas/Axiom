//! Inherit only clean pair results from one immutable, validated parent.
//! Index snapshots contain no references to the parent mesh.
use super::*;
use crate::topology::EdgeIndex;

impl Mesh {
    /// Check the result of an edit against a previously screened mesh. Uses
    /// exact vertex correspondence, never labels or tolerance-based matching.
    /// As with check_intersections, the caller checks topology separately.
    pub fn check_intersections_from(&self, parent: &Mesh) -> Result<()> {
        if self.checks.intersections.get().is_none()
            && let Some(matches) = correspondence(self, parent)
        {
            // Use the exact snapshot seen during matching, even if another
            // reader finishes publishing an index concurrently.
            let prior = matches.index;
            let index = EdgeIndex::prepare(
                self,
                prior.map(|p| (&p.edges, matches.map.as_slice())),
                &matches.kept,
            );
            if !self.inspect().passes_basic_checks {
                return self.check_intersections();
            }
            let (tree, counts) = if let Some(p) = prior {
                Bvh::updated(self, p, &matches.map, &matches.kept)
            } else {
                (Bvh::new(self), refit::Counts::default())
            };
            let mut scan = if self.component_report().0.genus.is_some_and(|g| g > 0)
                && let Some(mut proof) = layers::certify(self).or_else(|| drilled::certify(self))
            {
                // Preserve verified index correspondence for the next
                // edit, even when this solid admits a whole-mesh proof.
                proof.reused_faces = matches.kept.iter().filter(|&&v| v).count();
                proof
            } else {
                tree.scan::<true>(DEFAULT_SCAN_BUDGET, true, &matches.kept)
            };
            scan.reused_edges = index.as_ref().map_or(0, |(_, n)| *n);
            scan.reused_nodes = counts.reused;
            scan.refit_nodes = counts.refit;
            scan.built_nodes = tree.nodes.len() - counts.reused - counts.refit;
            // A failed delta must never certify a mesh. Leave the cell empty
            // for a full diagnostic scan in its ordinary witness order.
            scan.require_clean()?;
            let _ = self.checks.intersections.set(scan);
            self.check_intersections()?;
            if let Some((edges, _)) = index {
                let _ = self.checks.cut.set(Box::new(CutIndex::save(tree, edges)));
            }
            return Ok(());
        }
        self.check_intersections()
    }
}

// Keep winding. Cyclic renumbering of corners does not change an oriented face.
fn key([a, b, c]: Triangle) -> Triangle {
    if b < a && b < c {
        [b, c, a]
    } else if c < a && c < b {
        [c, a, b]
    } else {
        [a, b, c]
    }
}

fn bits(p: Point) -> [u64; 3] {
    p.to_array().map(f64::to_bits)
}

struct Matches<'a> {
    index: Option<&'a CutIndex>,
    kept: Vec<bool>,
    map: Vec<u32>,
}

#[cfg(test)]
fn retained_faces(mesh: &Mesh, parent: &Mesh) -> Option<Vec<bool>> {
    correspondence(mesh, parent).map(|m| m.kept)
}

fn correspondence<'a>(mesh: &Mesh, parent: &'a Mesh) -> Option<Matches<'a>> {
    let prior = parent.checks.intersections.get()?;
    if !prior.complete || prior.suspect_pairs != 0 || !parent.inspect().passes_basic_checks {
        return None;
    }

    // Prism cuts normally preserve the stock's entire vertex prefix.
    // General Boolean output can be compacted or arbitrarily reindexed.
    let old = parent.positions();
    let current = mesh.positions();
    let prefix = old
        .iter()
        .zip(current)
        .take_while(|(a, b)| bits(**a) == bits(**b))
        .count();
    let mut map = vec![u32::MAX; current.len()];
    for (i, v) in map[..prefix].iter_mut().enumerate() {
        *v = i as u32;
    }
    if prefix < old.len().min(current.len()) {
        let mut order: Vec<_> = (prefix..old.len()).collect();
        order.sort_unstable_by_key(|&i| bits(old[i]));
        let mut used = vec![false; old.len()];
        for (v, &p) in map[prefix..].iter_mut().zip(&current[prefix..]) {
            if let Ok(k) = order.binary_search_by_key(&bits(p), |&i| bits(old[i])) {
                let i = order[k];
                // The map must be injective so every pair preserves its
                // shared vertex/edge relationship. An alias stays dirty.
                if !used[i] {
                    used[i] = true;
                    *v = i as u32;
                }
            }
        }
    }
    if let Some(index) = parent.checks.cut.get()
        && EdgeIndex::eligible(mesh)
    {
        let mut remap = vec![u32::MAX; parent.triangles.len()];
        let mut kept = vec![false; mesh.triangles.len()];
        for (i, t) in mesh.triangles.iter().enumerate() {
            let original = t.map(|v| map[v as usize]);
            if !original.contains(&u32::MAX)
                && let Some(h) = index.edges.find(parent, original)
            {
                let slot = &mut remap[h as usize / 3];
                if *slot != u32::MAX {
                    return None;
                }
                *slot = (3 * i) as u32 + (3 - h % 3) % 3;
                kept[i] = true;
            }
        }
        return kept.iter().any(|&k| k).then_some(Matches {
            index: Some(index),
            kept,
            map: remap,
        });
    }
    let mut faces: Vec<_> = parent.triangles().iter().copied().map(key).collect();
    faces.sort_unstable();
    let retained: Vec<_> = mesh
        .triangles()
        .iter()
        .map(|t| {
            let original = t.map(|i| map[i as usize]);
            !original.contains(&u32::MAX) && faces.binary_search(&key(original)).is_ok()
        })
        .collect();
    retained.iter().any(|&x| x).then_some(Matches {
        index: None,
        kept: retained,
        map: Vec::new(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stock() -> Mesh {
        let m = cuboid(Point::ONE).unwrap().labeled("plate");
        m.check_intersections().unwrap();
        m
    }

    #[test]
    fn correspondence_tracks_connectivity_coordinates_and_reindexing() {
        let old = stock();
        let mut remapped = old
            .triangles()
            .iter()
            .rev()
            .map(|&[a, b, c]| [7 - b, 7 - c, 7 - a])
            .collect::<Vec<_>>();
        let reverse = || old.positions().iter().copied().rev().collect::<Vec<_>>();
        let same = Mesh::new(reverse(), remapped.clone())
            .unwrap()
            .labeled("changed");
        same.check_intersections_from(&old).unwrap();
        let scan = same.intersection_scan(DEFAULT_SCAN_BUDGET);
        assert_eq!(
            (scan.reused_faces, scan.tested_pairs, scan.work),
            (12, 0, 0)
        );
        assert_eq!(
            same.clone()
                .with_material(5)
                .intersection_scan(DEFAULT_SCAN_BUDGET),
            scan
        );
        // Swap a diagonal. The vertices and planes remain unchanged.
        remapped[10] = [7 - 2, 7 - 3, 7 - 1];
        remapped[11] = [7 - 2, 7 - 1, 7];
        let next = Mesh::new(reverse(), remapped).unwrap();
        next.check_intersections_from(&same).unwrap();
        let scan = next.intersection_scan(DEFAULT_SCAN_BUDGET);
        assert_eq!(scan.reused_faces, 10);
        assert!(scan.tested_pairs > 0);
        let mut positions = next.positions().to_vec();
        positions[0].x = f64::from_bits(positions[0].x.to_bits() + 1);
        let moved = next.with_positions(positions).unwrap();
        moved.check_intersections_from(&next).unwrap();
        let m = moved.intersection_scan(DEFAULT_SCAN_BUDGET);
        assert_eq!(
            m.reused_faces,
            moved.triangles().iter().filter(|t| !t.contains(&0)).count()
        );
        assert_eq!(moved.inspect(), *moved.topology().report());
        // Every custom budget is an independent traversal even after cache reuse.
        for limit in [0, 1, m.work - 1, m.work, DEFAULT_SCAN_BUDGET - 1] {
            assert_eq!(
                moved.intersection_scan(limit),
                Bvh::new(&moved).scan_all(limit)
            );
        }
    }

    #[test]
    fn changed_faces_hit_retained_faces_in_either_order_and_each_other() {
        let a = stock();
        let shift = |x| {
            a.transformed(Transform::from_translation(Point::X * x))
                .unwrap()
        };
        let far = shift(3.);
        let near = shift(0.25);
        let other = shift(3.5);
        for mesh in [
            Mesh::compose([&a, &near]).unwrap(),
            Mesh::compose([&near, &a]).unwrap(),
            Mesh::compose([&a, &far, &other]).unwrap(),
            Mesh::compose([&a, &a]).unwrap(), // coincident coordinates but different vertex IDs
            Mesh::compose([&a, &shift(1.)]).unwrap(), // flush contact
        ] {
            let mask = retained_faces(&mesh, &a).unwrap();
            assert_eq!(mask.iter().filter(|&&v| v).count(), 12);
            let bvh = Bvh::new(&mesh);
            let full = bvh.scan_all(DEFAULT_SCAN_BUDGET);
            let delta = bvh.scan::<true>(DEFAULT_SCAN_BUDGET, true, &mask);
            assert!(full.suspect_pairs > 0 && delta.complete);
            assert_eq!(delta.suspect_pairs, full.suspect_pairs);
            let [i, j] = delta.first_pair.unwrap();
            assert!(i < j && (!mask[i as usize] || !mask[j as usize]));
            assert!(mesh.check_intersections_from(&a).is_err());
            assert!(mesh.checks.intersections.get().is_none());
            assert_eq!(mesh.intersection_scan(DEFAULT_SCAN_BUDGET), full);
            assert!(retained_faces(&a, &mesh).is_none());
        }
    }

    #[test]
    fn budget_boundary_and_shell_classification_remain_independent() {
        let a = stock();
        let inner = cuboid(Point::splat(0.4)).unwrap();
        let m = Mesh::compose([&a, &inner]).unwrap();
        let mask = retained_faces(&m, &a).unwrap();
        let bvh = Bvh::new(&m);
        let delta = bvh.scan::<true>(DEFAULT_SCAN_BUDGET, true, &mask);
        assert!(delta.complete && delta.work > 0 && delta.suspect_pairs == 0);
        for budget in [0, 1, delta.work - 1, delta.work] {
            let r = bvh.scan::<true>(budget, true, &mask);
            assert_eq!(r.work, budget);
            assert_eq!(r.require_clean().is_ok(), budget == delta.work);
        }
        assert!(
            m.check_intersections_from(&a)
                .unwrap_err()
                .contains("shell")
        );
        assert!(m.check_intersections().is_err());
        let unchecked = cuboid(Point::ONE).unwrap();
        assert!(retained_faces(&a, &unchecked).is_none());
        let partial = Bvh::new(&unchecked).scan_all(1);
        unchecked.checks.intersections.set(partial).unwrap();
        assert!(retained_faces(&a, &unchecked).is_none());
    }
}
