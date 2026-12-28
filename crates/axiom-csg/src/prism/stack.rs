//! Trim an end section against a wider flange, or cut a through bore
//! across changing sections. Every new coordinate comes from an input.
use super::*;
use axiom_geometry::{DEFAULT_SCAN_BUDGET, Triangle};

#[derive(Default)]
struct Builder {
    positions: Vec<Point>,
    faces: Vec<Triangle>,
    labels: Vec<FaceLabel>,
    scratch: Vec<u32>,
}
struct Transfer {
    ids: Vec<u32>,
    caps: Vec<usize>,
}
impl Builder {
    // Remove selected end caps and shorten the incident vertical walls.
    // A moved diagonal may cover either original triangle of its panel.
    fn copy(
        &mut self,
        m: &Mesh,
        k: usize,
        ends: [f64; 2],
        trim: [Option<f64>; 2],
        reverse: bool,
    ) -> Option<Transfer> {
        let mut ids = vec![u32::MAX; m.positions().len()];
        let mut caps = vec![NONE; ids.len()];
        let tags = m.labels()?;
        let mut uniform = [NONE; 2];
        let mut panels = Vec::new();
        let mut dirs = vec![NONE; ids.len()];
        for (f, &t) in m.triangles().iter().enumerate() {
            let points = t.map(|v| m.positions()[v as usize]);
            let h = points.map(|p| p[k]);
            let selected = |x| {
                ends.iter()
                    .position(|&e| e == x)
                    .filter(|&i| trim[i].is_some())
            };
            if h[0] == h[1] && h[1] == h[2] {
                if let Some(i) = selected(h[0]) {
                    if uniform[i] == NONE {
                        uniform[i] = f;
                    }
                    if !compatible(&tags[uniform[i]], &tags[f]) {
                        return None;
                    }
                    for v in t {
                        caps[v as usize] = f;
                    }
                    continue;
                }
            } else if h.iter().any(|&x| selected(x).is_some()) {
                let i = (0..3).find(|&i| h[i] == h[(i + 1) % 3])?;
                let (mut a, mut b) = (i, (i + 1) % 3);
                if h[a] > h[(i + 2) % 3] {
                    std::mem::swap(&mut a, &mut b);
                }
                dirs[t[a] as usize] = f;
                panels.push((self.faces.len(), f, t[a] as usize));
            }
            let mut face = t.map(|v| {
                let id = &mut ids[v as usize];
                if *id == u32::MAX {
                    *id = self.positions.len() as u32;
                    let mut p = m.positions()[v as usize];
                    if let Some(i) = selected(p[k]) {
                        p[k] = trim[i].unwrap();
                    }
                    self.positions.push(p);
                }
                *id
            });
            if reverse {
                face.swap(1, 2);
            }
            self.faces.push(face);
            self.labels.push(tags[f].clone());
        }
        let mut mates = vec![NONE; ids.len()];
        for &(_, f, _) in &panels {
            let tri = m.triangles()[f];
            let xyz = tri.map(|i| m.positions()[i as usize]);
            let i = (0..3).find(|&i| project(xyz[i], k) == project(xyz[(i + 1) % 3], k))?;
            let (a, b) = (tri[i] as usize, tri[(i + 1) % 3] as usize);
            mates[a] = b;
            mates[b] = a;
        }
        for (out, f, v) in panels {
            let other = tags.get(*dirs.get(mates[v])?)?;
            if !compatible(&tags[f], other) {
                return None;
            }
            self.labels[out] = crate::attributed(&tags[f], [other], &mut self.scratch);
        }
        Some(Transfer { ids, caps })
    }

    // Interleave the two rims in order. Misaligned, eccentric or uneven
    // sampling can fold this strip. Require strictly oriented triangles
    // and a complete independent layer proof before accepting it.
    fn bridge(
        &mut self,
        k: usize,
        upper: bool,
        cap: &Mesh,
        outer: &[(u32, usize)],
        inner: &[(u32, usize)],
    ) -> Option<()> {
        let tags = cap.labels()?;
        let (n, m) = (outer.len(), inner.len());
        let at = |i: usize| if i < n { outer[i] } else { inner[i - n] };
        for ids in strip(n, m, |i| project(self.positions[at(i).0 as usize], k))? {
            let verts = ids.map(at);
            let mut t = verts.map(|v| v.0);
            if !upper {
                t.swap(1, 2);
            }
            let [a, b, c] = verts.map(|v| &tags[v.1]);
            self.faces.push(t);
            self.labels
                .push(crate::attributed(a, [b, c], &mut self.scratch));
        }
        Some(())
    }
}

fn rim(src: &Transfer, section: &[[u32; 2]], end: usize) -> Option<Vec<(u32, usize)>> {
    section
        .iter()
        .map(|pair| {
            let v = pair[end] as usize;
            let (id, f) = (src.ids[v], src.caps[v]);
            (id != u32::MAX && f != NONE).then_some((id, f))
        })
        .collect()
}

fn inside(
    src: &Transfer,
    section: &[[u32; 2]],
    end: usize,
    cap: &Mesh,
    k: usize,
    layer: usize,
    positions: &[Point],
) -> Option<Vec<(u32, usize)>> {
    let bounds = cap.bounds()?;
    let levels = [bounds.min[k], bounds.max[k]];
    let ids = section.iter().map(|pair| src.ids[pair[end] as usize]);
    if ids.clone().any(|v| v as usize >= positions.len()) {
        return None;
    }
    let tags = locate(
        cap,
        k,
        levels,
        ids.clone().map(|id| project(positions[id as usize], k)),
    )?;
    Some(ids.zip(tags).map(|(id, t)| (id, t[layer])).collect())
}

pub(crate) fn build(a: &Mesh, b: &Mesh, k: usize, flange: Option<usize>) -> Option<Mesh> {
    if a.positions().len() + b.positions().len() > MAX_CORNERS
        || a.triangles().len().saturating_mul(b.positions().len()) > MAX_PAIRS
    {
        return None;
    }
    let sections = a.prism_sections(k)?;
    let tool = b.prism_sections(k)?;
    if tool.len() != 1 || (flange.is_none() && sections.len() == 1) {
        return None;
    }
    let ends = |m: &Mesh| m.bounds().map(|p| [p.min[k], p.max[k]]);
    let (p, q) = (ends(a)?, ends(b)?);
    let mut out = Builder::default();
    if let Some(end) = flange {
        let opposite = 1 - end;
        let section = if end == 0 {
            sections.first()?
        } else {
            sections.last()?
        };
        let join = q[opposite];
        let start = a.positions()[section[0][opposite] as usize][k];
        if (end == 0 && join >= start) || (end == 1 && join <= start) {
            return None;
        }
        let mut trim = [None; 2];
        trim[end] = Some(join);
        let stock = out.copy(a, k, p, trim, false)?;
        trim[end] = None;
        trim[opposite] = Some(join);
        let head = out.copy(b, k, q, trim, false)?;
        let outer = rim(&head, &tool[0], opposite)?;
        let inner = inside(&stock, section, end, b, k, opposite, &out.positions)?;
        out.bridge(k, opposite == 1, b, &outer, &inner)?;
    } else {
        let stock = out.copy(a, k, p, p.map(Some), false)?;
        let drill = out.copy(b, k, q, p.map(Some), true)?;
        for (end, section) in [sections.first()?, sections.last()?]
            .into_iter()
            .enumerate()
        {
            let outer = rim(&stock, section, end)?;
            let inner = inside(&drill, &tool[0], end, a, k, end, &out.positions)?;
            out.bridge(k, end == 1, a, &outer, &inner)?;
        }
    }
    let mesh = Mesh::new(out.positions, out.faces)
        .ok()?
        .with_labels(out.labels)
        .ok()?;
    let r = mesh.inspect();
    if !r.passes_basic_checks || r.components != 1 || r.genus != Some(i64::from(flange.is_none())) {
        return None;
    }
    if mesh.intersection_scan(DEFAULT_SCAN_BUDGET).certificate != Some("prism_layers") {
        return None;
    }
    mesh.check_intersections().ok()?;
    Some(mesh)
}
