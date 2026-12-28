//! Iteratively separate the actual surfaces in the translation solver.
use super::*;
use axiom_geometry::{Bvh, DEFAULT_SCAN_BUDGET, Proximity};

const TOL: f64 = 1e-9;
#[derive(Debug, Clone, Serialize)]
pub struct Clearance {
    pub reused: bool,
    pub line: usize,
    pub a: String,
    pub b: String,
    pub minimum_m: f64,
    pub query: Proximity,
    pub iterations: usize,
}
pub(super) struct Pair<'a> {
    pub d: &'a Directive,
    pub a: usize,
    pub b: usize,
}
impl Pair<'_> {
    fn row(&self, n: Point, goal: f64) -> Row {
        let terms = (0..3)
            .filter(|&k| n[k] != 0.)
            .flat_map(|k| [(self.a + k, -n[k]), (self.b + k, n[k])])
            .collect();
        Row {
            id: format!(
                "{}:clearance({},{})",
                self.d.line, self.d.names[0], self.d.names[1]
            ),
            terms,
            target: goal,
            relation: Relation::AtLeast,
            weight: None,
        }
    }
}

fn check(a: &Mesh, b: &Mesh, remaining: &mut usize) -> Result<Proximity> {
    let q = Bvh::new(a).proximity(&Bvh::new(b), *remaining)?;
    *remaining -= q.work;
    Ok(q)
}
impl Scene {
    /// Check the same f32 world positions that GLB will store.
    pub fn check_f32_clearance(&self, parts: &[Part]) -> Result<Vec<Clearance>> {
        let mut remaining = DEFAULT_SCAN_BUDGET;
        let mut verified = vec![];
        for rule in &self.clearances {
            let rounded = |name: &str| -> Result<Mesh> {
                let m = &parts
                    .iter()
                    .find(|p| p.name == name)
                    .ok_or("missing part for clearance")?
                    .mesh;
                let m = Mesh::new(
                    m.positions()
                        .iter()
                        .map(|v| v.as_vec3().as_dvec3())
                        .collect(),
                    m.triangles().to_vec(),
                )?;
                if !m.inspect().passes_basic_checks {
                    return Err(format!("invalid rounded mesh {name}"));
                }
                m.check_intersections()?;
                Ok(m)
            };
            let query = check(&rounded(&rule.a)?, &rounded(&rule.b)?, &mut remaining)?;
            if query.solid_distance_m + TOL < rule.minimum_m {
                return Err(format!(
                    "line {}: f32 clearance between {} and {} becomes {:.12} m, required {:.12} m. Add margin, recenter or use OBJ",
                    rule.line, rule.a, rule.b, query.solid_distance_m, rule.minimum_m
                ));
            }
            verified.push(Clearance {
                query,
                reused: false,
                ..rule.clone()
            });
        }
        Ok(verified)
    }
}
pub(super) fn resolve(
    system: &mut System<'_>,
    parts: &[Part],
    pairs: &[Pair<'_>],
    previous: Option<&SceneCache>,
    projections: Option<&solver::ProjectionStore>,
    first: usize,
) -> std::result::Result<(solver::Solution, solver::Cache, Vec<Clearance>), Failure> {
    let n = 3 * system.indices.len();
    let solve = |rows: &[Row]| {
        solver::solve_with_projections(
            n,
            rows,
            &system.distances,
            TOL,
            previous.map(|p| &p.solver),
            projections,
        )
        .map_err(|e| fail(first, e))
    };
    let mut remaining = DEFAULT_SCAN_BUDGET;
    let mut candidates = Vec::new();
    let mut inserted = BTreeMap::new();
    if pairs.len() > 128 {
        return Err(fail(first, "maximum 128 clearance rules"));
    }
    for iteration in 0..=24 {
        let (solution, cache) = solve(&system.rows)?;
        if !solution.report.converged || pairs.is_empty() {
            return Ok((solution, cache, vec![]));
        }
        let x = &solution.coordinates;
        let mut placed = BTreeMap::new();
        let mut violated = None;
        candidates.clear();
        for (index, pair) in pairs.iter().enumerate() {
            let d = pair.d;
            let a = &d.names[0];
            let b = &d.names[1];
            let min = d.values[0];
            let offset = |i| Point::from_slice(&x[i..]);
            // A material-only edit cannot change the witness points. Require the
            // exact same placements and shared local geometry on both sides.
            if let Some(old) = previous
                && let Some(hit) = old.clearances.get(index)
                && hit.a == *a
                && hit.b == *b
                && hit.query.solid_distance_m + TOL >= min
                && [(a, pair.a), (b, pair.b)].iter().all(|&(name, i)| {
                    let e = &system.nodes[name];
                    let pose =
                        Transform::from_rotation_translation(e.world_rotation, e.world + offset(i));
                    let (index, part) = parts
                        .iter()
                        .enumerate()
                        .find(|(_, p)| p.name == *name)
                        .unwrap();
                    old.matching(index, part).is_some_and(|p| p.pose == pose)
                })
            {
                candidates.push(Clearance {
                    reused: true,
                    line: d.line,
                    minimum_m: min,
                    iterations: iteration,
                    ..hit.clone()
                });
                continue;
            }
            for (id, i) in [(a, pair.a), (b, pair.b)] {
                if !placed.contains_key(id) {
                    let e = &system.nodes[id];
                    let source = &parts.iter().find(|p| p.name == *id).unwrap().mesh;
                    let m = source
                        .transformed(Transform::from_rotation_translation(
                            e.world_rotation,
                            e.world + offset(i),
                        ))
                        .map_err(|s| fail(d.line, s))?;
                    if !m.inspect().passes_basic_checks {
                        return Err(fail(
                            d.line,
                            format!("invalid solid {id} in clearance query"),
                        ));
                    }
                    m.check_intersections().map_err(|e| fail(d.line, e))?;
                    placed.insert(id.clone(), m);
                }
            }
            let (left, right) = (&placed[a], &placed[b]);
            let q = check(left, right, &mut remaining).map_err(|e| fail(d.line, e))?;
            if q.solid_distance_m + TOL >= min {
                candidates.push(Clearance {
                    reused: false,
                    line: d.line,
                    a: a.clone(),
                    b: b.clone(),
                    minimum_m: min,
                    query: q,
                    iterations: iteration,
                });
                continue;
            }
            violated = Some(d.line);
            let relative = offset(pair.b) - offset(pair.a);
            let mut proposals = vec![];
            if q.solid_distance_m > 0.
                && let Some([u, v]) = q.closest_points
            {
                let dir = (v - u).normalize();
                proposals.push(pair.row(dir, dir.dot(relative) + min - q.solid_distance_m));
            }
            // At overlap or containment there is no reliable outward gradient.
            // Test both signs of each support axis, retaining the shortest
            // feasible displacement. Every solution is queried again.
            let l = left.bounds().unwrap();
            let r = right.bounds().unwrap();
            for k in 0..3 {
                proposals.push(pair.row(Point::AXES[k], relative[k] + l.max[k] - r.min[k] + min));
                proposals.push(pair.row(-Point::AXES[k], -relative[k] + r.max[k] - l.min[k] + min));
            }
            let slot = *inserted.entry(index).or_insert_with(|| {
                system.rows.push(proposals[0].clone());
                system.rows.len() - 1
            });
            let mut best = None;
            let mut cost = f64::INFINITY;
            for row in proposals {
                system.rows[slot] = row;
                let trial = solve(&system.rows)?.0;
                if !trial.report.converged {
                    continue;
                }
                let step = trial
                    .coordinates
                    .iter()
                    .zip(x)
                    .map(|(a, b)| (a - b).powi(2))
                    .sum::<f64>();
                if step < cost {
                    cost = step;
                    best = Some(system.rows[slot].clone());
                }
            }
            let Some(row) = best else {
                let mut report = solution.report;
                report.converged = false;
                let id = system.rows[slot].id.clone();
                report.conflicts.push(id.clone());
                let error = min - q.solid_distance_m;
                report.max_hard_error_m = error.max(report.max_hard_error_m);
                report.residuals.push(solver::Residual {
                    id,
                    error_m: -error,
                    weight: None,
                    violation: true,
                });
                return Err(Failure {
                    rotation: None,
                    line: d.line,
                    message: format!(
                        "clearance {a} to {b} is {:.12} m, required {min} m. Release a placement constraint or adjust dimensions",
                        q.solid_distance_m
                    ),
                    report: Some(Box::new(report)),
                });
            };
            system.rows[slot] = row;
        }
        if violated.is_none() {
            return Ok((solution, cache, candidates));
        }
        if iteration == 24 {
            return Err(fail(
                violated.unwrap(),
                "clearance iteration limit, revise anchors or allow more space",
            ));
        }
    }
    unreachable!()
}
