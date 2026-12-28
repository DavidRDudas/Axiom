//! Decompose the row/coordinate graph. A Euclidean distance joins all of its axes.
use super::*;
use std::{collections::BTreeMap, sync::Arc};

#[derive(Default, PartialEq)]
struct Block {
    variables: Vec<usize>,
    rows: Vec<Row>,
    distances: Vec<Distance>,
}

#[derive(Default)]
pub struct Cache {
    blocks: BTreeMap<usize, Arc<(Block, Solution)>>,
    factors: Factors,
}

impl Cache {
    pub fn take_projections(&mut self) -> ProjectionStore {
        std::mem::take(&mut self.factors)
    }

    /// Projection hits during this solve and charged bytes in the candidate.
    pub fn projection_stats(&self) -> (usize, usize) {
        self.factors.stats()
    }
}

pub(super) fn root(parent: &mut [usize], mut i: usize) -> usize {
    while parent[i] != i {
        parent[i] = parent[parent[i]];
        i = parent[i];
    }
    i
}

/// Return a separate candidate cache so a failed edit never changes the last good solution.
pub fn solve_cached(
    n: usize,
    rows: &[Row],
    distances: &[Distance],
    tol: f64,
    previous: Option<&Cache>,
) -> Result<(Solution, Cache), String> {
    solve_with_projections(n, rows, distances, tol, previous, None)
}

/// Keep whole-solution reuse tied to the revision, even when the projection
/// store came from a different edit or branch of the same session.
pub fn solve_with_projections(
    n: usize,
    rows: &[Row],
    distances: &[Distance],
    tol: f64,
    previous: Option<&Cache>,
    projections: Option<&ProjectionStore>,
) -> Result<(Solution, Cache), String> {
    let mut factors = Factors::fork(projections.or_else(|| previous.map(|p| &p.factors)));
    let (solution, mut cache) =
        solve_with_factors(n, rows, distances, tol, previous, &mut factors)?;
    cache.factors = factors;
    Ok((solution, cache))
}

pub(super) fn solve_with_factors(
    n: usize,
    rows: &[Row],
    distances: &[Distance],
    tol: f64,
    previous: Option<&Cache>,
    factors: &mut Factors,
) -> Result<(Solution, Cache), String> {
    if n > 6144 || rows.len() + distances.len() > 2048 || distances.len() > 128 {
        return Err("constraint graph budget exceeded".into());
    }
    if !tol.is_finite() || tol <= 0. {
        return Err("invalid tolerance".into());
    }
    // Index n collects constant equations. Isolated coordinates stay at zero.
    let mut parents: Vec<_> = (0..=n).collect();
    let mut representatives = Vec::new();
    let mut terms = 0;
    for axes in rows
        .iter()
        .map(|r| std::slice::from_ref(&r.terms))
        .chain(distances.iter().map(|d| d.axes.as_slice()))
    {
        let mut id = n;
        for &(i, _) in axes.iter().flatten() {
            terms += 1;
            if i >= n || terms > 65536 {
                return Err("invalid coordinate or too many constraint terms".into());
            }
            let k = root(&mut parents, i);
            if id != n {
                parents[id.max(k)] = id.min(k);
            }
            id = id.min(k);
        }
        representatives.push(id);
    }
    let mut groups = BTreeMap::<usize, Vec<usize>>::new();
    for (i, id) in representatives.into_iter().enumerate() {
        groups.entry(root(&mut parents, id)).or_default().push(i);
    }
    let mut blocks = BTreeMap::<usize, Block>::new();
    let mut local = vec![0; n];
    for (i, index) in local.iter_mut().enumerate() {
        let k = root(&mut parents, i);
        if groups.contains_key(&k) {
            let b = blocks.entry(k).or_default();
            *index = b.variables.len();
            b.variables.push(i);
        }
    }

    let mut report = Report {
        converged: true,
        variables: n,
        tolerance_m: tol,
        components: groups.len(),
        ..Report::default()
    };
    let mut coordinates = vec![0.; n];
    let mut cache = Cache::default();
    let mut residuals = Vec::with_capacity(rows.len() + distances.len());
    for (id, indices) in groups {
        let mut block = blocks.remove(&id).unwrap_or_default();
        for &i in &indices {
            if i < rows.len() {
                let mut r = rows[i].clone();
                for (k, _) in &mut r.terms {
                    *k = local[*k];
                }
                block.rows.push(r);
            } else {
                let mut d = distances[i - rows.len()].clone();
                for (k, _) in d.axes.iter_mut().flatten() {
                    *k = local[*k];
                }
                block.distances.push(d);
            }
        }
        let hit = previous
            .and_then(|c| c.blocks.get(&id))
            .filter(|p| p.1.report.converged && p.1.report.tolerance_m == tol && p.0 == block);
        let entry = if let Some(p) = hit {
            report.reused_components += 1;
            p.clone()
        } else {
            let solved = solve_component(
                block.variables.len(),
                &block.rows,
                &block.distances,
                tol,
                factors,
            )?;
            Arc::new((block, solved))
        };
        for (&k, &x) in entry.0.variables.iter().zip(&entry.1.coordinates) {
            coordinates[k] = x;
        }
        let r = &entry.1.report;
        report.converged &= r.converged;
        report.iterations = report.iterations.max(r.iterations);
        report.projection_sweeps += r.projection_sweeps;
        report.hard_equality_rank += r.hard_equality_rank;
        report.redundant_equalities += r.redundant_equalities;
        report.max_hard_error_m = report.max_hard_error_m.max(r.max_hard_error_m);
        report.weighted_squared_error += r.weighted_squared_error;
        residuals.extend(indices.into_iter().zip(r.residuals.iter().cloned()));
        cache.blocks.insert(id, entry);
    }
    if !report.weighted_squared_error.is_finite() {
        return Err("non-finite cost".into());
    }
    report.degrees_of_freedom = n - report.hard_equality_rank;
    residuals.sort_unstable_by_key(|(i, _)| *i);
    report.residuals = residuals.into_iter().map(|(_, r)| r).collect();
    report.conflicts = report
        .residuals
        .iter()
        .filter(|r| r.violation)
        .map(|r| r.id.clone())
        .collect();
    Ok((
        Solution {
            coordinates,
            report,
        },
        cache,
    ))
}
