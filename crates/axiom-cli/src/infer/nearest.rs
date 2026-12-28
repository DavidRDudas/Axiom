//! Exact nearest observation on a balanced 3D k-d tree.
//! Equal distances keep the first point in component traversal order.
use axiom_geometry::Point;

struct Node {
    point: Point,
    index: usize,
    axis: usize,
}
pub(super) struct Index(Vec<Node>);

impl Index {
    pub(super) fn new(points: &[Point]) -> Self {
        fn build(nodes: &mut [Node]) {
            if nodes.is_empty() {
                return;
            }
            let mut lo = nodes[0].point;
            let mut hi = lo;
            for n in nodes.iter() {
                lo = lo.min(n.point);
                hi = hi.max(n.point);
            }
            let axis = (hi - lo).max_position();
            let (left, node, right) = nodes.select_nth_unstable_by(nodes.len() / 2, |a, b| {
                a.point[axis]
                    .total_cmp(&b.point[axis])
                    .then(a.index.cmp(&b.index))
            });
            node.axis = axis;
            build(left);
            build(right);
        }
        let mut nodes: Vec<_> = points
            .iter()
            .enumerate()
            .map(|(index, &point)| Node {
                point,
                index,
                axis: 0,
            })
            .collect();
        build(&mut nodes);
        Self(nodes)
    }

    pub(super) fn query(&self, center: Point, remaining: usize) -> Option<(Point, f64, usize)> {
        struct Search {
            center: Point,
            remaining: usize,
            best: (f64, usize),
            point: Point,
        }
        impl Search {
            fn visit(&mut self, nodes: &[Node]) -> Option<()> {
                if nodes.is_empty() {
                    return Some(());
                }
                self.remaining = self.remaining.checked_sub(1)?;
                let (low, other) = nodes.split_at(nodes.len() / 2);
                let (mid, high) = other.split_first()?;
                let key = (mid.point.distance_squared(self.center), mid.index);
                if key < self.best {
                    self.point = mid.point;
                    self.best = key;
                }
                let delta = self.center[mid.axis] - mid.point[mid.axis];
                let (near, far) = if delta < 0. { (low, high) } else { (high, low) };
                self.visit(near)?;
                // Equality matters: a tied point on the opposite side can
                // own an earlier index and change the triangle bound.
                if delta * delta <= self.best.0 {
                    self.visit(far)?
                }
                Some(())
            }
        }
        if self.0.is_empty() {
            return None;
        }
        let mut search = Search {
            center,
            remaining,
            best: (f64::INFINITY, usize::MAX),
            point: Point::ZERO,
        };
        search.visit(&self.0)?;
        Some((search.point, search.best.0, remaining - search.remaining))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn verify(pts: &[Point], queries: &[Point]) {
        let tree = Index::new(pts);
        for &q in queries {
            let (mut nearest, mut best) = (pts[0], f64::INFINITY);
            for &p in pts {
                let d = p.distance_squared(q);
                if d < best {
                    best = d;
                    nearest = p
                }
            }
            let (p, d, n) = tree.query(q, pts.len()).unwrap();
            assert_eq!((p, d), (nearest, best));
            assert_eq!(tree.query(q, n), Some((p, d, n)));
            assert!(tree.query(q, n - 1).is_none());
        }
    }
    #[test]
    fn nearest_matches_direct_scan_with_ties_duplicates_and_budget_exhaustion() {
        let mut state = 31u32;
        let mut next = || {
            state = state.wrapping_mul(1664525).wrapping_add(1013904223);
            (state % 257) as f64 / 128. - 1.
        };
        let mut sample = || Point::new(next(), next(), next());
        let points: Vec<_> = (0..4096).map(|_| sample()).collect();
        let queries: Vec<_> = (0..128).map(|_| sample()).collect();
        verify(&points, &queries);
        verify(
            &[Point::X, -Point::X, Point::Y, -Point::Y, Point::X],
            &[Point::ZERO, Point::X, Point::Z],
        );
        verify(&[Point::Y; 65], &[Point::Y, Point::ZERO]);
    }
}
