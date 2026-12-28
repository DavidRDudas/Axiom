//! Reuse verified opposite half-edges. A partial or ambiguous patch is discarded.
use super::*;

// Both half-edge and vertex indices fit in 16 bits under this limit.
const LIMIT: usize = 16_384;
#[derive(Debug, Clone, Copy)]
pub(super) struct Edge {
    key: u32,
    forward: u16,
    backward: u16,
}
impl Edge {
    pub(super) fn halves(self) -> [u32; 2] {
        [self.forward as u32, self.backward as u32]
    }
}

#[derive(Debug)]
pub(crate) struct EdgeIndex(pub(super) Vec<Edge>);
pub(super) struct Patch {
    pub index: EdgeIndex,
    pub dirty: Vec<bool>,
}

fn key(a: u32, b: u32) -> u32 {
    (a.min(b) << 16) | a.max(b)
}

fn corners(mesh: &Mesh, h: u32) -> Triangle {
    let t = mesh.triangles[h as usize / 3];
    match h % 3 {
        0 => t,
        1 => [t[1], t[2], t[0]],
        _ => [t[2], t[0], t[1]],
    }
}

// The correspondence stores the new half-edge for corner zero of each old face.
fn remap(h: u32, map: &[u32]) -> Option<u32> {
    let dst = map[h as usize / 3];
    (dst != u32::MAX).then(|| dst - dst % 3 + (dst % 3 + h % 3) % 3)
}

impl EdgeIndex {
    pub(crate) fn eligible(mesh: &Mesh) -> bool {
        mesh.triangles.len() <= LIMIT && mesh.positions.len() <= 3 * LIMIT
    }

    // Look up one directed edge, then check its third vertex. No new face sort.
    pub(crate) fn find(&self, mesh: &Mesh, [a, b, c]: Triangle) -> Option<u32> {
        let i = self
            .0
            .binary_search_by_key(&key(a, b), |edge| edge.key)
            .ok()?;
        let edge = self.0[i];
        let h = if a < b { edge.forward } else { edge.backward } as u32;
        (corners(mesh, h)[2] == c).then_some(h)
    }

    pub(crate) fn prepare(
        mesh: &Mesh,
        prior: Option<(&Self, &[u32])>,
        kept: &[bool],
    ) -> Option<(Self, usize)> {
        if !Self::eligible(mesh) || mesh.triangles.is_empty() {
            return None;
        }
        let mut dirty = vec![false; mesh.positions.len()];
        let count = mesh.triangles.len();
        let mut pairs = Vec::with_capacity(3 * count / 2);
        let mut open = Vec::with_capacity(if prior.is_none() { 3 * count } else { 0 });
        let mut push = |h| {
            let [a, b, _] = corners(mesh, h);
            dirty[a as usize] = true;
            dirty[b as usize] = true;
            open.push(((key(a, b) as u64) << 32) | u64::from(h));
        };
        if let Some((index, map)) = prior {
            for &edge in &index.0 {
                match edge.halves().map(|h| remap(h, map)) {
                    [Some(h), Some(g)] => {
                        let [a, b, _] = corners(mesh, h);
                        let (ab, ba) = if a < b { (h, g) } else { (g, h) };
                        pairs.push(Edge {
                            key: key(a, b),
                            forward: ab as u16,
                            backward: ba as u16,
                        });
                    }
                    [Some(h), None] | [None, Some(h)] => push(h),
                    _ => {}
                }
            }
            // Compaction may change the lexicographic order of the old edges.
            if !pairs.is_sorted_by_key(|e| e.key) {
                pairs.sort_unstable_by_key(|e| e.key);
            }
        }
        let carried = pairs.len();
        for (f, _) in mesh.triangles.iter().enumerate() {
            if prior.is_none() || !kept[f] {
                for k in 0..3 {
                    push((3 * f + k) as u32);
                }
            }
        }
        open.sort_unstable();
        if 2 * carried + open.len() != 3 * count || open.len() % 2 != 0 {
            return None;
        }
        // Merge in reverse to avoid a second full edge buffer.
        let mut old = carried;
        let mut write = carried + open.len() / 2;
        pairs.resize(
            write,
            Edge {
                key: 0,
                forward: 0,
                backward: 0,
            },
        );
        let mut last = None;
        for chunk in open.rchunks_exact(2) {
            let k = (chunk[0] >> 32) as u32;
            if k != (chunk[1] >> 32) as u32 || last == Some(k) {
                return None;
            }
            last = Some(k);
            let (h, g) = (chunk[0] as u32, chunk[1] as u32);
            let [a, b, c] = corners(mesh, h);
            let [x, y, z] = corners(mesh, g);
            // Reject repeated vertices, winding conflicts and duplicate faces.
            if a == b || x != b || y != a || z == c {
                return None;
            }
            while old > 0 && pairs[old - 1].key > k {
                old -= 1;
                write -= 1;
                pairs[write] = pairs[old];
            }
            if old > 0 && pairs[old - 1].key == k {
                return None;
            }
            let (ab, ba) = if a < b { (h, g) } else { (g, h) };
            write -= 1;
            pairs[write] = Edge {
                key: k,
                forward: ab as u16,
                backward: ba as u16,
            };
        }
        let patch = Patch {
            index: Self(pairs),
            dirty,
        };
        if mesh.checks.topology.get().is_none() {
            let (report, mut roots) = mesh.analyze(None, Some(&patch));
            if !report.passes_basic_checks {
                return None;
            }
            if report.components <= 1 {
                roots = Vec::new();
            }
            let _ = mesh.checks.topology.set((report, roots));
        }
        Some((patch.index, carried))
    }
}
