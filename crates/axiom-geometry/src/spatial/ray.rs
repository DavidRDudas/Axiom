//! Two-sided first-hit queries on the native f64 triangles.
use super::*;

fn crosses(bounds: Bounds, origin: Point, dir: Point, mut far: f64) -> bool {
    let mut near = 0f64;
    for i in 0..3 {
        if dir[i] == 0. {
            if origin[i] < bounds.min[i] || origin[i] > bounds.max[i] {
                return false;
            }
            continue;
        }
        let a = (bounds.min[i] - origin[i]) / dir[i];
        let b = (bounds.max[i] - origin[i]) / dir[i];
        near = near.max(a.min(b));
        far = far.min(a.max(b));
        if near > far {
            return false;
        }
    }
    true
}

fn hit(origin: Point, dir: Point, [a, b, c]: [Point; 3]) -> Option<f64> {
    let (e, f) = (b - a, c - a);
    let h = dir.cross(f);
    let det = e.dot(h);
    if det.abs() <= 16. * f64::EPSILON * e.length() * h.length() {
        return None;
    }
    let s = origin - a;
    let u = s.dot(h) / det;
    let q = s.cross(e);
    let v = dir.dot(q) / det;
    let t = f.dot(q) / det;
    (u >= 0. && v >= 0. && u + v <= 1. && t > 0.).then_some(t)
}

impl Bvh<'_> {
    /// First positive t along origin + t * direction, in the caller's units.
    /// Each visited node and tested face consumes one unit of shared work.
    pub fn first_ray_hit(
        &self,
        origin: Point,
        direction: Point,
        remaining: &mut usize,
    ) -> Result<Option<f64>> {
        if !origin.is_finite() || !direction.is_finite() || direction == Point::ZERO {
            return Err("invalid ray".into());
        }
        if self.nodes.is_empty() {
            return Ok(None);
        }
        let mut stack = vec![0];
        let mut best = f64::INFINITY;
        let mut charge = || -> Result<()> {
            *remaining = remaining.checked_sub(1).ok_or("ray budget exhausted")?;
            Ok(())
        };
        while let Some(i) = stack.pop() {
            charge()?;
            let node = &self.nodes[i];
            if !crosses(node.bounds, origin, direction, best) {
                continue;
            }
            if let Some(children) = node.children {
                stack.extend(children);
            } else {
                for &id in &self.ids[node.start..node.end] {
                    charge()?;
                    if let Some(t) = hit(origin, direction, self.mesh.triangle_points(id as usize))
                    {
                        best = best.min(t);
                    }
                }
            }
        }
        Ok(best.is_finite().then_some(best))
    }
}

#[test]
fn axial_distance_inside_parallel_miss_and_budget() {
    let m = cuboid(Point::ONE).unwrap();
    let index = Bvh::new(&m);
    let mut budget = 100;
    assert_eq!(
        index
            .first_ray_hit(2. * Point::Y, -2. * Point::Y, &mut budget)
            .unwrap(),
        Some(0.75)
    );
    assert_eq!(
        index
            .first_ray_hit(Point::ZERO, Point::Z, &mut budget)
            .unwrap(),
        Some(0.5)
    );
    assert_eq!(
        index
            .first_ray_hit(Point::X, Point::Z, &mut budget)
            .unwrap(),
        None
    );
    assert!(index.first_ray_hit(Point::ZERO, Point::X, &mut 1).is_err());
    assert!(
        index
            .first_ray_hit(Point::ZERO, Point::ZERO, &mut budget)
            .is_err()
    );
}
