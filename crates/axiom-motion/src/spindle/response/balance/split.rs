//! Load interpolation of one or two measured resonance envelopes.
//! Fit complete sweeps, never a separate calibration at a target speed.
use super::{Result, valid};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Sweep {
    pub grams: f64,
    pub samples: Vec<[f64; 2]>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Target {
    pub id: String,
    pub grams: f64,
    pub rpm: Vec<f64>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    pub machine_id: String,
    pub unit: String,
    pub bands_rpm: Vec<[f64; 2]>,
    pub calibration: Vec<Sweep>,
    pub targets: Vec<Target>,
}
#[derive(Debug, Clone, Copy, Serialize)]
pub struct Mode {
    pub center_rpm: f64,
    pub width_ratio: f64,
    pub gain: f64,
}
#[derive(Debug, Clone, Copy, Serialize)]
pub struct Peak {
    pub rpm: f64,
    pub amplitude: f64,
}
#[derive(Debug, Serialize)]
pub struct Calibration {
    pub grams: f64,
    pub modes: Vec<Mode>,
    pub peaks: Vec<Option<Peak>>,
    pub rms: f64,
}
#[derive(Debug, Serialize)]
pub struct Forecast {
    pub id: String,
    pub grams: f64,
    pub modes: Vec<Mode>,
    pub peaks: Vec<Option<Peak>>,
    pub amplitude: Vec<f64>,
    pub extrapolated_load: bool,
    pub outside_common_speed_support: bool,
}
#[derive(Debug, Serialize)]
pub struct Estimate {
    pub calibration: Vec<Calibration>,
    pub forecasts: Vec<Forecast>,
}
impl Mode {
    // Unit-peak squared response for rotating excitation. Center denotes
    // the maximum, not the undamped natural frequency.
    fn power(self, n: f64) -> f64 {
        let z = self.width_ratio;
        let d = 1. - (1. - 2. * z * z) * (self.center_rpm / n).powi(2);
        let loss = 4. * z * z * (1. - 2. * z * z) * (self.center_rpm / n).powi(2);
        self.gain.powi(2) * (4. * z * z * (1. - z * z)) / (d * d + loss)
    }
}
fn amplitude(modes: &[Mode], n: f64) -> f64 {
    modes.iter().map(|m| m.power(n)).sum::<f64>().sqrt()
}

fn peaks(modes: &[Mode], bands: &[[f64; 2]]) -> Vec<Option<Peak>> {
    bands
        .iter()
        .map(|&[lo, hi]| {
            let step = (hi - lo) / 1024.;
            let y = |i: usize| amplitude(modes, lo + i as f64 * step);
            let j = (0..=1024).max_by(|&i, &j| y(i).total_cmp(&y(j))).unwrap();
            if j == 0 || j == 1024 {
                return None;
            }
            let (mut a, mut b) = (lo + (j - 1) as f64 * step, lo + (j + 1) as f64 * step);
            for _ in 0..48 {
                let u = (2. * a + b) / 3.;
                let v = (a + 2. * b) / 3.;
                if amplitude(modes, u) < amplitude(modes, v) {
                    a = u
                } else {
                    b = v
                }
            }
            let rpm = 0.5 * (a + b);
            Some(Peak {
                rpm,
                amplitude: amplitude(modes, rpm),
            })
        })
        .collect()
}

struct Column {
    mode: Mode,
    values: Vec<f64>,
    norm: f64,
    rhs: f64,
}
fn dot(x: &[f64], y: &[f64]) -> f64 {
    x.iter().zip(y).map(|(u, v)| u * v).sum()
}
fn basis(
    s: &Sweep,
    power: &[f64],
    band: [f64; 2],
    around: Option<Mode>,
    level: i32,
) -> Vec<Column> {
    let [lo, hi] = band;
    let mut out = vec![];
    let count = if level == 0 { 20 } else { 6 };
    for i in 0..=count {
        let center_rpm = match around {
            None => lo + (hi - lo) * (i as f64 / 20.),
            Some(m) => m.center_rpm + (i as f64 - 3.) * (hi - lo) / 20. / 4_f64.powi(level),
        };
        if !(lo..=hi).contains(&center_rpm) {
            continue;
        }
        for k in 0..=6 {
            let width_ratio = match around {
                None => 0.015 * 1.7_f64.powi(k),
                Some(m) => m.width_ratio * (0.2 * (k as f64 - 3.) / 4_f64.powi(level - 1)).exp(),
            };
            if !valid(width_ratio, 0.01, 0.4) {
                continue;
            }
            let mode = Mode {
                center_rpm,
                width_ratio,
                gain: 1.,
            };
            let values: Vec<_> = s.samples.iter().map(|v| mode.power(v[0])).collect();
            out.push(Column {
                norm: dot(&values, &values),
                rhs: dot(&values, power),
                mode,
                values,
            });
        }
    }
    out
}

fn fit(s: &Sweep, bands: &[[f64; 2]]) -> Result<Calibration> {
    let max = s.samples.iter().map(|x| x[1]).fold(0., f64::max);
    if max <= 1e-12 {
        return Err("no measurable peak".into());
    }
    let power: Vec<_> = s.samples.iter().map(|p| (p[1] / max).powi(2)).collect();
    let mut best: Vec<Mode> = vec![];
    let mut score = 0.;
    // Variable projection. At fixed centers and widths the two powers
    // have a 2x2 normal system. Reject a vanishing or inseparable branch.
    for level in 0..=3 {
        let grid: Vec<_> = bands
            .iter()
            .enumerate()
            .map(|(i, b)| basis(s, &power, *b, best.get(i).copied(), level))
            .collect();
        for a in &grid[0] {
            if grid.len() == 1 {
                let w = a.rhs / a.norm;
                if w * a.rhs > score {
                    score = w * a.rhs;
                    best = vec![Mode {
                        gain: max * w.sqrt(),
                        ..a.mode
                    }];
                }
                continue;
            }
            for b in &grid[1] {
                let cross = dot(&a.values, &b.values);
                let det = a.norm * b.norm - cross * cross;
                if det < 1e-6 * a.norm * b.norm {
                    continue;
                }
                let u = (a.rhs * b.norm - b.rhs * cross) / det;
                let v = (b.rhs * a.norm - a.rhs * cross) / det;
                let explained = u * a.rhs + v * b.rhs;
                if u > 0. && v > 0. && explained > score {
                    score = explained;
                    best = vec![
                        Mode {
                            gain: max * u.sqrt(),
                            ..a.mode
                        },
                        Mode {
                            gain: max * v.sqrt(),
                            ..b.mode
                        },
                    ];
                }
            }
        }
        if best.is_empty() {
            return Err("unresolved modal response".into());
        }
    }
    let peaks = peaks(&best, bands);
    if peaks.iter().any(Option::is_none) {
        return Err("no distinct interior calibration peak in each band".into());
    }
    let rms = (s
        .samples
        .iter()
        .map(|[n, z]| (amplitude(&best, *n) - z).powi(2))
        .sum::<f64>()
        / power.len() as f64)
        .sqrt();
    Ok(Calibration {
        grams: s.grams,
        modes: best,
        peaks,
        rms,
    })
}

fn speed(r: f64) -> bool {
    valid(r, 1., 1e6)
}
fn label(s: &str) -> bool {
    !s.trim().is_empty() && s.len() <= 100 && !s.chars().any(char::is_control)
}
impl Request {
    pub fn analyze(&self) -> Result<Estimate> {
        if !label(&self.machine_id)
            || !label(&self.unit)
            || !(1..=2).contains(&self.bands_rpm.len())
            || self
                .bands_rpm
                .iter()
                .any(|&[a, b]| !speed(a) || !speed(b) || b / a < 1.01 || b / a > 4.)
            || self.bands_rpm.windows(2).any(|w| w[0][1] > w[1][0])
            || !(2..=12).contains(&self.calibration.len())
            || !(1..=32).contains(&self.targets.len())
            || self
                .calibration
                .iter()
                .map(|s| s.samples.len())
                .sum::<usize>()
                > 1536
            || self
                .calibration
                .windows(2)
                .any(|w| w[0].grams >= w[1].grams)
        {
            return Err("invalid split response bands, mass order or study budget".into());
        }
        let mut calibration = vec![];
        let (mut lo, mut hi) = (1_f64, 1e6_f64);
        for s in &self.calibration {
            if !valid(s.grams, 1e-6, 1e6)
                || !(6..=512).contains(&s.samples.len())
                || s.samples
                    .iter()
                    .any(|[n, z]| !speed(*n) || !valid(*z, 0., 1e9))
                || s.samples.windows(2).any(|w| w[0][0] >= w[1][0])
                || self
                    .bands_rpm
                    .iter()
                    .any(|&[a, b]| s.samples.iter().filter(|p| (a..=b).contains(&p[0])).count() < 4)
            {
                return Err(
                    "need increasing finite speeds and four samples per resonance band".into(),
                );
            }
            lo = lo.max(s.samples[0][0]);
            hi = hi.min(s.samples[s.samples.len() - 1][0]);
            let fit = fit(s, &self.bands_rpm)?;
            if fit
                .peaks
                .iter()
                .flatten()
                .any(|p| p.rpm <= s.samples[0][0] || p.rpm >= s.samples[s.samples.len() - 1][0])
            {
                return Err("calibration peak not bracketed by observations".into());
            }
            calibration.push(fit);
        }
        let mut ids = BTreeSet::new();
        let mut forecasts = vec![];
        for t in &self.targets {
            if !label(&t.id)
                || !ids.insert(&t.id)
                || !valid(t.grams, 1e-6, 1e6)
                || !(1..=512).contains(&t.rpm.len())
                || t.rpm.iter().any(|n| !speed(*n))
                || t.rpm.windows(2).any(|w| w[0] >= w[1])
            {
                return Err("invalid split target or duplicate id".into());
            }
            let i = calibration
                .partition_point(|s| s.grams < t.grams)
                .clamp(1, calibration.len() - 1);
            let (a, b) = (&calibration[i - 1], &calibration[i]);
            let u = (t.grams - a.grams) / (b.grams - a.grams);
            if !valid(u, -2., 3.) {
                return Err("load beyond two calibration intervals".into());
            }
            let lerp = |x: f64, y: f64| x + (y - x) * u;
            let mut modes = vec![];
            for ((x, y), band) in a.modes.iter().zip(&b.modes).zip(&self.bands_rpm) {
                let center_rpm = lerp(x.center_rpm, y.center_rpm);
                let width_ratio = lerp(x.width_ratio, y.width_ratio);
                let gain = lerp(x.gain, y.gain);
                if !valid(center_rpm, band[0], band[1])
                    || !valid(width_ratio, 0.01, 0.4)
                    || !valid(gain, 1e-12, 1e12)
                {
                    return Err("projected mode outside fitted envelope".into());
                }
                modes.push(Mode {
                    center_rpm,
                    width_ratio,
                    gain,
                });
            }
            forecasts.push(Forecast {
                id: t.id.clone(),
                grams: t.grams,
                peaks: peaks(&modes, &self.bands_rpm),
                amplitude: t.rpm.iter().map(|&n| amplitude(&modes, n)).collect(),
                extrapolated_load: !(0.0..=1.0).contains(&u),
                outside_common_speed_support: t.rpm.iter().any(|&n| n < lo || n > hi),
                modes,
            });
        }
        Ok(Estimate {
            calibration,
            forecasts,
        })
    }
}
