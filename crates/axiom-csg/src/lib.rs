//! Validated floating point CSG. Inputs are required to be non-self-intersecting solids.
use axiom_geometry::{Bvh, DEFAULT_SCAN_BUDGET, FaceLabel, Mesh, Point, Result};
use boolmesh::prelude::*;
use serde::Serialize;
mod orthogonal;
mod prism;
mod rim;
pub use rim::{RimBlend, blend_path, blend_rim};

#[derive(Debug, Copy, Clone, Serialize, PartialEq, Eq)]
pub enum Operation {
    Union,
    Difference,
    Intersection,
}

#[derive(Clone, Debug, Serialize)]
pub struct Info {
    pub op: Operation,
    pub algorithm: &'static str,
    pub tolerance_m: f64,
    pub input_triangles: [usize; 2],
    pub output_triangles: usize,
    pub exact: bool,
}

#[derive(Debug)]
pub struct Output {
    pub mesh: Mesh,
    pub info: Info,
}

// Reuse one merge buffer for the operation. Only the distinct secondary
// contributors need storage in the output, including on later cuts.
fn attributed<const N: usize>(
    first: &FaceLabel,
    rest: [&FaceLabel; N],
    scratch: &mut Vec<u32>,
) -> FaceLabel {
    scratch.clear();
    scratch.extend_from_slice(&first.other_faces);
    for other in rest {
        if std::ptr::eq(first, other) {
            continue;
        }
        if other.face != first.face {
            scratch.push(other.face);
        }
        scratch.extend_from_slice(&other.other_faces);
    }
    scratch.sort_unstable();
    scratch.dedup();
    scratch.retain(|&f| f != first.face);
    FaceLabel {
        source: first.source.clone(),
        face: first.face,
        material: first.material,
        other_faces: scratch.to_vec(),
    }
}

/// Two regularized regions. They may meet on a line, so keep separate shells.
pub fn symmetric_difference(a: &Mesh, b: &Mesh) -> Result<[Output; 2]> {
    let a = a.clone().labeled("left");
    let b = b.clone().labeled("right");
    Ok([
        boolean(&a, &b, Operation::Difference)?,
        boolean(&b, &a, Operation::Difference)?,
    ])
}

fn backend(m: &Mesh, origin: Point, scale: f64, sign: f64) -> Result<Manifold> {
    let pos = m
        .positions()
        .iter()
        .flat_map(|p| ((*p - origin) / scale).to_array())
        .collect::<Vec<_>>();
    let idx = m
        .triangles()
        .iter()
        .flatten()
        .map(|&v| v as usize)
        .collect::<Vec<_>>();
    let attrs = (0..idx.len())
        .map(|i| sign * ((i / 3 + 1) as f64))
        .collect::<Vec<_>>();
    let data = Manifold::new_with_values(&pos, &idx, &attrs)?;
    if data.nf != m.triangles().len() || data.nv != m.positions().len() {
        return Err("normalization would change the input topology".into());
    }
    Ok(data)
}

// For a closed convex solid, all triangles bound supporting half-spaces.
// Require strict containment of the inner vertices, including at all facets.
// A failed or over-budget check simply leaves classification to the backend.
fn convex_contains(outer: &Mesh, inner: &Mesh) -> bool {
    use robust::{Coord3D, orient3d};
    let count = outer.positions().len() + inner.positions().len();
    if count.saturating_mul(outer.triangles().len()) > 8_000_000 {
        return false;
    }
    let coord = |p: Point| Coord3D {
        x: p.x,
        y: p.y,
        z: p.z,
    };
    // Avoid underflow in the adaptive expansion products.
    if outer
        .positions()
        .iter()
        .chain(inner.positions())
        .any(|p| p.to_array().iter().any(|&x| x != 0. && x.abs() < 1e-70))
    {
        return false;
    }
    outer.triangles().iter().all(|t| {
        let [a, b, c] = t.map(|i| coord(outer.positions()[i as usize]));
        outer
            .positions()
            .iter()
            .all(|&p| orient3d(a, b, c, coord(p)) >= 0.)
            && inner
                .positions()
                .iter()
                .all(|&p| orient3d(a, b, c, coord(p)) > 0.)
    })
}

/// An empty result represents the empty set. It cannot be exported as a solid.
pub fn boolean(a: &Mesh, b: &Mesh, op: Operation) -> Result<Output> {
    let (a, b) = (&a.clone().labeled("left"), &b.clone().labeled("right"));
    let counts = [a.triangles().len(), b.triangles().len()];
    if counts.iter().sum::<usize>() > 50000 || counts[0].saturating_mul(counts[1]) > 32_000_000 {
        return Err("CSG work budget exceeded, reduce segment counts".into());
    }
    for (id, m) in [("left", a), ("right", b)] {
        m.check_intersections()
            .map_err(|e| format!("{id} operand: {e}"))?;
        if !m.triangles().is_empty() && !m.inspect().passes_basic_checks {
            return Err(format!(
                "{id} input fails basic solid checks, inspect winding and closedness"
            ));
        }
    }
    let result = |mesh: Mesh, algorithm, tolerance_m| {
        let output_triangles = mesh.triangles().len();
        Output {
            mesh,
            info: Info {
                op,
                algorithm,
                tolerance_m,
                input_triangles: counts,
                output_triangles,
                exact: tolerance_m == 0.,
            },
        }
    };
    let empty = || Mesh::new(vec![], vec![]);
    if counts.contains(&0) || (a.positions() == b.positions() && a.triangles() == b.triangles()) {
        if op != Operation::Difference
            && !counts.contains(&0)
            && let Some(i) = a
                .labels()
                .unwrap()
                .iter()
                .zip(b.labels().unwrap())
                .position(|(x, y)| x.material != y.material)
        {
            return Err(format!(
                "coincident face {i} at {:?} has conflicting material slots, assign a common material before merging",
                a.triangle_points(i)[0]
            ));
        }
        let mesh = match op {
            Operation::Union if counts[0] == 0 => b.clone(),
            Operation::Union => a.clone(),
            Operation::Difference if counts[1] == 0 => a.clone(),
            Operation::Intersection if !counts.contains(&0) => a.clone(),
            _ => empty()?,
        };
        return Ok(result(mesh, "identity", 0.));
    }
    let (p, q) = (a.bounds().unwrap(), b.bounds().unwrap());
    // A shared boundary alone has no volume under regularized solid semantics.
    if op != Operation::Union && (p.max.cmple(q.min).any() || q.max.cmple(p.min).any()) {
        let mesh = if op == Operation::Intersection {
            empty()?
        } else {
            a.clone()
        };
        return Ok(result(mesh, "separated_interiors", 0.));
    }
    if p.max.cmplt(q.min).any() || q.max.cmplt(p.min).any() {
        let mesh = match op {
            Operation::Union => Mesh::compose([a, b])?,
            Operation::Difference => a.clone(),
            Operation::Intersection => empty()?,
        };
        return Ok(result(mesh, "disjoint_bounds", 0.));
    }
    if op == Operation::Intersection
        && let Some(mesh) = prism::cross::intersection(a, b, p, q)
    {
        return Ok(result(mesh, "crossed_prisms", 0.));
    }
    // An overlapping flange must cover the end section and extend beyond
    // exactly one end. The section proof checks actual rims, not just bounds.
    if op == Operation::Union {
        for (stock, head, s, t) in [(a, b, p, q), (b, a, q, p)] {
            for k in 0..3 {
                if !(0..3).all(|i| i == k || (t.min[i] <= s.min[i] && t.max[i] >= s.max[i])) {
                    continue;
                }
                let end = if t.min[k] < s.min[k] && t.max[k] > s.min[k] && t.max[k] < s.max[k] {
                    0
                } else if t.max[k] > s.max[k] && t.min[k] < s.max[k] && t.min[k] > s.min[k] {
                    1
                } else {
                    continue;
                };
                if let Some(mesh) = prism::stack::build(stock, head, k, Some(end)) {
                    return Ok(result(mesh, "prism_flange", 0.));
                }
            }
        }
    }
    // A straight through-cut requires strict clearance from all four side
    // bounds. Keep source order and certify each individual output.
    if op == Operation::Difference
        && let Some(k) = (0..3).find(|&k| {
            (0..3).all(|i| {
                if i == k {
                    q.min[i] < p.min[i] && q.max[i] > p.max[i]
                } else {
                    q.min[i] > p.min[i] && q.max[i] < p.max[i]
                }
            })
        })
    {
        if let Ok(Some(mesh)) = std::panic::catch_unwind(|| prism::difference(a, b, k)) {
            return Ok(result(mesh, "prism_through", 0.));
        }
        if let Some(mesh) = prism::stack::build(a, b, k, None) {
            return Ok(result(mesh, "prism_stack_bore", 0.));
        }
    }
    if op == Operation::Difference
        && let Ok(Some(mesh)) = std::panic::catch_unwind(|| prism::local::bore(a, b, q))
    {
        return Ok(result(mesh, "local_prism_bore", 0.));
    }
    if q.min.cmplt(p.min).all() && q.max.cmpgt(p.max).all() && convex_contains(b, a) {
        let mesh = match op {
            Operation::Difference => empty()?,
            Operation::Intersection => a.clone(),
            Operation::Union => b.clone(),
        };
        return Ok(result(mesh, "convex_containment", 0.));
    }
    if op != Operation::Difference
        && p.min.cmplt(q.min).all()
        && p.max.cmpgt(q.max).all()
        && convex_contains(a, b)
    {
        return Ok(result(
            if op == Operation::Union {
                a.clone()
            } else {
                b.clone()
            },
            "convex_containment",
            0.,
        ));
    }
    if let Some(mesh) = orthogonal::arrange(a, b, op) {
        return Ok(result(mesh, "orthogonal_cells", 0.));
    }
    if Bvh::new(a).surfaces_disjoint(&Bvh::new(b), DEFAULT_SCAN_BUDGET)? {
        let select = |m: &Mesh, other: &Mesh, right: bool| -> Result<Mesh> {
            let mut keep = vec![];
            for shell in m.shell_report(DEFAULT_SCAN_BUDGET)? {
                let inside =
                    other.contains_off_surface(m.triangle_points(shell.first_face as usize)[0]);
                let take = match op {
                    Operation::Intersection => inside,
                    Operation::Union => !inside,
                    Operation::Difference => inside == right,
                };
                if take {
                    keep.extend(
                        shell
                            .faces
                            .into_iter()
                            .map(|f| (f, right && op == Operation::Difference)),
                    )
                }
            }
            m.select_faces(keep)
        };
        let mesh = Mesh::compose([&select(a, b, false)?, &select(b, a, true)?])?;
        if op == Operation::Difference {
            mesh.check_intersections_from(a)?;
        } else {
            mesh.check_intersections()?;
        }
        return Ok(result(mesh, "separated_shells", 0.));
    }
    let min = p.min.min(q.min);
    let delta = p.max.max(q.max) - min;
    let scale = delta.max_element();
    let origin = min + delta * 0.5;
    let compute = || -> Result<(Mesh, f64)> {
        let left = backend(a, origin, scale, 1.)?;
        let right = backend(b, origin, scale, -1.)?;
        let method = match op {
            Operation::Union => OpType::Add,
            Operation::Difference => OpType::Subtract,
            Operation::Intersection => OpType::Intersect,
        };
        let out = compute_boolean(&left, &right, method)?;
        let tol = left.tol.max(right.tol) * scale;
        drop((left, right));
        if out.nf == 0 {
            return Ok((empty()?, tol));
        }
        let faces = out
            .hs
            .as_chunks::<3>()
            .0
            .iter()
            .map(|h| [0, 1, 2].map(|i| h[i].tail as u32))
            .collect();
        let vertices = out.ps.into_iter().map(|p| p * scale + origin).collect();
        let mut labels = Vec::with_capacity(out.nf);
        let mut scratch = Vec::new();
        for vals in out.vals.as_chunks::<3>().0 {
            let label = |v: f64| {
                let key = v.round();
                if key == 0. || !v.is_finite() || (v - key).abs() > 1e-5 {
                    return Err("invalid interpolated source");
                }
                let source = if key > 0. { a } else { b };
                source
                    .labels()
                    .unwrap()
                    .get(key.abs() as usize - 1)
                    .ok_or("invalid face provenance")
            };
            let tag = label(vals[0])?;
            let others = [label(vals[1])?, label(vals[2])?];
            for next in others {
                if tag.source != next.source || tag.material != next.material {
                    return Err(format!(
                        "mixed source or material at output face {}, split the coplanar group",
                        labels.len()
                    ));
                }
            }
            labels.push(attributed(tag, others, &mut scratch));
        }
        Ok((Mesh::new(vertices, faces)?.with_labels(labels)?, tol))
    };
    let (mesh, tol) = std::panic::catch_unwind(compute)
        .map_err(|_| "CSG backend aborted, check for tangencies or change tessellation")?
        .map_err(|e| {
            format!("CSG {op:?} near {origin:?}: {e}, inspect intersections or change tessellation")
        })?;
    if mesh.triangles().is_empty() {
        if op == Operation::Union {
            return Err("unexpected empty union".into());
        }
    } else {
        if op == Operation::Difference {
            mesh.check_intersections_from(a)?;
        } else {
            mesh.check_intersections()?;
        }
        let r = mesh.inspect();
        if !r.passes_basic_checks {
            return Err(format!(
                "CSG {op:?} failed topology checks near {:?}, inspect contact or change tessellation",
                r.first_problem_vertex
                    .map(|i| mesh.positions()[i as usize])
                    .unwrap_or(origin)
            ));
        }
    }
    Ok(result(mesh, "boolmesh_f64", tol))
}
