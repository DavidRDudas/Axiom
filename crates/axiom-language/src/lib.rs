//! Bounded Axiom source evaluation.
pub const MAX_BYTES: usize = 1_048_576;
use axiom_geometry::{self as geo, Mesh, Part, Point, Transform};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
mod hybrid;
mod parse;
mod session;
use parse::Op;
pub use parse::{Program, parse};
pub use session::{Binding, Evaluation, Profile, Session, Standalone};
pub const SPEC: &str = include_str!("../spec.txt");
pub const CONSTRAINTS: &str = include_str!("../constraints.txt");

#[derive(Debug, Clone, Copy, Serialize)]
pub struct Span {
    pub line: usize,
    pub column: usize,
    pub bytes: usize,
}
#[derive(Debug, Serialize)]
pub struct Diagnostic {
    pub code: &'static str,
    pub span: Span,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub solve: Option<Box<axiom_scene::SolveReport>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rotation: Option<Box<axiom_scene::RotationReport>>,
}
type Result<T> = std::result::Result<T, Diagnostic>;
type Check<T> = std::result::Result<T, String>;
impl Span {
    const START: Self = Self {
        line: 1,
        column: 1,
        bytes: 0,
    };
    fn error(self, code: &'static str, message: impl Into<String>) -> Diagnostic {
        Diagnostic {
            rotation: None,
            solve: None,
            code,
            span: self,
            message: message.into(),
        }
    }
}
#[derive(Copy, Clone, Debug, PartialEq)]
enum Unit {
    Scalar,
    Length,
    Angle,
}
#[derive(Copy, Clone, Debug, PartialEq)]
pub(crate) struct Number(f64, Unit);
impl Number {
    fn parse(s: &str) -> Check<Self> {
        let pos = s.trim_end_matches(|c: char| c.is_ascii_alphabetic()).len();
        let (num, suffix) = s.split_at(pos);
        let v = num
            .parse::<f64>()
            .map_err(|_| format!("invalid number {s}"))?;
        let (x, u) = match suffix {
            "" => (v, Unit::Scalar),
            "m" => (v, Unit::Length),
            "mm" => (v / 1000., Unit::Length),
            "cm" => (v / 100., Unit::Length),
            "rad" => (v, Unit::Angle),
            "deg" => (v.to_radians(), Unit::Angle),
            _ => return Err(format!("unknown unit '{suffix}'")),
        };
        Self::finite(x, u)
    }
    fn finite(x: f64, u: Unit) -> Check<Self> {
        if x.is_finite() {
            Ok(Self(x, u))
        } else {
            Err("non-finite number".into())
        }
    }
    fn binary(self, rhs: Self, op: &str) -> Check<Self> {
        let (Self(a, u), Self(b, v)) = (self, rhs);
        match op {
            "+" | "-" if u == v => Self::finite(if op == "+" { a + b } else { a - b }, u),
            "*" if u == Unit::Scalar => Self::finite(a * b, v),
            "*" if v == Unit::Scalar => Self::finite(a * b, u),
            "/" if b == 0. => Err("division by zero".into()),
            "/" if v == Unit::Scalar => Self::finite(a / b, u),
            "/" if u == v => Self::finite(a / b, Unit::Scalar),
            _ => Err(format!("incompatible units for {op}")),
        }
    }
}

#[derive(Clone, Debug)]
enum Value {
    Num(Number),
    Shape(Mesh),
    Field(axiom_field::Field),
}
impl Value {
    fn mesh(&self) -> Check<&Mesh> {
        if let Self::Shape(m) = self {
            Ok(m)
        } else {
            Err("expected mesh, use to_mesh(field,tolerance) for an implicit solid".into())
        }
    }
    fn number(&self) -> Check<Number> {
        if let Self::Num(n) = self {
            Ok(*n)
        } else {
            Err("expected number".into())
        }
    }
    fn scalar(&self) -> Check<f64> {
        match self.number()? {
            Number(x, Unit::Scalar) => Ok(x),
            _ => Err("expected unitless number".into()),
        }
    }
    fn length(&self) -> Check<f64> {
        match self.number()? {
            Number(_, Unit::Angle) => Err("expected length".into()),
            Number(x, _) => Ok(x),
        }
    }
    fn angle(&self) -> Check<f64> {
        match self.number()? {
            Number(x, Unit::Angle) => Ok(x),
            Number(x, Unit::Scalar) => Ok(x.to_radians()),
            _ => Err("expected angle".into()),
        }
    }
    fn segments(&self) -> Check<usize> {
        let n = self.scalar()?;
        if n.fract() != 0. || !(3.0..=4096.).contains(&n) {
            Err("segments must be an integer in 3..4096".into())
        } else {
            Ok(n as usize)
        }
    }
}

fn profile(values: &[Value]) -> Check<Vec<geo::Point2>> {
    if !values.len().is_multiple_of(2) || values.len() > 1024 {
        return Err("expected at most 512 coordinate pairs".into());
    }
    values
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| Ok(geo::Point2::new(pair[0].length()?, pair[1].length()?)))
        .collect()
}

// Exact quarter turns are signed permutations. Do not snap nearby angles.
fn rotation(angle: f64, make: fn(f64) -> Transform) -> Transform {
    let mut t = make(angle);
    if (-4..=4).any(|n| angle == f64::from(n) * std::f64::consts::FRAC_PI_2) {
        t.matrix3.x_axis = t.matrix3.x_axis.round();
        t.matrix3.y_axis = t.matrix3.y_axis.round();
        t.matrix3.z_axis = t.matrix3.z_axis.round();
    }
    t
}

fn call(
    name: &str,
    a: &[Value],
    log: &mut Vec<axiom_csg::Info>,
    reports: &mut Vec<axiom_field::Conversion>,
) -> Check<Value> {
    if matches!(name, "translate" | "rotate" | "scale")
        && matches!(a.first(), Some(Value::Field(_)))
    {
        return hybrid::call(name, a, reports);
    }
    let seg = |i: usize, default| a.get(i).map_or(Ok(default), Value::segments);
    let m = match (name, a) {
        ("-", [v]) => {
            let Number(x, u) = v.number()?;
            return Ok(Value::Num(Number(-x, u)));
        }
        ("+" | "-" | "*" | "/", [x, y]) => {
            return Ok(Value::Num(x.number()?.binary(y.number()?, name)?));
        }
        ("height_grid", [nx, nz, step, wall, data @ ..]) => {
            let integer = |x: &Value, min: f64, max: f64| -> Check<usize> {
                let n = x.scalar()?;
                if !(min..=max).contains(&n) || n.fract() != 0. {
                    return Err(format!("expected integer in {min}..{max}"));
                }
                Ok(n as usize)
            };
            let (nx, nz) = (integer(nx, 1., 480.)?, integer(nz, 1., 480.)?);
            let count = (nx + 1) * (nz + 1);
            if data.len() != count + nx * nz {
                return Err(format!(
                    "height_grid expects {count} heights then {} material slots",
                    nx * nz
                ));
            }
            let heights = data[..count]
                .iter()
                .map(Value::length)
                .collect::<Check<Vec<_>>>()?;
            let slot = |v: &Value| integer(v, 0., 65535.).map(|i| i as u32);
            let slots = data[count..].iter().map(slot).collect::<Check<Vec<_>>>()?;
            geo::height_grid(nx, nz, step.length()?, &heights, &slots, slot(wall)?)
        }
        ("box", [s]) => geo::cuboid(Point::splat(s.length()?)),
        ("instance", [m]) => Ok(m.mesh()?.clone()),
        ("beveled_box", [x, y, z, w]) => geo::beveled_box(
            Point::new(x.length()?, y.length()?, z.length()?),
            w.length()?,
        ),
        ("box", [x, y, z]) => geo::cuboid(Point::new(x.length()?, y.length()?, z.length()?)),
        ("box_bounds", [x0, y0, z0, x1, y1, z1]) => geo::cuboid_bounds(
            Point::new(x0.length()?, y0.length()?, z0.length()?),
            Point::new(x1.length()?, y1.length()?, z1.length()?),
        ),
        ("sphere", [r, ..]) if a.len() <= 3 => geo::sphere(r.length()?, seg(1, 48)?, seg(2, 24)?),
        ("torus", [r, t, ..]) if a.len() <= 4 => {
            geo::torus(r.length()?, t.length()?, seg(2, 64)?, seg(3, 24)?)
        }
        ("cylinder" | "cone", [r, h, ..]) if a.len() <= 3 => {
            let f = if name == "cone" {
                geo::cone
            } else {
                geo::cylinder
            };
            f(r.length()?, h.length()?, seg(2, 48)?)
        }
        ("translate", [m, x, y, z]) => {
            m.mesh()?
                .translated(Point::new(x.length()?, y.length()?, z.length()?))
        }
        ("scale", [m, x]) => m
            .mesh()?
            .transformed(Transform::from_scale(Point::splat(x.scalar()?))),
        ("scale", [m, x, y, z]) => m.mesh()?.transformed(Transform::from_scale(Point::new(
            x.scalar()?,
            y.scalar()?,
            z.scalar()?,
        ))),
        ("rotate", [m, x, y, z]) => m.mesh()?.transformed(
            rotation(z.angle()?, Transform::from_rotation_z)
                * rotation(y.angle()?, Transform::from_rotation_y)
                * rotation(x.angle()?, Transform::from_rotation_x),
        ),
        ("revolve", [n, points @ ..]) => geo::revolve(&profile(points)?, n.segments()?),
        ("extrude", [h, points @ ..]) => geo::extrude(&profile(points)?, h.length()?),
        ("bevel", [h, w, points @ ..]) => geo::bevel(&profile(points)?, h.length()?, w.length()?),
        ("sweep", [count, args @ ..]) => {
            let n = 2 * count.segments()?;
            if args.len() < n || !(args.len() - n).is_multiple_of(3) {
                return Err("expected profile pairs then XYZ stations".into());
            }
            let path = args[n..]
                .as_chunks::<3>()
                .0
                .iter()
                .map(|[x, y, z]| Ok(Point::new(x.length()?, y.length()?, z.length()?)))
                .collect::<Check<Vec<_>>>()?;
            geo::sweep(&profile(&args[..n])?, &path)
        }
        ("blend_path", [solid, start, mid, end, x, y, z, u, v, w]) => axiom_csg::blend_path(
            solid.mesh()?,
            [
                Point::new(x.length()?, y.length()?, z.length()?),
                Point::new(u.length()?, v.length()?, w.length()?),
            ],
            [start.length()?, mid.length()?, end.length()?],
        ),
        ("blend_rim", [solid, count, start, mid, end, junction, foot, args @ ..]) => {
            let n = count.scalar()?;
            if n.fract() != 0.
                || !(2.0..=32.0).contains(&n)
                || !args.len().is_multiple_of(3)
                || args.len() > 96
            {
                return Err(
                    "blend_rim expects a run length in 2..32 and the outer XYZ loop".into(),
                );
            }
            let loop_points = args
                .as_chunks::<3>()
                .0
                .iter()
                .map(|[x, y, z]| Ok(Point::new(x.length()?, y.length()?, z.length()?)))
                .collect::<Check<Vec<_>>>()?;
            axiom_csg::blend_rim(
                solid.mesh()?,
                &loop_points,
                axiom_csg::RimBlend {
                    count: n as usize,
                    radii: [start.length()?, mid.length()?, end.length()?],
                    upright: [junction.length()?, foot.length()?],
                },
            )
        }
        ("loft", [count, args @ ..]) => {
            let n = 2 * count.segments()? + 1;
            if !args.len().is_multiple_of(n) {
                return Err("incomplete loft station".into());
            }
            let sections = args
                .chunks(n)
                .map(|s| Ok((s[0].length()?, profile(&s[1..])?)))
                .collect::<Check<Vec<_>>>()?;
            geo::loft(
                &sections
                    .iter()
                    .map(|(y, p)| (*y, p.as_slice()))
                    .collect::<Vec<_>>(),
            )
        }
        ("material", [m, id]) => {
            let i = id.scalar()?;
            if i.fract() != 0. || !(0.0..=65535.).contains(&i) {
                return Err("material slot must be an integer 0..65535".into());
            }
            Ok(m.mesh()?.clone().with_material(i as u32))
        }
        ("arc_tube", [r, t, angle, n, s]) => geo::arc_tube(
            r.length()?,
            t.length()?,
            angle.angle()?,
            n.segments()?,
            s.segments()?,
        ),
        ("union" | "difference" | "intersection", [l, rest @ ..]) if !rest.is_empty() => {
            use axiom_csg::Operation::*;
            if log.len() + rest.len() > 128 {
                return Err("CSG limit of 128 operations reached".into());
            }
            let op = match name {
                "union" => Union,
                "difference" => Difference,
                _ => Intersection,
            };
            let mut m = l.mesh()?.clone();
            for r in rest {
                let tool = r.mesh()?;
                let describe = |mesh: &Mesh| {
                    mesh.labels()
                        .and_then(|l| l.first())
                        .map(|v| v.source.to_string())
                        .unwrap_or_else(|| "inline".into())
                };
                let result = axiom_csg::boolean(&m, tool, op)
                    .map_err(|e| format!("{name}({}, {}): {e}", describe(&m), describe(tool)))?;
                log.push(result.info);
                m = result.mesh;
            }
            Ok(m)
        }
        ("compose", [_, _, ..]) => {
            Mesh::compose(a.iter().map(Value::mesh).collect::<Check<Vec<_>>>()?)
        }
        _ => return hybrid::call(name, a, reports),
    }?;
    Ok(Value::Shape(m))
}

pub fn evaluate(src: &str) -> Result<Vec<Part>> {
    parse(src)?.evaluate()
}
