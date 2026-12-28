//! Deterministic minimum-displacement solves for bounded sets of spatial coordinates.
//! Lengths and residuals use metres. Rows are sparse until factorization.
use serde::Serialize;

mod components;
mod factors;
pub mod linkage;
use factors::{Direction, Factors};
pub mod rotation;
pub use components::{Cache, solve_cached, solve_with_projections};
pub use factors::Factors as ProjectionStore;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Relation {
    Equal,
    AtLeast,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Row {
    pub id: String,
    pub terms: Vec<(usize, f64)>,
    pub target: f64,
    pub relation: Relation,
    pub weight: Option<f64>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Distance {
    pub id: String,
    pub axes: [Vec<(usize, f64)>; 3],
    pub offset: [f64; 3],
    pub target: f64,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Residual {
    pub id: String,
    pub error_m: f64,
    pub weight: Option<f64>,
    pub violation: bool,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct Report {
    pub converged: bool,
    pub components: usize,
    pub reused_components: usize,
    pub iterations: usize,
    pub projection_sweeps: usize,
    pub variables: usize,
    pub hard_equality_rank: usize,
    pub degrees_of_freedom: usize,
    pub redundant_equalities: usize,
    pub tolerance_m: f64,
    pub max_hard_error_m: f64,
    pub weighted_squared_error: f64,
    pub residuals: Vec<Residual>,
    pub conflicts: Vec<String>,
}

#[derive(Debug)]
pub struct Solution {
    pub coordinates: Vec<f64>,
    pub report: Report,
}
fn dot(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(u, v)| u * v).sum()
}
fn add(a: &mut [f64], b: &[f64], s: f64) {
    for (x, y) in a.iter_mut().zip(b) {
        *x += y * s
    }
}
fn eval(terms: &[(usize, f64)], x: &[f64]) -> f64 {
    terms.iter().map(|&(i, c)| x[i] * c).sum()
}
#[cfg(test)]
fn project(v: &mut [f64], basis: &[Vec<f64>]) {
    for _ in 0..2 {
        for q in basis {
            let r = dot(v, q);
            add(v, q, -r)
        }
    }
}
impl Distance {
    fn delta(&self, x: &[f64]) -> [f64; 3] {
        std::array::from_fn(|i| self.offset[i] + eval(&self.axes[i], x))
    }
    fn linearize(&self, x: &[f64], axis: usize, stalled: bool, tol: f64) -> Row {
        let d = self.delta(x);
        let len = dot(&d, &d).sqrt();
        // The radial gradient can be parallel to a pinned axis. If we stalled
        // inside the sphere, try a different tangent plane to leave that axis.
        let normal = if len > 0. && !(stalled && self.target - len > tol) {
            d.map(|c| c / len)
        } else {
            let mut n = [0.; 3];
            n[axis] = 1.;
            n
        };
        let mut terms = vec![];
        for (i, v) in normal.into_iter().enumerate() {
            terms.extend(self.axes[i].iter().map(|&(j, c)| (j, c * v)));
        }
        Row {
            id: self.id.clone(),
            terms,
            target: self.target - dot(&self.offset, &normal),
            relation: Relation::Equal,
            weight: None,
        }
    }
}

struct Linear {
    x: Vec<f64>,
    rank: usize,
    redundant: usize,
    sweeps: usize,
    settled: bool,
}

// For unit equalities with at most one new coordinate per row, projecting
// twice against the resolved axes leaves just a signed coordinate vector.
// Keep row order, including fully determined rows and their redundancy test.
fn ordered_units(n: usize, rows: &[Row], tol: f64) -> Option<Linear> {
    let mut x = vec![0.; n];
    let mut known = vec![false; n];
    let mut rank = 0;
    let mut redundant = 0;
    for r in rows {
        if r.weight.is_some()
            || r.relation != Relation::Equal
            || r.terms.len() > 2
            || matches!(r.terms.as_slice(), [(a,_),(b,_)] if a == b)
        {
            return None;
        }
        let mut pivot = None;
        for &(i, sign) in &r.terms {
            if sign.abs() != 1. {
                return None;
            }
            if !known[i] && pivot.replace((i, sign)).is_some() {
                return None;
            }
        }
        let gap = r.target - eval(&r.terms, &x);
        if !gap.is_finite() {
            return None;
        }
        if let Some((i, sign)) = pivot {
            x[i] += sign * gap;
            known[i] = true;
            rank += 1;
        } else if gap.abs() <= tol {
            redundant += 1;
        }
    }
    Some(Linear {
        x,
        rank,
        redundant,
        sweeps: 0,
        settled: true,
    })
}

fn linear(n: usize, rows: &[Row], tol: f64, factors: Option<&mut Factors>) -> Linear {
    if let Some(result) = ordered_units(n, rows, tol) {
        return result;
    }
    projected_linear(n, rows, tol, factors)
}

fn projected_linear(n: usize, rows: &[Row], tol: f64, mut factors: Option<&mut Factors>) -> Linear {
    let count = rows.iter().filter(|r| r.weight.is_some()).count();
    let size = n + count;
    let mut x = vec![0.; size];
    let mut basis = vec![];
    let mut slack = n;
    let mut rank = 0;
    let mut redundant = 0;
    let mut bounds = vec![];
    let mut ordered: Vec<_> = rows.iter().collect();
    ordered.sort_by_key(|r| (r.relation == Relation::AtLeast, r.weight.is_some()));
    let charge = factors
        .as_ref()
        .and_then(|_| Factors::metadata_words(size, rows));
    let plan = charge.and_then(|_| factors.as_mut()?.lookup(n, rows));
    let mut capture = charge
        .filter(|_| plan.is_none())
        .map(|words| (words, Vec::with_capacity(rows.len())));
    for (index, r) in ordered.into_iter().enumerate() {
        let mut a = vec![0.; size];
        for &(i, v) in &r.terms {
            a[i] += v;
        }
        // A soft equality gets a private slack, so it cannot displace a hard solution.
        if let Some(w) = r.weight {
            a[slack] = 1e-6 / w.sqrt();
            slack += 1;
        }
        let local;
        let direction = if let Some(p) = &plan {
            &p.directions[index]
        } else {
            let d = Direction::new(&a, r.relation, &mut basis);
            if let Some((_, entries)) = &mut capture {
                entries.push(d);
                &entries[index]
            } else {
                local = d;
                &local
            }
        };
        if direction.q.is_empty() {
            if r.relation == Relation::Equal
                && r.weight.is_none()
                && (dot(&a, &x) - r.target).abs() <= tol
            {
                redundant += 1
            }
            continue;
        }
        if r.relation == Relation::AtLeast {
            let mut normal = vec![0.; size];
            direction.advance(&mut normal, 1.);
            bounds.push((a, normal, direction.norm2, r.target, 0_f64));
            continue;
        }
        let gap = r.target - dot(&a, &x);
        direction.advance(&mut x, gap / direction.norm2);
        if r.weight.is_none() {
            rank += 1
        }
    }
    if let (Some(cache), Some((words, directions))) = (factors, capture) {
        cache.insert(n, rows, directions, words);
    }
    // Dual coordinate projection onto half-spaces restricted to the equality null space.
    let mut settled = bounds.is_empty();
    let mut sweeps = 0;
    while !settled && sweeps < 512 {
        sweeps += 1;
        let mut step = 0_f64;
        for (a, q, k, target, lambda) in &mut bounds {
            let next = (*lambda + (*target - dot(a, &x)) / *k).max(0.);
            add(&mut x, q, next - *lambda);
            step = step.max((next - *lambda).abs() * k.sqrt());
            *lambda = next;
        }
        settled = step <= tol;
    }
    x.truncate(n);
    Linear {
        x,
        rank,
        redundant,
        sweeps,
        settled,
    }
}

/// Return the diagnostics even when hard constraints conflict. Commit only converged results.
pub fn solve(n: usize, rows: &[Row], distances: &[Distance], tol: f64) -> Result<Solution, String> {
    Ok(solve_cached(n, rows, distances, tol, None)?.0)
}

fn within_factorization_budget(size: usize, m: usize) -> bool {
    size <= 768 && m <= 2048 && m * size * size.min(m) <= 100_000_000
}

fn solve_component(
    n: usize,
    rows: &[Row],
    distances: &[Distance],
    tol: f64,
    factors: &mut Factors,
) -> Result<Solution, String> {
    let size = n.saturating_add(rows.iter().filter(|r| r.weight.is_some()).count());
    let m = rows.len().saturating_add(distances.len());
    if !within_factorization_budget(size, m) || distances.len() > 128 {
        return Err("constraint factorization budget exceeded, split this assembly".into());
    }
    let valid = |terms: &[(usize, f64)]| {
        terms
            .iter()
            .all(|&(i, c)| i < n && c.is_finite() && c.abs() <= 1e12)
    };
    if !tol.is_finite()
        || tol <= 0.
        || rows.iter().any(|r| {
            !valid(&r.terms)
                || !r.target.is_finite()
                || r.weight
                    .is_some_and(|w| !(1e-6..=1e6).contains(&w) || r.relation != Relation::Equal)
        })
        || distances.iter().any(|d| {
            !d.target.is_finite()
                || d.target < 0.
                || !d.axes.iter().all(|a| valid(a))
                || !d.offset.iter().all(|v| v.is_finite())
        })
    {
        return Err("invalid coordinate, tolerance, weight or constraint".into());
    }
    let mut result = linear(n, rows, tol, Some(factors));
    let mut iterations = 1;
    let mut sweeps = result.sweeps;
    let mut stationary = distances.is_empty();
    let mut stalled = false;
    let mut all = std::borrow::Cow::Borrowed(rows);
    while !stationary && iterations < 48 {
        let augmented = all.to_mut();
        augmented.truncate(rows.len());
        for d in distances {
            augmented.push(d.linearize(&result.x, (iterations - 1) % 3, stalled, tol))
        }
        let next = linear(n, augmented, tol, None);
        let stable = next
            .x
            .iter()
            .zip(&result.x)
            .all(|(a, b)| (a - b).abs() <= tol);
        iterations += 1;
        sweeps += next.sweeps;
        result = next;
        stalled = stable;
        stationary = stable
            && distances.iter().all(|d| {
                let delta = d.delta(&result.x);
                (dot(&delta, &delta).sqrt() - d.target).abs() <= tol
            });
    }
    let mut residuals = vec![];
    let mut conflicts = vec![];
    let mut max = 0_f64;
    let mut cost = 0.;
    for (i, r) in all.iter().enumerate() {
        let error = if i < rows.len() {
            let gap = eval(&r.terms, &result.x) - r.target;
            if r.relation == Relation::AtLeast {
                gap.min(0.)
            } else {
                gap
            }
        } else {
            let d = &distances[i - rows.len()];
            let delta = d.delta(&result.x);
            dot(&delta, &delta).sqrt() - d.target
        };
        if !error.is_finite() {
            return Err("non-finite residual, rescale the model".into());
        }
        let violation = r.weight.is_none() && error.abs() > tol;
        if violation {
            conflicts.push(r.id.clone())
        }
        if let Some(w) = r.weight {
            cost += w * error * error
        } else {
            max = max.max(error.abs())
        }
        residuals.push(Residual {
            id: r.id.clone(),
            error_m: error,
            weight: r.weight,
            violation,
        });
    }
    if !cost.is_finite() || result.x.iter().any(|v| !v.is_finite()) {
        return Err("non-finite solution".into());
    }
    Ok(Solution {
        coordinates: result.x,
        report: Report {
            converged: stationary && result.settled && conflicts.is_empty(),
            components: 1,
            reused_components: 0,
            iterations,
            projection_sweeps: sweeps,
            variables: n,
            hard_equality_rank: result.rank,
            degrees_of_freedom: n - result.rank,
            redundant_equalities: result.redundant,
            tolerance_m: tol,
            max_hard_error_m: max,
            weighted_squared_error: cost,
            residuals,
            conflicts,
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(terms: Vec<(usize, f64)>, target: f64) -> Row {
        Row {
            id: "r".into(),
            terms,
            target,
            weight: None,
            relation: Relation::Equal,
        }
    }

    #[test]
    fn ordered_pivots_match_dense_projection_including_redundant_rows() {
        let mut rows = vec![row(vec![(0, -1.)], -0.)];
        for i in 1..64 {
            let mut terms = vec![(i, if i % 3 == 0 { -1. } else { 1. }), ((i - 1) / 2, -1.)];
            if i % 2 == 0 {
                terms.reverse();
            }
            rows.push(row(terms, (i as f64).sin()));
        }
        rows.push(rows[23].clone());
        rows.push(row(vec![(63, 1.), (4, -1.)], -3.));
        rows.push(row(vec![], 0.));
        let fast = ordered_units(65, &rows, 1e-9).unwrap();
        let dense = projected_linear(65, &rows, 1e-9, None);
        assert_eq!(fast.rank, 64);
        assert_eq!(fast.redundant, 2);
        assert_eq!(fast.rank, dense.rank);
        assert_eq!(fast.redundant, dense.redundant);
        assert!(
            fast.x
                .iter()
                .zip(dense.x)
                .all(|(x, y)| x.to_bits() == y.to_bits())
        );
        let result = solve(65, &rows, &[], 1e-9).unwrap();
        assert!(!result.report.converged);
        assert_eq!(result.report.conflicts.len(), 1);
        assert_eq!(result.report.degrees_of_freedom, 1);
    }

    #[test]
    fn ordered_pivots_fall_back_before_changing_the_minimum_norm() {
        let mut soft = row(vec![(1, 1.)], 2.);
        soft.weight = Some(2.);
        let mut bound = row(vec![(1, 1.)], 4.);
        bound.relation = Relation::AtLeast;
        for last in [
            row(vec![(1, 1.), (2, -1.)], 2.),
            row(vec![(1, 1.), (1, -1.)], 2.),
            row(vec![(1, 0.5)], 2.),
            row(vec![(0, -1.), (1, 1.), (2, 1.)], 2.),
            soft,
            bound,
        ] {
            let rows = [row(vec![(0, 1.)], 3.), last];
            assert!(ordered_units(3, &rows, 1e-9).is_none());
            assert_eq!(
                linear(3, &rows, 1e-9, None).x,
                projected_linear(3, &rows, 1e-9, None).x
            );
        }
    }

    #[test]
    fn trimmed_basis_matches_full_two_pass_projection() {
        let mut dense = Vec::new();
        let mut basis = Vec::new();
        for i in 0..100 {
            let mut a = vec![0.; 68];
            for j in 0..=i % 5 {
                a[(i * 23 + j * 7) % 68] = (i as f64 + j as f64).cos();
            }
            if i % 9 == 0 {
                a.fill(0.);
            }
            if i % 7 == 0 {
                a[23] = 1e-18;
            }
            let mut q = a.clone();
            project(&mut q, &dense);
            let k = dot(&q, &q);
            let d = Direction::new(&a, Relation::Equal, &mut basis);
            assert_eq!(k.to_bits(), d.norm2.to_bits());
            if k <= 1e-26 * dot(&a, &a).max(1.) {
                assert!(d.q.is_empty());
            } else {
                let mut restored = vec![0.; q.len()];
                d.advance(&mut restored, 1.);
                for (&x, y) in q.iter().zip(restored) {
                    assert_eq!(x.to_bits(), y.to_bits());
                }
                dense.push(q.into_iter().map(|v| v / k.sqrt()).collect());
            }
        }
    }

    #[test]
    fn projected_edits_keep_free_motion_and_recompute_conflicts() {
        let mut rows: Vec<_> = (1..20)
            .rev()
            .map(|i| row(vec![(i, 1.), (i - 1, -1.)], 1.))
            .collect();
        let (free, before) = solve_cached(20, &rows, &[], 1e-9, None).unwrap();
        assert!(free.report.converged);
        assert_eq!(free.report.degrees_of_freedom, 1);
        assert!((free.coordinates[0] + 9.5).abs() < 1e-12);
        rows[5].target = 2.;
        let (edit, after) = solve_cached(20, &rows, &[], 1e-9, Some(&before)).unwrap();
        assert_eq!(after.projection_stats().0, 1);
        assert_eq!(
            edit.coordinates,
            solve(20, &rows, &[], 1e-9).unwrap().coordinates
        );
        assert!(edit.coordinates.iter().sum::<f64>().abs() < 1e-12);
        rows.push(rows[3].clone());
        let (_, redundant) = solve_cached(20, &rows, &[], 1e-9, Some(&after)).unwrap();
        assert_eq!(redundant.projection_stats().0, 0);
        rows.last_mut().unwrap().target += 1e-5;
        rows.last_mut().unwrap().id = "closure".into();
        let (conflict, candidate) = solve_cached(20, &rows, &[], 1e-9, Some(&redundant)).unwrap();
        assert_eq!(candidate.projection_stats().0, 1);
        assert_eq!(conflict.report.conflicts, ["closure"]);
        let (relaxed, _) = solve_cached(20, &rows, &[], 1e-4, Some(&redundant)).unwrap();
        assert!(relaxed.report.converged);
        assert_eq!(relaxed.report.redundant_equalities, 1);
    }

    #[test]
    fn mixed_projections_require_identical_order_terms_and_weights() {
        let mut rows: Vec<_> = (1..16)
            .map(|i| row(vec![(i, 1.), (i - 1, -1.)], 0.))
            .collect();
        rows[3].weight = Some(2.);
        rows[7].relation = Relation::AtLeast;
        let (_, cache) = solve_cached(16, &rows, &[], 1e-9, None).unwrap();
        rows[7].target = 2.;
        rows[3].target = -0.5;
        for i in 0..6 {
            let mut trial = rows.clone();
            match i {
                0 => (),
                1 => trial[3].weight = Some(3.),
                2 => trial[2].terms.reverse(),
                3 => trial[7].relation = Relation::Equal,
                4 => trial[5].terms[0].1 = 1.0000000000000002,
                _ => trial.swap(2, 4),
            }
            let (edit, next) = solve_cached(16, &trial, &[], 1e-9, Some(&cache)).unwrap();
            assert_eq!(next.projection_stats().0, usize::from(i == 0));
            let fresh = solve(16, &trial, &[], 1e-9).unwrap();
            assert_eq!(edit.coordinates, fresh.coordinates);
            assert_eq!(edit.report.residuals, fresh.report.residuals);
            assert_eq!(
                edit.report.projection_sweeps,
                fresh.report.projection_sweeps
            );
            assert_eq!(
                edit.report.weighted_squared_error,
                fresh.report.weighted_squared_error
            );
        }
    }
}
