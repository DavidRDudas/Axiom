//! Synchronous repeat measurements with per-record shaft datum and bounded
//! sensitivity of a known-change prediction. No distributional assumptions.
use super::{
    Balance, BalanceFit, C, Phasor, Qr, Result, Trial, Unit, Vector, angle, norm, polar, product,
    valid, vectors,
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Record {
    pub datum_deg: f64,
    pub readings: Vec<Phasor>,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Setting {
    pub additions: Vec<Vector>,
    pub records: Vec<Record>,
}
#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Limits {
    pub reading_um: f64,
    pub phase_deg: f64,
    pub amount: f64,
    pub angle_deg: f64,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct RepeatTest {
    pub rpm: f64,
    pub unit: Unit,
    pub reference: Vec<Record>,
    pub trials: Vec<Setting>,
    pub change: Vec<Vector>,
    pub limits: Limits,
}
#[derive(Debug, Serialize)]
pub struct SettingStats {
    pub count: usize,
    pub means: Vec<Phasor>,
    pub rms_scatter_um: Vec<f64>,
    pub max_scatter_um: Vec<f64>,
    pub radii_um: Vec<f64>,
}
#[derive(Debug, Serialize)]
pub struct Forecast {
    pub probe: usize,
    pub peak_to_peak_um: f64,
    pub amplitude_range_um: Option<[f64; 2]>,
    pub phase_deg: Option<f64>,
    pub half_width_deg: Option<f64>,
    pub reading_bound_um: f64,
    pub weight_bound_um: Option<f64>,
    pub radius_um: Option<f64>,
}
#[derive(Debug, Serialize)]
pub struct RepeatEstimate {
    pub nominal: BalanceFit,
    pub settings: Vec<SettingStats>,
    pub multipliers: Vec<Vector>,
    pub rank_perturbation: f64,
    pub all_settings_repeated: bool,
    pub unresolved_phases: usize,
    pub forecasts: Vec<Forecast>,
}

fn arc(radius: f64, deg: f64) -> f64 {
    2. * radius * (deg.to_radians() / 2.).sin()
}
impl Limits {
    fn setting(self, records: &[Record], probes: usize) -> Result<SettingStats> {
        if !(1..=32).contains(&records.len())
            || records
                .iter()
                .any(|s| s.readings.len() != probes || !valid(s.datum_deg, -360., 360.))
        {
            return Err(
                "expected 1..32 repeats, identical probe order and a shaft datum per record".into(),
            );
        }
        let count = records.len();
        let mut stats = SettingStats {
            count,
            means: vec![],
            rms_scatter_um: vec![],
            max_scatter_um: vec![],
            radii_um: vec![],
        };
        for i in 0..probes {
            let values = records
                .iter()
                .map(|r| Ok(r.readings[i].value()? * polar(1., -r.datum_deg)))
                .collect::<Result<Vec<_>>>()?;
            let mean =
                values.iter().copied().fold(C::default(), |s, x| s + x) * (1. / count as f64);
            let mut ss = 0.;
            let mut max = 0_f64;
            let mut radius = 0_f64;
            for v in values {
                let scatter = (v - mean).abs();
                ss += scatter * scatter;
                max = max.max(scatter);
                radius = radius.max(scatter + self.reading_um + arc(v.abs(), self.phase_deg));
            }
            stats.means.push(Phasor {
                peak_to_peak_um: mean.abs(),
                phase_deg: (mean.abs() > 0.).then(|| angle(mean)),
            });
            stats.rms_scatter_um.push((ss / count as f64).sqrt());
            stats.max_scatter_um.push(max);
            stats.radii_um.push(radius);
        }
        Ok(stats)
    }
    fn weight_radius(self, weights: &[C]) -> f64 {
        weights
            .iter()
            .map(|z| (self.amount + arc(z.abs(), self.angle_deg)).powi(2))
            .sum::<f64>()
            .sqrt()
    }
}
impl RepeatTest {
    pub fn estimate(&self) -> Result<RepeatEstimate> {
        let l = self.limits;
        let n = self.change.len();
        let m = self.trials.len();
        let probes = self.reference.first().map_or(0, |s| s.readings.len());
        if !(1..=8).contains(&n)
            || !(n..=32).contains(&m)
            || !(n..=8).contains(&probes)
            || !valid(l.reading_um, 0., 1e10)
            || !valid(l.phase_deg, 0., 180.)
            || !valid(l.amount, 0., 1e7)
            || !valid(l.angle_deg, 0., 180.)
        {
            return Err("invalid repeat study dimensions or uncertainty limits".into());
        }
        let d = vectors(&self.change, n)?;
        let mut settings = vec![l.setting(&self.reference, probes)?];
        let mut w = Vec::new();
        let mut trials = Vec::new();
        for trial in &self.trials {
            w.push(vectors(&trial.additions, n)?);
            let s = l.setting(&trial.records, probes)?;
            trials.push(Trial {
                additions: trial.additions.clone(),
                readings: s.means.clone(),
            });
            settings.push(s);
        }
        let nominal = Balance::Measured {
            rpm: self.rpm,
            unit: self.unit,
            reference: settings[0].means.clone(),
            trials,
            change: Some(self.change.clone()),
        }
        .fit()?;
        let qr = Qr::new(&w)?;
        // A single reference is subtracted from every trial. Combining its
        // coefficient before taking norms retains this correlation exactly.
        let mut multipliers = vec![C(1., 0.)];
        let mut basis = vec![C::default(); m];
        for j in 0..m {
            basis[j] = C(1., 0.);
            let alpha = product(&qr.solve(&basis), &d);
            basis[j] = C::default();
            multipliers[0] -= alpha;
            multipliers.push(alpha)
        }
        let inverse = qr.gain.iter().map(|s| s * s).sum::<f64>().sqrt();
        let perturb = w
            .iter()
            .map(|row| l.weight_radius(row).powi(2))
            .sum::<f64>()
            .sqrt();
        let rho = inverse * perturb;
        let mut forecasts = vec![];
        for (i, channel) in nominal.channels.iter().enumerate() {
            let p = channel.after_change.expect("known change supplied");
            let eps0 = settings[0].radii_um[i];
            let reading_bound_um = settings
                .iter()
                .zip(&multipliers)
                .map(|(s, a)| s.radii_um[i] * a.abs())
                .sum::<f64>();
            let weight_bound_um = if rho < 1. {
                // For fixed perturbed readings, compare the projections with
                // and without weight errors using the residual orthogonality.
                let b0 = settings[0].means[i].value()?;
                let b = settings[1..]
                    .iter()
                    .map(|s| Ok(s.means[i].value()? - b0))
                    .collect::<Result<Vec<_>>>()?;
                let h = qr.solve(&b);
                let db = settings[1..]
                    .iter()
                    .map(|s| (s.radii_um[i] + eps0).powi(2))
                    .sum::<f64>()
                    .sqrt();
                let hmax = norm(&h) + inverse * db;
                let rmax = if m == n {
                    0.
                } else {
                    w.iter()
                        .zip(&b)
                        .map(|(row, y)| (*y - product(row, &h)).norm2())
                        .sum::<f64>()
                        .sqrt()
                        + db
                };
                let gamma = inverse / (1. - rho);
                let dh = gamma * perturb * (hmax + gamma * rmax);
                Some(norm(&d) * dh + l.weight_radius(&d) * (hmax + dh))
            } else {
                None
            };
            let radius_um = weight_bound_um.map(|a| a + reading_bound_um);
            let peak = p.peak_to_peak_um;
            let amplitude_range_um = radius_um.map(|r| [(peak - r).max(0.), peak + r]);
            let half_width_deg = radius_um
                .filter(|&r| r < peak && p.phase_deg.is_some())
                .map(|r| (r / peak).asin().to_degrees());
            forecasts.push(Forecast {
                probe: i,
                peak_to_peak_um: peak,
                amplitude_range_um,
                half_width_deg,
                phase_deg: half_width_deg.and(p.phase_deg),
                reading_bound_um,
                weight_bound_um,
                radius_um,
            });
        }
        Ok(RepeatEstimate {
            nominal,
            multipliers: multipliers.into_iter().map(Vector::from).collect(),
            rank_perturbation: rho,
            all_settings_repeated: settings.iter().all(|s| s.count > 1),
            settings,
            unresolved_phases: forecasts.iter().filter(|p| p.phase_deg.is_none()).count(),
            forecasts,
        })
    }
}
