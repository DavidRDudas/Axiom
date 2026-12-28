//! Synchronous forecasts on a single machine with two active balance planes.
//! The full list of targets shares one beam assembly or one pooled modal fit.
use super::{C, Qr, Response, Result, Vector, angle, product, sweep::Sample, valid};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Mode {
    pub rpm: f64,
    pub damping_ratio: f64,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Anchor {
    pub mode: Mode,
    pub baseline: Vector,
    /// Complex gains per unit applied load, in a common phase convention.
    pub direct: [Vector; 2],
    pub conjugate: [Vector; 2],
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Run {
    pub rpm: f64,
    pub weights: [Vector; 2],
    pub readings: Vec<Sample>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Target {
    pub id: String,
    pub rpm: f64,
    pub weights: [Vector; 2],
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Support {
    pub rpm: f64,
    /// Multipliers on each support's direct elastic rates.
    pub factors: [f64; 2],
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Model {
    /// Measured or supplied single-speed gains. Rotate both parts of the
    /// real-linear weight map by the same normalized response per probe.
    Anchored {
        units: String,
        reference_rpm: f64,
        channels: Vec<Anchor>,
    },
    /// The supplied unbalance is residual. Add the two target moments in g mm.
    Shaft {
        response: Box<Response>,
        disks: [usize; 2],
        support_curve: Vec<Support>,
    },
    /// All observations must share the same phase origin, units and bearing state.
    Modal {
        modes: Vec<Mode>,
        units: String,
        calibration: Vec<Run>,
        /// Require this actual distance to the closest training rpm.
        separation_rpm: f64,
    },
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Bridge {
    pub machine_id: String,
    pub model: Model,
    pub targets: Vec<Target>,
}

#[derive(Debug, Serialize)]
pub struct Probe {
    pub magnitude: f64,
    pub phase_deg: Option<f64>,
    /// Propagation of supplied calibration reading errors only.
    pub reading_radius: Option<f64>,
    pub phase_half_width_deg: Option<f64>,
}

#[derive(Debug, Serialize)]
pub struct Forecast {
    pub id: String,
    pub rpm: f64,
    pub probes: Vec<Probe>,
    pub nearest_rpm_distance: Option<f64>,
    pub reading_gain: Option<f64>,
    pub outside_drive_range: Option<bool>,
    pub support_factors: Option<[f64; 2]>,
    pub relative_residual: Option<f64>,
    pub outside_linear_range: Option<bool>,
}

#[derive(Debug, Serialize)]
pub struct Fit {
    pub training_rpm: [f64; 2],
    pub observations: usize,
    pub independent_fractions: Vec<f64>,
    pub coefficients: Vec<Vec<Vector>>,
    pub rms: Vec<f64>,
}

#[derive(Debug, Serialize)]
pub struct Report {
    pub machine_id: String,
    pub units: String,
    pub fit: Option<Fit>,
    pub forecasts: Vec<Forecast>,
}

fn label(s: &str) -> bool {
    !s.trim().is_empty() && s.len() <= 80 && !s.chars().any(char::is_control)
}

fn weights(pair: [Vector; 2]) -> Result<[C; 2]> {
    Ok([pair[0].value()?, pair[1].value()?])
}

fn shape(m: Mode, rpm: f64) -> C {
    let r = rpm / m.rpm;
    C(r * r, 0.) / C(1. - r * r, 2. * m.damping_ratio * r)
}

fn features(modes: &[Mode], rpm: f64, w: [C; 2]) -> Vec<C> {
    let mut v = Vec::with_capacity(3 * modes.len());
    for m in modes {
        let h = shape(*m, rpm);
        v.extend([h, h * w[0], h * w[1]]);
    }
    v
}

fn support(curve: &[Support], rpm: f64) -> Result<[f64; 2]> {
    if curve.is_empty() {
        return Ok([1.; 2]);
    }
    let i = curve.partition_point(|p| p.rpm < rpm);
    if i == curve.len() || rpm < curve[0].rpm {
        return Err("target outside support curve".into());
    }
    let b = &curve[i];
    if b.rpm == rpm {
        return Ok(b.factors);
    }
    let a = &curve[i - 1];
    let t = (rpm - a.rpm) / (b.rpm - a.rpm);
    Ok(std::array::from_fn(|j| {
        a.factors[j] + t * (b.factors[j] - a.factors[j])
    }))
}

impl Bridge {
    pub fn analyze(&self) -> Result<Report> {
        let mut ids = std::collections::BTreeSet::new();
        if !label(&self.machine_id)
            || !(1..=256).contains(&self.targets.len())
            || self.targets.iter().any(|t| {
                !label(&t.id)
                    || !ids.insert(&t.id)
                    || !valid(t.rpm, 0.01, 1e6)
                    || weights(t.weights).is_err()
            })
        {
            return Err("provide one machine and 1..256 uniquely named valid targets".into());
        }
        match &self.model {
            Model::Anchored {
                units,
                reference_rpm,
                channels,
            } => self.anchored(units, *reference_rpm, channels),
            Model::Shaft {
                response,
                disks,
                support_curve,
            } => self.shaft(response, *disks, support_curve),
            Model::Modal {
                modes,
                units,
                calibration,
                separation_rpm,
            } => self.modal(modes, units, calibration, *separation_rpm),
        }
    }

    fn anchored(&self, units: &str, reference: f64, channels: &[Anchor]) -> Result<Report> {
        if !label(units) || !valid(reference, 0.01, 1e6) || !(1..=8).contains(&channels.len()) {
            return Err(
                "require 1..8 anchored probes with units and a positive calibration speed".into(),
            );
        }
        let mut forecasts = Vec::new();
        for t in &self.targets {
            if (t.rpm - reference).abs() < 1e-6 {
                return Err("anchor and forecast speeds must differ".into());
            }
            let w = weights(t.weights)?;
            let mut probes = Vec::new();
            for p in channels {
                let mode = p.mode;
                if !valid(mode.rpm, 0.01, 1e6) || !valid(mode.damping_ratio, 1e-5, 2.) {
                    return Err("invalid anchored mode".into());
                }
                let mut base = p.baseline.value()?;
                for (i, &u) in w.iter().enumerate() {
                    base += p.direct[i].value()? * u + p.conjugate[i].value()? * C(u.0, -u.1);
                }
                let z = base * (shape(mode, t.rpm) / shape(mode, reference));
                if !z.abs().is_finite() {
                    return Err("non-finite anchor prediction".into());
                }
                probes.push(Probe {
                    magnitude: z.abs(),
                    phase_deg: (z.abs() > 1e-12).then(|| angle(z)),
                    reading_radius: None,
                    phase_half_width_deg: None,
                });
            }
            forecasts.push(Forecast {
                id: t.id.clone(),
                rpm: t.rpm,
                probes,
                nearest_rpm_distance: Some((t.rpm - reference).abs()),
                reading_gain: None,
                outside_drive_range: None,
                support_factors: None,
                relative_residual: None,
                outside_linear_range: None,
            });
        }
        Ok(Report {
            machine_id: self.machine_id.clone(),
            units: units.into(),
            fit: None,
            forecasts,
        })
    }

    fn shaft(&self, q: &Response, disks: [usize; 2], curve: &[Support]) -> Result<Report> {
        if disks[0] == disks[1]
            || disks.iter().any(|&d| d >= q.machine.disks.len())
            || q.machine.disks[disks[0]].at_mm == q.machine.disks[disks[1]].at_mm
            || curve.len() > 128
            || curve.windows(2).any(|x| x[0].rpm >= x[1].rpm)
            || curve
                .iter()
                .any(|p| !valid(p.rpm, 0., 1e6) || p.factors.iter().any(|&v| !valid(v, 1e-5, 1e5)))
            || (!curve.is_empty() && q.machine.bearings.iter().any(|b| b.contact.is_some()))
        {
            return Err("use distinct active disk stations and an increasing direct support curve without contacts".into());
        }
        // Geometry, static seats and the shaft pencil do not depend on the
        // synchronous loads. A residual or total force of zero is valid.
        let model = q.prepare_loads(false)?;
        let mut work = q.clone();
        let mut forecasts = Vec::new();
        for t in &self.targets {
            if !valid(t.rpm, q.sweep.from_rpm, q.sweep.to_rpm) {
                return Err("target outside declared shaft speed range".into());
            }
            let factors = support(curve, t.rpm)?;
            for (i, k) in factors.iter().enumerate() {
                let b = &mut work.machine.bearings[i];
                b.stiffness_n_mm = q.machine.bearings[i].stiffness_n_mm * k;
                work.mounts[i].transverse_n_mm = q.mounts[i].transverse_n_mm.map(|v| v * k);
            }
            for (d, w) in disks.into_iter().zip(weights(t.weights)?) {
                let u = q.unbalance[d];
                let z = super::polar(u.g_mm, u.phase_deg) + w;
                work.unbalance[d].g_mm = z.abs();
                work.unbalance[d].phase_deg = angle(z);
            }
            work.validate_loads(false)?;
            // A target can exactly cancel all residual loads.
            let frame = model.at(&work, t.rpm)?;
            forecasts.push(Forecast {
                id: t.id.clone(),
                rpm: t.rpm,
                probes: frame
                    .readings
                    .into_iter()
                    .map(|p| Probe {
                        magnitude: p.peak_to_peak_um,
                        phase_deg: p.phase_deg,
                        reading_radius: None,
                        phase_half_width_deg: None,
                    })
                    .collect(),
                nearest_rpm_distance: None,
                reading_gain: None,
                outside_drive_range: None,
                support_factors: Some(factors),
                relative_residual: Some(frame.relative_residual),
                outside_linear_range: Some(frame.outside_linear_range),
            });
        }
        Ok(Report {
            machine_id: self.machine_id.clone(),
            units: "peak_to_peak_um".into(),
            fit: None,
            forecasts,
        })
    }

    fn modal(&self, modes: &[Mode], units: &str, runs: &[Run], gap: f64) -> Result<Report> {
        let n = runs.first().map_or(0, |r| r.readings.len());
        if !label(units)
            || !(1..=5).contains(&modes.len())
            || modes
                .iter()
                .any(|m| !valid(m.rpm, 0.01, 1e6) || !valid(m.damping_ratio, 1e-5, 2.))
            || !(1..=8).contains(&n)
            || !(3 * modes.len()..=256).contains(&runs.len())
            || !valid(gap, 0.000001, 1e6)
        {
            return Err("require 1..5 damped modes, positive speed separation and 3 runs per mode minimum (256 total maximum)".into());
        }
        let mut lo = 1e6_f64;
        let mut hi = 0_f64;
        let mut design = Vec::new();
        let mut drives = Vec::new();
        let mut limit = [0_f64; 2];
        let mut values = vec![Vec::new(); n];
        for r in runs {
            if !valid(r.rpm, 0.01, 1e6) || r.readings.len() != n {
                return Err("invalid calibration speed or probe count".into());
            }
            lo = lo.min(r.rpm);
            hi = hi.max(r.rpm);
            let w = weights(r.weights)?;
            for i in 0..2 {
                limit[i] = limit[i].max(w[i].abs());
            }
            drives.push(w);
            design.push(features(modes, r.rpm, w));
            for (v, s) in values.iter_mut().zip(&r.readings) {
                if !valid(s.radius, 0., 1e7) {
                    return Err("invalid calibration radius".into());
                }
                v.push(s.value.value()?);
            }
        }
        let qr = Qr::limited(&design, 15)?;
        let coeff = values.iter().map(|v| qr.solve(v)).collect::<Vec<_>>();
        let rms = values
            .iter()
            .zip(&coeff)
            .map(|(v, c)| {
                (design
                    .iter()
                    .zip(v)
                    .map(|(x, y)| (product(x, c) - *y).norm2())
                    .sum::<f64>()
                    / runs.len() as f64)
                    .sqrt()
            })
            .collect();
        let columns = (0..runs.len())
            .map(|i| {
                let mut v = vec![C::default(); runs.len()];
                v[i] = C(1., 0.);
                qr.solve(&v)
            })
            .collect::<Vec<_>>();
        let mut forecasts = Vec::new();
        for t in &self.targets {
            let w = weights(t.weights)?;
            let distance = runs
                .iter()
                .map(|r| (t.rpm - r.rpm).abs())
                .fold(f64::INFINITY, f64::min);
            if !valid(t.rpm, lo, hi) || distance < gap {
                return Err(
                    "target must be inside calibration span and separated from all training speeds"
                        .into(),
                );
            }
            if drives
                .iter()
                .any(|d| (0..2).all(|i| (w[i] - d[i]).abs() <= 1e-10 * w[i].abs().max(1.)))
            {
                return Err("target weight pair already used in calibration".into());
            }
            let x = features(modes, t.rpm, w);
            let gains = columns
                .iter()
                .map(|c| product(&x, c).abs())
                .collect::<Vec<_>>();
            let mut probes = Vec::new();
            for (j, c) in coeff.iter().enumerate() {
                let z = product(&x, c);
                let a = z.abs();
                let r = gains
                    .iter()
                    .zip(runs)
                    .map(|(g, s)| g * s.readings[j].radius)
                    .sum::<f64>();
                if !a.is_finite() || !r.is_finite() {
                    return Err("non-finite modal prediction".into());
                }
                let resolved = a > 1e-12 && a > r;
                probes.push(Probe {
                    magnitude: a,
                    phase_deg: resolved.then(|| angle(z)),
                    reading_radius: Some(r),
                    phase_half_width_deg: Some(if resolved {
                        (r / a).asin().to_degrees()
                    } else {
                        180.
                    }),
                });
            }
            forecasts.push(Forecast {
                id: t.id.clone(),
                rpm: t.rpm,
                probes,
                nearest_rpm_distance: Some(distance),
                reading_gain: Some(gains.iter().sum()),
                outside_drive_range: Some((0..2).any(|i| w[i].abs() > limit[i] * (1. + 1e-12))),
                support_factors: None,
                relative_residual: None,
                outside_linear_range: None,
            });
        }
        Ok(Report {
            machine_id: self.machine_id.clone(),
            units: units.into(),
            fit: Some(Fit {
                training_rpm: [lo, hi],
                observations: runs.len(),
                independent_fractions: qr.independence,
                coefficients: coeff
                    .iter()
                    .map(|c| c.iter().copied().map(Vector::from).collect())
                    .collect(),
                rms,
            }),
            forecasts,
        })
    }
}
