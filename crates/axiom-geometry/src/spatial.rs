//! Median-split triangle BVH and adaptive orientation tests.
use super::*;
mod cells;
mod drilled;
mod layers;
mod proximity;
mod radial;
mod ray;
mod refit;
mod reuse;
pub use proximity::{DistanceIndex, Proximity};
pub(super) use refit::CutIndex;

pub const DEFAULT_SCAN_BUDGET: usize = 200_000_000;

impl Mesh {
    /// Full adjacency-aware screen. Requests with a custom budget run independently,
    /// including their own partial counts and first-witness traversal order.
    pub fn intersection_scan(&self, budget: usize) -> IntersectionScan {
        let scan = || Bvh::new(self).scan_all(budget);
        if budget == DEFAULT_SCAN_BUDGET {
            self.checks
                .intersections
                .get_or_init(|| {
                    radial::certify(self)
                        .or_else(|| layers::certify(self))
                        .or_else(|| drilled::certify(self))
                        .or_else(|| cells::certify(self))
                        .unwrap_or_else(scan)
                })
                .clone()
        } else {
            scan()
        }
    }
    pub fn check_intersections(&self) -> Result<()> {
        self.intersection_scan(DEFAULT_SCAN_BUDGET)
            .require_clean()?;
        if !self.triangles.is_empty() {
            self.check_shells(DEFAULT_SCAN_BUDGET)?;
        }
        Ok(())
    }
}

impl IntersectionScan {
    fn require_clean(&self) -> Result<()> {
        if let Some(pair) = self.first_pair {
            return Err(format!(
                "possible intersection between triangles {pair:?} in {:?}, inspect overlaps or use a union",
                self.first_region
            ));
        }
        if !self.complete {
            return Err("intersection analysis exhausted its budget".into());
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Default)]
pub struct IntersectionScan {
    pub complete: bool,
    pub budget: usize,
    pub work: usize,
    /// Only pairs that reached the predicates on this scan.
    pub tested_pairs: usize,
    /// Alternative complete screen. Work counts faces for radial projection.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub certificate: Option<&'static str>,
    /// These faces inherit mutual clearance, but are still targets of changed faces.
    #[serde(skip_serializing_if = "is_zero")]
    pub reused_faces: usize,
    /// Unchanged, already paired manifold edges transferred to this result.
    #[serde(skip_serializing_if = "is_zero")]
    pub reused_edges: usize,
    /// Nodes whose entire subtree kept its partition and bounds.
    #[serde(skip_serializing_if = "is_zero")]
    pub reused_nodes: usize,
    #[serde(skip_serializing_if = "is_zero")]
    pub refit_nodes: usize,
    #[serde(skip_serializing_if = "is_zero")]
    pub built_nodes: usize,
    pub suspect_pairs: usize,
    pub first_pair: Option<[u32; 2]>,
    pub first_region: Option<Bounds>,
}

fn is_zero(count: &usize) -> bool {
    *count == 0
}

impl Bounds {
    pub fn overlaps(self, other: Self) -> bool {
        self.min.cmple(other.max).all() && other.min.cmple(self.max).all()
    }
    fn merged(self, b: Self) -> Self {
        Self {
            min: self.min.min(b.min),
            max: self.max.max(b.max),
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct Node {
    bounds: Bounds,
    start: usize,
    end: usize,
    children: Option<[usize; 2]>,
}
pub struct Bvh<'m> {
    mesh: &'m Mesh,
    nodes: Vec<Node>,
    ids: Vec<u32>,
    boxes: Vec<Bounds>,
}

impl<'m> Bvh<'m> {
    pub fn new(mesh: &'m Mesh) -> Self {
        let boxes = mesh
            .triangles
            .iter()
            .map(|t| Bounds::of(&t.map(|i| mesh.positions[i as usize])).unwrap())
            .collect();
        let n = mesh.triangles.len();
        let mut b = Self {
            mesh,
            nodes: vec![],
            ids: (0..n as u32).collect(),
            boxes,
        };
        if n != 0 {
            b.build(0, n);
        }
        b
    }
    fn build(&mut self, start: usize, end: usize) -> usize {
        let ids = &mut self.ids[start..end];
        let bounds = ids
            .iter()
            .map(|&i| self.boxes[i as usize])
            .reduce(Bounds::merged)
            .unwrap();
        let index = self.nodes.len();
        self.nodes.push(Node {
            bounds,
            start,
            end,
            children: None,
        });
        if ids.len() > 8 {
            let axis = bounds.size().max_position();
            let mid = ids.len() / 2;
            let key = |i: u32| {
                let b = self.boxes[i as usize];
                b.min[axis] + b.max[axis]
            };
            ids.select_nth_unstable_by(mid, |&a, &b| key(a).total_cmp(&key(b)).then(a.cmp(&b)));
            let left = self.build(start, start + mid);
            let right = self.build(start + mid, end);
            self.nodes[index].children = Some([left, right]);
        }
        index
    }

    /// Skip pairs sharing any vertex index. Budget counts node visits and leaf candidates.
    pub fn scan_non_adjacent(&self, budget: usize) -> IntersectionScan {
        self.scan::<false>(budget, false, &[])
    }
    pub fn scan_all(&self, budget: usize) -> IntersectionScan {
        self.scan::<false>(budget, true, &[])
    }
    fn scan<const REUSE: bool>(
        &self,
        budget: usize,
        adjacent: bool,
        retained: &[bool],
    ) -> IntersectionScan {
        let mut scan = IntersectionScan {
            budget,
            reused_faces: retained.iter().filter(|&&v| v).count(),
            ..Default::default()
        };
        let mut stack = Vec::new();
        for (id, &bounds) in self.boxes.iter().enumerate() {
            if REUSE && retained[id] {
                continue;
            }
            let a = self.mesh.triangles[id];
            stack.push(0);
            while let Some(i) = stack.pop() {
                if scan.work == budget {
                    return scan;
                }
                scan.work += 1;
                let node = &self.nodes[i];
                if !node.bounds.overlaps(bounds) {
                    continue;
                }
                if let Some(kids) = node.children {
                    stack.extend(kids);
                    continue;
                }
                for &other in &self.ids[node.start..node.end] {
                    if scan.work == budget {
                        return scan;
                    }
                    scan.work += 1;
                    let j = other as usize;
                    // A retained face never initiates a query. Test changed/retained
                    // pairs even when the retained face has a smaller index.
                    if (j <= id && !(REUSE && retained[j])) || !self.boxes[j].overlaps(bounds) {
                        continue;
                    }
                    let b = self.mesh.triangles[j];
                    let (a, b) = if REUSE && j < id { (b, a) } else { (a, b) };
                    let shared = a.iter().any(|v| b.contains(v));
                    if shared && !adjacent {
                        continue;
                    }
                    scan.tested_pairs += 1;
                    let point = |v: u32| self.mesh.positions[v as usize];
                    if if shared {
                        predicate::adjacent_overlap(self.mesh, a, b)
                    } else {
                        predicate::intersect(a.map(point), b.map(point))
                    } {
                        scan.suspect_pairs += 1;
                        scan.first_pair
                            .get_or_insert([id.min(j) as u32, id.max(j) as u32]);
                        scan.first_region.get_or_insert(Bounds {
                            min: bounds.min.max(self.boxes[j].min),
                            max: bounds.max.min(self.boxes[j].max),
                        });
                    }
                }
            }
        }
        scan.complete = true;
        scan
    }
}

#[test]
fn intersections_and_budget() {
    let m = cuboid(Point::ONE).unwrap();
    let b = m
        .transformed(Transform::from_translation(Point::splat(0.5)))
        .unwrap();
    let combined = Mesh::compose([&m, &b]).unwrap();
    let tree = Bvh::new(&combined);
    assert!(!tree.scan_non_adjacent(1).complete);
    let report = tree.scan_non_adjacent(5000);
    assert!(report.complete && report.suspect_pairs > 0 && report.first_pair.is_some());
    let a = [Point::ZERO, Point::X, Point::Y];
    assert!(predicate::intersect(a, a));
    assert!(!predicate::intersect(
        a,
        a.map(|p| p + 0.6 * (Point::X + Point::Y))
    ));
    let t = torus(1., 0.12, 36, 16).unwrap();
    let r = Bvh::new(&t).scan_non_adjacent(1_000_000);
    assert!(r.complete && r.suspect_pairs == 0);
}
