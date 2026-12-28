//! Deterministic orthonormal bases from global covariance and local plane votes.
use super::*;

pub(super) fn covariance(pts: &[V]) -> DMat3 {
    let mean = pts.iter().sum::<V>() / pts.len() as f64;
    pts.iter().fold(DMat3::ZERO, |a, &p| {
        let d = p - mean;
        a + DMat3::from_cols(d * d.x, d * d.y, d * d.z)
    })
}

// A small fixed cyclic Jacobi solve. Columns of Q are the eigenvectors.
pub(super) fn axes(mut a: DMat3) -> [(f64, V); 3] {
    let mut q = DMat3::IDENTITY;
    for _ in 0..10 {
        let mut changed = false;
        for (i, j) in [(0, 1), (0, 2), (1, 2)] {
            if a.col(i)[j].abs() <= 1e-15 * (a.col(i)[i].abs() + a.col(j)[j].abs()) {
                continue;
            }
            let (s, c) = (0.5 * (2. * a.col(i)[j]).atan2(a.col(i)[i] - a.col(j)[j])).sin_cos();
            let mut r = DMat3::IDENTITY;
            r.col_mut(i)[i] = c;
            r.col_mut(i)[j] = s;
            r.col_mut(j)[i] = -s;
            r.col_mut(j)[j] = c;
            a = r.transpose() * a * r;
            q *= r;
            changed = true;
        }
        if !changed {
            break;
        }
    }
    let mut dirs = [0, 1, 2].map(|i| (a.col(i)[i], q.col(i).normalize()));
    dirs.sort_by(|a, b| a.0.total_cmp(&b.0));
    dirs
}

fn basis(x: V, y: V) -> DMat3 {
    let z = x.cross(y).normalize();
    DMat3::from_cols(x, z.cross(x), z)
}

// Choose the equivalent right-handed box frame closest to the world axes.
// This also stabilizes dimension names for repeated instances.
pub(super) fn canonical(frame: DMat3) -> DMat3 {
    let mut best = frame;
    let mut score = f64::NEG_INFINITY;
    for i in 0..3 {
        for j in 0..3 {
            if i == j {
                continue;
            }
            for u in [-1., 1.] {
                for v in [-1., 1.] {
                    let r = basis(frame.col(i) * u, frame.col(j) * v);
                    let alignment = r.x_axis.x + r.y_axis.y + r.z_axis.z;
                    if alignment > score {
                        score = alignment;
                        best = r;
                    }
                }
            }
        }
    }
    best
}

fn normal(pool: &[V], seed: V, tolerance: f64) -> V {
    let mut axis = seed;
    // Refit both support planes independently. Centering each one removes
    // the bias due to different footprints on opposite sides of a step.
    for _ in 0..2 {
        let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
        for p in pool {
            let s = axis.dot(*p);
            lo = lo.min(s);
            hi = hi.max(s);
        }
        let width = (2. * tolerance).min((hi - lo) * 0.1);
        let mut matrix = DMat3::ZERO;
        for side in [lo, hi] {
            let face: Vec<_> = pool
                .iter()
                .copied()
                .filter(|p| (axis.dot(*p) - side).abs() <= width)
                .collect();
            if face.len() >= 6 {
                matrix += covariance(&face)
            }
        }
        let [(small, n), (middle, _), _] = axes(matrix);
        if middle <= 0. || small > 0.005 * middle || n.dot(axis).abs() < 0.999 {
            break;
        }
        axis = n * axis.dot(n).signum();
    }
    axis
}
pub(super) struct Directions {
    pub boxes: Vec<DMat3>,
    pub cylinders: Vec<V>,
}

pub(super) fn hypotheses(pts: &[V], tol: f64) -> Directions {
    let mut bins: Vec<(usize, V)> = Vec::new();
    let mut near = Vec::with_capacity(pts.len());
    let n = pts.len().min(96);
    for k in 0..n {
        let p = pts[k * pts.len() / n];
        near.clear();
        near.extend(
            pts.iter()
                .enumerate()
                .map(|(i, &v)| (p.distance_squared(v), i)),
        );
        let m = near.len().min(14);
        near.select_nth_unstable_by(m - 1, |a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        let patch: Vec<_> = near[..m].iter().map(|&(_, i)| pts[i]).collect();
        let [(small, d), (middle, _), (large, _)] = axes(covariance(&patch));
        if middle <= large * 0.01 || small > 0.002 * middle {
            continue;
        }
        if let Some((count, sum)) = bins
            .iter_mut()
            .find(|(_, s)| s.normalize().dot(d).abs() > 0.995)
        {
            *count += 1;
            *sum += d * d.dot(*sum).signum()
        } else {
            bins.push((1, d))
        }
    }
    bins.sort_by_key(|b| std::cmp::Reverse(b.0));
    let local: Vec<_> = bins
        .iter()
        .take(5)
        .filter(|(n, _)| *n >= 2)
        .map(|(_, s)| normal(pts, s.normalize(), tol))
        .collect();
    let principal = axes(covariance(pts)).map(|(_, v)| v);
    let mut boxes = vec![DMat3::IDENTITY];
    let mut add = |r| {
        let f = canonical(r);
        if boxes.iter().all(|b| !b.abs_diff_eq(f, 1e-8)) {
            boxes.push(f)
        }
    };
    for (j, &y) in local.iter().enumerate() {
        for &x in &local[..j] {
            if x.dot(y).abs() < 0.06 {
                add(basis(x, y));
                add(basis(y, x));
            }
        }
    }
    add(basis(principal[0], principal[1]));
    let mut cylinders = vec![V::Y];
    for mut axis in local.into_iter().chain(principal) {
        if axis.y < 0. {
            axis = -axis
        }
        if cylinders.iter().all(|v| v.cross(axis).length() > 1e-8) {
            cylinders.push(axis)
        }
    }
    Directions { boxes, cylinders }
}

// Cylinder spin is unobservable. Rotate the local Y axis using X and Z only.
pub(super) fn cylinder_frame(direction: V) -> DMat3 {
    DMat3::from_rotation_z((-direction.x).atan2(direction.y))
        * DMat3::from_rotation_x(direction.z.atan2(direction.x.hypot(direction.y)))
}
pub(super) fn angles(frame: DMat3) -> V {
    let (z, y, x) = frame.to_euler(glam::EulerRot::ZYX);
    V::new(x, y, z) * (180. / std::f64::consts::PI)
}
pub(super) fn average(group: &[Piece]) -> DMat3 {
    let mut x = V::ZERO;
    let mut y = V::ZERO;
    for p in group {
        x += p.model.frame.x_axis;
        y += p.model.frame.y_axis
    }
    if group[0].model.kind == Kind::Cylinder {
        cylinder_frame(y.normalize())
    } else {
        basis(x.normalize(), y.normalize())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tilted_covariance_recovers_axes() {
        let r = DMat3::from_euler(glam::EulerRot::ZYX, 0.43, 0.13, -0.14);
        let [(a, x), (b, y), (c, z)] =
            axes(r * DMat3::from_diagonal(V::new(1., 2., 4.)) * r.transpose());
        assert!((a - 1.).abs() + (b - 2.).abs() + (c - 4.).abs() < 1e-12);
        for (n, v) in [x, y, z].into_iter().zip([r.x_axis, r.y_axis, r.z_axis]) {
            assert!(n.dot(v).abs() > 1. - 1e-12)
        }
        assert!(canonical(r).abs_diff_eq(r, 1e-12));
    }
}
