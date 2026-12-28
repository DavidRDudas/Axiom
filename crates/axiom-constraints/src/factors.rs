//! Immutable row projections shared across axes, linearizations and edits.
use super::{Relation, Row, add, dot};
use std::{collections::VecDeque, sync::Arc};

// Per store. Charge retained spans, key terms and row metadata.
// The limit is in eight-byte words, excluding allocator overhead.
const MAX_WORDS: usize = 524_288;
const MAX_PLANS: usize = 8;

pub(super) struct BasisVector {
    start: usize,
    unit: Box<[f64]>,
}

pub(super) struct Direction {
    start: usize,
    // Empty for a contiguous span. Scalar factorization admits at most 768 columns.
    indices: Box<[u16]>,
    pub q: Box<[f64]>,
    pub norm2: f64,
}

impl Direction {
    fn words(&self) -> usize {
        self.q.len() + self.indices.len().div_ceil(4)
    }

    pub fn advance(&self, x: &mut [f64], scale: f64) {
        if !self.indices.is_empty() {
            if !scale.is_finite() {
                // The skipped implicit zeros must still produce NaNs.
                let mut dense = vec![0.; x.len()];
                self.advance(&mut dense, 1.);
                add(x, &dense, scale);
                return;
            }
            for (&i, &v) in self.indices.iter().zip(&self.q) {
                x[usize::from(i)] += v * scale;
            }
            return;
        }
        let end = self.start + self.q.len();
        // Preserve IEEE zero times infinity on the numerical error path.
        if !scale.is_finite() {
            x[..self.start].fill(f64::NAN);
            x[end..].fill(f64::NAN);
        }
        add(&mut x[self.start..end], &self.q, scale);
    }

    pub fn new(a: &[f64], relation: Relation, basis: &mut Vec<BasisVector>) -> Self {
        let mut q = a.to_vec();
        // Only the nonzero span of a unit vector can change this row. Keep
        // every nonzero term, in coordinate order, on both passes.
        let mut lo = a.iter().position(|&x| x != 0.).unwrap_or(a.len());
        let mut hi = a.iter().rposition(|&x| x != 0.).map_or(0, |i| i + 1);
        for _ in 0..2 {
            for b in basis.iter() {
                let end = b.start + b.unit.len();
                let left = lo.max(b.start);
                let right = hi.min(end);
                if left >= right {
                    continue;
                }
                let r = dot(&q[left..right], &b.unit[left - b.start..right - b.start]);
                if r != 0. {
                    add(&mut q[b.start..end], &b.unit, -r);
                    lo = lo.min(b.start);
                    hi = hi.max(end);
                }
            }
        }
        let norm2 = dot(&q, &q);
        if norm2 <= 1e-26 * dot(a, a).max(1.) {
            return Self {
                start: 0,
                indices: Box::default(),
                q: Box::default(),
                norm2,
            };
        }
        let start = q.iter().position(|&x| x != 0.).unwrap();
        let end = q.iter().rposition(|&x| x != 0.).unwrap() + 1;
        if relation == Relation::Equal {
            let norm = norm2.sqrt();
            let unit = q[start..end].iter().map(|v| v / norm).collect();
            basis.push(BasisVector { start, unit });
        }
        // Keep projection arithmetic dense and ordered. Compact only after
        // both passes and the rank test. There is no magnitude cutoff.
        let width = end - start;
        if width >= 24 && q[start..end].iter().filter(|&&v| v != 0.).count() <= width / 2 {
            let indices: Box<[u16]> = (start..end)
                .filter(|&i| q[i] != 0.)
                .map(|i| i as u16)
                .collect();
            let values = indices.iter().map(|&i| q[usize::from(i)]).collect();
            return Self {
                start,
                indices,
                q: values,
                norm2,
            };
        }
        let q = if width == q.len() {
            q.into_boxed_slice()
        } else {
            Box::from(&q[start..end])
        };
        Self {
            start,
            indices: Box::default(),
            q,
            norm2,
        }
    }
}

struct Key {
    terms: Box<[(usize, u64)]>,
    relation: Relation,
    weight: Option<u64>,
}

impl Key {
    fn matches(&self, row: &Row) -> bool {
        self.relation == row.relation
            && self.weight == row.weight.map(f64::to_bits)
            && self
                .terms
                .iter()
                .copied()
                .eq(row.terms.iter().map(|&(i, v)| (i, v.to_bits())))
    }
}

pub(super) struct Plan {
    n: usize,
    rows: Vec<Key>,
    pub directions: Vec<Direction>,
    words: usize,
}

/// A bounded set of target-independent plans. A session can hold this
/// separately from its versioned solution blocks and rotation traces.
#[derive(Default)]
pub struct Factors {
    plans: VecDeque<Arc<Plan>>,
    words: usize,
    hits: usize,
}

impl Factors {
    pub(super) fn fork(previous: Option<&Self>) -> Self {
        previous.map_or_else(Self::default, |p| Self {
            plans: p.plans.clone(),
            words: p.words,
            hits: 0,
        })
    }

    pub fn stats(&self) -> (usize, usize) {
        (self.hits, self.words * 8)
    }

    pub(super) fn metadata_words(size: usize, rows: &[Row]) -> Option<usize> {
        if size < 12 || rows.len() < 8 {
            return None;
        }
        let words = 12 * rows.len() + 2 * rows.iter().map(|r| r.terms.len()).sum::<usize>();
        // Bound the worst case before appending directions. Only charge stored entries.
        (words + size * rows.len() <= MAX_WORDS).then_some(words)
    }

    pub(super) fn lookup(&mut self, n: usize, rows: &[Row]) -> Option<Arc<Plan>> {
        let index = self.plans.iter().position(|p| {
            p.n == n
                && p.rows.len() == rows.len()
                && p.rows.iter().zip(rows).all(|(key, row)| key.matches(row))
        })?;
        let plan = self.plans.remove(index)?;
        self.hits += 1;
        self.plans.push_back(plan.clone());
        Some(plan)
    }

    pub(super) fn insert(
        &mut self,
        n: usize,
        rows: &[Row],
        directions: Vec<Direction>,
        metadata: usize,
    ) {
        let words = metadata + directions.iter().map(Direction::words).sum::<usize>();
        while self.words + words > MAX_WORDS || self.plans.len() >= MAX_PLANS {
            self.words -= self.plans.pop_front().unwrap().words;
        }
        let rows = rows
            .iter()
            .map(|r| Key {
                terms: r.terms.iter().map(|&(i, v)| (i, v.to_bits())).collect(),
                relation: r.relation,
                weight: r.weight.map(f64::to_bits),
            })
            .collect();
        self.words += words;
        self.plans.push_back(Arc::new(Plan {
            n,
            rows,
            directions,
            words,
        }));
    }
}

#[test]
fn cached_directions_store_only_the_nonzero_span() {
    let mut a = vec![0.; 320];
    a[90] = -1.;
    a[92] = 1.;
    let d = Direction::new(&a, Relation::Equal, &mut Vec::new());
    assert_eq!(d.start, 90);
    assert_eq!(&*d.q, &[-1., 0., 1.]);
    let mut x = vec![0.; 320];
    d.advance(&mut x, 1.);
    assert_eq!(a, x);
    d.advance(&mut x, f64::INFINITY);
    assert!(x[89].is_nan() && x[91].is_nan() && x[93].is_nan());
    assert_eq!(x[90], f64::NEG_INFINITY);
}

#[test]
fn eviction_respects_byte_and_plan_limits_and_previous_snapshots() {
    use super::projected_linear;
    let mut rows: Vec<_> = (1..17)
        .map(|i| Row {
            id: i.to_string(),
            terms: vec![(i, 1.), (i - 1, -1.)],
            weight: None,
            relation: Relation::Equal,
            target: 1.,
        })
        .collect();
    assert!(Factors::metadata_words(768, &vec![rows[0].clone(); 700]).is_none());
    let mut cache = Factors::default();
    projected_linear(17, &rows, 1e-9, Some(&mut cache));
    let mut copy = Factors::fork(Some(&cache));
    for i in 2..=10 {
        rows[0].terms[0].1 = i as f64;
        projected_linear(17, &rows, 1e-9, Some(&mut copy));
        assert!(copy.words <= MAX_WORDS && copy.plans.len() <= MAX_PLANS);
    }
    rows[0].terms[0].1 = 1.;
    assert!(copy.lookup(17, &rows).is_none());
    assert!(cache.lookup(17, &rows).is_some());
    // Two distinct, individually admissible matrices cannot both fit.
    rows[0].terms = vec![(0, 1.)];
    rows[0].relation = Relation::AtLeast;
    rows = vec![rows[0].clone(); 2048];
    // A dense equality spreads each bound across every coordinate.
    rows[0].relation = Relation::Equal;
    rows[0].terms = (0..220).map(|i| (i, 1.)).collect();
    projected_linear(220, &rows, 1e-9, Some(&mut copy));
    rows[0].terms[0].1 = 2.;
    projected_linear(220, &rows, 1e-9, Some(&mut copy));
    assert!(copy.words <= MAX_WORDS);
    assert_eq!(copy.plans.len(), 1);
}

#[test]
fn indexed_projection_keeps_tiny_terms_and_reconstructs_sweeps() {
    let mut a = vec![0.; 768];
    a[4] = -1.;
    a[381] = 1e-90;
    a[767] = 1.;
    let d = Direction::new(&a, Relation::AtLeast, &mut Vec::new());
    assert_eq!(d.words(), 4);
    assert_eq!(&*d.indices, &[4, 381, 767]);
    for scale in [1., -2., f64::INFINITY] {
        let mut x = vec![0.; 768];
        let mut y = x.clone();
        d.advance(&mut x, scale);
        add(&mut y, &a, scale);
        for (u, v) in x.into_iter().zip(y) {
            assert!(u.to_bits() == v.to_bits() || (u.is_nan() && v.is_nan()));
        }
    }
}
