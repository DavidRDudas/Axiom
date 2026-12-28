//! Small complex least squares with reorthogonalization and column scaling.
//! Keep the original units for the solution and sensitivity to probe errors.
use super::{C, Result};

fn inner(x: &[C], y: &[C]) -> C {
    x.iter()
        .zip(y)
        .fold(C::default(), |sum, (a, b)| sum + C(a.0, -a.1) * *b)
}
pub(super) fn norm(x: &[C]) -> f64 {
    x.iter().map(|v| v.norm2()).sum::<f64>().sqrt()
}

pub(in crate::spindle::response) struct Qr {
    basis: Vec<Vec<C>>,
    inverse: Vec<Vec<C>>,
    pub gain: Vec<f64>,
    pub independence: Vec<f64>,
}
impl Qr {
    pub fn new(rows: &[Vec<C>]) -> Result<Self> {
        Self::limited(rows, 8)
    }
    pub(super) fn limited(rows: &[Vec<C>], limit: usize) -> Result<Self> {
        let n = rows.first().map_or(0, Vec::len);
        if n == 0 || n > limit || rows.len() < n || rows.iter().any(|x| x.len() != n) {
            return Err("need at least one independent complex observation per plane".into());
        }
        let mut basis = Vec::<Vec<C>>::new();
        let mut scales = Vec::new();
        let mut r = vec![vec![C::default(); n]; n];
        for j in 0..n {
            let mut v = rows.iter().map(|row| row[j]).collect::<Vec<_>>();
            let scale = norm(&v);
            if !scale.is_finite() || scale < 1e-18 {
                return Err("invisible balance plane or missing trial excitation".into());
            }
            scales.push(scale);
            for x in &mut v {
                *x = *x * (1. / scale);
            }
            for _ in 0..2 {
                for (i, u) in basis.iter().enumerate() {
                    let a = inner(u, &v);
                    r[i][j] += a;
                    for (x, y) in v.iter_mut().zip(u) {
                        *x -= *y * a;
                    }
                }
            }
            let d = norm(&v);
            if !d.is_finite() || d < 1e-9 {
                return Err("indistinguishable balance planes or trial vectors".into());
            }
            r[j][j] = C(d, 0.);
            for x in &mut v {
                *x = *x * (1. / d);
            }
            basis.push(v);
        }
        // Back substitution for each unit right hand side. Norm of row j of
        // R^-1 Q* equals that of row j of R^-1 for orthonormal Q.
        let mut inverse = vec![vec![C::default(); n]; n];
        for j in 0..n {
            for i in (0..=j).rev() {
                let mut x = if i == j { C(1., 0.) } else { C::default() };
                for (a, row) in r[i].iter().zip(&inverse).take(j + 1).skip(i + 1) {
                    x -= *a * row[j];
                }
                inverse[i][j] = x / r[i][i];
            }
        }
        let independence = inverse
            .iter()
            .map(|v| (1. / norm(v)).min(1.))
            .collect::<Vec<_>>();
        if independence.iter().any(|&x| !x.is_finite() || x < 1e-9) {
            return Err("insufficient separation of plane responses".into());
        }
        for (row, s) in inverse.iter_mut().zip(scales) {
            for v in row {
                *v = *v * (1. / s);
            }
        }
        let gain = inverse.iter().map(|v| norm(v)).collect();
        Ok(Self {
            basis,
            inverse,
            gain,
            independence,
        })
    }
    pub fn solve(&self, rhs: &[C]) -> Vec<C> {
        let y = self.basis.iter().map(|q| inner(q, rhs)).collect::<Vec<_>>();
        self.inverse.iter().map(|row| product(row, &y)).collect()
    }
}
pub(super) fn product(row: &[C], x: &[C]) -> C {
    debug_assert_eq!(row.len(), x.len());
    row.iter()
        .zip(x)
        .fold(C::default(), |s, (a, b)| s + *a * *b)
}
