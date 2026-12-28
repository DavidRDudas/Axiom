//! Phase-referenced 1x identification at fixed mechanical properties.
//! Measured trials supply cumulative additions relative to the baseline.
//! The inferred unbalance is the component represented by the chosen planes.
pub mod bridge;
pub mod curves;
pub mod interference;
pub mod load;
pub mod magnitude;
pub mod phase;
mod qr;
pub mod repeat;
pub mod split;
mod support;
pub mod survey;
pub mod sweep;
pub mod transfer;
use super::{C, Reading, Response, Result, Unbalance, valid};
pub(super) use qr::Qr;
use qr::{norm, product};
use serde::{Deserialize, Serialize};
pub use support::{SupportEstimate, SupportSearch};

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Vector {
    pub magnitude: f64,
    pub phase_deg: f64,
}
#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Phasor {
    pub peak_to_peak_um: f64,
    pub phase_deg: Option<f64>,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Sample {
    pub rpm: f64,
    pub readings: Vec<Option<Phasor>>,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Trial {
    pub additions: Vec<Vector>,
    pub readings: Vec<Phasor>,
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Unit {
    GMm,
    GramsAtFixedRadius,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Balance {
    Modeled {
        response: Box<Response>,
        observations: Vec<Sample>,
        #[serde(skip_serializing_if = "Option::is_none")]
        support_fit: Option<SupportSearch>,
        change: Option<Vec<Vector>>,
    },
    Measured {
        rpm: f64,
        unit: Unit,
        reference: Vec<Phasor>,
        trials: Vec<Trial>,
        change: Option<Vec<Vector>>,
    },
}
#[derive(Debug, Serialize)]
pub struct Plane {
    pub equivalent: Vector,
    pub independent_fraction: f64,
    pub gain_per_um: f64,
}
#[derive(Debug, Serialize)]
pub struct Channel {
    pub rpm: f64,
    pub probe: usize,
    pub influence_um_per_unit: Vec<Vector>,
    pub observed: Reading,
    pub fitted: Reading,
    pub error_um: f64,
    /// Preserve the unexplained component when predicting a known change.
    pub after_change: Option<Reading>,
}
#[derive(Debug, Serialize)]
pub struct Calibration {
    pub trial_independent_fractions: Vec<f64>,
    pub trial_rms_um: f64,
    pub extra_trials: usize,
}
#[derive(Debug, Serialize)]
pub struct BalanceFit {
    pub unit: Unit,
    pub planes: Vec<Plane>,
    pub channels: Vec<Channel>,
    pub rms_error_um: f64,
    pub relative_error: Option<f64>,
    pub extra_readings: usize,
    pub weak_separation: bool,
    pub calibration: Option<Calibration>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub support: Option<SupportEstimate>,
    pub fitted_response: Option<Response>,
    pub outside_linear_range: Option<bool>,
    pub harmonic_solves: usize,
}
fn polar(m: f64, deg: f64) -> C {
    let (s, c) = deg.to_radians().sin_cos();
    C(c * m, s * m)
}
fn angle(z: C) -> f64 {
    if z.abs() == 0. {
        0.
    } else {
        z.1.atan2(z.0).to_degrees()
    }
}
impl Vector {
    fn from(z: C) -> Self {
        Self {
            magnitude: z.abs(),
            phase_deg: angle(z),
        }
    }
    fn value(self) -> Result<C> {
        if !valid(self.magnitude, 0., 1e7) || !valid(self.phase_deg, -360., 360.) {
            return Err("invalid plane magnitude or angle".into());
        }
        Ok(polar(self.magnitude, self.phase_deg))
    }
}
impl Phasor {
    fn value(self) -> Result<C> {
        if !valid(self.peak_to_peak_um, 0., 1e10)
            || self.phase_deg.is_some_and(|p| !valid(p, -360., 360.))
            || self.peak_to_peak_um > 0. && self.phase_deg.is_none()
        {
            return Err(
                "need nonnegative peak-to-peak um and phase for every nonzero reading".into(),
            );
        }
        Ok(polar(
            self.peak_to_peak_um,
            self.phase_deg.unwrap_or_default(),
        ))
    }
}
fn reading(z: C) -> Reading {
    Reading {
        peak_to_peak_um: z.abs(),
        phase_deg: (z.abs() > 1e-12).then(|| angle(z)),
    }
}
fn vectors(v: &[Vector], n: usize) -> Result<Vec<C>> {
    if v.len() != n {
        return Err("one vector per plane required".into());
    }
    v.iter().copied().map(Vector::value).collect()
}
#[derive(Default)]
struct System {
    rows: Vec<Vec<C>>,
    rhs: Vec<C>,
    labels: Vec<(f64, usize)>,
    calibration: Option<Calibration>,
    solves: usize,
}
impl System {
    fn measured(rpm: f64, reference: &[Phasor], trials: &[Trial]) -> Result<Self> {
        if !valid(rpm, 0.001, 1e6)
            || !(1..=8).contains(&reference.len())
            || !(1..=32).contains(&trials.len())
            || trials.iter().any(|t| t.readings.len() != reference.len())
        {
            return Err("invalid trial count, speed or probe count".into());
        }
        let n = trials[0].additions.len();
        if !(1..=8).contains(&n) {
            return Err("expected 1..8 balance planes".into());
        }
        let w = trials
            .iter()
            .map(|t| vectors(&t.additions, n))
            .collect::<Result<Vec<_>>>()?;
        let qr = Qr::new(&w)?;
        let mut out = Self::default();
        let mut ss = 0.;
        for (i, r) in reference.iter().enumerate() {
            let b = r.value()?;
            let delta = trials
                .iter()
                .map(|t| Ok(t.readings[i].value()? - b))
                .collect::<Result<Vec<_>>>()?;
            let h = qr.solve(&delta);
            for (row, y) in w.iter().zip(&delta) {
                ss += (product(row, &h) - *y).norm2();
            }
            out.labels.push((rpm, i));
            out.rhs.push(b);
            out.rows.push(h);
        }
        out.calibration = Some(Calibration {
            trial_independent_fractions: qr.independence,
            trial_rms_um: (ss / (trials.len() * reference.len()) as f64).sqrt(),
            extra_trials: trials.len() - n,
        });
        Ok(out)
    }
    fn modeled(response: &Response, obs: &[Sample]) -> Result<Self> {
        let mut q = response.clone();
        let n = q.machine.disks.len();
        if !(1..=8).contains(&n)
            || !(1..=64).contains(&obs.len())
            || obs.windows(2).any(|w| w[0].rpm >= w[1].rpm)
            || q.unbalance.len() != n
            || q.unbalance
                .iter()
                .any(|u| !valid(u.g_mm, 0., 1e7) || !valid(u.phase_deg, -360., 360.))
        {
            return Err("invalid disk template, measurement count or speed order".into());
        }
        // The unbalance values in the template are not priors.
        q.unbalance.fill(Unbalance {
            g_mm: 0.,
            phase_deg: 0.,
        });
        q.unbalance[0].g_mm = 1.;
        let model = q.prepare()?;
        let mut out = Self::default();
        for s in obs {
            if !valid(s.rpm, 0.001, q.machine.ceiling_rpm)
                || s.readings.len() != q.probes.len()
                || s.readings.iter().all(Option::is_none)
            {
                return Err(
                    "need one entry per probe with at least one known reading per speed".into(),
                );
            }
            let start = out.rows.len();
            for (i, p) in s.readings.iter().enumerate() {
                if let Some(m) = p {
                    out.labels.push((s.rpm, i));
                    out.rhs.push(m.value()?);
                    out.rows.push(Vec::with_capacity(n));
                }
            }
            for disk in 0..n {
                q.unbalance[0].g_mm = 0.;
                q.unbalance[disk].g_mm = 1.;
                let frame = model.at(&q, s.rpm)?;
                out.solves += 1;
                for (row, (_, probe)) in out.rows[start..].iter_mut().zip(&out.labels[start..]) {
                    let r = frame.readings[*probe];
                    row.push(
                        r.phase_deg
                            .map_or(C::default(), |deg| polar(r.peak_to_peak_um, deg)),
                    );
                }
                q.unbalance[disk].g_mm = 0.;
            }
        }
        Ok(out)
    }
}
fn apply(q: &mut Response, u: &[C]) -> Result<bool> {
    let mut nonzero = false;
    for (disk, z) in q.unbalance.iter_mut().zip(u) {
        if !valid(z.abs(), 0., 1e7) {
            return Err("imbalance outside response budget".into());
        }
        *disk = Unbalance {
            g_mm: z.abs(),
            phase_deg: angle(*z),
        };
        nonzero |= disk.g_mm > 0.;
    }
    Ok(nonzero)
}
impl Balance {
    pub fn fit(&self) -> Result<BalanceFit> {
        let (s, unit, change) = match self {
            Self::Measured {
                rpm,
                unit,
                reference,
                trials,
                change,
            } => (System::measured(*rpm, reference, trials)?, *unit, change),
            Self::Modeled {
                response,
                observations,
                change,
                support_fit,
            } => {
                if let Some(search) = support_fit {
                    return search.fit(response, observations, change);
                }
                (System::modeled(response, observations)?, Unit::GMm, change)
            }
        };
        let qr = Qr::new(&s.rows)?;
        let x = qr.solve(&s.rhs);
        if x.iter().any(|v| !valid(v.abs(), 0., 1e7)) {
            return Err("unresolved or excessive imbalance".into());
        }
        let delta = change.as_ref().map(|v| vectors(v, x.len())).transpose()?;
        let planes = x
            .iter()
            .enumerate()
            .map(|(j, z)| Plane {
                equivalent: Vector::from(*z),
                independent_fraction: qr.independence[j],
                gain_per_um: qr.gain[j],
            })
            .collect();
        let mut ss = 0.;
        let channels = s
            .rows
            .iter()
            .zip(&s.rhs)
            .zip(&s.labels)
            .map(|((row, &b), &(rpm, probe))| {
                let y = product(row, &x);
                let error_um = (y - b).abs();
                ss += error_um * error_um;
                Channel {
                    rpm,
                    probe,
                    observed: reading(b),
                    fitted: reading(y),
                    error_um,
                    influence_um_per_unit: row.iter().map(|z| Vector::from(*z)).collect(),
                    after_change: delta.as_ref().map(|v| reading(b + product(row, v))),
                }
            })
            .collect();
        let weak = |a: &[f64]| a.iter().any(|&v| v < 0.01);
        let mut fit = BalanceFit {
            unit,
            planes,
            channels,
            extra_readings: s.rows.len() - x.len(),
            weak_separation: weak(&qr.independence)
                || s.calibration
                    .as_ref()
                    .is_some_and(|c| weak(&c.trial_independent_fractions)),
            rms_error_um: (ss / s.rhs.len() as f64).sqrt(),
            relative_error: (norm(&s.rhs) > 0.).then(|| ss.sqrt() / norm(&s.rhs)),
            calibration: s.calibration,
            support: None,
            fitted_response: None,
            outside_linear_range: None,
            harmonic_solves: s.solves,
        };
        if let Self::Modeled {
            response,
            observations,
            ..
        } = self
        {
            let mut q = (**response).clone();
            let mut outside = false;
            let mut check = |q: &Response| -> Result<()> {
                let model = q.prepare()?;
                for row in observations {
                    outside |= model.at(q, row.rpm)?.outside_linear_range;
                    fit.harmonic_solves += 1;
                }
                Ok(())
            };
            if apply(&mut q, &x)? {
                check(&q)?;
                fit.fitted_response = Some(q.clone());
            }
            if let Some(delta) = delta {
                let changed = x.iter().zip(delta).map(|(a, b)| *a + b).collect::<Vec<_>>();
                if apply(&mut q, &changed)? {
                    check(&q)?;
                }
            }
            fit.outside_linear_range = Some(outside);
        }
        Ok(fit)
    }
}
