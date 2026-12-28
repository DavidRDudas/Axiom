//! Revolved clamped splines. Homogeneous subdivision keeps rational weights.
use super::*;
use parametric::turn;

fn valid(p: Point2) -> bool {
    p.is_finite() && p.x >= 0. && p.abs().max_element() <= 1e12
}

/// Uniform Catmull-Rom with linearly extrapolated end neighbors.
pub fn catmull_lathe(points: &[Point2], tolerance: f64) -> Result<Converted> {
    if !(3..=171).contains(&points.len()) || !points.iter().copied().all(valid) {
        return Err("expected 3..171 Catmull-Rom profile points".into());
    }
    let mut chain = vec![points[0]];
    for (i, seg) in points.windows(2).enumerate() {
        let (a, b) = (seg[0], seg[1]);
        let prev = if i == 0 { 2. * a - b } else { points[i - 1] };
        let next = points.get(i + 2).copied().unwrap_or(2. * b - a);
        chain.extend([a + (b - prev) / 6., b - (next - a) / 6., b]);
    }
    let mut c = bezier_lathe(&chain, tolerance)?;
    c.report.method = "uniform_catmull_rom_revolution";
    Ok(c)
}

fn check_size(n: usize, degree: usize) -> Result<()> {
    if !(1..=5).contains(&degree) || n <= degree || n > 512 {
        return Err("profile degree must be 1..5 with degree+1 to 512 controls".into());
    }
    Ok(())
}

/// Open uniform knots and unit weights.
pub fn bspline_lathe(points: &[Point2], degree: usize, tolerance: f64) -> Result<Converted> {
    let n = points.len();
    check_size(n, degree)?;
    let controls: Vec<_> = points.iter().map(|&p| (p, 1.)).collect();
    let knots: Vec<_> = (0..=n + degree)
        .map(|i| i.saturating_sub(degree).min(n - degree) as f64)
        .collect();
    let mut c = nurbs_lathe(&controls, degree, &knots, tolerance)?;
    c.report.method = "clamped_bspline_revolution";
    Ok(c)
}

/// Clamped positive weights. A knot of multiplicity p joins two degree p
/// Bernstein pieces at a common endpoint. Discontinuous profiles are rejected.
pub fn nurbs_lathe(
    controls: &[(Point2, f64)],
    degree: usize,
    knots: &[f64],
    tolerance: f64,
) -> Result<Converted> {
    positive(tolerance)?;
    let n = controls.len();
    check_size(n, degree)?;
    if controls
        .iter()
        .any(|&(p, w)| !valid(p) || !(1e-8..=1e8).contains(&w))
    {
        return Err("invalid NURBS profile or weight outside 1e-8..1e8".into());
    }
    if knots.len() != n + degree + 1
        || knots.iter().any(|&k| !k.is_finite() || k.abs() > 1e12)
        || knots.windows(2).any(|k| k[0] > k[1])
        || knots[0] != knots[degree]
        || knots[n] != knots[n + degree]
        || knots[degree] >= knots[degree + 1]
        || knots[n - 1] >= knots[n]
    {
        return Err("expected count+degree+1 nondecreasing knots with clamped ends".into());
    }
    let mut ctrl: Vec<V> = controls.iter().map(|&(p, w)| (p * w).extend(w)).collect();
    let mut k = knots.to_vec();
    let mut i = degree + 1;
    while i < n {
        let u = knots[i];
        let start = i;
        while knots[i] == u {
            i += 1;
        }
        let m = i - start;
        if m > degree {
            return Err("interior knot multiplicity exceeds degree".into());
        }
        for s in m..degree {
            // Insert a copy of u by local interpolation in homogeneous space.
            let end = k.partition_point(|&v| v <= u) - 1;
            ctrl.insert(end - s, ctrl[end - s]);
            for j in (end - degree + 1..=end - s).rev() {
                let t = (u - k[j]) / (k[j + degree] - k[j]);
                ctrl[j] = ctrl[j - 1].lerp(ctrl[j], t);
            }
            k.insert(end + 1, u);
        }
    }
    let mut flat = vec![controls[0].0];
    let mut error = 0f64;
    for span in ctrl.windows(degree + 1).step_by(degree) {
        error = error.max(subdivide(span, tolerance * 0.5, 0, &mut flat)?);
    }
    turn(&flat, tolerance, error, "clamped_nurbs_revolution")
}

fn subdivide(span: &[V], limit: f64, depth: u32, flat: &mut Vec<Point2>) -> Result<f64> {
    if flat.len() >= 512 || depth > 24 {
        return Err("rational profile exceeds subdivision budget".into());
    }
    let project = |q: V| q.truncate() / q.z;
    let p = span.len() - 1;
    let a = project(span[0]);
    let b = project(span[p]);
    let ab = b - a;
    let d = ab.length_squared();
    // The closed tube around the finite chord is convex. Positive rational
    // weights preserve the convex hull of the projected controls.
    let mut error = 0f64;
    for &q in &span[1..p] {
        let v = project(q) - a;
        let t = if d > 0. {
            (v.dot(ab) / d).clamp(0., 1.)
        } else {
            0.
        };
        error = error.max((v - ab * t).length());
    }
    if error <= limit && d > 0. {
        flat.push(b);
        return Ok(error);
    }
    let mut left = [V::ZERO; 6];
    let mut right = [V::ZERO; 6];
    left[..=p].copy_from_slice(span);
    right[p] = span[p];
    for i in 1..=p {
        for j in (i..=p).rev() {
            left[j] = 0.5 * (left[j] + left[j - 1]);
        }
        right[p - i] = left[p];
    }
    let e = subdivide(&left[..=p], limit, depth + 1, flat)?;
    Ok(e.max(subdivide(&right[..=p], limit, depth + 1, flat)?))
}
