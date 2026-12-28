use super::*;
mod patch;
pub(crate) mod regular;
mod rows;
mod small;
pub(crate) use patch::EdgeIndex;
use patch::Patch;

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Report {
    pub vertices: usize,
    pub edges: usize,
    pub triangles: usize,
    pub bounds: Option<Bounds>,
    pub area: f64,
    pub signed_volume: f64,
    pub components: usize,
    pub euler: i64,
    pub genus: Option<i64>,
    pub boundary_edges: usize,
    pub non_manifold_edges: usize,
    pub non_manifold_vertices: usize,
    pub inconsistent_edges: usize,
    pub duplicate_faces: usize,
    pub degenerate_faces: usize,
    pub unused_vertices: usize,
    pub watertight: bool,
    pub passes_basic_checks: bool,
    pub first_problem_vertex: Option<u32>,
}

struct Sets(Vec<u32>);
impl Sets {
    fn new(n: usize) -> Self {
        Self((0..n as u32).collect())
    }
    fn root(&mut self, mut i: u32) -> u32 {
        while self.0[i as usize] != i {
            let parent = self.0[i as usize];
            self.0[i as usize] = self.0[parent as usize];
            i = self.0[i as usize];
        }
        i
    }
    fn join(&mut self, a: u32, b: u32) {
        let i = self.root(a);
        let j = self.root(b);
        self.0[i as usize] = j;
    }
}

#[derive(Default)]
struct Sum {
    total: f64,
    residual: f64,
}
impl Sum {
    fn add(&mut self, x: f64) {
        let y = x - self.residual;
        let t = self.total + y;
        self.residual = (t - self.total) - y;
        self.total = t;
    }
}

/// Half-edge 3*f+k leaves corner k of triangle f. IDs are snapshot-local.
pub struct HalfEdges<'a> {
    mesh: &'a Mesh,
    pub(crate) roots: Vec<u32>,
    twins: Vec<Option<u32>>,
    report: Report,
}
impl HalfEdges<'_> {
    pub fn next(h: u32) -> u32 {
        if h % 3 == 2 { h - 2 } else { h + 1 }
    }
    pub fn twin(&self, h: u32) -> Option<u32> {
        self.twins.get(h as usize).copied().flatten()
    }
    pub fn origin(&self, h: u32) -> Option<u32> {
        self.mesh
            .triangles
            .get(h as usize / 3)
            .map(|t| t[h as usize % 3])
    }
    pub fn report(&self) -> &Report {
        &self.report
    }
    pub fn neighbors(&self, f: u32) -> impl Iterator<Item = u32> + '_ {
        (0..3).filter_map(move |i| self.twin(f.checked_mul(3)? + i).map(|h| h / 3))
    }
}

impl Mesh {
    pub fn inspect(&self) -> Report {
        self.component_report().0.clone()
    }
    // A single connected component needs no per-face root storage.
    pub(crate) fn component_report(&self) -> &(Report, Vec<u32>) {
        if self.checks.topology.get().is_none()
            && let Some(r) = (if let Some(&root) = self.checks.connected_root.get() {
                connected_report(self, root as usize)
            } else {
                regular::inspect(self)
                    .or_else(|| small::root(self).and_then(|root| connected_report(self, root)))
                    .or_else(|| rows::root(self).and_then(|root| connected_report(self, root)))
            })
        {
            let _ = self.checks.topology.set((r, vec![]));
        }
        // The compact edge pass checks opposite half-edges, duplicates and fans
        // in the same order as analyze. Fall through for full error diagnostics.
        if self.checks.topology.get().is_none() && EdgeIndex::eligible(self) {
            EdgeIndex::prepare(self, None, &[]);
        }
        self.checks.topology.get_or_init(|| {
            let (report, mut roots) = self.analyze(None, None);
            if report.components <= 1 {
                roots = Vec::new();
            }
            (report, roots)
        })
    }
    pub fn topology(&self) -> HalfEdges<'_> {
        let mut twins = vec![None; 3 * self.triangles.len()];
        let (report, roots) = self.analyze(Some(&mut twins), None);
        HalfEdges {
            mesh: self,
            roots,
            twins,
            report,
        }
    }
    // Inspection needs the same edge groups and fan checks, but no twin table.
    fn analyze(
        &self,
        mut twins: Option<&mut [Option<u32>]>,
        patch: Option<&Patch>,
    ) -> (Report, Vec<u32>) {
        let nv = self.positions.len();
        let nf = self.triangles.len();
        let capacity = if patch.is_some() { 0 } else { nf };
        let mut edges = Vec::with_capacity(3 * capacity);
        let mut faces = Vec::with_capacity(capacity);
        let mut bad = vec![false; nv];
        let mut first = None;
        let mut area = Sum::default();
        let mut degenerate = 0;
        for (f, &tri) in self.triangles.iter().enumerate() {
            let [a, b, c] = tri.map(|i| self.positions[i as usize]);
            let (double, collapsed) = measure_face(a, b, c);
            if collapsed {
                degenerate += 1;
                first.get_or_insert(tri[0]);
            }
            area.add(double * 0.5);
            if patch.is_some() {
                continue;
            }
            let mut key = tri;
            key.sort_unstable();
            faces.push(key);
            for k in 0..3 {
                let (i, j) = (tri[k], tri[(k + 1) % 3]);
                edges.push((i.min(j), i.max(j), (3 * f + k) as u32));
            }
        }
        faces.sort_unstable();
        let mut duplicates = 0;
        for pair in faces.windows(2) {
            if pair[0] == pair[1] {
                duplicates += 1;
                first.get_or_insert(pair[0][0]);
            }
        }
        drop(faces);
        let mut shells = Sets::new(nf);
        let mut fans = Sets::new(nf * 3);
        edges.sort_unstable();
        let origin = |h: u32| self.triangles[h as usize / 3][h as usize % 3];
        let next = HalfEdges::next;
        let (mut e, mut boundary, mut nonmanifold, mut winding) = (0, 0, 0, 0);
        if let Some(patch) = patch {
            // Traverse the same key and half-edge order as the full audit.
            // This preserves shell roots and the volume summation origin.
            for edge in &patch.index.0 {
                let [h, g] = edge.halves();
                shells.join(h.min(g) / 3, h.max(g) / 3);
                if patch.dirty[origin(h) as usize] {
                    fans.join(h, next(g));
                }
                if patch.dirty[origin(g) as usize] {
                    fans.join(next(h), g);
                }
            }
            e = patch.index.0.len();
        }
        for group in edges.chunk_by(|a, b| a.0 == b.0 && a.1 == b.1) {
            e += 1;
            let (i, j, h) = group[0];
            for &(_, _, g) in &group[1..] {
                shells.join(h / 3, g / 3);
            }
            match group.len() {
                1 => boundary += 1,
                2 => {
                    let g = group[1].2;
                    if origin(h) == origin(g) {
                        winding += 1;
                        fans.join(h, g);
                        fans.join(next(h), next(g));
                    } else {
                        if let Some(table) = &mut twins {
                            table[h as usize] = Some(g);
                            table[g as usize] = Some(h);
                        }
                        fans.join(h, next(g));
                        fans.join(next(h), g);
                        continue;
                    }
                }
                _ => {
                    nonmanifold += 1;
                    bad[i as usize] = true;
                    bad[j as usize] = true;
                }
            }
            first.get_or_insert(i);
        }
        drop(edges);
        let mut seen = vec![None; nv];
        for h in 0..(3 * nf) as u32 {
            let v = origin(h) as usize;
            if patch.is_some_and(|p| !p.dirty[v]) {
                seen[v] = Some(0);
                continue;
            }
            let root = fans.root(h);
            if *seen[v].get_or_insert(root) != root {
                bad[v] = true;
                first.get_or_insert(v as u32);
            }
        }
        let unused = seen.iter().filter(|v| v.is_none()).count();
        let bad_count = bad.iter().filter(|&&v| v).count();
        let mut volume = Sum::default();
        let mut components = 0;
        for (f, &tri) in self.triangles.iter().enumerate() {
            let root = shells.root(f as u32) as usize;
            shells.0[f] = root as u32;
            components += usize::from(f == root);
            // A local reference for each shell limits cancellation at large offsets.
            let reference = self.positions[self.triangles[root][0] as usize];
            let [a, b, c] = tri.map(|v| self.positions[v as usize] - reference);
            volume.add(a.dot(b.cross(c)) / 6.);
        }
        let euler = (nv - unused) as i64 - e as i64 + nf as i64;
        let closed =
            nf > 0 && boundary + nonmanifold + winding + bad_count + duplicates + degenerate == 0;
        let report = Report {
            vertices: nv,
            edges: e,
            triangles: nf,
            bounds: self.bounds(),
            area: area.total,
            signed_volume: volume.total,
            components,
            euler,
            genus: closed.then_some(components as i64 - euler / 2),
            boundary_edges: boundary,
            non_manifold_edges: nonmanifold,
            non_manifold_vertices: bad_count,
            inconsistent_edges: winding,
            duplicate_faces: duplicates,
            degenerate_faces: degenerate,
            unused_vertices: unused,
            watertight: closed,
            passes_basic_checks: closed && volume.total > 0. && unused == 0,
            first_problem_vertex: first,
        };
        (report, shells.0)
    }
}

// Shared measurement for proven, connected, closed index structures with
// no unused vertices. The caller supplies the full audit's reference face.
fn connected_report(mesh: &Mesh, root: usize) -> Option<Report> {
    let vertices = mesh.positions.len();
    let triangles = mesh.triangles.len();
    let origin = mesh.positions[mesh.triangles[root][0] as usize];
    let mut area = Sum::default();
    let mut volume = Sum::default();
    for &t in mesh.triangles.iter() {
        let [a, b, c] = t.map(|v| mesh.positions[v as usize]);
        let (double, collapsed) = measure_face(a, b, c);
        if collapsed {
            return None;
        }
        area.add(double * 0.5);
        volume.add((a - origin).dot((b - origin).cross(c - origin)) / 6.);
    }
    // The vertex measurements above must still succeed on every new set
    // of positions. A collapse falls through to full diagnostics instead.
    if mesh.checks.connected_root.get().is_none() {
        let _ = mesh.checks.connected_root.set(root as u32);
    }
    let euler = vertices as i64 - (triangles / 2) as i64;
    Some(Report {
        vertices,
        triangles,
        edges: 3 * triangles / 2,
        bounds: mesh.bounds(),
        area: area.total,
        signed_volume: volume.total,
        components: 1,
        euler,
        genus: Some(1 - euler / 2),
        boundary_edges: 0,
        non_manifold_edges: 0,
        non_manifold_vertices: 0,
        inconsistent_edges: 0,
        duplicate_faces: 0,
        degenerate_faces: 0,
        unused_vertices: 0,
        watertight: true,
        passes_basic_checks: volume.total > 0.,
        first_problem_vertex: None,
    })
}

fn measure_face(a: Point, b: Point, c: Point) -> (f64, bool) {
    let double = (b - a).cross(c - a).length();
    let longest = (a - b)
        .length_squared()
        .max((a - c).length_squared())
        .max((b - c).length_squared());
    (double, double <= 64. * f64::EPSILON * longest)
}

#[cfg(test)]
mod position_tests {
    use super::*;

    fn compare(mesh: &Mesh) {
        let fresh = Mesh::new(mesh.positions().to_vec(), mesh.triangles().to_vec()).unwrap();
        let full = fresh.topology().report().clone();
        assert_eq!(mesh.inspect(), full);
        assert_eq!(
            mesh.inspect().signed_volume.to_bits(),
            full.signed_volume.to_bits()
        );
        for budget in [1, DEFAULT_SCAN_BUDGET] {
            assert_eq!(
                mesh.intersection_scan(budget),
                fresh.intersection_scan(budget)
            );
        }
        assert_eq!(
            mesh.check_shells(DEFAULT_SCAN_BUDGET),
            fresh.check_shells(DEFAULT_SCAN_BUDGET)
        );
    }

    #[test]
    fn coordinates_inherit_only_the_index_proof() {
        for parent in [
            cuboid(Point::new(0.123, 0.31, 1.23)).unwrap(),
            torus(1., 0.17, 7, 6).unwrap(),
            torus(1., 0.17, 13, 9).unwrap(),
        ] {
            let original = parent.inspect();
            parent.check_intersections().unwrap();
            parent.check_shells(DEFAULT_SCAN_BUDGET).unwrap();
            let root = parent.checks.connected_root.get().copied().unwrap();
            let rounded = parent
                .with_positions(
                    parent
                        .positions()
                        .iter()
                        .map(|p| p.as_vec3().as_dvec3())
                        .collect(),
                )
                .unwrap();
            assert_eq!(rounded.checks.connected_root.get(), Some(&root));
            assert!(rounded.checks.topology.get().is_none());
            assert!(rounded.checks.intersections.get().is_none());
            assert!(rounded.checks.single_shell_volume.get().is_none());
            assert!(rounded.checks.cut.get().is_none());
            compare(&rounded);
            let flipped = rounded
                .with_positions(rounded.positions().iter().map(|p| -*p).collect())
                .unwrap();
            compare(&flipped);
            assert!(flipped.inspect().signed_volume < 0.);
            let mut changed = parent.positions().to_vec();
            let [a, b, _] = parent.triangles()[0];
            changed[a as usize] = changed[b as usize];
            let collapsed = rounded.with_positions(changed).unwrap();
            compare(&collapsed);
            assert!(collapsed.inspect().degenerate_faces > 0);
            assert_eq!(parent.inspect(), original);
        }
    }

    #[test]
    fn folded_positions_still_require_a_fresh_intersection_screen() {
        let parent = cuboid(Point::ONE).unwrap();
        parent.check_intersections().unwrap();
        parent.inspect();
        let mut positions = parent.positions().to_vec();
        // Push one corner through the interior of the opposite face.
        positions[0] = Point::new(0.1, 0.17, 0.75);
        let folded = parent.with_positions(positions).unwrap();
        assert!(folded.checks.connected_root.get().is_some());
        compare(&folded);
        assert!(folded.intersection_scan(DEFAULT_SCAN_BUDGET).suspect_pairs > 0);
        parent.check_intersections().unwrap();
    }

    #[test]
    fn unverified_or_edited_indices_never_inherit_a_proof() {
        let solid = cuboid(Point::ONE).unwrap();
        let p = solid.positions().to_vec();
        assert!(
            solid
                .with_positions(p.clone())
                .unwrap()
                .checks
                .connected_root
                .get()
                .is_none()
        );
        solid.inspect();
        assert!(solid.checks.connected_root.get().is_some());
        assert!(solid.with_positions(vec![Point::ZERO; 7]).is_err());
        assert!(solid.with_positions(vec![Point::NAN; 8]).is_err());
        let reflected = solid
            .transformed(Transform::from_scale(Point::new(-1., 1., 1.)))
            .unwrap();
        assert!(reflected.checks.connected_root.get().is_none());
        let open = Mesh::new(p.clone(), solid.triangles()[1..].to_vec()).unwrap();
        let multiple = Mesh::compose([&solid, &reflected]).unwrap();
        for m in [open, multiple] {
            m.inspect();
            let derived = m.with_positions(m.positions().to_vec()).unwrap();
            assert!(derived.checks.connected_root.get().is_none());
            compare(&derived);
        }
    }
}
