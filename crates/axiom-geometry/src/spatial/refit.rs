//! Flat preorder BVH snapshots for successive differences. Retained subtrees
//! keep their partition and all their bounds. Only array offsets and IDs move.
use super::*;
use crate::topology::EdgeIndex;

#[derive(Debug)]
pub(crate) struct CutIndex {
    pub(super) edges: EdgeIndex,
    nodes: Vec<Node>,
    ids: Vec<u32>,
    boxes: Vec<Bounds>,
}

impl CutIndex {
    pub(super) fn save(tree: Bvh<'_>, edges: EdgeIndex) -> Self {
        Self {
            edges,
            nodes: tree.nodes,
            ids: tree.ids,
            boxes: tree.boxes,
        }
    }
}

#[derive(Default)]
pub(super) struct Counts {
    pub reused: usize,
    pub refit: usize,
}

struct Update<'a> {
    parent: &'a CutIndex,
    // Kept IDs in the original leaf order. prefix[i] counts live slots before i.
    live: Vec<u32>,
    prefix: Vec<usize>,
    counts: Counts,
}

impl<'m> Bvh<'m> {
    pub(super) fn updated(
        mesh: &'m Mesh,
        old: &CutIndex,
        map: &[u32],
        retained: &[bool],
    ) -> (Self, Counts) {
        let n = retained.len();
        let mut change = Update {
            parent: old,
            live: Vec::with_capacity(n),
            prefix: Vec::with_capacity(old.ids.len() + 1),
            counts: Counts::default(),
        };
        let mut boxes = vec![old.nodes[0].bounds; n];
        change.prefix.push(0);
        for &i in &old.ids {
            let dest = map[i as usize];
            if dest != u32::MAX {
                let f = dest / 3;
                change.live.push(f);
                boxes[f as usize] = old.boxes[i as usize];
            }
            change.prefix.push(change.live.len());
        }
        let mut added = Vec::with_capacity(n - change.live.len());
        for (i, &keep) in retained.iter().enumerate() {
            if !keep {
                added.push(i as u32);
                boxes[i] = Bounds::of(&mesh.triangle_points(i)).unwrap();
            }
        }
        let mut tree = Self {
            mesh,
            nodes: Vec::with_capacity(old.nodes.len() + added.len() / 2),
            ids: Vec::with_capacity(n),
            boxes,
        };
        change.visit(&mut tree, 0, old.nodes.len(), &mut added, 0);
        debug_assert_eq!(tree.ids.len(), n);
        (tree, change.counts)
    }
}

impl Update<'_> {
    fn visit(
        &mut self,
        tree: &mut Bvh<'_>,
        index: usize,
        limit: usize,
        added: &mut [u32],
        depth: usize,
    ) -> usize {
        let old = self.parent.nodes[index];
        let live = &self.live[self.prefix[old.start]..self.prefix[old.end]];
        let n = live.len() + added.len();
        let root = tree.nodes.len();
        let start = tree.ids.len();
        debug_assert!(n > 0);
        if added.is_empty() && n == old.end - old.start {
            tree.ids.extend_from_slice(live);
            self.counts.reused += limit - index;
            tree.nodes
                .extend(self.parent.nodes[index..limit].iter().map(|node| Node {
                    bounds: node.bounds,
                    start: start + (node.start - old.start),
                    end: start + (node.end - old.start),
                    children: node.children.map(|kids| kids.map(|i| root + (i - index))),
                }));
            return root;
        }

        // Route new triangles along the longest axis without repartitioning
        // survivors. Rebuild an overfull leaf or a skewed subtree locally.
        if let Some([l, r]) = old.children
            && n > 8
            && depth < 18
        {
            let a = self.parent.nodes[l];
            let b = self.parent.nodes[r];
            let axis = old.bounds.size().max_position();
            let center = |p: Bounds| p.min[axis] + p.max[axis];
            let split = (center(a.bounds) + center(b.bounds)) * 0.5;
            let mut mid = 0;
            for i in 0..added.len() {
                if center(tree.boxes[added[i] as usize]) < split {
                    added.swap(mid, i);
                    mid += 1;
                }
            }
            let left = self.prefix[a.end] - self.prefix[a.start] + mid;
            if left.min(n - left) * 8 >= n {
                self.counts.refit += 1;
                tree.nodes.push(old);
                let (lo, hi) = added.split_at_mut(mid);
                let i = self.visit(tree, l, r, lo, depth + 1);
                let j = self.visit(tree, r, limit, hi, depth + 1);
                tree.nodes[root] = Node {
                    start,
                    end: start + n,
                    children: Some([i, j]),
                    bounds: tree.nodes[i].bounds.merged(tree.nodes[j].bounds),
                };
                return root;
            }
        }
        tree.ids.extend_from_slice(live);
        tree.ids.extend_from_slice(added);
        if old.children.is_none() && n <= 8 && !live.is_empty() {
            self.counts.refit += 1;
        }
        tree.build(start, start + n)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn verify(mesh: &Mesh) {
        let index = mesh.checks.cut.get().unwrap();
        let fresh = Bvh::new(mesh);
        let scan = mesh.intersection_scan(DEFAULT_SCAN_BUDGET);
        assert_eq!(
            scan.reused_nodes + scan.refit_nodes + scan.built_nodes,
            index.nodes.len()
        );
        assert_eq!(index.boxes, fresh.boxes);
        let mut ids = index.ids.clone();
        ids.sort_unstable();
        assert!(ids.into_iter().eq(0..mesh.triangles().len() as u32));
        let mut stack = vec![(0, 0, mesh.triangles().len(), 0)];
        let mut seen = vec![false; index.nodes.len()];
        while let Some((i, lo, hi, depth)) = stack.pop() {
            let node = index.nodes[i];
            assert!(!seen[i] && depth <= 30 && lo < hi);
            seen[i] = true;
            assert_eq!((node.start, node.end), (lo, hi));
            let exact = index.ids[lo..hi]
                .iter()
                .map(|&id| fresh.boxes[id as usize])
                .reduce(Bounds::merged)
                .unwrap();
            assert_eq!(node.bounds, exact);
            if let Some([l, r]) = node.children {
                let mid = index.nodes[l].end;
                stack.push((r, mid, hi, depth + 1));
                stack.push((l, lo, mid, depth + 1));
            } else {
                assert!(hi - lo <= 8);
            }
        }
        assert!(seen.iter().all(|&v| v));
        let restored = Bvh {
            mesh,
            nodes: index.nodes.clone(),
            ids: index.ids.clone(),
            boxes: index.boxes.clone(),
        };
        let a = restored.scan_all(DEFAULT_SCAN_BUDGET);
        let b = fresh.scan_all(DEFAULT_SCAN_BUDGET);
        assert!(a.complete && b.complete && a.suspect_pairs == 0 && b.suspect_pairs == 0);
        assert_eq!(a.tested_pairs, b.tested_pairs);
        let topology = mesh.topology();
        assert_eq!(topology.report(), &mesh.inspect());
        if mesh.inspect().components > 1 {
            assert_eq!(topology.roots, mesh.component_report().1);
        }
        for (f, &tri) in mesh.triangles().iter().enumerate() {
            let mut t = tri;
            for offset in 0..3 {
                assert_eq!(index.edges.find(mesh, t), Some((3 * f + offset) as u32));
                t.rotate_left(1);
            }
        }
    }

    #[test]
    fn grow_prune_reindex_and_release_old_snapshots() {
        let cubes = (0..26)
            .map(|i| {
                cuboid(Point::ONE)
                    .unwrap()
                    .transformed(Transform::from_translation(Point::X * (2. * i as f64)))
                    .unwrap()
            })
            .collect::<Vec<_>>();
        let mut old = cubes[0].clone();
        old.check_intersections().unwrap();
        let mut reused = 0;
        for n in (2..=26).chain((2..26).rev()).chain([18, 19, 20, 20]) {
            let union = Mesh::compose(cubes[..n].iter()).unwrap();
            let mut faces = union.triangles().to_vec();
            let mut points = union.positions().to_vec();
            if n % 3 == 0 {
                points.reverse();
                for f in &mut faces {
                    *f = f.map(|v| points.len() as u32 - 1 - v);
                }
            }
            faces.rotate_left(n);
            for (i, t) in faces.iter_mut().enumerate() {
                t.rotate_left(i % 3);
            }
            let next = Mesh::new(points, faces).unwrap();
            let weak = Arc::downgrade(&old.checks);
            next.check_intersections_from(&old).unwrap();
            verify(&next);
            let scan = next.intersection_scan(DEFAULT_SCAN_BUDGET);
            if old.checks.cut.get().is_some() {
                assert_eq!(
                    scan.reused_edges,
                    old.inspect().edges.min(next.inspect().edges)
                );
                if scan.reused_nodes > 0 {
                    reused += 1;
                }
            }
            old = next;
            if n > 2 {
                assert!(weak.upgrade().is_none());
            }
        }
        assert!(reused > 30);
        let intruder = cuboid(Point::ONE)
            .unwrap()
            .transformed(Transform::from_translation(Point::new(24.4, 0.1, 0.2)))
            .unwrap();
        let bad = Mesh::compose([&old, &intruder]).unwrap();
        assert!(
            bad.check_intersections_from(&old)
                .unwrap_err()
                .contains("intersection")
        );
        assert!(bad.checks.cut.get().is_none());
        assert_eq!(
            bad.intersection_scan(DEFAULT_SCAN_BUDGET),
            Bvh::new(&bad).scan_all(DEFAULT_SCAN_BUDGET)
        );
        verify(&old);
    }

    #[test]
    fn topology_conflicts_and_budget_fallback_never_seed_an_index() {
        let first = cuboid(Point::ONE).unwrap();
        first.check_intersections().unwrap();
        let old = Mesh::new(first.positions().to_vec(), first.triangles().to_vec()).unwrap();
        old.check_intersections_from(&first).unwrap();
        let mut reversed = old.triangles().to_vec();
        reversed[2].swap(1, 2);
        let mut duplicate = old.triangles().to_vec();
        duplicate.push(duplicate[1]);
        for tris in [reversed, duplicate, old.triangles()[1..].to_vec()] {
            let bad = Mesh::new(old.positions().to_vec(), tris).unwrap();
            assert!(bad.check_intersections_from(&old).is_err());
            assert_eq!(&bad.inspect(), bad.topology().report());
            assert!(bad.checks.cut.get().is_none());
        }
        let large = sphere(1., 128, 68).unwrap();
        assert!(!EdgeIndex::eligible(&large));
        let test = Mesh::new(large.positions().to_vec(), large.triangles().to_vec()).unwrap();
        large.check_intersections().unwrap();
        test.check_intersections_from(&large).unwrap();
        assert!(test.checks.cut.get().is_none());
        assert_eq!(test.inspect(), large.inspect());
    }
}
