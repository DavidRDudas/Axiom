//! Same-machine inverse calibration from labeled, non-crossing modes.
//! The support parameter is shared. Each mode has its own compliance law.
use super::{Result, valid};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Standard {
    pub rate_n_mm: f64,
    pub modes_hz: Vec<f64>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ModalTest {
    pub calibration: Vec<Standard>,
    pub observed_hz: Vec<f64>,
    pub frequency_error_hz: f64,
}

#[derive(Debug, Serialize)]
pub struct ModeEstimate {
    pub fixed_s2: f64,
    pub slope_s2_n_mm: f64,
    pub max_residual_s2: f64,
    pub max_deleted_residual_s2: f64,
    pub compliance_mm_n: f64,
    pub rate_n_mm: Option<f64>,
    pub outside_calibration: bool,
}
#[derive(Debug, Serialize)]
pub struct ModalEstimate {
    pub rate_n_mm: f64,
    pub scenario_lower_n_mm: f64,
    pub scenario_upper_n_mm: Option<f64>,
    pub deleted_lower_n_mm: f64,
    pub deleted_upper_n_mm: Option<f64>,
    pub extrapolated: bool,
    pub discordant_modes: bool,
    pub modes: Vec<ModeEstimate>,
}

fn median(values: &mut [f64]) -> f64 {
    values.sort_by(f64::total_cmp);
    (values[(values.len() - 1) / 2] + values[values.len() / 2]) * 0.5
}
fn valid_modes(f: &[f64], n: usize) -> bool {
    f.len() == n && f.iter().all(|&v| valid(v, 0.001, 1e6)) && f.windows(2).all(|w| w[0] < w[1])
}
fn period2(hz: f64) -> f64 {
    1. / (hz * hz)
}
impl ModalTest {
    pub fn estimate(&self) -> Result<ModalEstimate> {
        let n = self.observed_hz.len();
        let s = &self.calibration;
        if !(1..=8).contains(&n)
            || !(3..=32).contains(&s.len())
            || !valid_modes(&self.observed_hz, n)
            || !valid(self.frequency_error_hz, 0., self.observed_hz[0] * 0.5)
            || s.iter()
                .any(|x| !valid(x.rate_n_mm, 0.01, 1e10) || !valid_modes(&x.modes_hz, n))
            || s.windows(2)
                .any(|w| w[1].rate_n_mm < w[0].rate_n_mm * 1.000001)
        {
            return Err("expected increasing support standards, sorted positive modes and valid frequency resolution".into());
        }
        let low = s[0].rate_n_mm;
        let high = s[s.len() - 1].rate_n_mm;
        let count = s.len() as f64;
        let xmean = s.iter().map(|row| row.rate_n_mm.recip()).sum::<f64>() / count;
        let xx = s
            .iter()
            .map(|row| (row.rate_n_mm.recip() - xmean).powi(2))
            .sum::<f64>();
        let mut modes = Vec::new();
        let mut centers = Vec::new();
        let mut lower = Vec::new();
        let mut upper = Vec::new();
        let mut deleted_lower = Vec::new();
        let mut deleted_upper = Vec::new();
        for (i, &hz) in self.observed_hz.iter().enumerate() {
            let mean = s.iter().map(|row| period2(row.modes_hz[i])).sum::<f64>() / count;
            let slope = s
                .iter()
                .map(|row| (row.rate_n_mm.recip() - xmean) * (period2(row.modes_hz[i]) - mean))
                .sum::<f64>()
                / xx;
            let fixed = mean - slope * xmean;
            if fixed < -mean * 1e-10 || slope * (low.recip() - high.recip()) < mean * 1e-6 {
                return Err(format!(
                    "mode {} has negative fixed compliance or inadequate positive sensitivity",
                    i + 1
                ));
            }
            let fixed = fixed.max(0.);
            let residual = s
                .iter()
                .map(|row| (period2(row.modes_hz[i]) - fixed - slope / row.rate_n_mm).abs())
                .fold(0_f64, f64::max);
            // PRESS residual for a two-column (intercept, compliance) fit.
            // A nearly unit leverage leaves the deleted fit unidentified.
            let mut deleted = residual;
            for row in s {
                let dx = row.rate_n_mm.recip() - xmean;
                let remaining = 1. - 1. / count - dx * dx / xx;
                if remaining < 1e-9 {
                    return Err("calibration dominated by one support setting".into());
                }
                let error = (period2(row.modes_hz[i]) - mean - slope * dx).abs();
                deleted = deleted.max(error / remaining);
            }
            let c = (period2(hz) - fixed) / slope;
            let rate = (c > 0. && c.recip().is_finite()).then(|| c.recip());
            modes.push(ModeEstimate {
                fixed_s2: fixed,
                slope_s2_n_mm: slope,
                max_residual_s2: residual,
                max_deleted_residual_s2: deleted,
                compliance_mm_n: c,
                rate_n_mm: rate,
                outside_calibration: rate.is_none_or(|k| k < low || k > high),
            });
            centers.push(c);
            // Median is coordinatewise monotone, even when the mode giving
            // the median changes at a frequency limit.
            lower.push((period2(hz + self.frequency_error_hz) - fixed - residual) / slope);
            upper.push((period2(hz - self.frequency_error_hz) - fixed + residual) / slope);
            deleted_lower.push((period2(hz + self.frequency_error_hz) - fixed - deleted) / slope);
            deleted_upper.push((period2(hz - self.frequency_error_hz) - fixed + deleted) / slope);
        }
        let c = median(&mut centers);
        if c <= 0. || !valid(c.recip(), 0.01, 1e10) {
            return Err("no supported positive median stiffness".into());
        }
        let lo = median(&mut lower);
        let hi = median(&mut upper);
        let outer = median(&mut deleted_lower);
        Ok(ModalEstimate {
            deleted_lower_n_mm: median(&mut deleted_upper).recip(),
            deleted_upper_n_mm: (outer > 0. && outer.recip().is_finite()).then(|| outer.recip()),
            rate_n_mm: 1. / c,
            scenario_lower_n_mm: 1. / hi,
            scenario_upper_n_mm: (lo > 0. && lo.recip().is_finite()).then(|| lo.recip()),
            extrapolated: c.recip() < low || c.recip() > high,
            discordant_modes: lower[n - 1] > upper[0] || centers[0] <= 0.,
            modes,
        })
    }
}
