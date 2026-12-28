//! Bounded implicit solids. Negative inside, zero on the surface, units in metres.
use axiom_geometry::{Bounds, DistanceIndex, Mesh, Point as V, Point2};
use glam::DQuat;
use serde::Serialize;
use std::sync::Arc;
mod certify;
mod contour;
mod parametric;
mod splines;
pub use parametric::{bezier_lathe, bezier_panel};
pub use splines::{bspline_lathe, catmull_lathe, nurbs_lathe};
type Result<T> = std::result::Result<T, String>;

#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Metric {
    SignedDistance,
    Implicit,
}

#[derive(Clone, Copy, Debug, Serialize)]
pub enum Op {
    Union,
    Intersection,
    Difference,
}

/// Reports describe the conversion at the point where it was requested.
#[derive(Clone, Debug, Serialize)]
pub struct Conversion {
    pub method: &'static str,
    pub tolerance_m: f64,
    pub bound_m: f64,
    pub bound_scope: &'static str,
    pub triangles: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub extraction: Option<contour::Stats>,
}
pub struct Converted {
    pub mesh: Mesh,
    pub report: Conversion,
}

#[derive(Clone)]
pub struct Field(Arc<Node>);
impl std::fmt::Debug for Field {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Field")
            .field("metric", &self.metric())
            .field("cost", &self.0.cost)
            .finish()
    }
}
struct Node {
    shape: Shape,
    metric: Metric,
    cost: usize,
    depth: usize,
}
enum Shape {
    Sphere(f64),
    RoundBox(V, f64),
    Cylinder(f64, f64),
    Cone(f64, f64),
    Torus(f64, f64),
    Capsule(V, V, f64),
    Ellipsoid(V),
    Plane(V, f64),
    Mesh(DistanceIndex),
    Combine(Field, Field, Op, f64),
    Translate(Field, V),
    Rotate(Field, DQuat),
    Scale(Field, f64),
    Shell(Field, f64),
    Noise(Field, f64, f64),
    Twist(Field, f64),
    Repeat(Field, usize, V),
}

fn finite(v: V) -> Result<()> {
    if v.is_finite() && v.abs().max_element() <= 1e12 {
        Ok(())
    } else {
        Err("field coordinates must be finite and within ±1e12 m".into())
    }
}
fn positive(x: f64) -> Result<()> {
    if (1e-10..=1e12).contains(&x) {
        Ok(())
    } else {
        Err("dimension outside 1e-10..1e12".into())
    }
}
fn centered(h: V) -> Bounds {
    Bounds { min: -h, max: h }
}
fn spread(b: Bounds, r: f64) -> Bounds {
    Bounds {
        min: b.min - r,
        max: b.max + r,
    }
}
fn mapped(b: Bounds, f: impl Fn(V) -> V) -> Bounds {
    let mut points = [V::ZERO; 8];
    for (i, p) in points.iter_mut().enumerate() {
        for j in 0..3 {
            p[j] = if i & (1 << j) == 0 {
                b.min[j]
            } else {
                b.max[j]
            };
        }
        *p = f(*p);
    }
    Bounds::of(&points).unwrap()
}

impl Field {
    fn make(shape: Shape, metric: Metric, cost: usize, depth: usize) -> Result<Self> {
        if cost > 4096 || depth > 64 {
            return Err("field graph exceeds 4096 evaluation units or 64 levels".into());
        }
        let f = Self(Arc::new(Node {
            shape,
            metric,
            cost,
            depth,
        }));
        if let Some(b) = f.bounds() {
            finite(b.min)?;
            finite(b.max)?;
        }
        Ok(f)
    }
    fn primitive(shape: Shape) -> Result<Self> {
        Self::make(shape, Metric::SignedDistance, 1, 1)
    }
    fn wrap(&self, shape: Shape, metric: Metric) -> Result<Self> {
        Self::make(shape, metric, self.0.cost + 1, self.0.depth + 1)
    }
    pub fn metric(&self) -> Metric {
        self.0.metric
    }
    pub fn shares_expression(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
    pub fn sphere(radius: f64) -> Result<Self> {
        positive(radius)?;
        Self::primitive(Shape::Sphere(radius))
    }
    /// Full outer dimensions. Radius zero gives sharp corners.
    pub fn rounded_box(size: V, radius: f64) -> Result<Self> {
        finite(size)?;
        positive(size.min_element())?;
        if !(0.0..=0.5 * size.min_element()).contains(&radius) {
            return Err("rounding exceeds half the shortest side".into());
        }
        Self::primitive(Shape::RoundBox(size * 0.5, radius))
    }
    pub fn cylinder(radius: f64, height: f64) -> Result<Self> {
        positive(radius)?;
        positive(height)?;
        Self::primitive(Shape::Cylinder(radius, height * 0.5))
    }
    pub fn cone(radius: f64, height: f64) -> Result<Self> {
        positive(radius)?;
        positive(height)?;
        Self::primitive(Shape::Cone(radius, height * 0.5))
    }
    pub fn torus(major: f64, minor: f64) -> Result<Self> {
        positive(major)?;
        positive(minor)?;
        if major <= minor {
            return Err("ring torus requires major > minor".into());
        }
        Self::primitive(Shape::Torus(major, minor))
    }
    pub fn capsule(a: V, b: V, r: f64) -> Result<Self> {
        finite(a)?;
        finite(b)?;
        positive(r)?;
        if a == b {
            return Self::sphere(r)?.translated(a);
        }
        positive(a.distance(b))?;
        Self::primitive(Shape::Capsule(a, b - a, r))
    }
    /// Conservative scaled radial field. Its zero set is the specified ellipsoid.
    pub fn ellipsoid(axes: V) -> Result<Self> {
        finite(axes)?;
        positive(axes.min_element())?;
        Self::make(Shape::Ellipsoid(axes), Metric::Implicit, 1, 1)
    }
    pub fn plane(normal: V, offset: f64) -> Result<Self> {
        finite(normal)?;
        finite(V::splat(offset))?;
        Self::primitive(Shape::Plane(
            normal.try_normalize().ok_or("zero plane normal")?,
            offset,
        ))
    }
    pub fn from_mesh(mesh: &Mesh) -> Result<Self> {
        let index = DistanceIndex::new(mesh)?;
        Self::make(
            Shape::Mesh(index),
            Metric::SignedDistance,
            32 + mesh.triangles().len().ilog2() as usize,
            1,
        )
    }
    pub fn translated(&self, by: V) -> Result<Self> {
        finite(by)?;
        self.wrap(Shape::Translate(self.clone(), by), self.metric())
    }
    pub fn rotated(&self, radians: V) -> Result<Self> {
        finite(radians)?;
        let q = DQuat::from_rotation_z(radians.z)
            * DQuat::from_rotation_y(radians.y)
            * DQuat::from_rotation_x(radians.x);
        self.wrap(Shape::Rotate(self.clone(), q), self.metric())
    }
    pub fn scaled(&self, k: f64) -> Result<Self> {
        positive(k)?;
        self.wrap(Shape::Scale(self.clone(), k), self.metric())
    }
    pub fn combine(&self, b: &Self, op: Op, blend: f64) -> Result<Self> {
        if !(0.0..=1e12).contains(&blend) {
            return Err("blend radius must be nonnegative".into());
        }
        Self::make(
            Shape::Combine(self.clone(), b.clone(), op, blend),
            Metric::Implicit,
            self.0.cost + b.0.cost + 1,
            1 + self.0.depth.max(b.0.depth),
        )
    }
    pub fn shell(&self, thickness: f64) -> Result<Self> {
        positive(thickness)?;
        self.wrap(
            Shape::Shell(self.clone(), 0.5 * thickness),
            Metric::Implicit,
        )
    }
    pub fn displaced(&self, amplitude: f64, period: f64) -> Result<Self> {
        positive(amplitude)?;
        positive(period)?;
        self.wrap(
            Shape::Noise(self.clone(), amplitude, period),
            Metric::Implicit,
        )
    }
    pub fn twisted(&self, angle: f64, height: f64) -> Result<Self> {
        finite(V::splat(angle))?;
        positive(height)?;
        self.wrap(Shape::Twist(self.clone(), angle / height), Metric::Implicit)
    }
    pub fn repeated(&self, n: usize, delta: V) -> Result<Self> {
        if !(2..=256).contains(&n) {
            return Err("repeat count must be 2..256".into());
        }
        finite(delta)?;
        Self::make(
            Shape::Repeat(self.clone(), n, delta),
            Metric::Implicit,
            1 + n * self.0.cost,
            1 + self.0.depth,
        )
    }
    pub fn bounds(&self) -> Option<Bounds> {
        self.support(0.)
    }
    /// Conservative enclosure of {p | f(p) <= level}. None means unbounded.
    fn support(&self, level: f64) -> Option<Bounds> {
        use Shape::*;
        let base = match &self.0.shape {
            Sphere(r) => centered(V::splat(*r)),
            RoundBox(h, _) => centered(*h),
            Cylinder(r, h) | Cone(r, h) => centered(V::new(*r, *h, *r)),
            Capsule(a, v, r) => spread(Bounds::of(&[*a, *a + *v])?, *r),
            Torus(r, t) => centered(V::new(r + t, *t, r + t)),
            Mesh(index) => index.bounds(),
            Ellipsoid(axes) => return Some(centered(*axes * (1. + level / axes.min_element()))),
            Plane(..) => return None,
            Translate(f, t) => return Some(mapped(f.support(level)?, |v| v + *t)),
            Rotate(f, q) => return Some(mapped(f.support(level)?, |v| *q * v)),
            Scale(f, k) => return Some(mapped(f.support(level / k)?, |v| v * *k)),
            Shell(f, t) => return f.support(level + t),
            Noise(f, a, _) => return f.support(level + a),
            Twist(f, _) => {
                let b = f.support(level)?;
                let r = radial(b);
                return Some(Bounds {
                    min: V::new(-r, b.min.y, -r),
                    max: V::new(r, b.max.y, r),
                });
            }
            Repeat(f, n, t) => {
                let b = f.support(level)?;
                let end = *t * (*n - 1) as f64;
                return Some(Bounds {
                    min: b.min + end.min(V::ZERO),
                    max: b.max + end.max(V::ZERO),
                });
            }
            Combine(a, b, op, k) => {
                return match op {
                    Op::Union => {
                        let (x, y) = (a.support(level + k * 0.25)?, b.support(level + k * 0.25)?);
                        Some(Bounds {
                            min: x.min.min(y.min),
                            max: x.max.max(y.max),
                        })
                    }
                    Op::Intersection => match (a.support(level), b.support(level)) {
                        (Some(x), Some(y)) => Some(Bounds {
                            min: x.min.max(y.min),
                            max: x.max.min(y.max),
                        }),
                        (x, y) => x.or(y),
                    },
                    Op::Difference => a.support(level),
                };
            }
        };
        Some(spread(base, level))
    }
    /// Lipschitz upper bound on the given domain. Rigid and uniform scale transforms preserve it.
    pub fn lipschitz(&self, domain: Bounds) -> f64 {
        use Shape::*;
        match &self.0.shape {
            Combine(a, b, _, _) => a.lipschitz(domain).max(b.lipschitz(domain)),
            Translate(f, t) => f.lipschitz(mapped(domain, |p| p - *t)),
            Rotate(f, q) => f.lipschitz(mapped(domain, |p| q.conjugate() * p)),
            Scale(f, k) => f.lipschitz(mapped(domain, |p| p / *k)),
            Shell(f, _) => f.lipschitz(domain),
            Noise(f, a, w) => f.lipschitz(domain) + 3. * 3f64.sqrt() * a / w,
            Twist(f, k) => {
                let r = radial(domain);
                f.lipschitz(Bounds {
                    min: V::new(-r, domain.min.y, -r),
                    max: V::new(r, domain.max.y, r),
                }) * (1. + r * k.abs())
            }
            Repeat(f, n, d) => {
                let s = *d * (*n - 1) as f64;
                f.lipschitz(Bounds {
                    min: domain.min - s.max(V::ZERO),
                    max: domain.max - s.min(V::ZERO),
                })
            }
            _ => 1.,
        }
    }
    pub fn sample(&self, p: V) -> f64 {
        use Shape::*;
        let pair = |x: f64, y: f64| Point2::new(x, y);
        let radius = || pair(p.x, p.z).length();
        match &self.0.shape {
            Sphere(r) => p.length() - r,
            RoundBox(h, r) => {
                let q = p.abs() - *h + *r;
                q.max(V::ZERO).length() + q.max_element().min(0.) - r
            }
            Cylinder(r, h) => {
                let q = pair(radius() - r, p.y.abs() - h);
                q.max(Point2::ZERO).length() + q.max_element().min(0.)
            }
            Cone(r, h) => {
                let s = pair(radius(), p.y + h);
                let edge = pair(-r, 2. * h);
                let local = s - pair(*r, 0.);
                let side = (local - edge * (local.dot(edge) / edge.length_squared()).clamp(0., 1.))
                    .length();
                let cap = pair(local.x.max(0.), s.y).length();
                let d = cap.min(side);
                if s.y >= 0. && s.x * 2. * h <= r * (2. * h - s.y) {
                    -d
                } else {
                    d
                }
            }
            Torus(r, t) => pair(radius() - r, p.y).length() - t,
            Capsule(a, v, r) => {
                let d = p - *a;
                (d - *v * (d.dot(*v) / v.length_squared()).clamp(0., 1.)).length() - r
            }
            Mesh(m) => m.signed_distance(p),
            Ellipsoid(a) => ((p / *a).length() - 1.) * a.min_element(),
            Plane(n, offset) => p.dot(*n) - offset,
            Translate(f, t) => f.sample(p - *t),
            Rotate(f, q) => f.sample(q.conjugate() * p),
            Scale(f, k) => f.sample(p / *k) * k,
            Combine(a, b, op, k) => {
                let (x, y) = (a.sample(p), b.sample(p));
                match op {
                    Op::Union => smooth_min(x, y, *k),
                    Op::Intersection => -smooth_min(-x, -y, *k),
                    Op::Difference => -smooth_min(-x, y, *k),
                }
            }
            Shell(f, t) => f.sample(p).abs() - t,
            Noise(f, a, w) => f.sample(p) + a * (2. * axiom_geometry::value_noise(p / *w) - 1.),
            Twist(f, k) => f.sample(DQuat::from_rotation_y(-p.y * k) * p),
            Repeat(f, n, d) => (0..*n)
                .map(|i| f.sample(p - *d * i as f64))
                .fold(f64::INFINITY, f64::min),
        }
    }
}
fn radial(b: Bounds) -> f64 {
    let h = b.min.abs().max(b.max.abs());
    Point2::new(h.x, h.z).length()
}
fn smooth_min(x: f64, y: f64, k: f64) -> f64 {
    let h = (k - (x - y).abs()).max(0.);
    x.min(y) - if k > 0. { 0.25 * h * h / k } else { 0. }
}
fn screen(m: &Mesh) -> Result<()> {
    let r = m.inspect();
    if !r.passes_basic_checks {
        return Err(format!(
            "conversion failed solid checks, {} open edges, {} nonmanifold edges, {} nonmanifold vertices, {} degenerate faces",
            r.boundary_edges, r.non_manifold_edges, r.non_manifold_vertices, r.degenerate_faces
        ));
    }
    m.check_intersections()
}
