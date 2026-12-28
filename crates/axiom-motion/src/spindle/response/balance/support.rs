//! One real pedestal stiffness outside a complex linear least-squares fit.
//! Variable projection keeps the disk amplitudes and phases linear.
use super::{
    Balance, BalanceFit, C, Qr, Response, Result, Sample, System, Vector, norm, product, valid,
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct SupportSearch {
    pub index: usize,
    pub lower_n_mm: f64,
    pub upper_n_mm: f64,
}
#[derive(Debug, Serialize)]
pub struct SupportEstimate {
    pub index: usize,
    pub rate_n_mm: f64,
    pub at_limit: bool,
    pub initial_rms_um: f64,
    pub projected_sensitivity: f64,
    pub evaluations: usize,
}
struct Point {
    rate: f64,
    rms: f64,
    prediction: Vec<C>,
}

impl SupportSearch {
    pub(super) fn fit(
        &self,
        base: &Response,
        obs: &[Sample],
        change: &Option<Vec<Vector>>,
    ) -> Result<BalanceFit> {
        let lower = self.lower_n_mm;
        let upper = self.upper_n_mm;
        let n = base.machine.disks.len();
        if self.index > 1
            || !valid(lower, 0.01, 1e10)
            || !valid(upper, lower * 1.001, 1e10)
            || !valid(
                base.machine.bearings[self.index].stiffness_n_mm,
                lower,
                upper,
            )
            || n > 8
            || obs.len() > 64
            || obs.len() * (40 * n + 2) > 8192
        {
            return Err("invalid support index, search bounds or solve budget".into());
        }
        let count = obs
            .iter()
            .map(|v| v.readings.iter().flatten().count())
            .sum::<usize>();
        if count <= n {
            return Err("support estimation requires extra probe readings".into());
        }
        let mut q = base.clone();
        let mut evaluations = 0;
        let mut evaluate = |rate: f64| -> Result<Point> {
            q.machine.bearings[self.index].stiffness_n_mm = rate;
            let s = System::modeled(&q, obs)?;
            if norm(&s.rhs) <= 1e-12 {
                return Err("stiffness requires a nonzero signal".into());
            }
            let x = Qr::new(&s.rows)?.solve(&s.rhs);
            let prediction = s
                .rows
                .iter()
                .map(|row| product(row, &x))
                .collect::<Vec<_>>();
            let ss = prediction
                .iter()
                .zip(s.rhs)
                .map(|(a, b)| (*a - b).norm2())
                .sum::<f64>();
            if !ss.is_finite() {
                return Err("invalid projected residual".into());
            }
            evaluations += 1;
            Ok(Point {
                rate,
                rms: (ss / count as f64).sqrt(),
                prediction,
            })
        };
        let mut best = evaluate(base.machine.bearings[self.index].stiffness_n_mm)?;
        let initial_rms_um = best.rms;
        let step = (upper / lower).ln() / 10.;
        let sample = |x: f64| (lower * x.exp()).clamp(lower, upper);
        for i in 0..=10 {
            let candidate = evaluate(sample(i as f64 * step))?;
            if candidate.rms < best.rms {
                best = candidate;
            }
        }
        let center = (best.rate / lower).ln();
        let mut lo = (center - step).max(0.);
        let mut hi = (center + step).min(10. * step);
        let ratio = (5_f64.sqrt() - 1.) / 2.;
        let mut a = evaluate(sample(hi - ratio * (hi - lo)))?;
        let mut b = evaluate(sample(lo + ratio * (hi - lo)))?;
        for _ in 0..24 {
            if a.rms < b.rms {
                hi = lo + ratio * (hi - lo);
                b = a;
                a = evaluate(sample(hi - ratio * (hi - lo)))?;
            } else {
                lo = hi - ratio * (hi - lo);
                a = b;
                b = evaluate(sample(lo + ratio * (hi - lo)))?;
            }
        }
        for p in [a, b] {
            if p.rms < best.rms {
                best = p
            }
        }
        // Differentiate the re-fitted prediction, including the ability of
        // the disk vectors to absorb changes to the support.
        let h = if best.rate * 1.0001 <= upper {
            0.0001
        } else {
            -0.0001
        };
        let neighbor = evaluate(best.rate * (1. + h))?;
        let diff = neighbor
            .prediction
            .iter()
            .zip(&best.prediction)
            .map(|(a, b)| *a - *b)
            .collect::<Vec<_>>();
        let sensitivity = norm(&diff) / (h.abs() * norm(&best.prediction).max(1e-12));
        let at_limit = best.rate <= lower * 1.00001 || best.rate >= upper * 0.99999;
        q.machine.bearings[self.index].stiffness_n_mm = best.rate;
        let mut fit = Balance::Modeled {
            response: Box::new(q),
            observations: obs.to_vec(),
            change: change.clone(),
            support_fit: None,
        }
        .fit()?;
        fit.harmonic_solves += evaluations * n * obs.len();
        fit.weak_separation |= sensitivity < 1e-4;
        fit.support = Some(SupportEstimate {
            index: self.index,
            rate_n_mm: best.rate,
            at_limit,
            initial_rms_um,
            projected_sensitivity: sensitivity,
            evaluations: evaluations + 1,
        });
        Ok(fit)
    }
}
