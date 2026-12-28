//! Single-speed affine response checks. Test all the stated settings,
//! then optionally predict a separate, known installed weight vector.
use super::{C, Qr, Result, Unit, Vector, angle, norm, polar, product, valid, vectors};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Signal {
    PeakToPeakUm,
    MillivoltsRms,
}
#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Errors {
    pub amplitude: f64,
    pub phase_deg: f64,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Run {
    pub weights: Vec<Vector>,
    /// Ordered [amplitude, phase in degrees] pairs in the declared signal unit.
    pub readings: Vec<[f64; 2]>,
    pub errors: Option<Errors>,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Transfer {
    pub rpm: f64,
    pub unit: Unit,
    pub signal: Signal,
    pub errors: Errors,
    pub weight_error: f64,
    pub angle_error_deg: f64,
    pub runs: Vec<Run>,
    pub target: Option<Vec<Vector>>,
}
#[derive(Debug, Serialize)]
pub struct RankCheck {
    pub max_rank: usize,
    pub informative: bool,
    pub tail_norm: f64,
    pub lower_bound: f64,
    pub error_budget: f64,
    pub excluded: bool,
    pub sweeps: usize,
}
#[derive(Debug, Serialize)]
pub struct Channel {
    pub probe: usize,
    pub amplitude: f64,
    pub nominal_phase_deg: Option<f64>,
    pub input_radius: Option<f64>,
    pub phase_half_width_deg: Option<f64>,
    pub calibration_rms: f64,
}
#[derive(Debug, Serialize)]
pub struct Prediction {
    pub channels: Vec<Channel>,
    pub multipliers: Vec<Vector>,
    pub rank_perturbation: f64,
}
#[derive(Debug, Serialize)]
pub struct Omission {
    pub probe: usize,
    pub installed_limits: RankCheck,
    pub arbitrary_weights: RankCheck,
    pub arbitrary_weights_and_datums: RankCheck,
}
#[derive(Debug, Serialize)]
pub struct Report {
    pub probe_omissions: Vec<Omission>,
    pub planes: usize,
    pub probes: usize,
    pub settings: usize,
    pub weight_scale: f64,
    pub installed_limits: RankCheck,
    pub arbitrary_weights: RankCheck,
    pub arbitrary_weights_and_datums: RankCheck,
    pub prediction: Option<Prediction>,
}
fn mean(x: &[C]) -> C {
    x.iter().copied().fold(C::default(), |s, v| s + v) * (1. / x.len() as f64)
}
fn center(cols: &mut [Vec<C>]) -> Vec<C> {
    cols.iter_mut()
        .map(|x| {
            let m = mean(x);
            for v in x {
                *v -= m;
            }
            m
        })
        .collect()
}
fn inner(x: &[C], y: &[C]) -> C {
    x.iter()
        .zip(y)
        .fold(C::default(), |s, (a, b)| s + C(a.0, -a.1) * *b)
}
fn energy(v: &[C]) -> f64 {
    v.iter().map(|z| z.norm2()).sum()
}

// One-sided complex Jacobi. The columns are small (<=16) and >=1.
// Orthogonalizing columns avoids subtraction of nearby eigenvalues.
fn check(mut cols: Vec<Vec<C>>, rank: usize, budget: f64, centered: bool) -> Result<RankCheck> {
    let n = cols.len();
    let informative = rank < n.min(cols[0].len() - usize::from(centered));
    let scale2 = cols.iter().map(|v| energy(v)).sum::<f64>();
    let mut sweeps = 0;
    let mut off = 0.;
    for sweep in 1..=64 {
        sweeps = sweep;
        for j in 1..n {
            for i in 0..j {
                let (left, right) = cols.split_at_mut(j);
                let (x, y) = (&mut left[i], &mut right[0]);
                let g = inner(x, y);
                let mag = g.abs();
                if mag <= scale2 * 1e-16 {
                    continue;
                }
                let phase = C(g.0 / mag, -g.1 / mag);
                let gap = energy(y) - energy(x);
                let t = (2. * mag / (gap.abs() + gap.hypot(2. * mag))).copysign(gap);
                let c = 1. / (1. + t * t).sqrt();
                let s = t * c;
                for (a, b) in x.iter_mut().zip(y) {
                    let u = *a;
                    let v = *b * phase;
                    *a = u * c - v * s;
                    *b = u * s + v * c;
                }
            }
        }
        off = 0.;
        for (i, col) in cols.iter().enumerate() {
            for other in &cols[..i] {
                off += 2. * inner(col, other).norm2();
            }
        }
        if off.sqrt() <= scale2 * 1e-13 {
            break;
        }
    }
    if off.sqrt() > scale2 * 1e-13 {
        return Err("response rank iteration budget exhausted".into());
    }
    let mut squares = cols.iter().map(|v| energy(v)).collect::<Vec<_>>();
    squares.sort_by(|x, y| y.total_cmp(x));
    let tail = squares.iter().skip(rank).sum::<f64>();
    // Discard the largest rank eigenvalues. Their sum can exceed the
    // corresponding diagonal sum by at most rank times the off-diagonal norm.
    let floor = (tail - rank as f64 * off.sqrt() - scale2 * 1e-13)
        .max(0.)
        .sqrt();
    Ok(RankCheck {
        max_rank: rank,
        informative,
        tail_norm: tail.sqrt(),
        lower_bound: floor,
        error_budget: budget,
        excluded: informative && floor > budget,
        sweeps,
    })
}
fn arc(v: f64, degrees: f64) -> f64 {
    2. * v * (degrees.to_radians() / 2.).sin()
}
impl Errors {
    fn ok(self) -> bool {
        valid(self.amplitude, 0., 1e10) && valid(self.phase_deg, 0., 180.)
    }
}
impl Transfer {
    fn deviation(&self, v: Vector) -> f64 {
        self.weight_error + arc(v.magnitude, self.angle_error_deg)
    }
    pub fn analyze(&self) -> Result<Report> {
        let mut report = self.evaluate()?;
        if report.probes > 1
            && (report.installed_limits.excluded
                || report.arbitrary_weights.excluded
                || report.arbitrary_weights_and_datums.excluded)
        {
            // Recompute the budget and rank capacity after every omission.
            // Never drop a probe from the original forecast or recurse.
            for probe in 0..report.probes {
                let mut subset = self.clone();
                subset.target = None;
                for run in &mut subset.runs {
                    run.readings.remove(probe);
                }
                let result = subset.evaluate()?;
                report.probe_omissions.push(Omission {
                    probe,
                    installed_limits: result.installed_limits,
                    arbitrary_weights: result.arbitrary_weights,
                    arbitrary_weights_and_datums: result.arbitrary_weights_and_datums,
                });
            }
        }
        Ok(report)
    }
    fn evaluate(&self) -> Result<Report> {
        let m = self.runs.len();
        let first = self.runs.first().ok_or("missing settings")?;
        let (n, p) = (first.weights.len(), first.readings.len());
        if !(2..=32).contains(&m)
            || !(1..=8).contains(&n)
            || !(1..=8).contains(&p)
            || !valid(self.rpm, 0.001, 1e6)
            || !self.errors.ok()
            || !valid(self.weight_error, 0., 1e7)
            || !valid(self.angle_error_deg, 0., 180.)
        {
            return Err(
                "need 2..32 settings, 1..8 planes and probes, valid error limits and one speed"
                    .into(),
            );
        }
        let mut y = vec![Vec::with_capacity(m); p];
        let mut w = vec![Vec::with_capacity(m); n];
        let mut eps = vec![Vec::with_capacity(m); p];
        let mut ew2 = 0.;
        for r in &self.runs {
            let e = r.errors.unwrap_or(self.errors);
            if r.readings.len() != p || r.weights.len() != n || !e.ok() {
                return Err(
                    "need consistent measurement channels, weight planes and valid reading limits"
                        .into(),
                );
            }
            for (col, &v) in w.iter_mut().zip(&r.weights) {
                col.push(v.value()?);
                ew2 += self.deviation(v).powi(2);
            }
            for (j, &[a, b]) in r.readings.iter().enumerate() {
                if !valid(a, 0., 1e10) || !valid(b, -360., 360.) {
                    return Err("invalid amplitude or phase".into());
                }
                y[j].push(polar(a, b));
                eps[j].push(e.amplitude + arc(a, e.phase_deg));
            }
        }
        let ey = eps.iter().flatten().map(|t| t * t).sum::<f64>().sqrt();
        let ew = ew2.sqrt();
        let arbitrary_weights_and_datums = check(y.clone(), n + 1, ey, false)?;
        let y0 = center(&mut y);
        let w0 = center(&mut w);
        let arbitrary_weights = check(y.clone(), n, ey, true)?;
        // Keep the augmented data in signal units, balancing the declared
        // noise energies when both are nonzero. Any fixed scale is valid.
        let ratio = if ey > 0. && ew > 0. {
            ey / ew
        } else {
            let rms = |x: &[Vec<C>]| {
                x.iter()
                    .map(|col| energy(col))
                    .sum::<f64>()
                    .sqrt()
                    .max(1e-10)
            };
            rms(&y) / rms(&w)
        };
        let weight_scale = ratio.clamp(1e-10, 1e10);
        let mut joint = y.clone();
        joint.extend(
            w.iter()
                .map(|col| col.iter().map(|&x| x * weight_scale).collect::<Vec<_>>()),
        );
        let installed_limits = check(joint, n, ey.hypot(weight_scale * ew), true)?;
        let prediction = if let Some(target) = &self.target {
            if m <= n {
                return Err("need more calibration settings than planes for a forecast".into());
            }
            let mut d = vectors(target, n)?;
            for (z, t) in d.iter_mut().zip(w0) {
                *z -= t;
            }
            let rows = (0..m)
                .map(|i| w.iter().map(|col| col[i]).collect::<Vec<_>>())
                .collect::<Vec<_>>();
            let qr = Qr::new(&rows)?;
            let avg = 1. / m as f64;
            let mut basis = vec![C::default(); m];
            let mut alpha = Vec::with_capacity(m);
            for i in 0..m {
                basis[i] = C(1., 0.);
                alpha.push(product(&qr.solve(&basis), &d));
                basis[i] = C::default();
            }
            let shift = C(avg, 0.) - mean(&alpha);
            for x in &mut alpha {
                *x += shift;
            }
            let gain = qr.gain.iter().map(|g| g * g).sum::<f64>().sqrt();
            let rho = ew * gain;
            let ed = target
                .iter()
                .map(|&v| self.deviation(v).powi(2))
                .sum::<f64>()
                .sqrt()
                + ew * avg.sqrt();
            let mut channels = vec![];
            for (probe, b) in y.iter().enumerate() {
                let h = qr.solve(b);
                let z = y0[probe] + product(&d, &h);
                let residual = rows
                    .iter()
                    .zip(b)
                    .map(|(r, t)| (*t - product(r, &h)).norm2())
                    .sum::<f64>()
                    .sqrt();
                let limits = &eps[probe];
                let amplitude = z.abs();
                let radius = if rho < 1. {
                    // Centering is a contraction. Use the same LS residual
                    // orthogonality bound as the measured repeat estimator.
                    let db = limits.iter().map(|t| t * t).sum::<f64>().sqrt();
                    let gamma = gain / (1. - rho);
                    let hmax = norm(&h) + gain * db;
                    let rmax = if m == n + 1 { 0. } else { residual + db };
                    let dh = gamma * ew * (hmax + gamma * rmax);
                    let reading = alpha
                        .iter()
                        .zip(limits)
                        .map(|(a, t)| a.abs() * t)
                        .sum::<f64>();
                    Some(reading + norm(&d) * dh + ed * (hmax + dh))
                } else {
                    None
                };
                channels.push(Channel {
                    probe,
                    amplitude,
                    nominal_phase_deg: (amplitude > 0.).then(|| angle(z)),
                    input_radius: radius,
                    phase_half_width_deg: radius
                        .filter(|r| *r < amplitude)
                        .map(|r| (r / amplitude).asin().to_degrees()),
                    calibration_rms: residual * avg.sqrt(),
                });
            }
            Some(Prediction {
                channels,
                multipliers: alpha.into_iter().map(Vector::from).collect(),
                rank_perturbation: rho,
            })
        } else {
            None
        };
        Ok(Report {
            probe_omissions: Vec::new(),
            planes: n,
            probes: p,
            settings: m,
            weight_scale,
            installed_limits,
            arbitrary_weights,
            arbitrary_weights_and_datums,
            prediction,
        })
    }
}
