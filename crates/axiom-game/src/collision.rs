//! Convex outer approximations by supporting planes of a 26-DOP.
use super::*;
use glam::DMat3;
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Collision {
    None,
    Box,
    Convex,
    Compound,
    Mesh,
}
impl Collision {
    pub fn name(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Box => "box",
            Self::Convex => "convex",
            Self::Compound => "compound",
            Self::Mesh => "mesh",
        }
    }
}

fn dop(points: &[V], axis_only: bool) -> Result<Mesh> {
    let b = Bounds::of(points).unwrap();
    let center = (b.min + b.max) * 0.5;
    let span = b.size().max_element();
    let pts: Vec<_> = points.iter().map(|p| (*p - center) / span).collect();
    let mut planes = vec![];
    for x in -1..=1 {
        for y in -1..=1 {
            for z in -1..=1 {
                let a = V::new(x as f64, y as f64, z as f64);
                if a == V::ZERO || axis_only && a.length_squared() > 1. {
                    continue;
                }
                let n = a.normalize();
                let h = pts
                    .iter()
                    .map(|p| p.dot(n))
                    .fold(f64::NEG_INFINITY, f64::max);
                // L1 padding is equivalent to adding a small axis-aligned box.
                planes.push((n, h + 2e-5 * n.abs().element_sum()));
            }
        }
    }
    let mut verts = Vec::<V>::new();
    for (i, &(a, u)) in planes.iter().enumerate() {
        for (j, &(b, v)) in planes.iter().enumerate().take(i) {
            for &(c, w) in &planes[..j] {
                let m = DMat3::from_cols(a, b, c).transpose();
                if m.determinant().abs() < 1e-8 {
                    continue;
                }
                let p = m.inverse() * V::new(u, v, w);
                if planes.iter().all(|&(n, d)| n.dot(p) <= d + 1e-10)
                    && verts.iter().all(|&q| q.distance(p) > 1e-9)
                {
                    verts.push(p);
                }
            }
        }
    }
    let mut faces = vec![];
    for (n, d) in planes {
        let mut ring: Vec<_> = verts
            .iter()
            .enumerate()
            .filter_map(|(i, &p)| ((p.dot(n) - d).abs() < 1e-9).then_some(i as u32))
            .collect();
        if ring.len() < 3 {
            continue;
        }
        let mid = ring.iter().map(|&i| verts[i as usize]).sum::<V>() / ring.len() as f64;
        let x = n.any_orthonormal_vector();
        let y = n.cross(x);
        let angle = |i: u32| {
            let p = verts[i as usize] - mid;
            p.dot(y).atan2(p.dot(x))
        };
        ring.sort_by(|&a, &b| angle(a).total_cmp(&angle(b)));
        for i in 2..ring.len() {
            faces.push([ring[0], ring[i - 1], ring[i]]);
        }
    }
    let m = Mesh::new(verts.iter().map(|&p| p * span + center).collect(), faces)?;
    if !m.inspect().passes_basic_checks {
        return Err("convex proxy precision loss, try box collision".into());
    }
    m.check_intersections()?;
    Ok(m)
}
fn pieces(m: &Mesh, ids: &mut [usize], depth: usize, out: &mut Vec<Mesh>) -> Result<()> {
    let points: Vec<_> = ids.iter().flat_map(|&i| m.triangle_points(i)).collect();
    if depth == 0 || ids.len() <= 24 {
        out.push(dop(&points, false)?);
        return Ok(());
    }
    let axis = Bounds::of(&points).unwrap().size().max_position();
    let mid = ids.len() / 2;
    let key = |i: usize| {
        m.triangle_points(i)
            .into_iter()
            .map(|p| p[axis])
            .sum::<f64>()
    };
    ids.select_nth_unstable_by(mid, |&a, &b| key(a).total_cmp(&key(b)).then(a.cmp(&b)));
    pieces(m, &mut ids[..mid], depth - 1, out)?;
    pieces(m, &mut ids[mid..], depth - 1, out)
}

pub(super) fn build(parts: &[Part], kind: Collision) -> Result<Vec<Part>> {
    let mut result = vec![];
    for p in parts {
        let mut hulls = vec![];
        match kind {
            Collision::None => continue,
            Collision::Mesh => hulls.push(p.mesh.clone()),
            Collision::Box | Collision::Convex => {
                hulls.push(dop(p.mesh.positions(), kind == Collision::Box)?)
            }
            Collision::Compound => pieces(
                &p.mesh,
                &mut (0..p.mesh.triangles().len()).collect::<Vec<_>>(),
                2,
                &mut hulls,
            )?,
        }
        for (i, mesh) in hulls.into_iter().enumerate() {
            result.push(Part {
                name: format!("{}_{}_{i}", kind.name(), p.name),
                mesh,
            });
        }
    }
    Ok(result)
}

#[test]
fn supporting_planes_cover_source() {
    let part = Part {
        name: "ring".into(),
        mesh: axiom_geometry::torus(1., 0.35, 36, 16).unwrap(),
    };
    for mode in [Collision::Convex, Collision::Box, Collision::Compound] {
        let hulls = build(std::slice::from_ref(&part), mode).unwrap();
        let contains = |m: &Mesh, p: V| {
            (0..m.triangles().len()).all(|i| {
                let t = m.triangle_points(i);
                normal(t).dot(p - t[0]) < 1e-9
            })
        };
        for i in 0..part.mesh.triangles().len() {
            let tri = part.mesh.triangle_points(i);
            assert!(
                hulls
                    .iter()
                    .any(|h| tri.iter().all(|&p| contains(&h.mesh, p)))
            );
        }
    }
}
