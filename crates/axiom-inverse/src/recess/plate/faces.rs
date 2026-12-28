//! Fit one dominant outward plane per eye, then six opposing stock faces.
//! Camera axes need only point approximately at a shared interior location.
use super::*;

pub(super) struct Stock {
    pub frame: DMat3,
    pub center: V,
    pub half: V,
    pub support: [[usize; 2]; 3],
    pub tilt_deg: f64,
}
struct Plane {
    normal: V,
    points: Vec<V>,
    facing: V,
}

fn plane(pts: &[V], forward: V, focus: V, t: f64) -> Option<Plane> {
    if pts.len() < 48 {
        return None;
    }
    let mut seed = 17u32;
    let mut sample = || {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        pts[seed as usize % pts.len()]
    };
    let mut best = 0;
    let mut result = None;
    for _ in 0..128 {
        let a = sample();
        let Some(mut axis) = (sample() - a).cross(sample() - a).try_normalize() else {
            continue;
        };
        if axis.dot(forward) > 0. {
            axis = -axis
        }
        if axis.dot(forward) > -0.88 || axis.dot(a - focus) < 3. * t {
            continue;
        }
        let score = pts.iter().filter(|p| axis.dot(**p - a).abs() <= t).count();
        if score > best {
            best = score;
            result = Some((axis, a))
        }
    }
    let (mut normal, mut center) = result?;
    let mut points = Vec::new();
    for _ in 0..3 {
        points = pts
            .iter()
            .copied()
            .filter(|p| normal.dot(*p - center).abs() <= t)
            .collect();
        if points.len() < 48 {
            return None;
        }
        let [(small, n), (middle, _), (large, _)] =
            orientation::axes(orientation::covariance(&points));
        if middle < large * 0.005 || small > middle * 0.02 {
            return None;
        }
        normal = n * (-n.dot(forward)).signum();
        center = points.iter().sum::<V>() / points.len() as f64;
    }
    if normal.dot(forward) > -0.88 || normal.dot(center - focus) < 3. * t {
        return None;
    }
    Some(Plane {
        normal,
        points,
        facing: -forward,
    })
}
pub(super) fn stock(scan: &Scan, t: f64) -> Result<Stock> {
    let mut cameras = scan.cameras.clone();
    cameras.sort_by(|a, b| order(&a.0, &b.0));
    if cameras.len() < 6 || cameras.windows(2).any(|w| w[0].0 == w[1].0) {
        return Err("need distinct cameras covering six faces".into());
    }
    // Closest least-squares point to all the optical axes.
    let mut a = DMat3::ZERO;
    let mut b = V::ZERO;
    for &(eye, f) in &cameras {
        let p = DMat3::IDENTITY - DMat3::from_cols(f * f.x, f * f.y, f * f.z);
        a += p;
        b += p * eye;
    }
    if a.determinant() <= 1e-4 {
        return Err("no common interior focus".into());
    }
    let focus = a.inverse() * b;
    let mut planes = Vec::new();
    for (eye, forward) in cameras {
        let p: Vec<_> = scan
            .pixels
            .iter()
            // A back screen may occupy most of an edge-on view. Vote
            // from the camera side of the common focus only.
            .filter(|v| v.eye == eye && (v.p - focus).dot(forward) < 0.)
            .map(|v| v.p)
            .collect();
        if let Some(face) = plane(&p, forward, focus, t) {
            planes.push(face)
        }
    }
    planes.sort_by_key(|a| std::cmp::Reverse(a.points.len()));
    let mut families: Vec<V> = Vec::new();
    for p in &planes {
        if let Some(n) = families
            .iter_mut()
            .find(|x| x.normalize().dot(p.normal).abs() > 0.998)
        {
            *n += p.normal * p.normal.dot(*n).signum();
        } else if families
            .iter()
            .all(|x| x.normalize().dot(p.normal).abs() < 0.06)
        {
            families.push(p.normal);
        }
    }
    if families.len() != 3 {
        return Err("need three orthogonal plane families".into());
    }
    let normal = |i: usize| {
        let n = families[i].normalize();
        let k = (0..3)
            .max_by(|&i, &j| n[i].abs().total_cmp(&n[j].abs()))
            .unwrap();
        n * n[k].signum()
    };
    let mut axes = [normal(0), normal(1), normal(2)];
    let bands = |axis: V| -> Result<[Vec<f64>; 2]> {
        let mut h: [Vec<_>; 2] = Default::default();
        for p in &planes {
            let dot = p.normal.dot(axis);
            if dot.abs() > 0.998 {
                h[usize::from(dot > 0.)].extend(p.points.iter().map(|q| axis.dot(*q)));
            }
        }
        if h.iter().any(|v| v.len() < 48) {
            return Err("missing opposing face support".into());
        }
        Ok(h)
    };
    let mut widths = [0.; 3];
    for (i, &n) in axes.iter().enumerate() {
        let [a, b] = bands(n)?;
        widths[i] = median(b) - median(a);
    }
    let mut indices = [0, 1, 2];
    indices.sort_by(|&i, &j| widths[i].total_cmp(&widths[j]));
    let [thin, short, long] = indices;
    if widths[thin] < 10. * t || widths[short] < 1.3 * widths[thin] {
        return Err("need a distinct plate thickness with opposing planes".into());
    }
    let y = axes[thin];
    let z = axes[long].cross(y).normalize();
    axes = [y.cross(z), y, z];
    let frame = DMat3::from_cols(axes[0], y, z);
    let mut center = V::ZERO;
    let mut half = V::ZERO;
    let mut support = [[0; 2]; 3];
    for (i, n) in axes.into_iter().enumerate() {
        let mut heights = [0.; 2];
        for (s, values) in bands(n)?.into_iter().enumerate() {
            let h = median(values.clone());
            let good = values.iter().filter(|v| (**v - h).abs() <= t).count();
            if good * 10 < values.len() * 9 {
                return Err("inconsistent parallel stock planes".into());
            }
            heights[s] = h;
            support[i][s] = good;
        }
        center += n * ((heights[1] + heights[0]) * 0.5);
        half[i] = (heights[1] - heights[0]) * 0.5;
    }
    if (frame.transpose() * (focus - center))
        .abs()
        .cmpge(half)
        .any()
    {
        return Err("camera focus outside inferred plate".into());
    }
    // Report how far the fitted normal is from the mean aimed direction.
    let aimed = planes
        .iter()
        .filter(|p| p.normal.dot(y).abs() > 0.998)
        .map(|p| p.facing * p.normal.dot(y).signum())
        .sum::<V>()
        .normalize();
    Ok(Stock {
        center,
        half,
        frame,
        support,
        tilt_deg: y.angle_between(aimed).to_degrees(),
    })
}
