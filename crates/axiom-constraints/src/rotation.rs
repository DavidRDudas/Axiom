//! World-space angular increments on SO(3). No geometry or scene dependencies.
use super::{
    Factors, Relation, Row,
    components::{root, solve_with_factors},
};
use glam::{DQuat as Q, DVec3 as V};
use serde::Serialize;
use std::{collections::BTreeMap, sync::Arc};

const TOL: f64 = 1e-9;
#[derive(Debug)]
pub enum Target {
    /// R_a = R_b * relative.
    Frame(Q),
    /// Angle between directed axes, in [0, pi].
    Angle(V, V, f64),
}
#[derive(Debug)]
pub struct Rule {
    pub id: String,
    pub a: usize,
    pub b: usize,
    pub target: Target,
}
#[derive(Debug, Clone, Default, Serialize)]
pub struct Report {
    pub iterations: usize,
    pub variables: usize,
    pub rank: usize,
    pub degrees_of_freedom: usize,
    pub max_error_rad: f64,
    pub residuals_rad: Vec<(String, f64)>,
    pub converged: bool,
}

fn frame_delta(a: Q, b: Q, relative: Q) -> V {
    let mut dq = b * relative * a.conjugate();
    if dq.w < 0. {
        dq = -dq;
    }
    dq.normalize().to_scaled_axis()
}

fn corrections(target: &Target, a: Q, b: Q) -> (f64, Vec<(V, f64)>) {
    match *target {
        Target::Frame(q) => {
            let delta = frame_delta(a, b, q);
            (
                delta.length(),
                V::AXES.into_iter().zip(delta.to_array()).collect(),
            )
        }
        Target::Angle(u, v, theta) => {
            let (x, y) = (a * u, b * v);
            let cross = x.cross(y);
            let angle = cross.length().atan2(x.dot(y));
            let gap = angle - theta;
            let n = if cross.length_squared() < 1e-24 {
                x.any_orthonormal_vector()
            } else {
                cross.normalize()
            };
            let mut rows = vec![(n, gap)];
            if theta == 0. || theta == std::f64::consts::PI {
                // Aligning two directions removes two rotations, leaving axial spin.
                rows.push((x.cross(n).normalize(), 0.));
            }
            (gap.abs(), rows)
        }
    }
}

// A fixed endpoint supplies a boundary orientation, never an unknown linking
// two components. Include both endpoints and the exact target in the key.
// Rule labels are output metadata, always taken from the current input.
#[derive(Clone, PartialEq)]
struct Endpoint {
    index: usize,
    fixed: bool,
    initial: [u64; 4],
}

#[derive(Clone, PartialEq)]
enum Goal {
    Frame([u64; 4]),
    Angle([u64; 3], [u64; 3], u64),
}

#[derive(Clone, PartialEq)]
struct Input(Endpoint, Endpoint, Goal);

#[derive(Clone)]
struct Step {
    errors: Vec<f64>,
    increments: Vec<V>,
    rank: usize,
}

#[derive(Clone)]
struct Trace {
    inputs: Vec<Input>,
    steps: Vec<Step>,
}

#[derive(Default)]
pub struct Cache {
    traces: Vec<Arc<Trace>>,
    factors: Factors,
    /// Components served entirely from an earlier solve.
    pub reused_components: usize,
    /// Includes replayed prefixes when a new edit requires extra updates.
    pub reused_steps: usize,
}
impl Cache {
    pub fn take_projections(&mut self) -> super::ProjectionStore {
        std::mem::take(&mut self.factors)
    }

    /// Projection hits during this solve and charged bytes in the candidate.
    pub fn projection_stats(&self) -> (usize, usize) {
        self.factors.stats()
    }
    pub fn components(&self) -> usize {
        self.traces.len()
    }
}

#[derive(Default)]
struct Component {
    frames: Vec<usize>,
    rules: Vec<usize>,
}

fn partition(fixed: &[bool], rules: &[Rule]) -> (Vec<Component>, Vec<Option<usize>>) {
    let n = fixed.len();
    let mut parents: Vec<_> = (0..n).collect();
    for r in rules {
        if !fixed[r.a] && !fixed[r.b] {
            let a = root(&mut parents, r.a);
            let b = root(&mut parents, r.b);
            parents[a.max(b)] = a.min(b);
        }
    }
    let mut groups = BTreeMap::<usize, Component>::new();
    for (i, r) in rules.iter().enumerate() {
        // Group constant equations together, just like the scalar solver.
        let id = [r.a, r.b]
            .into_iter()
            .find(|&k| !fixed[k])
            .map_or(n, |k| root(&mut parents, k));
        groups.entry(id).or_default().rules.push(i);
    }
    let mut indices = vec![None; n];
    for (i, index) in indices.iter_mut().enumerate() {
        if !fixed[i]
            && let Some(c) = groups.get_mut(&root(&mut parents, i))
        {
            *index = Some(3 * c.frames.len());
            c.frames.push(i);
        }
    }
    (groups.into_values().collect(), indices)
}

impl Component {
    fn inputs(&self, frames: &[Q], fixed: &[bool], rules: &[Rule]) -> Vec<Input> {
        let endpoint = |index: usize| Endpoint {
            index,
            fixed: fixed[index],
            initial: frames[index].to_array().map(f64::to_bits),
        };
        self.rules
            .iter()
            .map(|&i| {
                let r = &rules[i];
                let goal = match r.target {
                    Target::Frame(q) => Goal::Frame(q.to_array().map(f64::to_bits)),
                    Target::Angle(x, y, t) => Goal::Angle(
                        x.to_array().map(f64::to_bits),
                        y.to_array().map(f64::to_bits),
                        t.to_bits(),
                    ),
                };
                Input(endpoint(r.a), endpoint(r.b), goal)
            })
            .collect()
    }

    // A prescribed relative frame supplies three independent signed unit
    // equations. Resolve them together only if each row has a known endpoint.
    // A loop closure still contributes its actual angular error.
    fn ordered_frames(
        &self,
        frames: &[Q],
        indices: &[Option<usize>],
        rules: &[Rule],
    ) -> Option<Step> {
        let n = self.frames.len();
        // The scalar fallback partitions each axis independently.
        if !super::within_factorization_budget(n, self.rules.len()) {
            return None;
        }
        let mut increments = vec![V::ZERO; n];
        let mut known = vec![false; n];
        let mut errors = Vec::with_capacity(self.rules.len());
        let mut rank = 0;
        for &i in &self.rules {
            let r = &rules[i];
            let Target::Frame(q) = r.target else {
                return None;
            };
            let delta = frame_delta(frames[r.a], frames[r.b], q);
            if !delta.is_finite() {
                return None;
            }
            errors.push(delta.length());
            let endpoint = |id: usize| match indices[id] {
                None => Ok(V::ZERO),
                Some(k) if known[k / 3] => Ok(increments[k / 3]),
                Some(k) => Err(k / 3),
            };
            let (pivot, step) = match (endpoint(r.a), endpoint(r.b)) {
                (Err(a), Ok(b)) => (a, delta + b),
                (Ok(a), Err(b)) => (b, a - delta),
                (Ok(_), Ok(_)) => continue,
                (Err(_), Err(_)) => return None,
            };
            increments[pivot] += step;
            known[pivot] = true;
            rank += 3;
        }
        Some(Step {
            errors,
            increments,
            rank,
        })
    }

    fn step(
        &self,
        frames: &[Q],
        indices: &[Option<usize>],
        rules: &[Rule],
        factors: &mut Factors,
    ) -> Result<Step, String> {
        if let Some(step) = self.ordered_frames(frames, indices, rules) {
            return Ok(step);
        }
        self.scalar_step(frames, indices, rules, factors)
    }

    fn scalar_step(
        &self,
        frames: &[Q],
        indices: &[Option<usize>],
        rules: &[Rule],
        factors: &mut Factors,
    ) -> Result<Step, String> {
        let mut rows = Vec::new();
        let mut errors = Vec::with_capacity(self.rules.len());
        for &i in &self.rules {
            let r = &rules[i];
            let (error, directions) = corrections(&r.target, frames[r.a], frames[r.b]);
            errors.push(error);
            for (axis, target) in directions {
                let mut terms = vec![];
                for (id, sign) in [(r.a, 1.), (r.b, -1.)] {
                    if let Some(i) = indices[id] {
                        for k in 0..3 {
                            if axis[k] != 0. {
                                terms.push((i + k, sign * axis[k]));
                            }
                        }
                    }
                }
                rows.push(Row {
                    id: r.id.clone(),
                    terms,
                    target,
                    relation: Relation::Equal,
                    weight: None,
                });
            }
        }
        let (update, _) =
            solve_with_factors(3 * self.frames.len(), &rows, &[], TOL * 0.1, None, factors)?;
        Ok(Step {
            errors,
            rank: update.report.hard_equality_rank,
            increments: update
                .coordinates
                .as_chunks::<3>()
                .0
                .iter()
                .copied()
                .map(V::from_array)
                .collect(),
        })
    }
}

/// Each unpinned frame contributes three angular velocity coordinates. Final
/// acceptance always uses actual angular errors, never an increment norm.
pub fn solve_frames(frames: &mut [Q], fixed: &[bool], rules: &[Rule]) -> Result<Report, String> {
    Ok(solve_frames_cached(frames, fixed, rules, None)?.0)
}

/// Replay unchanged components in lockstep. A different component can change
/// the stopping iteration, even after a local residual has fallen below TOL.
pub fn solve_frames_cached(
    frames: &mut [Q],
    fixed: &[bool],
    rules: &[Rule],
    previous: Option<&Cache>,
) -> Result<(Report, Cache), String> {
    solve_frames_with_projections(frames, fixed, rules, previous, None)
}

/// Use the revision's rotation trace and an optional independent projection store.
pub fn solve_frames_with_projections(
    frames: &mut [Q],
    fixed: &[bool],
    rules: &[Rule],
    previous: Option<&Cache>,
    projections: Option<&super::ProjectionStore>,
) -> Result<(Report, Cache), String> {
    if frames.len() != fixed.len()
        || frames.iter().any(|q| !q.is_finite() || !q.is_normalized())
        || rules.len() > 1024
        || rules.iter().any(|r| {
            r.a >= frames.len()
                || r.b >= frames.len()
                || match r.target {
                    Target::Angle(x, y, t) => {
                        !x.is_normalized()
                            || !y.is_normalized()
                            || !(0.0..=std::f64::consts::PI).contains(&t)
                    }
                    Target::Frame(q) => !q.is_finite() || !q.is_normalized(),
                }
        })
    {
        return Err("invalid angular rule, frame, axis or angle".into());
    }
    let n = 3 * fixed.iter().filter(|&&locked| !locked).count();
    // Apply the scalar solver's aggregate budgets before decomposition.
    // At most six terms per angular row keeps the total below 65,536.
    let rows: usize = rules
        .iter()
        .map(|r| match r.target {
            Target::Frame(_) => 3,
            Target::Angle(_, _, theta) => {
                1 + usize::from(theta == 0. || theta == std::f64::consts::PI)
            }
        })
        .sum();
    if n > 6144 || rows > 2048 {
        return Err("constraint graph budget exceeded".into());
    }
    let (components, indices) = partition(fixed, rules);
    let mut cache = Cache {
        factors: Factors::fork(projections.or_else(|| previous.map(|p| &p.factors))),
        ..Cache::default()
    };
    for (i, c) in components.iter().enumerate() {
        let inputs = c.inputs(frames, fixed, rules);
        let old = previous
            .and_then(|p| p.traces.get(i))
            .filter(|t| t.inputs == inputs);
        cache.traces.push(old.cloned().unwrap_or_else(|| {
            Arc::new(Trace {
                inputs,
                steps: Vec::new(),
            })
        }));
    }
    let mut report = Report {
        variables: n,
        residuals_rad: rules.iter().map(|r| (r.id.clone(), 0.)).collect(),
        ..Default::default()
    };
    let mut increments = vec![V::ZERO; frames.len()];
    for iter in 0..=40 {
        // A hit on the last iteration implies a hit on every preceding one.
        cache.reused_components = 0;
        report.max_error_rad = 0.;
        report.rank = 0;
        for (c, trace) in components.iter().zip(&mut cache.traces) {
            if iter == trace.steps.len() {
                let step = c.step(frames, &indices, rules, &mut cache.factors)?;
                Arc::make_mut(trace).steps.push(step);
            } else {
                cache.reused_components += 1;
                cache.reused_steps += 1;
            }
            let step = &trace.steps[iter];
            report.rank += step.rank;
            for (&i, &error) in c.rules.iter().zip(&step.errors) {
                report.max_error_rad = report.max_error_rad.max(error);
                report.residuals_rad[i].1 = error;
            }
            for (&i, &v) in c.frames.iter().zip(&step.increments) {
                increments[i] = v;
            }
        }
        report.degrees_of_freedom = n - report.rank;
        report.iterations = iter;
        report.converged = report.max_error_rad <= TOL;
        if report.converged || iter == 40 {
            break;
        }
        let mut largest = 0_f64;
        for ((q, &locked), &step) in frames.iter_mut().zip(fixed).zip(&increments) {
            if !locked {
                largest = largest.max(step.length());
                *q = (Q::from_scaled_axis(step.clamp_length_max(1.0)) * *q).normalize();
            }
        }
        if largest < 1e-13 {
            break;
        }
    }
    Ok((report, cache))
}

#[test]
fn ordered_frame_updates_match_axis_rows_and_reject_unresolved_endpoints() {
    let mut frames = vec![Q::from_rotation_x(0.3)];
    let mut rules = Vec::new();
    for i in 1..=50 {
        let (a, b) = if i % 2 == 0 { (i - 1, i) } else { (i, i - 1) };
        let angle = 0.17 * i as f64;
        frames.push(Q::from_rotation_y(angle));
        rules.push(Rule {
            id: i.to_string(),
            a,
            b,
            target: Target::Frame(Q::from_rotation_z(-angle)),
        });
    }
    rules.push(Rule {
        id: "closure".into(),
        a: 1,
        b: 50,
        target: Target::Frame(Q::IDENTITY),
    });
    let mut fixed = vec![false; frames.len()];
    fixed[0] = true;
    let (parts, indices) = partition(&fixed, &rules);
    let c = &parts[0];
    let fast = c.ordered_frames(&frames, &indices, &rules).unwrap();
    let scalar = c
        .scalar_step(&frames, &indices, &rules, &mut Factors::default())
        .unwrap();
    assert_eq!(fast.rank, scalar.rank);
    assert_eq!(fast.errors, scalar.errors);
    assert!(
        fast.increments
            .iter()
            .zip(scalar.increments)
            .all(|(a, b)| a.to_array().map(f64::to_bits) == b.to_array().map(f64::to_bits))
    );
    rules.swap(0, 1);
    assert!(c.ordered_frames(&frames, &indices, &rules).is_none());
    rules.swap(0, 1);
    rules[2].target = Target::Angle(V::X, V::Y, 0.);
    assert!(c.ordered_frames(&frames, &indices, &rules).is_none());
}

#[test]
fn long_ordered_chain_keeps_the_factorization_limit() {
    let rules: Vec<_> = (1..=465)
        .map(|i| Rule {
            id: i.to_string(),
            a: i,
            b: i - 1,
            target: Target::Frame(Q::IDENTITY),
        })
        .collect();
    let mut fixed = [false; 466];
    fixed[0] = true;
    let error = solve_frames(&mut [Q::IDENTITY; 466], &fixed, &rules).unwrap_err();
    assert!(error.contains("factorization budget"));
}

#[test]
fn relative_and_axial_rotation() {
    let mut q = [Q::IDENTITY; 3];
    let rules = [
        Rule {
            id: "pivot".into(),
            a: 1,
            b: 0,
            target: Target::Frame(Q::from_rotation_z(1.4)),
        },
        Rule {
            id: "shaft".into(),
            a: 2,
            b: 1,
            target: Target::Angle(V::X, V::Y, 0.),
        },
    ];
    let r = solve_frames(&mut q, &[true, false, false], &rules).unwrap();
    assert!(r.converged && r.degrees_of_freedom == 1);
    assert!((q[2] * V::X - q[1] * V::Y).length() < TOL);
    assert!(
        !solve_frames(&mut [Q::IDENTITY; 3], &[true; 3], &rules)
            .unwrap()
            .converged
    );
}
