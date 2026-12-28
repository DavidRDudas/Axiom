//! Optional postcondition on the actual emitted triangles, in metres.
use super::*;
use axiom_geometry::{Mesh, Point};

const MAX_COMPARISONS: usize = 32_000_000;
const MAX_DEPTH: usize = 28;

#[derive(Default)]
pub(super) struct Support {
    comparisons: usize,
    covered: usize,
    depth: usize,
    upper: f64,
}

impl Support {
    pub(super) fn report(&self, limit: f64) -> Value {
        json!({
            "limit_m":limit, "upper_bound_m":self.upper,
            "covered_subtriangles":self.covered,"max_depth":self.depth,
            "point_comparisons":self.comparisons
        })
    }

    pub(super) fn check(
        &mut self,
        name: &str,
        mesh: &Mesh,
        points: &[Point],
        limit: f64,
    ) -> Result<(), Value> {
        let mut stack = Vec::with_capacity(MAX_DEPTH + 1);
        let samples = nearest::Index::new(points);
        for (index, t) in mesh.triangles().iter().enumerate() {
            stack.push((t.map(|i| mesh.positions()[i as usize]), 0));
            while let Some((v, depth)) = stack.pop() {
                let unresolved = |why: &str, comparisons: usize| {
                    json!({
                        "code":"INVERSE_UNRESOLVED",
                        "message":format!("surface coverage unresolved on {name}, {why}"),
                        "piece":name, "triangle":index, "limit_m":limit,
                        "point_comparisons":comparisons,"depth":depth
                    })
                };
                let center = (v[0] + v[1] + v[2]) / 3.;
                let Some((nearest, best, work)) =
                    samples.query(center, MAX_COMPARISONS - self.comparisons)
                else {
                    return Err(unresolved("comparison budget exhausted", MAX_COMPARISONS));
                };
                let guard = 128.
                    * f64::EPSILON
                    * v.iter().map(|p| p.abs().max_element()).fold(1., f64::max);
                if best.sqrt() > limit + guard {
                    return Err(json!({
                        "code":"INVERSE_COVERAGE",
                        "message":format!("unsupported surface on {name}, gap {} m exceeds {limit} m",best.sqrt()),
                        "piece":name, "triangle":index, "limit_m":limit,
                        "witness_m":center, "nearest_observation_m":nearest,
                        "gap_m":best.sqrt(), "point_comparisons":self.comparisons + work
                    }));
                }
                // A closed Euclidean ball is convex. One observation within
                // range of all three vertices covers every point inside.
                let upper = v.iter().map(|p| p.distance(nearest)).fold(0., f64::max) + guard;
                if upper <= limit {
                    self.covered += 1;
                    self.upper = self.upper.max(upper);
                    self.depth = self.depth.max(depth);
                } else {
                    if depth == MAX_DEPTH {
                        return Err(unresolved(
                            "subdivision depth exhausted",
                            self.comparisons + work,
                        ));
                    }
                    let lengths = Point::new(
                        v[0].distance_squared(v[1]),
                        v[1].distance_squared(v[2]),
                        v[2].distance_squared(v[0]),
                    );
                    let i = lengths.max_position();
                    let (a, b, c) = (v[i], v[(i + 1) % 3], v[(i + 2) % 3]);
                    let mid = (a + b) * 0.5;
                    stack.push(([mid, b, c], depth + 1));
                    stack.push(([a, mid, c], depth + 1));
                }
                self.comparisons += work;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exhausted_work_is_distinct_from_a_measured_gap() {
        let mesh = axiom_geometry::cuboid(Point::ONE).unwrap();
        let mut s = Support {
            comparisons: MAX_COMPARISONS,
            ..Support::default()
        };
        let d = s.check("stock", &mesh, mesh.positions(), 1.).unwrap_err();
        assert_eq!(d["code"], "INVERSE_UNRESOLVED");
        assert!(d.get("witness_m").is_none());
        let mut s = Support::default();
        s.check("stock", &mesh, mesh.positions(), 0.75).unwrap();
        assert!(s.covered > mesh.triangles().len());
        assert!(s.upper <= 0.75);
    }
}
