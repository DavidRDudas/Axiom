//! Bound the distance of every output patch to at least one field zero.
//! No claim of reverse coverage for features missed by all lattice samples.
use super::*;
use contour::Sampler;

pub(super) fn check(mesh: &Mesh, s: &mut Sampler<'_>, tol: f64) -> Result<Option<f64>> {
    let mut bound = 0f64;
    for &p in mesh.positions() {
        let r = s.eval(p)?.abs();
        s.stats.sampled_max_abs_field_m = s.stats.sampled_max_abs_field_m.max(r);
        if r > s.stats.lipschitz * tol {
            return Ok(None);
        }
    }
    for i in 0..mesh.triangles().len() {
        let tri = mesh.triangle_points(i);
        let n = (tri[1] - tri[0]).cross(tri[2] - tri[0]).normalize();
        let Some(d) = patch(s, tri, n, tol, 0)? else {
            return Ok(None);
        };
        bound = bound.max(d)
    }
    Ok(Some(bound))
}
fn patch(s: &mut Sampler<'_>, tri: [V; 3], n: V, tol: f64, depth: u32) -> Result<Option<f64>> {
    let [a, b, c] = tri;
    let p = (a + b + c) / 3.;
    let r = tri
        .iter()
        .map(|q| p.distance_squared(*q))
        .fold(0., f64::max)
        .sqrt();
    if r < tol {
        let value = s.eval(p)?;
        let d = value.abs();
        s.stats.sampled_max_abs_field_m = s.stats.sampled_max_abs_field_m.max(d);
        if d > s.stats.lipschitz * tol {
            return Ok(None);
        }
        if s.stats.metric == Metric::SignedDistance {
            if d + r <= tol {
                s.stats.verified_patches += 1;
                return Ok(Some(d + r));
            }
        } else {
            // Continuity and opposite signs give a zero within step of the centroid.
            let available = (tol - r) * (1. - 1e-9);
            let near = (1.15 * d).max(tol * 1e-4).min(available);
            let dir = if value < 0. { n } else { -n };
            for step in [near, available] {
                let x = s.eval(p + dir * step)?;
                if (x < 0.) != (value < 0.) {
                    s.stats.verified_patches += 1;
                    return Ok(Some(step + r));
                }
                if step == available {
                    break;
                }
            }
            if depth >= 2 {
                let g = s.normal(p, s.stats.pitch_m * 1e-4)?;
                let x = s.eval(p + g * available)?;
                let y = s.eval(p - g * available)?;
                if (x < 0.) != (y < 0.) {
                    s.stats.verified_patches += 1;
                    return Ok(Some(available + r));
                }
            }
        }
    }
    if depth >= 6 {
        s.stats.missed_probe = Some(p);
        return Ok(None);
    }
    let (ab, bc, ca) = ((a + b) * 0.5, (b + c) * 0.5, (c + a) * 0.5);
    let mut upper = 0f64;
    for part in [[a, ab, ca], [ab, b, bc], [ca, bc, c], [ab, bc, ca]] {
        let Some(d) = patch(s, part, n, tol, depth + 1)? else {
            return Ok(None);
        };
        upper = upper.max(d);
    }
    Ok(Some(upper))
}
