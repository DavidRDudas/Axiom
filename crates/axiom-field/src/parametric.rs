//! Error-controlled conversion of two families of closed parametric solids.
use super::*;

fn converted(
    mesh: Mesh,
    method: &'static str,
    tolerance_m: f64,
    bound_m: f64,
) -> Result<Converted> {
    if bound_m > tolerance_m || !bound_m.is_finite() {
        return Err("parametric accuracy exceeds budget".into());
    }
    let triangles = mesh.triangles().len();
    Ok(Converted {
        mesh,
        report: Conversion {
            method,
            tolerance_m,
            bound_m,
            bound_scope: "parametric_surface_to_mesh_local",
            triangles,
            extraction: None,
        },
    })
}

/// Flatten by de Casteljau subdivision. Compare the control hull with the
/// degree-elevated chord at the same parameter to bound the whole segment.
fn flatten(
    [a, b, c, d]: [Point2; 4],
    limit: f64,
    depth: usize,
    out: &mut Vec<Point2>,
) -> Result<f64> {
    let error = b
        .distance(a.lerp(d, 1. / 3.))
        .max(c.distance(a.lerp(d, 2. / 3.)));
    if out.len() >= 512 || depth > 24 {
        return Err("Bezier profile exceeds subdivision budget".into());
    }
    if error <= limit {
        out.push(d);
        return Ok(error);
    }
    let ab = (a + b) * 0.5;
    let bc = (b + c) * 0.5;
    let cd = (c + d) * 0.5;
    let x = (ab + bc) * 0.5;
    let y = (bc + cd) * 0.5;
    let mid = (x + y) * 0.5;
    let left = flatten([a, ab, x, mid], limit, depth + 1, out)?;
    Ok(left.max(flatten([mid, y, cd, d], limit, depth + 1, out)?))
}

pub fn bezier_lathe(profile: &[Point2], tolerance: f64) -> Result<Converted> {
    positive(tolerance)?;
    if !(4..=512).contains(&profile.len())
        || !(profile.len() - 1).is_multiple_of(3)
        || profile
            .iter()
            .any(|v| v.x < 0. || !v.is_finite() || v.abs().max_element() > 1e12)
    {
        return Err("expected 3n+1 cubic control pairs (radius,y), nonnegative radii".into());
    }
    let mut flat = vec![profile[0]];
    let mut error = 0f64;
    for q in profile.windows(4).step_by(3) {
        error = error.max(flatten(
            [q[0], q[1], q[2], q[3]],
            tolerance * 0.5,
            0,
            &mut flat,
        )?);
    }
    turn(&flat, tolerance, error, "cubic_bezier_revolution")
}

pub(super) fn turn(
    flat: &[Point2],
    tolerance: f64,
    error: f64,
    method: &'static str,
) -> Result<Converted> {
    let radius = flat.iter().map(|v| v.x).fold(0., f64::max);
    positive(radius)?;
    // 1 - cos(pi/n) <= pi^2 / (2 n^2).
    let n = (std::f64::consts::PI * (radius / tolerance).sqrt())
        .ceil()
        .max(8.);
    if n > 4096. {
        return Err("angular accuracy exceeds 4096 segments".into());
    }
    let mesh = axiom_geometry::revolve(flat, n as usize)?;
    converted(
        mesh,
        method,
        tolerance,
        error + radius * (std::f64::consts::PI / n).powi(2) * 0.5,
    )
}

fn bernstein(u: f64) -> [f64; 4] {
    let a = 1. - u;
    [a.powi(3), 3. * a * a * u, 3. * a * u * u, u.powi(3)]
}
/// Bicubic height patch in X,-Z over a planar base at y=0, with ruled sides.
/// Controls are ordered by rows with u varying fastest.
pub fn bezier_panel(
    width: f64,
    depth: f64,
    heights: [f64; 16],
    tolerance: f64,
) -> Result<Converted> {
    positive(width)?;
    positive(depth)?;
    positive(tolerance)?;
    for h in heights {
        positive(h)?;
    }
    let mut uu = 0f64;
    let mut vv = 0f64;
    let mut uv = 0f64;
    let z = |i: usize, j: usize| heights[j * 4 + i];
    for j in 0..4 {
        for i in 0..4 {
            if i < 2 {
                uu = uu.max(6. * (z(i, j) - 2. * z(i + 1, j) + z(i + 2, j)).abs())
            }
            if j < 2 {
                vv = vv.max(6. * (z(i, j) - 2. * z(i, j + 1) + z(i, j + 2)).abs())
            }
            if i < 3 && j < 3 {
                uv = uv.max(9. * (z(i, j) - z(i + 1, j) - z(i, j + 1) + z(i + 1, j + 1)).abs())
            }
        }
    }
    // In each axis barycentric variance is at most h^2/4. Bound
    // the mixed term by Cauchy-Schwarz. The affine X,Z components are exact.
    let curvature = (uu + 2. * uv + vv) / 8.;
    let n = (curvature / tolerance).sqrt().ceil().max(1.);
    if n > 498. {
        return Err("panel tolerance exceeds triangle budget".into());
    }
    let bound = curvature / (n * n);
    let n = n as u32;
    let index = |i: u32, j: u32| j * (n + 1) + i;
    let stride = (n + 1).pow(2);
    let mut vertices = Vec::with_capacity(2 * stride as usize);
    for j in 0..=n {
        let v = f64::from(j) / f64::from(n);
        for i in 0..=n {
            let u = f64::from(i) / f64::from(n);
            let mut h = 0.;
            for (y, b) in bernstein(v).iter().enumerate() {
                for (x, a) in bernstein(u).iter().enumerate() {
                    h += z(x, y) * a * b;
                }
            }
            vertices.push(V::new((u - 0.5) * width, h, (0.5 - v) * depth));
        }
    }
    vertices.extend_from_within(..);
    for p in &mut vertices[stride as usize..] {
        p.y = 0.;
    }
    let mut faces = vec![];
    for j in 0..n {
        for i in 0..n {
            let a = index(i, j);
            let b = a + 1;
            let d = index(i, j + 1);
            let c = d + 1;
            faces.extend([
                [a, b, c],
                [a, c, d],
                [a + stride, c + stride, b + stride],
                [a + stride, d + stride, c + stride],
            ]);
        }
    }
    for i in 0..n {
        for [a, b] in [
            [index(i, 0), index(i + 1, 0)],
            [index(n, i), index(n, i + 1)],
            [index(i + 1, n), index(i, n)],
            [index(0, i + 1), index(0, i)],
        ] {
            faces.extend([[b, a, a + stride], [b, a + stride, b + stride]]);
        }
    }
    let mesh = Mesh::new(vertices, faces)?;
    screen(&mesh)?;
    converted(mesh, "bicubic_bezier_panel", tolerance, bound)
}
