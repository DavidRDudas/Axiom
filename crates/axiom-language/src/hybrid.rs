//! Explicit boundaries between triangle meshes, implicit fields and parametric solids.
use super::*;
use axiom_field::{Converted, Field, Op};

impl Value {
    fn field(&self) -> Check<&Field> {
        match self {
            Self::Field(f) => Ok(f),
            _ => Err("expected a field, use to_field(mesh) for an explicit conversion".into()),
        }
    }
}
fn xyz(a: &Value, b: &Value, c: &Value) -> Check<Point> {
    Ok(Point::new(a.length()?, b.length()?, c.length()?))
}

fn degree(value: &Value) -> Check<usize> {
    let p = value.scalar()?;
    if p.fract() != 0. || !(1.0..=5.0).contains(&p) {
        return Err("expected integer degree from 1 to 5".into());
    }
    Ok(p as usize)
}

pub(super) fn call(
    name: &str,
    a: &[Value],
    reports: &mut Vec<axiom_field::Conversion>,
) -> Check<Value> {
    let mut converted = |m: Converted| {
        reports.push(m.report);
        Ok(Value::Shape(m.mesh))
    };
    let f = match (name, a) {
        ("sdf_sphere", [r]) => Field::sphere(r.length()?),
        ("sdf_box", [x, y, z]) => Field::rounded_box(xyz(x, y, z)?, 0.),
        ("sdf_rounded_box", [x, y, z, r]) => Field::rounded_box(xyz(x, y, z)?, r.length()?),
        ("sdf_cylinder", [r, h]) => Field::cylinder(r.length()?, h.length()?),
        ("sdf_cone", [r, h]) => Field::cone(r.length()?, h.length()?),
        ("sdf_torus", [r, t]) => Field::torus(r.length()?, t.length()?),
        ("sdf_capsule", [x, y, z, u, v, w, r]) => {
            Field::capsule(xyz(x, y, z)?, xyz(u, v, w)?, r.length()?)
        }
        ("sdf_ellipsoid", [x, y, z]) => Field::ellipsoid(xyz(x, y, z)?),
        ("sdf_plane", [x, y, z, d]) => Field::plane(
            Point::new(x.scalar()?, y.scalar()?, z.scalar()?),
            d.length()?,
        ),
        ("to_field", [m]) => {
            let m = m.mesh()?;
            let f = Field::from_mesh(m)?;
            reports.push(axiom_field::Conversion {
                method: "screened_mesh_distance",
                tolerance_m: 0.,
                bound_m: 0.,
                bound_scope: "source_triangles_unchanged",
                triangles: m.triangles().len(),
                extraction: None,
            });
            Ok(f)
        }
        ("to_mesh", [f, t]) => return converted(f.field()?.extract(t.length()?)?),
        ("field_value", [f, x, y, z]) => {
            return Ok(Value::Num(Number::finite(
                f.field()?.sample(xyz(x, y, z)?),
                Unit::Length,
            )?));
        }
        ("translate", [f, x, y, z]) => f.field()?.translated(xyz(x, y, z)?),
        ("rotate", [f, x, y, z]) => {
            f.field()?
                .rotated(Point::new(x.angle()?, y.angle()?, z.angle()?))
        }
        ("scale", [f, k]) => f.field()?.scaled(k.scalar()?),
        ("field_shell", [f, t]) => f.field()?.shell(t.length()?),
        ("field_noise", [f, a, w]) => f.field()?.displaced(a.length()?, w.length()?),
        ("twist_y", [f, angle, h]) => f.field()?.twisted(angle.angle()?, h.length()?),
        ("field_array", [f, count, x, y, z]) => {
            let n = count.scalar()?;
            if n.fract() != 0. {
                return Err("array count must be integral".into());
            }
            f.field()?.repeated(n as usize, xyz(x, y, z)?)
        }
        ("smooth_union" | "smooth_intersection" | "smooth_difference", [a, b, k]) => {
            let op = match name {
                "smooth_union" => Op::Union,
                "smooth_intersection" => Op::Intersection,
                _ => Op::Difference,
            };
            a.field()?.combine(b.field()?, op, k.length()?)
        }
        ("bezier_lathe", [t, pairs @ ..]) => {
            return converted(axiom_field::bezier_lathe(&profile(pairs)?, t.length()?)?);
        }
        ("catmull_lathe", [t, pairs @ ..]) => {
            return converted(axiom_field::catmull_lathe(&profile(pairs)?, t.length()?)?);
        }
        ("bspline_lathe", [t, p, pairs @ ..]) => {
            return converted(axiom_field::bspline_lathe(
                &profile(pairs)?,
                degree(p)?,
                t.length()?,
            )?);
        }
        ("nurbs_lathe", [t, p, count, data @ ..]) => {
            let n = count.scalar()?;
            let p = degree(p)?;
            if n.fract() != 0.
                || !(2.0..=512.0).contains(&n)
                || data.len() != 4 * n as usize + p + 1
            {
                return Err(
                    "expected control count, (radius,Y,weight) triples, then count+degree+1 knots"
                        .into(),
                );
            }
            let (triples, knots) = data.split_at(3 * n as usize);
            let pts = triples
                .as_chunks::<3>()
                .0
                .iter()
                .map(|[r, y, w]| Ok((geo::Point2::new(r.length()?, y.length()?), w.scalar()?)))
                .collect::<Check<Vec<_>>>()?;
            let knots = knots.iter().map(Value::scalar).collect::<Check<Vec<_>>>()?;
            return converted(axiom_field::nurbs_lathe(&pts, p, &knots, t.length()?)?);
        }
        ("bezier_panel", [x, z, t, heights @ ..]) if heights.len() == 16 => {
            let mut h = [0.; 16];
            for (dst, v) in h.iter_mut().zip(heights) {
                *dst = v.length()?;
            }
            return converted(axiom_field::bezier_panel(
                x.length()?,
                z.length()?,
                h,
                t.length()?,
            )?);
        }
        _ => {
            return Err(format!(
                "unknown operation or wrong arity: {name}({} arguments), see axiom spec",
                a.len()
            ));
        }
    }?;
    Ok(Value::Field(f))
}
