//! Condition-specific complex response surfaces at the synchronous order.
//! No interpolation between bearing states or extrapolation to new speed bands.
use super::{C, Qr, Result, Vector, angle, qr::product, valid};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DriveUnit {
    GramsAtFixedRadius,
    GMm,
    TrialMultiple,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SensorUnit {
    Native,
    Volts,
    PeakUm,
    MmPerS,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Law {
    Linear,
    /// Two-plane fits use common and differential rotating loads.
    Cubic,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Sample {
    pub value: Vector,
    /// Absolute complex radius in output units.
    pub radius: f64,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Record {
    pub rpm: f64,
    pub readings: Vec<Sample>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Trial {
    /// Total added load in each plane relative to the baseline.
    pub weights: [Vector; 2],
    pub measurement: Record,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Band {
    pub condition: String,
    pub rpm: f64,
    pub tolerance_rpm: f64,
    pub baseline: Record,
    pub trials: Vec<Trial>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Target {
    pub id: String,
    pub condition: String,
    pub rpm: f64,
    pub weights: [Vector; 2],
    pub weight_radius: [f64; 2],
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Sweep {
    pub drive_unit: DriveUnit,
    pub sensor_unit: SensorUnit,
    /// None for shaft phase. Otherwise input readings are already referenced
    /// to this zero-based probe within each simultaneous observation.
    pub reference_probe: Option<usize>,
    pub law: Law,
    /// Optional independently chosen model discrepancy as a fraction of
    /// the largest calibration amplitude on each channel.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub discrepancy_factor: Option<f64>,
    pub bands: Vec<Band>,
    pub targets: Vec<Target>,
}

#[derive(Debug, Serialize)]
pub struct Diagnostics {
    pub condition: String,
    pub nominal_rpm: f64,
    pub drive_scale: f64,
    pub terms: usize,
    pub extra_trials: usize,
    pub independent_fractions: Vec<f64>,
    pub fit_rms: Vec<f64>,
    pub coefficients: Vec<Vec<Vector>>,
}

#[derive(Debug, Serialize)]
pub struct Prediction {
    pub magnitude: f64,
    pub phase_deg: Option<f64>,
    pub amplitude_range: [f64; 2],
    pub phase_half_width_deg: f64,
    pub reading_radius: f64,
    pub placement_radius: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub discrepancy_radius: Option<f64>,
}

#[derive(Debug, Serialize)]
pub struct Forecast {
    pub id: String,
    pub band_index: usize,
    pub reading_gain: f64,
    pub outside_drive_range: bool,
    pub probes: Vec<Prediction>,
}

#[derive(Debug, Serialize)]
pub struct Analysis {
    pub fits: Vec<Diagnostics>,
    pub forecasts: Vec<Forecast>,
}

fn label(s: &str) -> bool {
    !s.trim().is_empty() && s.len() <= 80 && !s.chars().any(char::is_control)
}

impl Record {
    fn check(&self, band: &Band, n: usize, reference: Option<usize>) -> Result<()> {
        if !band.contains(self.rpm) || self.readings.len() != n {
            return Err("measurement speed or probe count is inconsistent with its band".into());
        }
        for (i, s) in self.readings.iter().enumerate() {
            s.value.value()?;
            if !valid(s.radius, 0., 1e7) {
                return Err("invalid reading error radius".into());
            }
            if Some(i) == reference && (s.value.magnitude <= s.radius || s.value.phase_deg != 0.) {
                return Err("reference probe needs resolved amplitude and zero phase".into());
            }
        }
        Ok(())
    }
}

fn loads(weights: [Vector; 2]) -> Result<[C; 2]> {
    Ok([weights[0].value()?, weights[1].value()?])
}

struct Basis {
    law: Law,
    active: [bool; 2],
    scale: f64,
}

impl Basis {
    fn modes(&self, w: [C; 2], errors: [f64; 2]) -> Vec<(C, f64)> {
        let [a, b] = w;
        let [ea, eb] = errors;
        let modes = match self.active {
            [true, true] => vec![(a + b, ea + eb), (a - b, ea + eb)],
            [true, false] => vec![(a, ea)],
            _ => vec![(b, eb)],
        };
        modes
            .into_iter()
            .map(|(z, e)| (z * (1. / self.scale), e / self.scale))
            .collect()
    }

    fn row(&self, w: [C; 2], errors: [f64; 2]) -> (Vec<C>, Vec<f64>) {
        let modes = self.modes(w, errors);
        let (mut terms, mut bounds): (Vec<_>, Vec<_>) = modes.iter().copied().unzip();
        if self.law == Law::Cubic {
            for (z, e) in modes {
                terms.push(z * z.norm2());
                let a = z.abs();
                // Difference bound for (z+d)^2 conj(z+d) - z^2 conj(z).
                bounds.push(e * (3. * a * a + 3. * a * e + e * e));
            }
        }
        (terms, bounds)
    }
}

struct Fit {
    basis: Basis,
    // Response of the fitted coefficients to one unit change in each trial.
    columns: Vec<Vec<C>>,
    coefficients: Vec<Vec<C>>,
    limits: Vec<f64>,
    diagnostics: Diagnostics,
}

impl Band {
    fn contains(&self, rpm: f64) -> bool {
        valid(rpm, 1., 1e6) && (rpm - self.rpm).abs() <= self.tolerance_rpm
    }

    fn fit(&self, n: usize, reference: Option<usize>, law: Law) -> Result<Fit> {
        if !label(&self.condition)
            || !valid(self.rpm, 1., 1e6)
            || !valid(self.tolerance_rpm, 0., 0.1 * self.rpm)
            || !(1..=32).contains(&self.trials.len())
        {
            return Err(
                "require a bearing condition, speed band within ±10% and 1–32 trials".into(),
            );
        }
        self.baseline.check(self, n, reference)?;
        let mut active = [false; 2];
        let mut scale: f64 = 0.;
        let mut drives = Vec::new();
        for t in &self.trials {
            t.measurement.check(self, n, reference)?;
            drives.push(loads(t.weights)?);
            let mut peak: f64 = 0.;
            for (on, w) in active.iter_mut().zip(t.weights) {
                *on |= w.magnitude > 0.;
                peak = peak.max(w.magnitude);
            }
            if peak < 1e-6 {
                return Err("trial needs a load of at least 1e-6".into());
            }
            scale = scale.max(peak);
        }
        let basis = Basis { law, active, scale };
        let mut limits = vec![0_f64; active.iter().filter(|&&x| x).count()];
        let mut design = Vec::new();
        for d in drives {
            let (terms, _) = basis.row(d, [0.; 2]);
            for (a, z) in limits.iter_mut().zip(&terms) {
                *a = a.max(z.abs());
            }
            design.push(terms);
        }
        let qr = Qr::new(&design).map_err(|_| {
            "insufficient independent load levels for this response law".to_string()
        })?;
        let terms = design[0].len();
        let mut columns = Vec::new();
        let mut impulse = vec![C::default(); design.len()];
        for i in 0..design.len() {
            impulse[i] = C(1., 0.);
            columns.push(qr.solve(&impulse));
            impulse[i] = C::default();
        }
        let mut coefficients = Vec::new();
        let mut fit_rms = Vec::new();
        for (i, b) in self.baseline.readings.iter().enumerate() {
            let base = b.value.value()?;
            let delta = self
                .trials
                .iter()
                .map(|t| Ok(t.measurement.readings[i].value.value()? - base))
                .collect::<Result<Vec<_>>>()?;
            let h = qr.solve(&delta);
            let s = design
                .iter()
                .zip(delta)
                .map(|(row, y)| (product(row, &h) - y).norm2())
                .sum::<f64>();
            fit_rms.push((s / design.len() as f64).sqrt());
            coefficients.push(h);
        }
        let diagnostics = Diagnostics {
            condition: self.condition.clone(),
            nominal_rpm: self.rpm,
            drive_scale: scale,
            terms,
            extra_trials: design.len() - terms,
            independent_fractions: qr.independence,
            fit_rms,
            coefficients: coefficients
                .iter()
                .map(|h| h.iter().copied().map(Vector::from).collect())
                .collect(),
        };
        Ok(Fit {
            basis,
            columns,
            coefficients,
            limits,
            diagnostics,
        })
    }
}

fn width(p: &Prediction) -> f64 {
    let r = p.reading_radius + p.placement_radius + p.discrepancy_radius.unwrap_or(0.);
    if r >= p.magnitude || p.phase_deg.is_none() {
        180.
    } else {
        (r / p.magnitude).asin().to_degrees()
    }
}
impl Fit {
    fn predict(
        &self,
        band: &Band,
        index: usize,
        t: &Target,
        reference: Option<usize>,
        factor: Option<f64>,
    ) -> Result<Forecast> {
        let w = loads(t.weights)?;
        for (i, z) in w.iter().enumerate() {
            if !valid(t.weight_radius[i], 0., 1e7)
                || (!self.basis.active[i] && (z.abs() > 0. || t.weight_radius[i] > 0.))
            {
                return Err("invalid placement radius or no trial for a requested plane".into());
            }
        }
        let (row, deltas) = self.basis.row(w, t.weight_radius);
        let outside_drive_range = self
            .limits
            .iter()
            .zip(&row)
            .any(|(&m, z)| z.abs() > m * (1. + 1e-12));
        let a: Vec<_> = self.columns.iter().map(|v| product(&row, v)).collect();
        let base_factor = a.iter().fold(C(1., 0.), |v, &x| v - x).abs();
        let reading_gain = base_factor + a.iter().map(|x| x.abs()).sum::<f64>();
        let mut probes = Vec::new();
        for (i, h) in self.coefficients.iter().enumerate() {
            let b = band.baseline.readings[i];
            let z = b.value.value()? + product(&row, h);
            let mut reading_radius = base_factor * b.radius;
            // Each perturbation of a trial coefficient also moves the baseline
            // coefficient by its negative. Include that cross term in the bound.
            let mut placement_radius = product_bound(h, &deltas);
            for ((d, col), tr) in a.iter().zip(&self.columns).zip(&band.trials) {
                let e = tr.measurement.readings[i].radius;
                reading_radius += d.abs() * e;
                placement_radius += product_bound(col, &deltas) * (e + b.radius);
            }
            let discrepancy_radius = factor.map(|k| {
                k * band
                    .trials
                    .iter()
                    .map(|tr| tr.measurement.readings[i].value.magnitude)
                    .fold(b.value.magnitude, f64::max)
            });
            let r = reading_radius + placement_radius + discrepancy_radius.unwrap_or(0.);
            let magnitude = z.abs();
            let scale = b.value.magnitude
                + h.iter()
                    .zip(&row)
                    .map(|(x, y)| x.abs() * y.abs())
                    .sum::<f64>();
            let mut p = Prediction {
                magnitude,
                phase_deg: (magnitude > scale * 64. * f64::EPSILON).then(|| angle(z)),
                amplitude_range: [(magnitude - r).max(0.), magnitude + r],
                phase_half_width_deg: 180.,
                reading_radius,
                placement_radius,
                discrepancy_radius,
            };
            p.phase_half_width_deg = width(&p);
            probes.push(p);
        }
        if let Some(j) = reference {
            let origin = probes[j].phase_deg;
            let error = probes[j].phase_half_width_deg;
            for (k, p) in probes.iter_mut().enumerate() {
                p.phase_deg = origin
                    .zip(p.phase_deg)
                    .map(|(o, x)| (x - o + 180.).rem_euclid(360.) - 180.);
                p.phase_half_width_deg = if j == k && error < 180. {
                    0.
                } else {
                    (p.phase_half_width_deg + error).min(180.)
                };
            }
        }
        Ok(Forecast {
            id: t.id.clone(),
            band_index: index,
            reading_gain,
            outside_drive_range,
            probes,
        })
    }
}

fn product_bound(row: &[C], delta: &[f64]) -> f64 {
    row.iter().zip(delta).map(|(z, e)| z.abs() * e).sum()
}

impl Sweep {
    pub fn analyze(&self) -> Result<Analysis> {
        if !(1..=32).contains(&self.bands.len()) || !(1..=128).contains(&self.targets.len()) {
            return Err("require 1–32 speed bands and 1–128 targets".into());
        }
        if self.discrepancy_factor.is_some_and(|k| !valid(k, 0., 100.)) {
            return Err("expected a model discrepancy factor from 0 to 100".into());
        }
        let n = self.bands[0].baseline.readings.len();
        if !(1..=16).contains(&n) || self.reference_probe.is_some_and(|i| i >= n) {
            return Err("require 1–16 probes and a valid phase reference".into());
        }
        let mut fits = Vec::new();
        for (i, b) in self.bands.iter().enumerate() {
            if self.bands[..i].iter().any(|p| {
                p.condition == b.condition
                    && (b.rpm - p.rpm).abs() <= b.tolerance_rpm + p.tolerance_rpm
            }) {
                return Err("overlapping speed bands for one bearing condition".into());
            }
            fits.push(b.fit(n, self.reference_probe, self.law)?);
        }
        let mut ids = std::collections::BTreeSet::new();
        let mut forecasts = Vec::new();
        for t in &self.targets {
            if !label(&t.id) || !ids.insert(&t.id) {
                return Err("invalid or duplicate target identifier".into());
            }
            let i = self
                .bands
                .iter()
                .position(|b| b.condition == t.condition && b.contains(t.rpm))
                .ok_or("no matching bearing condition and speed band")?;
            forecasts.push(fits[i].predict(
                &self.bands[i],
                i,
                t,
                self.reference_probe,
                self.discrepancy_factor,
            )?);
        }
        Ok(Analysis {
            fits: fits.into_iter().map(|f| f.diagnostics).collect(),
            forecasts,
        })
    }
}
