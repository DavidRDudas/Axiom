//! Complex band solve for a single harmonic. Pivoting can double the
//! upper bandwidth. Only the active trailing parts of rows are exchanged.
use super::Result;
use std::ops::{Add, AddAssign, Div, Mul, Neg, Sub, SubAssign};

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct C(pub f64, pub f64);
impl C {
    pub fn abs(self) -> f64 {
        self.0.hypot(self.1)
    }
    pub fn norm2(self) -> f64 {
        self.0 * self.0 + self.1 * self.1
    }
}
impl Add for C {
    type Output = Self;
    fn add(self, r: Self) -> Self {
        Self(self.0 + r.0, self.1 + r.1)
    }
}
impl Sub for C {
    type Output = Self;
    fn sub(self, r: Self) -> Self {
        Self(self.0 - r.0, self.1 - r.1)
    }
}
impl AddAssign for C {
    fn add_assign(&mut self, r: Self) {
        *self = *self + r
    }
}
impl SubAssign for C {
    fn sub_assign(&mut self, r: Self) {
        *self = *self - r
    }
}
impl Neg for C {
    type Output = Self;
    fn neg(self) -> Self {
        Self(-self.0, -self.1)
    }
}
impl Mul<f64> for C {
    type Output = Self;
    fn mul(self, r: f64) -> Self {
        Self(self.0 * r, self.1 * r)
    }
}
impl Mul for C {
    type Output = Self;
    fn mul(self, r: Self) -> Self {
        Self(self.0 * r.0 - self.1 * r.1, self.0 * r.1 + self.1 * r.0)
    }
}
impl Div for C {
    type Output = Self;
    fn div(self, r: Self) -> Self {
        let den = r.norm2();
        Self(
            (self.0 * r.0 + self.1 * r.1) / den,
            (self.1 * r.0 - self.0 * r.1) / den,
        )
    }
}

const HALF: usize = 9;
#[derive(Clone)]
pub(super) struct Matrix(Vec<[C; 3 * HALF + 1]>);
impl Matrix {
    pub fn new(n: usize) -> Self {
        Self(vec![[C::default(); 3 * HALF + 1]; n])
    }
    pub fn directed(&mut self, i: usize, j: usize, z: C) {
        debug_assert!(i.abs_diff(j) <= HALF);
        self.0[i][j + HALF - i] += z;
    }
    pub fn add(&mut self, i: usize, j: usize, z: C) {
        self.directed(i, j, z);
        if i != j {
            self.0[j][i + HALF - j] += z
        }
    }
    pub fn spring(&mut self, a: usize, b: usize, z: C) {
        self.add(a, a, z);
        self.add(b, b, z);
        self.add(a, b, -z)
    }
    fn get(&self, i: usize, j: usize) -> C {
        self.0[i][j + HALF - i]
    }
    fn eliminate(&mut self, f: &mut [C]) -> Result<()> {
        let n = f.len();
        for k in 0..n {
            let end = (k + HALF + 1).min(n);
            let stop = (k + 2 * HALF + 1).min(n);
            let mut pivot = k;
            for i in k + 1..end {
                if self.get(i, k).norm2() > self.get(pivot, k).norm2() {
                    pivot = i
                }
            }
            if pivot != k {
                f.swap(k, pivot);
                for j in k..stop {
                    let v = self.get(k, j);
                    self.0[k][j + HALF - k] = self.get(pivot, j);
                    self.0[pivot][j + HALF - pivot] = v;
                }
            }
            let d = self.get(k, k);
            if !d.norm2().is_finite() || d.norm2() < 1e-60 {
                return Err("singular harmonic system".into());
            }
            for i in k + 1..end {
                let z = self.get(i, k);
                if z.norm2() == 0. {
                    continue;
                }
                let a = z / d;
                f[i] -= a * f[k];
                for j in k + 1..stop {
                    let v = a * self.get(k, j);
                    self.0[i][j + HALF - i] -= v;
                }
            }
        }
        for i in (0..n).rev() {
            for j in i + 1..(i + 2 * HALF + 1).min(n) {
                f[i] -= self.get(i, j) * f[j]
            }
            f[i] = f[i] / self.get(i, i);
            if !f[i].norm2().is_finite() {
                return Err("nonfinite harmonic response".into());
            }
        }
        Ok(())
    }
    pub fn solve(self, force: Vec<C>) -> Result<(Vec<C>, f64)> {
        let mut x = force.clone();
        self.clone().eliminate(&mut x)?;
        let mut err = 0_f64;
        for (i, &f) in force.iter().enumerate() {
            let mut residual = -f;
            let mut scale = f.abs();
            for (j, &v) in x
                .iter()
                .enumerate()
                .take(i + HALF + 1)
                .skip(i.saturating_sub(HALF))
            {
                let term = self.get(i, j) * v;
                residual += term;
                scale += term.abs();
            }
            err = err.max(residual.abs() / scale.max(1e-15));
        }
        if !err.is_finite() || err > 1e-7 {
            return Err("harmonic balance residual too large".into());
        }
        Ok((x, err))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pivot_preserves_complex_fill_and_declines_singular() {
        let mut m = Matrix::new(20);
        for i in 1..20 {
            m.add(i, i, C(1., 0.2));
        }
        m.add(0, 9, C(4., 1.));
        m.add(9, 18, C(5., -3.));
        m.add(10, 19, C(0.1, 1.));
        let (x, e) = m.solve(vec![C(1., 0.); 20]).unwrap();
        assert!(e < 1e-12);
        assert!((x[9] * C(4., 1.) - C(1., 0.)).abs() < 1e-12);
        assert!(Matrix::new(4).solve(vec![C(1., 0.); 4]).is_err());
    }
}
