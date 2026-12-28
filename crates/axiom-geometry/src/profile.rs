use super::*;
use std::f64::consts::TAU;

fn orientation(a: Point2, b: Point2, c: Point2) -> f64 {
    predicate::turn(a, b, c)
}
fn validate(profile: &[Point2], convex: bool) -> Result<()> {
    let n = profile.len();
    if !(3..=512).contains(&n)
        || profile
            .iter()
            .any(|p| !p.is_finite() || p.abs().max_element() > 1e50)
    {
        return Err("expected 3..512 finite profile points".into());
    }
    let mut area = 0.;
    for i in 0..n {
        let (a, b) = (profile[i], profile[(i + 1) % n]);
        area += orientation(profile[0], a, b);
        if a == b {
            return Err(format!("zero-length profile edge {i}"));
        }
        if convex && orientation(a, b, profile[(i + 2) % n]) <= 0. {
            return Err("expected strictly convex counterclockwise section".into());
        }
        for j in i + 2..n {
            if i == 0 && j == n - 1 {
                continue;
            }
            let (c, d) = (profile[j], profile[(j + 1) % n]);
            if a.max(b).cmplt(c.min(d)).any() || c.max(d).cmplt(a.min(b)).any() {
                continue;
            }
            let same_side = |u: f64, v: f64| u != 0. && v != 0. && u.signum() == v.signum();
            if !same_side(orientation(a, b, c), orientation(a, b, d))
                && !same_side(orientation(c, d, a), orientation(c, d, b))
            {
                return Err(format!("profile edges {i} and {j} cross or touch"));
            }
        }
    }
    if area <= 0. {
        return Err("profile must be counterclockwise and enclose area".into());
    }
    Ok(())
}

fn solid(mesh: Mesh) -> Result<Mesh> {
    if !mesh.inspect().passes_basic_checks {
        return Err(
            "generated surface fails basic mesh checks, inspect profile dimensions and ordering"
                .into(),
        );
    }
    mesh.check_intersections()?;
    Ok(mesh)
}

/// A closed counterclockwise polygon in (radius, y). Axis points only at the two ends.
pub fn revolve(profile: &[Point2], n: usize) -> Result<Mesh> {
    validate(profile, false)?;
    let poles = profile[0].x == 0. && profile[profile.len() - 1].x == 0.;
    if profile
        .iter()
        .enumerate()
        .any(|(i, p)| p.x < 0. || (p.x == 0. && !(poles && (i == 0 || i == profile.len() - 1))))
    {
        return Err("radius must be positive except for a pair of end poles".into());
    }
    solid(primitive::lathe(profile, n, !poles)?)
}

/// Capped circular section swept counterclockwise in XY, centered on the +X direction.
pub fn arc_tube(radius: f64, tube: f64, angle: f64, steps: usize, sides: usize) -> Result<Mesh> {
    primitive::segments(steps)?;
    primitive::segments(sides)?;
    if !radius.is_finite()
        || !tube.is_finite()
        || radius <= tube
        || tube <= 0.
        || !angle.is_finite()
        || angle <= 0.
        || angle >= TAU
    {
        return Err("arc requires radius > tube > 0 and angle in (0,360) degrees".into());
    }
    if 2 * (steps + 1) * sides > MAX_TRIANGLES {
        return Err("arc exceeds triangle budget".into());
    }
    let mut v = Vec::new();
    let mut t = Vec::new();
    for i in 0..=steps {
        let (s, c) = (angle * (i as f64 / steps as f64 - 0.5)).sin_cos();
        let radial = Point::new(c, s, 0.);
        for j in 0..sides {
            let (u, w) = (TAU * j as f64 / sides as f64).sin_cos();
            v.push(radial * (radius + tube * w) + Point::Z * (tube * u));
            let a = (i * sides + j) as u32;
            let b = (i * sides + (j + 1) % sides) as u32;
            let k = sides as u32;
            if i > 0 {
                t.extend([[a - k, a, b], [a - k, b, b - k]])
            }
        }
    }
    for i in [0, steps] {
        let base = (i * sides) as u32;
        for j in 1..sides as u32 - 1 {
            let mut face = [base, base + j, base + j + 1];
            if i != 0 {
                face.swap(1, 2)
            }
            t.push(face);
        }
    }
    solid(Mesh::new(v, t)?)
}

// Deterministic ear clipping for simple CCW loops, preserving boundary indices.
fn cap(p: &[Point2]) -> Result<Vec<Triangle>> {
    let mut ids: Vec<_> = (0..p.len()).collect();
    let mut tris = vec![];
    while ids.len() >= 3 {
        let len = ids.len();
        let mut found = false;
        for i in 0..len {
            let t = [ids[(i + len - 1) % len], ids[i], ids[(i + 1) % len]];
            let [a, b, c] = t.map(|i| p[i]);
            if orientation(a, b, c) <= 0.
                || ids.iter().any(|&k| {
                    !t.contains(&k)
                        && orientation(a, b, p[k]) >= 0.
                        && orientation(b, c, p[k]) >= 0.
                        && orientation(c, a, p[k]) >= 0.
                })
            {
                continue;
            }
            tris.push(t.map(|k| k as u32));
            ids.remove(i);
            found = true;
            break;
        }
        if !found {
            return Err("cannot triangulate section, inspect folded edges".into());
        }
    }
    Ok(tris)
}

fn stitch(v: Vec<Point>, start: &[Point2], finish: &[Point2]) -> Result<Mesh> {
    let n = start.len() as u32;
    let end = v.len() as u32 - n;
    let mut faces = vec![];
    for a in 0..end {
        let b = if (a + 1).is_multiple_of(n) {
            a + 1 - n
        } else {
            a + 1
        };
        faces.extend([[a, b, b + n], [a, b + n, a + n]]);
    }
    faces.extend(cap(start)?.into_iter().map(|[x, y, z]| [x, z, y]));
    faces.extend(cap(finish)?.into_iter().map(|t| t.map(|i| i + end)));
    solid(Mesh::new(v, faces)?)
}

/// Corresponding simple polygons in the (X,-Z) plane.
pub fn loft(sections: &[(f64, &[Point2])]) -> Result<Mesh> {
    if !(2..=512).contains(&sections.len()) {
        return Err("loft needs 2..512 sections".into());
    }
    let first = sections[0].1;
    let mut v = vec![];
    for (i, &(y, p)) in sections.iter().enumerate() {
        if !y.is_finite() || (i > 0 && y <= sections[i - 1].0) || p.len() != first.len() {
            return Err("loft needs increasing heights and corresponding vertices".into());
        }
        validate(p, false)?;
        v.extend(p.iter().map(|p| Point::new(p.x, y, -p.y)));
    }
    stitch(v, first, sections.last().unwrap().1)
}

/// Parallel-transport frame along an open polyline, using bisector tangents.
pub fn sweep(profile: &[Point2], path: &[Point]) -> Result<Mesh> {
    validate(profile, false)?;
    if !(2..=512).contains(&path.len()) {
        return Err("sweep requires 2..512 path points".into());
    }
    let dirs = path
        .windows(2)
        .map(|w| {
            (w[1] - w[0])
                .try_normalize()
                .ok_or("repeated or invalid path station")
        })
        .collect::<std::result::Result<Vec<_>, _>>()?;
    let mut previous = dirs[0];
    let axis = if previous.x.abs() < 0.9 {
        Point::X
    } else {
        Point::Y
    };
    let mut x = (axis - previous * axis.dot(previous)).normalize();
    let mut v = Vec::new();
    for (i, &p) in path.iter().enumerate() {
        let tangent = (dirs[i.saturating_sub(1)] + dirs[i.min(dirs.len() - 1)])
            .try_normalize()
            .ok_or("path reverses direction")?;
        if tangent.dot(previous) < -0.999999 {
            return Err("near reversal in sweep frame".into());
        }
        x = Rotation::from_rotation_arc(previous, tangent) * x;
        let y = tangent.cross(x).normalize();
        x = y.cross(tangent);
        v.extend(profile.iter().map(|q| p + x * q.x + y * q.y));
        previous = tangent;
    }
    stitch(v, profile, profile)
}

/// Bevel the top and bottom rims of a convex extrusion by equal setbacks.
pub fn bevel(profile: &[Point2], height: f64, width: f64) -> Result<Mesh> {
    validate(profile, true)?;
    if !width.is_finite() || width <= 0. || height <= 2. * width {
        return Err("invalid rim bevel width".into());
    }
    let n = profile.len();
    let mut inner = vec![];
    for (i, &b) in profile.iter().enumerate() {
        let u = (b - profile[(i + n - 1) % n]).normalize().perp();
        let v = (profile[(i + 1) % n] - b).normalize().perp();
        inner.push(b + (u + v) * (width / (1. + u.dot(v))));
    }
    for i in 0..n {
        let j = (i + 1) % n;
        if (inner[j] - inner[i]).dot(profile[j] - profile[i]) <= 0. {
            return Err("bevel collapses profile edge".into());
        }
    }
    loft(&[
        (0., &inner),
        (width, profile),
        (height - width, profile),
        (height, &inner),
    ])
}

pub fn extrude(profile: &[Point2], height: f64) -> Result<Mesh> {
    loft(&[(0., profile), (height, profile)])
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sections() {
        let p = [[0., 0.], [1., 0.], [1., 1.], [0., 1.]].map(Point2::from_array);
        let q = p.map(|p| p * 2.);
        assert_eq!(extrude(&p, 2.).unwrap().inspect().signed_volume, 2.);
        assert!(
            (loft(&[(0., &p), (1., &q)]).unwrap().inspect().signed_volume - 7. / 3.).abs() < 1e-12
        );
        assert!(extrude(&[p[0], p[2], p[1], p[3]], 1.).is_err());
        assert!(revolve(&[p[0], p[2], p[1], p[3]], 12).is_err());
        assert!(revolve(&p, 16).unwrap().inspect().passes_basic_checks);
        assert_eq!(
            revolve(&p.map(|v| v + Point2::X), 16)
                .unwrap()
                .inspect()
                .genus,
            Some(1)
        );
    }
    #[test]
    fn curved_sweep() {
        let m = arc_tube(2., 0.5, TAU / 2., 64, 48).unwrap();
        assert!((m.inspect().signed_volume - TAU * TAU / 8.).abs() < 0.03);
        assert!(arc_tube(1., 2., TAU, 64, 48).is_err());
    }
}
