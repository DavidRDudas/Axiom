//! Continuous separating-axis tests for piecewise translating triangle solids.
use super::*;
use axiom_geometry::{Bvh, Mesh};
use serde::Serialize;

#[derive(Debug, Serialize)]
pub struct Sweep {
    pub a: String,
    pub b: String,
    pub start_s: f64,
    pub end_s: f64,
    pub first_contact_s: Option<f64>,
    pub initial_overlap_or_touch: bool,
    pub faces: Option<[usize; 2]>,
    pub segments_tested: usize,
    pub work: usize,
}

fn spend(left: &mut usize, n: usize) -> Result<()> {
    *left = left
        .checked_sub(n)
        .ok_or("continuous sweep budget exceeded")?;
    Ok(())
}

fn triangle(m: &Mesh, i: usize) -> [V; 3] {
    m.triangles()[i].map(|k| m.positions()[k as usize])
}
fn edges([a, b, c]: [V; 3]) -> [V; 3] {
    [b - a, c - b, a - c]
}

// In the frame of B the projected interval of A moves at constant velocity.
// Intersect all admissible time intervals, including in-plane normals for coplanarity.
fn entry(a: [V; 3], b: [V; 3], delta: V, pad: f64, mut exit: f64) -> Option<f64> {
    let ea = edges(a);
    let eb = edges(b);
    let na = ea[0].cross(ea[1]);
    let nb = eb[0].cross(eb[1]);
    let mut enter = 0f64;
    for axis in [na, nb]
        .into_iter()
        .chain(ea.into_iter().flat_map(|x| eb.map(|y| x.cross(y))))
        .chain(ea.map(|x| na.cross(x)))
        .chain(eb.map(|y| nb.cross(y)))
    {
        let Some(n) = axis.try_normalize() else {
            continue;
        };
        let interval = |p: [V; 3]| {
            let v = V::from(p.map(|x| n.dot(x)));
            (v.min_element(), v.max_element())
        };
        let (lo, hi) = interval(a);
        let (low, high) = interval(b);
        let v = delta.dot(n);
        let min = low - hi - pad;
        let max = high - lo + pad;
        if v == 0. {
            if min > 0. || max < 0. {
                return None;
            }
        } else {
            let (u, w) = (min / v, max / v);
            enter = enter.max(u.min(w));
            exit = exit.min(u.max(w));
            if enter > exit {
                return None;
            }
        }
    }
    Some(enter)
}

fn segment(a: &Mesh, b: &Mesh, delta: V, left: &mut usize) -> Result<Option<(f64, [usize; 2])>> {
    let mut best = None;
    let mut end = 1.;
    let scale = [a, b]
        .into_iter()
        .flat_map(|m| m.positions())
        .map(|p| p.abs().max_element())
        .fold(delta.abs().max_element(), f64::max);
    let pad = 256. * f64::EPSILON * scale.max(1.);
    if pad > 1e-8 {
        return Err("sweep precision exceeds 10 nm, recenter the model".into());
    }
    let eps = V::splat(pad);
    for i in 0..a.triangles().len() {
        spend(left, b.triangles().len())?;
        let p = triangle(a, i);
        let lo = p[0].min(p[1]).min(p[2]) + delta.min(V::ZERO) - eps;
        let hi = p[0].max(p[1]).max(p[2]) + delta.max(V::ZERO) + eps;
        for j in 0..b.triangles().len() {
            let q = triangle(b, j);
            if q[0].min(q[1]).min(q[2]).cmpgt(hi).any() || q[0].max(q[1]).max(q[2]).cmplt(lo).any()
            {
                continue;
            }
            spend(left, 17)?;
            if let Some(t) = entry(p, q, delta, pad, end)
                && (best.is_none() || t < end)
            {
                end = t;
                best = Some((t, [i, j]));
            }
        }
    }
    Ok(best)
}

impl Timeline<'_> {
    /// Earliest contact of two closed solids, over all linear pieces of both paths.
    pub fn sweep(&self, a: &str, b: &str, start: f64, end: f64, budget: usize) -> Result<Sweep> {
        if a == b || !(0. <= start && start < end && end <= self.duration) {
            return Err("sweep needs distinct names and an increasing interval inside clip".into());
        }
        let mut left = budget;
        let mut knots = vec![start, end];
        let mut ids = vec![];
        for name in [a, b] {
            let id = self
                .parts
                .iter()
                .position(|p| p.name == name)
                .ok_or_else(|| format!("unknown sweep part '{name}'"))?;
            if self.skin(name).is_some() {
                return Err("continuous sweep excludes skinned meshes".into());
            }
            let m = &self.parts[id].mesh;
            spend(&mut left, m.positions().len() + m.triangles().len())?;
            if !m.inspect().passes_basic_checks {
                return Err(format!("expected a closed solid '{name}'"));
            }
            m.check_intersections()?;
            let mut owner = self.owner[id];
            while let Some(i) = owner {
                let joint = &self.joints[i];
                if joint.kind != Kind::Slider || self.loops.iter().any(|l| l.output == i) {
                    return Err(
                        "continuous mesh sweep supports piecewise linear slider chains only".into(),
                    );
                }
                knots.extend(
                    joint
                        .keys
                        .iter()
                        .map(|k| k[0])
                        .filter(|&s| s > start && s < end),
                );
                owner = joint.parent;
            }
            ids.push(id);
        }
        knots.sort_by(f64::total_cmp);
        knots.dedup();
        let mut report = Sweep {
            a: a.into(),
            b: b.into(),
            start_s: start,
            end_s: end,
            first_contact_s: None,
            initial_overlap_or_touch: false,
            faces: None,
            segments_tested: 0,
            work: 0,
        };
        let positions = |t| -> Result<_> {
            let frames = self.frames(t)?;
            Ok([0, 1].map(|k| self.owner[ids[k]].map_or(V::ZERO, |j| frames[j].translation)))
        };
        let mut prev = positions(start)?;
        for t in knots.windows(2) {
            spend(&mut left, self.joints.len())?;
            let next = positions(t[1])?;
            let posed = |i: usize, offset| {
                self.parts[ids[i]]
                    .mesh
                    .transformed(Transform::from_translation(offset))
            };
            let x = posed(0, prev[0])?;
            let y = posed(1, prev[1])?;
            spend(&mut left, x.positions().len() + y.positions().len())?;
            if t[0] == start {
                let q = Bvh::new(&x).proximity(&Bvh::new(&y), left)?;
                spend(&mut left, q.work)?;
                if q.solid_distance_m == 0. {
                    report.first_contact_s = Some(start);
                    report.initial_overlap_or_touch = true;
                    break;
                }
            }
            let delta = (next[0] - prev[0]) - (next[1] - prev[1]);
            report.segments_tested += 1;
            if delta != V::ZERO
                && let Some((u, faces)) = segment(&x, &y, delta, &mut left)?
            {
                report.first_contact_s = Some(t[0] + (t[1] - t[0]) * u);
                report.faces = Some(faces);
                break;
            }
            prev = next;
        }
        report.work = budget - left;
        Ok(report)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sliding_coplanar_faces_need_in_plane_axes() {
        let t = [V::ZERO, V::X, V::Y];
        let other = t.map(|p| p + 2. * V::X);
        assert_eq!(entry(t, other, V::X * 2., 0., 1.), Some(0.5));
        assert_eq!(entry(t, other, V::Y, 0., 1.), None);
    }
}
