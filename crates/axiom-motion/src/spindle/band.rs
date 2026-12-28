//! Symmetric band matrices. At most two adjacent stations, each with
//! displacement and slope in each of two planes, interact. Two
//! optional housing translations may intervene.
use super::Result;
const WIDTH: usize = 10;
#[derive(Clone, Debug)]
pub(super) struct Band(Vec<[f64; WIDTH]>);
impl Band {
    pub(super) fn new(n: usize) -> Self {
        Self(vec![[0.; WIDTH]; n])
    }
    pub(super) fn add(&mut self, i: usize, j: usize, v: f64) {
        self.0[i.max(j)][i.abs_diff(j)] += v;
    }
    pub(super) fn get(&self, i: usize, j: usize) -> f64 {
        self.0[i.max(j)][i.abs_diff(j)]
    }
    pub(super) fn entries(&self, width: usize) -> impl Iterator<Item = (usize, usize, f64)> + '_ {
        self.0.iter().enumerate().flat_map(move |(i, row)| {
            row.iter()
                .take((i + 1).min(width))
                .enumerate()
                .map(move |(j, &v)| (i, i - j, v))
        })
    }

    // LDL^T by band-limited symmetric elimination. A limiting negative
    // pivot is used only in spectral counts, never to regularize statics.
    fn factor(&mut self, band: usize, spectral: bool) -> Result<usize> {
        let mut negatives = 0;
        for k in 0..self.0.len() {
            let mut pivot = self.0[k][0];
            if !pivot.is_finite() || (!spectral && pivot <= 0.) {
                return Err("singular or unstable spindle matrix".into());
            }
            if pivot.abs() < 1e-60 {
                if !spectral {
                    return Err("singular static pivot".into());
                }
                pivot = -1e-60;
                self.0[k][0] = pivot;
            }
            negatives += usize::from(pivot < 0.);
            let end = (k + band).min(self.0.len());
            for i in k + 1..end {
                let multiplier = self.0[i][i - k] / pivot;
                if multiplier != 0. {
                    for j in i..end {
                        self.0[j][j - i] -= multiplier * self.0[j][j - k];
                    }
                    self.0[i][i - k] = multiplier;
                }
            }
        }
        Ok(negatives)
    }
    pub(super) fn solve(&self, mut f: Vec<f64>) -> Result<Vec<f64>> {
        let mut a = self.clone();
        a.factor(4, false)?;
        for i in 0..f.len() {
            for j in i.saturating_sub(3)..i {
                f[i] -= a.get(i, j) * f[j]
            }
        }
        for i in (0..f.len()).rev() {
            f[i] /= a.get(i, i);
            for j in i + 1..(i + 4).min(f.len()) {
                f[i] -= a.get(j, i) * f[j]
            }
        }
        Ok(f)
    }
}

pub(super) struct Pencil {
    pub k: Band,
    pub mass: Band,
    pub gyro: Band,
    pub coupled: bool,
}
impl Pencil {
    pub(super) fn new(n: usize, coupled: bool) -> Self {
        Self {
            k: Band::new(n),
            mass: Band::new(n),
            gyro: Band::new(n),
            coupled,
        }
    }
    // omega is the positive vibration frequency. For circular whirl the
    // sign distinguishes co- and counter-rotation. For unequal stiffness
    // the gyroscopic block couples the two real quadrature components.
    fn count(&self, omega: f64, spin: Option<f64>, sign: f64, work: &mut Band) -> Result<usize> {
        let g = sign * spin.unwrap_or(omega) * omega;
        let band = if self.coupled { WIDTH } else { 4 };
        for (i, row) in work.0.iter_mut().enumerate() {
            for (j, v) in row.iter_mut().enumerate().take(band) {
                *v = self.k.0[i][j] + g * self.gyro.0[i][j] - omega * omega * self.mass.0[i][j];
            }
        }
        work.factor(band, true)
    }
    pub(super) fn roots(
        &self,
        spin: Option<f64>,
        sign: f64,
        limit: f64,
    ) -> Result<[Option<f64>; 2]> {
        let mut work = self.k.clone();
        let total = self.count(limit, spin, sign, &mut work)?;
        let mut roots = [None; 2];
        // D(omega)/omega decreases for fixed spin; D(omega)/omega^2
        // decreases along the synchronous line. Inertia counts each crossing.
        for (index, root) in roots.iter_mut().enumerate().take(total) {
            let (mut lo, mut hi) = (0., limit);
            for _ in 0..46 {
                let mid = (lo + hi) * 0.5;
                if self.count(mid, spin, sign, &mut work)? <= index {
                    lo = mid
                } else {
                    hi = mid
                }
            }
            *root = Some((hi + lo) * 0.5 * 30. / super::PI)
        }
        Ok(roots)
    }
}
