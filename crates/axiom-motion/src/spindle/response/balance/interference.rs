//! Two coherent synchronous responses fitted once per complete calibration sweep.
use super::split::Peak;
use super::{C, Qr, Result, angle, polar, valid};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Run {
    pub grams: Option<f64>,
    pub samples: Vec<[f64; 2]>,
    pub phase_deg: Option<Vec<f64>>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Target {
    pub id: String,
    pub grams: Option<f64>,
    pub rpm: Vec<f64>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    pub machine_id: String,
    pub unit: String,
    pub bands_rpm: [[f64; 2]; 2],
    #[serde(default)]
    pub background_degree: u8,
    pub calibration: Vec<Run>,
    pub targets: Vec<Target>,
}

#[derive(Clone, Copy, Debug, Serialize)]
pub struct Mode {
    pub natural_rpm: f64,
    pub damping_ratio: f64,
    pub gain: f64,
    // Relative to mode one for envelope fits. Only signed fits have an absolute reference.
    pub residue_deg: f64,
}
#[derive(Clone, Copy, Debug, Serialize)]
pub struct Model {
    pub modes: [Mode; 2],
    pub background_xy: [[f64; 2]; 3],
    pub reference_rpm: f64,
    pub at_limit: [bool; 2],
}
#[derive(Clone, Debug, Serialize)]
pub struct Region {
    pub spans_rpm: Vec<[f64; 2]>,
    pub center_rpm: Option<f64>,
    pub clipped: bool,
    pub maxima: usize,
}
#[derive(Debug, Serialize)]
pub struct Calibration {
    pub grams: Option<f64>,
    pub model: Model,
    pub rms: f64,
    pub regions: [Region; 2],
}
#[derive(Debug, Serialize)]
pub struct Forecast {
    pub id: String,
    pub grams: Option<f64>,
    pub model: Model,
    pub amplitude: Vec<f64>,
    pub phase_deg: Option<Vec<Option<f64>>>,
    pub modal_cross_power: Vec<f64>,
    pub peaks: [Option<Peak>; 2],
    pub regions: [Region; 2],
    pub shift_from_first_rpm: [Option<[f64; 2]>; 2],
    pub extrapolated_load: bool,
    pub outside_common_speed_support: bool,
}
#[derive(Debug, Serialize)]
pub struct Estimate {
    pub phase_referenced: bool,
    pub near_peak_fraction: f64,
    pub calibration: Vec<Calibration>,
    pub forecasts: Vec<Forecast>,
}

fn response(f: f64, z: f64, n: f64) -> C {
    let r = f / n;
    C(1., 0.) / C(r * r - 1., 2. * z * r)
}

impl Model {
    fn check_limits(&mut self, bands: [[f64; 2]; 2]) {
        self.at_limit = [0, 1].map(|i| {
            let m = self.modes[i];
            let [a, b] = bands[i];
            let margin = (b - a) * 1e-5;
            m.natural_rpm <= a + margin
                || m.natural_rpm >= b - margin
                || m.damping_ratio <= 0.004001
                || m.damping_ratio >= 0.39999
        });
    }
    fn contributions(&self, n: f64) -> (C, f64) {
        let [a, b] = self
            .modes
            .map(|m| response(m.natural_rpm, m.damping_ratio, n) * polar(m.gain, m.residue_deg));
        let u = n / self.reference_rpm - 1.;
        let background = self
            .background_xy
            .iter()
            .rev()
            .fold(C::default(), |v, &[x, y]| v * u + C(x, y));
        (a + b + background, 2. * (a.0 * b.0 + a.1 * b.1))
    }
}

#[cfg(test)]
#[test]
fn clipped_or_competing_peaks_have_no_single_center() {
    let mut model = Model {
        modes: [1200., 1800.].map(|f| Mode {
            natural_rpm: f,
            damping_ratio: 0.01,
            gain: 1.,
            residue_deg: 0.,
        }),
        background_xy: [[0., 0.]; 3],
        reference_rpm: 1500.,
        at_limit: [false; 2],
    };
    let (peak, r) = region(model, [1000., 2200.]);
    assert_eq!(r.spans_rpm.len(), 2);
    assert!(peak.is_none() && r.center_rpm.is_none());
    model.modes[1].gain = 0.;
    let (peak, r) = region(model, [1000., 1200.]);
    assert!(r.clipped && peak.is_none());
}
const FRACTION: f64 = 0.99;
const GRID: usize = 2048;
fn region(model: Model, [lo, hi]: [f64; 2]) -> (Option<Peak>, Region) {
    let step = (hi - lo) / GRID as f64;
    let speed = |i: usize| lo + i as f64 * step;
    let amp = |n| model.contributions(n).0.abs();
    let values: Vec<_> = (0..=GRID).map(|i| amp(speed(i))).collect();
    let j = (0..=GRID)
        .max_by(|&i, &k| values[i].total_cmp(&values[k]))
        .unwrap();
    let mut a = speed(j.saturating_sub(1));
    let mut b = speed((j + 1).min(GRID));
    for _ in 0..40 {
        let u = (2. * a + b) / 3.;
        let v = (a + 2. * b) / 3.;
        if amp(u) < amp(v) { a = u } else { b = v }
    }
    let rpm = if j == 0 || j == GRID {
        speed(j)
    } else {
        (a + b) / 2.
    };
    let amplitude = amp(rpm);
    let threshold = FRACTION * amplitude;
    let maxima = values
        .windows(3)
        .filter(|v| v[1] >= threshold && v[1] > v[0] && v[1] >= v[2])
        .count();
    let clipped = values[0] >= threshold || values[GRID] >= threshold;
    let mut spans_rpm = vec![];
    let mut start = lo;
    for (i, v) in values.windows(2).enumerate() {
        if (v[0] >= threshold) != (v[1] >= threshold) {
            let x = speed(i) + step * (threshold - v[0]) / (v[1] - v[0]);
            if v[0] < threshold {
                start = x
            } else {
                spans_rpm.push([start, x])
            }
        }
    }
    if values[GRID] >= threshold {
        spans_rpm.push([start, hi])
    }
    let center_rpm = match spans_rpm.as_slice() {
        [[x, y]] if !clipped && maxima == 1 => Some((x + y) / 2.),
        _ => None,
    };
    (
        center_rpm.map(|_| Peak { rpm, amplitude }),
        Region {
            spans_rpm,
            center_rpm,
            clipped,
            maxima,
        },
    )
}

struct Data {
    // Speed cell widths keep densely sampled dwells from dominating the fit.
    rows: Vec<(f64, f64, f64)>,
    measured: Option<Vec<C>>,
    scale: f64,
    degree: u8,
    reference: f64,
}
impl Data {
    fn new(s: &Run, degree: u8, reference: f64) -> Self {
        let end = s.samples.len() - 1;
        let range = s.samples[end][0] - s.samples[0][0];
        let mut rows = vec![];
        let mut measured = s.phase_deg.as_ref().map(|_| vec![]);
        let mut scale = 0.;
        for (i, &[n, a]) in s.samples.iter().enumerate() {
            let w = ((s.samples[(i + 1).min(end)][0] - s.samples[i.saturating_sub(1)][0])
                / (2. * range))
                .sqrt();
            rows.push((n, w, a * w));
            scale += (a * w).powi(2);
            if let (Some(p), Some(y)) = (&s.phase_deg, &mut measured) {
                y.push(polar(a * w, p[i]))
            }
        }
        Self {
            rows,
            measured,
            scale,
            degree,
            reference,
        }
    }

    // Signed case: eliminate both complex residues and a smooth residual by QR.
    // Without phase, eliminate only the common nonnegative gain analytically.
    fn evaluate(&self, p: [f64; 6]) -> Option<(f64, Model)> {
        let z = [p[2].exp(), p[3].exp()];
        if p[1] <= p[0] * 1.001 || !z.iter().all(|&v| valid(v, 0.004, 0.4)) || p[4].abs() > 9. {
            return None;
        }
        let basis = |n| [response(p[0], z[0], n), response(p[1], z[1], n)];
        let (gain, background, error) = if let Some(y) = &self.measured {
            let matrix: Vec<_> = self
                .rows
                .iter()
                .map(|&(n, w, _)| {
                    let [a, b] = basis(n);
                    let u = n / self.reference - 1.;
                    let mut row = vec![a * w, b * w, C(w, 0.)];
                    if self.degree >= 1 {
                        row.push(C(w * u, 0.))
                    }
                    if self.degree == 2 {
                        row.push(C(w * u * u, 0.))
                    }
                    row
                })
                .collect();
            let qr = Qr::new(&matrix).ok()?;
            if qr.independence.iter().any(|&s| s < 0.01) {
                return None;
            }
            let g = qr.solve(y);
            let error = matrix
                .iter()
                .zip(y)
                .map(|(r, t)| (super::product(r, &g) - *t).norm2())
                .sum();
            (
                [g[0], g[1]],
                [0, 1, 2].map(|i| g.get(2 + i).copied().unwrap_or_default()),
                error,
            )
        } else {
            let rel = polar(p[4].exp(), p[5]);
            let (mut dot, mut norm) = (0., 0.);
            for &(n, w, y) in &self.rows {
                let [a, b] = basis(n);
                let x = (a + b * rel).norm2().sqrt() * w;
                norm += x * x;
                dot += x * y;
            }
            let g = dot / norm;
            (
                [C(g, 0.), rel * g],
                [C::default(); 3],
                (self.scale - dot * g).max(0.),
            )
        };
        let modes = [0, 1].map(|i| Mode {
            natural_rpm: p[i],
            damping_ratio: z[i],
            gain: gain[i].abs(),
            residue_deg: angle(gain[i]),
        });
        Some((
            error,
            Model {
                modes,
                background_xy: background.map(|v| [v.0, v.1]),
                reference_rpm: self.reference,
                at_limit: [false; 2],
            },
        ))
    }
}

fn fit(s: &Run, bands: [[f64; 2]; 2], degree: u8) -> Result<Calibration> {
    let data = Data::new(s, degree, (bands[0][0] + bands[1][1]) / 2.);
    if data.scale <= 1e-24 {
        return Err("no measurable response".into());
    }
    let top = bands.map(|[a, b]| {
        *s.samples
            .iter()
            .filter(|v| (a..=b).contains(&v[0]))
            .max_by(|u, v| u[1].total_cmp(&v[1]))
            .unwrap()
    });
    let dim = if data.measured.is_some() { 4 } else { 6 };
    let inside = |p: [f64; 6]| {
        if (0..2).any(|i| !valid(p[i], bands[i][0], bands[i][1])) {
            return None;
        }
        data.evaluate(p)
    };
    let mut best = None;
    // Multi-start pattern search. A joint pattern step follows correlated
    // changes in the two pole frequencies and widths along a narrow valley.
    for (seed, width) in [0.025_f64, 0.085, 0.18].into_iter().enumerate() {
        let center = [0, 1].map(|i| {
            if seed == 1 {
                (bands[i][0] + bands[i][1]) / 2.
            } else {
                top[i][0]
            }
        });
        let ratio = (top[1][1].max(1e-12) / top[0][1].max(1e-12))
            .ln()
            .clamp(-6., 6.);
        for phase in [0., 90., 180., -90.]
            .into_iter()
            .take(if dim == 4 { 1 } else { 4 })
        {
            let mut p = [center[0], center[1], width.ln(), width.ln(), ratio, phase];
            let Some(mut curr) = inside(p) else { continue };
            let mut step = [
                (bands[0][1] - bands[0][0]) / 7.,
                (bands[1][1] - bands[1][0]) / 7.,
                0.6,
                0.6,
                0.6,
                45.,
            ];
            for _ in 0..64 {
                let old = p;
                for i in 0..dim {
                    let x = p[i];
                    for sign in [-1., 1.] {
                        let mut trial = p;
                        trial[i] = x + step[i] * sign;
                        if let Some(v) = inside(trial)
                            && v.0 < curr.0
                        {
                            p = trial;
                            curr = v;
                        }
                    }
                }
                if old == p {
                    step = step.map(|d| d / 2.);
                    if step[2] < 1e-7 {
                        break;
                    }
                } else {
                    let trial = std::array::from_fn(|i| 2. * p[i] - old[i]);
                    if let Some(v) = inside(trial)
                        && v.0 < curr.0
                    {
                        p = trial;
                        curr = v;
                    }
                }
            }
            if best.as_ref().is_none_or(|(err, _)| curr.0 < *err) {
                best = Some(curr)
            }
        }
    }
    let (error, mut model) = best.ok_or("no separable response within the specified bands")?;
    model.check_limits(bands);
    let regions = bands.map(|b| region(model, b).1);
    Ok(Calibration {
        grams: s.grams,
        model,
        rms: error.sqrt(),
        regions,
    })
}

fn project(
    c: &[Calibration],
    grams: Option<f64>,
    bands: [[f64; 2]; 2],
    signed: bool,
) -> Result<(Model, bool)> {
    if c.len() == 1 {
        if grams != c[0].grams {
            return Err("single sweep requires the same load".into());
        }
        return Ok((c[0].model, false));
    }
    let i = c.partition_point(|s| s.grams < grams).clamp(1, c.len() - 1);
    let (a, b) = (&c[i - 1], &c[i]);
    let u = (grams.unwrap() - a.grams.unwrap()) / (b.grams.unwrap() - a.grams.unwrap());
    if !valid(u, -2., 3.) {
        return Err("load beyond two calibration intervals".into());
    }
    let lerp = |x: f64, y: f64| x + (y - x) * u;
    let mut model = a.model;
    for (j, m) in model.modes.iter_mut().enumerate() {
        let n = b.model.modes[j];
        m.natural_rpm = lerp(m.natural_rpm, n.natural_rpm);
        m.damping_ratio = lerp(m.damping_ratio, n.damping_ratio);
        if signed {
            let r = polar(m.gain, m.residue_deg) * (1. - u) + polar(n.gain, n.residue_deg) * u;
            m.gain = r.abs();
            m.residue_deg = angle(r)
        } else {
            m.gain = lerp(m.gain, n.gain);
            m.residue_deg = angle(polar(
                1.,
                m.residue_deg + u * angle(polar(1., n.residue_deg - m.residue_deg)),
            ));
        }
        if !valid(m.natural_rpm, bands[j][0], bands[j][1])
            || !valid(m.damping_ratio, 0.004, 0.4)
            || !valid(m.gain, 0., 1e14)
        {
            return Err("projected mode outside fitted envelope".into());
        }
    }
    if model.modes[1].natural_rpm <= model.modes[0].natural_rpm * 1.001 {
        return Err("indistinguishable projected modes".into());
    }
    model.background_xy = [0, 1, 2]
        .map(|i| [0, 1].map(|j| lerp(a.model.background_xy[i][j], b.model.background_xy[i][j])));
    model.check_limits(bands);
    Ok((model, !(0.0..=1.0).contains(&u)))
}

impl Request {
    pub fn analyze(&self) -> Result<Estimate> {
        let label =
            |s: &str| !s.trim().is_empty() && s.len() <= 100 && !s.chars().any(char::is_control);
        let bands = self.bands_rpm;
        if !label(&self.machine_id)
            || !label(&self.unit)
            || bands
                .iter()
                .any(|&[a, b]| !valid(a, 1., 1e6) || !valid(b, 1., 1e6) || !valid(b / a, 1.01, 4.))
            || bands[0][1] > bands[1][0]
            || !(1..=12).contains(&self.calibration.len())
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
            return Err("invalid interference bands, load order or study budget".into());
        }
        let phase_referenced = self.calibration[0].phase_deg.is_some();
        if self.background_degree > 2 || (self.background_degree != 0 && !phase_referenced) {
            return Err("background degree 1 or 2 requires measured phase".into());
        }
        let mass = |g: Option<f64>| {
            g.is_some() == self.calibration[0].grams.is_some()
                && g.is_none_or(|x| valid(x, 1e-6, 1e6))
        };
        let (mut lo, mut hi) = (1_f64, 1e6_f64);
        for s in &self.calibration {
            if !mass(s.grams)
                || !(12..=512).contains(&s.samples.len())
                || s.samples
                    .iter()
                    .any(|&[n, y]| !valid(n, 1., 1e6) || !valid(y, 0., 1e9))
                || s.samples.windows(2).any(|w| w[0][0] >= w[1][0])
                || bands
                    .iter()
                    .any(|&[a, b]| s.samples.iter().filter(|p| (a..=b).contains(&p[0])).count() < 5)
                || s.phase_deg.is_some() != phase_referenced
                || s.phase_deg.as_ref().is_some_and(|p| {
                    p.len() != s.samples.len() || p.iter().any(|x| !valid(*x, -360., 360.))
                })
            {
                return Err("need consistent masses, phase and increasing speeds with five samples per band".into());
            }
            lo = lo.max(s.samples[0][0]);
            hi = hi.min(s.samples[s.samples.len() - 1][0]);
        }
        let mut ids = BTreeSet::new();
        for t in &self.targets {
            if !label(&t.id)
                || !ids.insert(&t.id)
                || !mass(t.grams)
                || !(1..=512).contains(&t.rpm.len())
                || t.rpm.iter().any(|&n| !valid(n, 1., 1e6))
                || t.rpm.windows(2).any(|w| w[0] >= w[1])
                || (self.background_degree > 0 && t.rpm.iter().any(|&n| n < lo || n > hi))
            {
                return Err("invalid interference target, mass or duplicate id".into());
            }
        }
        let calibration = self
            .calibration
            .iter()
            .map(|s| fit(s, bands, self.background_degree))
            .collect::<Result<Vec<_>>>()?;
        let mut forecasts = vec![];
        for t in &self.targets {
            let (model, extrapolated_load) =
                project(&calibration, t.grams, bands, phase_referenced)?;
            let [(p, r), (q, s)] = bands.map(|b| region(model, b));
            let regions = [r, s];
            let shift_from_first_rpm = [0, 1].map(|i| {
                let ref_region = &calibration[0].regions[i];
                ref_region.center_rpm?;
                regions[i].center_rpm?;
                let [x, y] = ref_region.spans_rpm[0];
                let [a, b] = regions[i].spans_rpm[0];
                Some([a - y, b - x])
            });
            let (z, modal_cross_power): (Vec<_>, Vec<_>) =
                t.rpm.iter().map(|&n| model.contributions(n)).unzip();
            let amplitude = z.iter().map(|x| x.abs()).collect();
            let phase_deg = phase_referenced.then(|| {
                z.iter()
                    .map(|&x| (x.abs() > 1e-12).then(|| angle(x)))
                    .collect()
            });
            forecasts.push(Forecast {
                id: t.id.clone(),
                grams: t.grams,
                model,
                amplitude,
                phase_deg,
                modal_cross_power,
                peaks: [p, q],
                regions,
                shift_from_first_rpm,
                extrapolated_load,
                outside_common_speed_support: t.rpm.iter().any(|&n| n < lo || n > hi),
            });
        }
        Ok(Estimate {
            phase_referenced,
            near_peak_fraction: FRACTION,
            calibration,
            forecasts,
        })
    }
}
