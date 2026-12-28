//! Direct, fixed-speed 1× response. Keep trial readings out of the target schema.
//! The two ordered trials excite disk 1 and disk 2 respectively.
use super::{C, Qr, Result, Vector, angle, valid};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InputUnit {
    GramsAtFixedRadius,
    GMm,
    RemovalShots,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OutputUnit {
    MmPerS,
    PeakToPeakUm,
    PeakUm,
    MvRms,
    ProportionalVoltage,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Direction {
    Same,
    Opposite,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FirstTrial {
    Removed,
    Retained,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DiskTrial {
    pub weight: Vector,
    pub readings: Vec<Vector>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Measurements {
    pub rpm: f64,
    pub input_unit: InputUnit,
    pub output_unit: OutputUnit,
    pub angle_to_phase: Direction,
    pub first_trial: FirstTrial,
    pub baseline: Vec<Vector>,
    pub trials: [DiskTrial; 2],
    /// Optional common bound on each measured complex vector, in output units.
    pub reading_error: Option<f64>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Target {
    pub id: String,
    /// All weights present relative to the original baseline, including retained trials.
    pub disks: [Vec<Vector>; 2],
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Survey {
    pub calibration: Measurements,
    pub targets: Vec<Target>,
}

#[derive(Debug, Serialize)]
pub struct Signal {
    pub magnitude: f64,
    pub phase_deg: Option<f64>,
}
impl Signal {
    fn new(z: C, scale: f64) -> Self {
        let magnitude = z.abs();
        let resolved = magnitude > 64. * f64::EPSILON * scale;
        Self {
            magnitude,
            phase_deg: resolved.then(|| angle(z)),
        }
    }
}

#[derive(Debug, Serialize)]
pub struct Prediction {
    pub predicted: Signal,
    pub amplitude_change: f64,
    pub amplitude_range: Option<[f64; 2]>,
    /// 180 means the assumed error disk includes the origin.
    pub phase_half_width_deg: Option<f64>,
}

#[derive(Debug, Serialize)]
pub struct Forecast {
    pub id: String,
    pub trial_multiples: [f64; 2],
    pub reading_error_gain: f64,
    pub error_radius: Option<f64>,
    pub channels: Vec<Prediction>,
}

#[derive(Debug, Serialize)]
pub struct Estimate {
    pub influence_by_probe: Vec<[Signal; 2]>,
    /// None if the response cannot separate the planes in an inverse fit.
    pub second_independent_fraction: Option<f64>,
    pub forecasts: Vec<Forecast>,
}

struct Probe {
    reference: C,
    response: [C; 2],
}

/// Immutable fit. No trial, target or observation is updated during prediction.
pub struct MeasuredRotor {
    unit: InputUnit,
    direction: Direction,
    retained: bool,
    bound: Option<f64>,
    trials: [C; 2],
    probes: Vec<Probe>,
}

fn weight(v: Vector, unit: InputUnit, direction: Direction) -> Result<C> {
    let z = v.value()?;
    if matches!(unit, InputUnit::RemovalShots) && v.magnitude.fract() != 0. {
        return Err("shot count must be an integer".into());
    }
    Ok(match direction {
        Direction::Same => z,
        Direction::Opposite => C(z.0, -z.1),
    })
}
impl Measurements {
    pub fn fit(&self) -> Result<MeasuredRotor> {
        let n = self.baseline.len();
        if !valid(self.rpm, 0.01, 1e6)
            || !(1..=32).contains(&n)
            || self.trials.iter().any(|t| t.readings.len() != n)
            || self.reading_error.is_some_and(|e| !valid(e, 0., 1e7))
        {
            return Err(
                "need one positive speed, 1–32 matching probes and a nonnegative error bound"
                    .into(),
            );
        }
        let retained = matches!(self.first_trial, FirstTrial::Retained);
        if matches!(self.input_unit, InputUnit::RemovalShots) && !retained {
            return Err("removed material must carry through to the second trial".into());
        }
        let mut trials = [C::default(); 2];
        for (u, t) in trials.iter_mut().zip(&self.trials) {
            *u = weight(t.weight, self.input_unit, self.angle_to_phase)?;
            if t.weight.magnitude < 1e-6 {
                return Err("each disk needs a nonzero trial of at least 1e-6 input units".into());
            }
        }
        let mut probes = Vec::with_capacity(n);
        for (i, b) in self.baseline.iter().enumerate() {
            let reference = b.value()?;
            let first = self.trials[0].readings[i].value()?;
            let second = self.trials[1].readings[i].value()?;
            let previous = if retained { first } else { reference };
            probes.push(Probe {
                reference,
                response: [
                    (first - reference) / trials[0],
                    (second - previous) / trials[1],
                ],
            });
        }
        Ok(MeasuredRotor {
            unit: self.input_unit,
            direction: self.angle_to_phase,
            retained,
            bound: self.reading_error,
            trials,
            probes,
        })
    }
}

impl MeasuredRotor {
    pub fn predict(&self, target: &Target) -> Result<Forecast> {
        if target.id.trim().is_empty()
            || target.id.len() > 80
            || target.id.chars().any(char::is_control)
        {
            return Err("use a short nonempty target identifier".into());
        }
        let mut total = [C::default(); 2];
        for (sum, items) in total.iter_mut().zip(&target.disks) {
            if items.len() > 64 {
                return Err("at most 64 weights per disk".into());
            }
            for &w in items {
                *sum += weight(w, self.unit, self.direction)?;
            }
        }
        let r = total[0] / self.trials[0];
        let s = total[1] / self.trials[1];
        // Collect the *shared* measurement terms before taking magnitudes.
        let one = C(1., 0.);
        let gain = if self.retained {
            (one - r).abs() + (r - s).abs() + s.abs()
        } else {
            (one - r - s).abs() + r.abs() + s.abs()
        };
        let radius = self.bound.map(|e| gain * e);
        let channels = self
            .probes
            .iter()
            .map(|p| {
                let [left, right] = [p.response[0] * total[0], p.response[1] * total[1]];
                let predicted = Signal::new(
                    p.reference + left + right,
                    p.reference.abs() + left.abs() + right.abs(),
                );
                let m = predicted.magnitude;
                Prediction {
                    amplitude_change: m - p.reference.abs(),
                    amplitude_range: radius.map(|e| [(m - e).max(0.), m + e]),
                    phase_half_width_deg: radius.map(|e| {
                        if e >= m || predicted.phase_deg.is_none() {
                            180.
                        } else {
                            (e / m).asin().to_degrees()
                        }
                    }),
                    predicted,
                }
            })
            .collect();
        Ok(Forecast {
            id: target.id.clone(),
            trial_multiples: [r.abs(), s.abs()],
            reading_error_gain: gain,
            error_radius: radius,
            channels,
        })
    }
}
impl Survey {
    pub fn analyze(&self) -> Result<Estimate> {
        if !(1..=128).contains(&self.targets.len()) {
            return Err("provide 1–128 forecast targets".into());
        }
        let fit = self.calibration.fit()?;
        let mut ids = std::collections::BTreeSet::new();
        let mut forecasts = Vec::with_capacity(self.targets.len());
        for t in &self.targets {
            if !ids.insert(&t.id) {
                return Err("duplicate target identifier".into());
            }
            forecasts.push(fit.predict(t)?);
        }
        let rows: Vec<_> = fit.probes.iter().map(|p| p.response.to_vec()).collect();
        let second_independent_fraction = Qr::new(&rows).ok().map(|q| q.independence[1]);
        let influence_by_probe = fit
            .probes
            .iter()
            .map(|p| p.response.map(|z| Signal::new(z, z.abs())))
            .collect();
        Ok(Estimate {
            influence_by_probe,
            second_independent_fraction,
            forecasts,
        })
    }
}
