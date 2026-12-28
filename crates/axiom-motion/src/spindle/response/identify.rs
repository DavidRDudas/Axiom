//! Bounded identification from positive peak-to-peak readings. The
//! observation set never includes a validation channel implicitly.
use super::{Response, Result, valid};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Parameter {
    LeftRate,
    RightRate,
    SupportLoss,
    HousingMass,
    BranchRate,
    RelaxationTime,
    DriveRate,
    LinkLoss,
    MotorMass,
    MotorRate,
    MotorLoss,
    ShaftLoss,
    Unbalance,
}
#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Variable {
    pub parameter: Parameter,
    pub lower: f64,
    pub upper: f64,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Observation {
    pub rpm: f64,
    pub peak_to_peak_um: Vec<Option<f64>>,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Identification {
    pub response: Response,
    pub variables: Vec<Variable>,
    pub observations: Vec<Observation>,
    pub budget: usize,
}
#[derive(Debug, Serialize)]
pub struct Estimate {
    pub parameter: Parameter,
    pub factor: f64,
    pub at_limit: bool,
    pub rms_log_sensitivity: f64,
    pub independent_fraction: f64,
}
#[derive(Debug, Serialize)]
pub struct Fit {
    pub estimates: Vec<Estimate>,
    pub fitted: Response,
    pub evaluations: usize,
    pub readings: usize,
    pub initial_rms_log: f64,
    pub rms_log: f64,
    pub mean_absolute_percent: f64,
    pub weak_local_information: bool,
    pub stopped_by_budget: bool,
    pub outside_linear_range: bool,
}
fn dot(x: &[f64], y: &[f64]) -> f64 {
    x.iter().zip(y).map(|(a, b)| a * b).sum()
}
fn rms(x: &[f64]) -> f64 {
    (dot(x, x) / x.len() as f64).sqrt()
}

// Modified Gram-Schmidt on the sensitivity columns augmented by sqrt(lambda) I.
// No normal equations, so collinear probe channels do not square conditioning.
fn step(columns: &[Vec<f64>], residual: &[f64], lambda: f64) -> Vec<f64> {
    let n = columns.len();
    let mut basis = Vec::<Vec<f64>>::new();
    let mut r = vec![vec![0.; n]; n];
    let mut z = vec![];
    for (i, col) in columns.iter().enumerate() {
        let mut v = col.clone();
        v.resize(v.len() + n, 0.);
        v[residual.len() + i] = (lambda * (1. + dot(col, col))).sqrt();
        for (j, u) in basis.iter().enumerate() {
            r[j][i] = dot(&v, u);
            for (a, b) in v.iter_mut().zip(u) {
                *a -= r[j][i] * b;
            }
        }
        r[i][i] = dot(&v, &v).sqrt();
        for a in &mut v {
            *a /= r[i][i];
        }
        z.push(-dot(&v, residual));
        basis.push(v);
    }
    for i in (0..n).rev() {
        z[i] = (z[i] - dot(&r[i][i + 1..], &z[i + 1..])) / r[i][i];
    }
    z
}
// Fraction of one local column unexplained by all other columns.
fn independence(columns: &[Vec<f64>], i: usize) -> f64 {
    let mut basis = Vec::<Vec<f64>>::new();
    for j in (0..columns.len()).filter(|&j| j != i).chain([i]) {
        let mut v = columns[j].clone();
        let norm = dot(&v, &v).sqrt();
        for u in &basis {
            let d = dot(u, &v);
            for (a, b) in v.iter_mut().zip(u) {
                *a -= d * b;
            }
        }
        let remaining = dot(&v, &v).sqrt();
        if j == i {
            return remaining / norm.max(1e-15);
        }
        if remaining > 1e-10 {
            for a in &mut v {
                *a /= remaining;
            }
            basis.push(v)
        }
    }
    unreachable!()
}
impl Identification {
    fn scaled(&self, x: &[f64]) -> Result<Response> {
        let mut q = self.response.clone();
        for (v, x) in self.variables.iter().zip(x) {
            let s = x.exp();
            let motor = q.motor.as_mut();
            match v.parameter {
                Parameter::LeftRate | Parameter::RightRate => {
                    let i = usize::from(v.parameter == Parameter::RightRate);
                    q.machine.bearings[i].stiffness_n_mm *= s;
                    if let Some(k) = &mut q.mounts[i].transverse_n_mm {
                        *k *= s;
                    }
                }
                Parameter::HousingMass => {
                    for b in &mut q.machine.bearings {
                        if let Some(m) = &mut b.housing_kg {
                            *m *= s
                        }
                    }
                }
                Parameter::SupportLoss => {
                    for b in &mut q.mounts {
                        b.viscous_ns_m *= s
                    }
                }
                Parameter::BranchRate => {
                    for b in &mut q.mounts {
                        if let Some(m) = &mut b.branch {
                            m.rate_n_mm *= s
                        }
                    }
                }
                Parameter::RelaxationTime => {
                    for b in &mut q.mounts {
                        if let Some(m) = &mut b.branch {
                            m.time_s *= s
                        }
                    }
                }
                Parameter::ShaftLoss => q.shaft_loss_s *= s,
                Parameter::DriveRate => {
                    if let Some(k) = &mut q.machine.drive_n_mm {
                        *k *= s
                    }
                }
                Parameter::MotorMass => {
                    if let Some(m) = motor {
                        m.mass_kg *= s
                    }
                }
                Parameter::MotorRate => {
                    if let Some(m) = motor {
                        m.mount_n_mm *= s
                    }
                }
                Parameter::MotorLoss => {
                    if let Some(m) = motor {
                        m.mount_ns_m *= s
                    }
                }
                Parameter::LinkLoss => {
                    if let Some(m) = motor {
                        m.link_ns_m *= s
                    }
                }
                Parameter::Unbalance => {
                    for u in &mut q.unbalance {
                        u.g_mm *= s
                    }
                }
            }
        }
        q.validate()?;
        Ok(q)
    }
    pub fn fit(&self) -> Result<Fit> {
        let n = self.variables.len();
        let obs = &self.observations;
        let base = &self.response;
        let machine = &base.machine;
        let model = base.prepare()?;
        if !(1..=4).contains(&n)
            || !(32..=256).contains(&self.budget)
            || !(2..=64).contains(&obs.len())
            || obs.len() * self.budget > 8192
            || obs.windows(2).any(|w| w[0].rpm >= w[1].rpm)
        {
            return Err("invalid identification size, budget or observation order".into());
        }
        let mut count = 0;
        for row in obs {
            if !valid(row.rpm, 0.001, machine.ceiling_rpm)
                || row.peak_to_peak_um.len() != base.probes.len()
                || row.peak_to_peak_um.iter().all(Option::is_none)
                || row
                    .peak_to_peak_um
                    .iter()
                    .flatten()
                    .any(|&a| !valid(a, 1e-9, 1e12))
            {
                return Err("expected positive peak-to-peak values or null at each probe".into());
            }
            count += row.peak_to_peak_um.iter().flatten().count();
        }
        if count < 2 * n {
            return Err("too few independent measurement opportunities".into());
        }
        for (i, v) in self.variables.iter().enumerate() {
            let active = match v.parameter {
                Parameter::SupportLoss => base.mounts.iter().any(|b| b.viscous_ns_m > 0.),
                Parameter::BranchRate | Parameter::RelaxationTime => {
                    base.mounts.iter().any(|b| b.branch.is_some())
                }
                Parameter::HousingMass => machine.bearings.iter().any(|b| b.housing_kg.is_some()),
                Parameter::DriveRate => machine.drive_n_mm.unwrap_or_default() > 0.,
                Parameter::MotorMass | Parameter::MotorRate => base.motor.is_some(),
                Parameter::MotorLoss => base.motor.is_some_and(|m| m.mount_ns_m > 0.),
                Parameter::LinkLoss => base.motor.is_some_and(|m| m.link_ns_m > 0.),
                Parameter::ShaftLoss => base.shaft_loss_s > 0.,
                _ => true,
            };
            if !active
                || !valid(v.lower, 0.01, 1.)
                || !valid(v.upper, 1., 100.)
                || v.upper - v.lower < 0.001
                || self.variables[..i]
                    .iter()
                    .any(|b| b.parameter == v.parameter)
            {
                return Err("inactive, repeated or invalid scale parameter".into());
            }
        }
        let lo = self
            .variables
            .iter()
            .map(|v| v.lower.ln())
            .collect::<Vec<_>>();
        let hi = self
            .variables
            .iter()
            .map(|v| v.upper.ln())
            .collect::<Vec<_>>();
        self.scaled(&lo)?;
        self.scaled(&hi)?;
        // Fixed shaft geometry and force directions. The only nonlinear
        // contacts allowed have statically determinate loads. Their local
        // tangents are independent of every fitted parameter.
        let eval = |x: &[f64]| -> Result<(Vec<f64>, bool)> {
            let q = self.scaled(x)?;
            let mut residual = Vec::with_capacity(count);
            let mut outside = false;
            for row in obs {
                let p = model.at(&q, row.rpm)?;
                outside |= p.outside_linear_range;
                for (a, b) in p.readings.iter().zip(&row.peak_to_peak_um) {
                    if let Some(measured) = b {
                        residual.push((a.peak_to_peak_um.max(1e-12) / measured).ln())
                    }
                }
            }
            Ok((residual, outside))
        };

        let mut x = vec![0.; n];
        let (mut residual, mut outside) = eval(&x)?;
        let initial_rms_log = rms(&residual);
        let mut evaluations = 1;
        // Deterministic broad search before following a local resonance.
        for seed in 1..=(self.budget / 4).min(32) {
            let trial = (0..n)
                .map(|i| {
                    let radix = [2, 3, 5, 7][i];
                    let (mut m, mut t, mut a) = (seed, 0., 1.);
                    while m > 0 {
                        a /= radix as f64;
                        t += a * (m % radix) as f64;
                        m /= radix;
                    }
                    lo[i] + t * (hi[i] - lo[i])
                })
                .collect::<Vec<_>>();
            let (r, o) = eval(&trial)?;
            evaluations += 1;
            if rms(&r) < rms(&residual) {
                residual = r;
                outside = o;
                x = trial;
            }
        }
        let jacobian = |x: &[f64], r: &[f64]| -> Result<Vec<Vec<f64>>> {
            (0..n)
                .map(|i| {
                    let h = if x[i] + 1e-5 <= hi[i] { 1e-5 } else { -1e-5 };
                    let mut y = x.to_vec();
                    y[i] += h;
                    Ok(eval(&y)?
                        .0
                        .iter()
                        .zip(r)
                        .map(|(a, b)| (a - b) / h)
                        .collect())
                })
                .collect()
        };
        let mut lambda = 0.001_f64;
        let mut stopped_by_budget = true;
        while evaluations + 2 * n < self.budget {
            if rms(&residual) < 1e-9 {
                stopped_by_budget = false;
                break;
            }
            let columns = jacobian(&x, &residual)?;
            evaluations += n;
            let delta = step(&columns, &residual, lambda);
            let trial = (0..n)
                .map(|i| (x[i] + delta[i].clamp(-0.5, 0.5)).clamp(lo[i], hi[i]))
                .collect::<Vec<_>>();
            if trial.iter().zip(&x).all(|(a, b)| (a - b).abs() < 1e-7) {
                stopped_by_budget = false;
                break;
            }
            let (r, o) = eval(&trial)?;
            evaluations += 1;
            if rms(&r) < rms(&residual) {
                residual = r;
                outside = o;
                x = trial;
                lambda = (lambda / 3.).max(1e-10);
            } else {
                lambda *= 10.;
            }
        }
        let columns = jacobian(&x, &residual)?;
        evaluations += n;
        let estimates = self
            .variables
            .iter()
            .enumerate()
            .map(|(i, v)| Estimate {
                parameter: v.parameter,
                factor: x[i].exp(),
                at_limit: x[i] - lo[i] < 1e-6 || hi[i] - x[i] < 1e-6,
                rms_log_sensitivity: rms(&columns[i]),
                independent_fraction: independence(&columns, i),
            })
            .collect::<Vec<_>>();
        let weak_local_information = estimates
            .iter()
            .any(|e| e.independent_fraction < 0.01 || e.rms_log_sensitivity < 1e-5);
        let fitted = self.scaled(&x)?;
        fitted.prepare()?;
        Ok(Fit {
            estimates,
            fitted,
            evaluations,
            readings: count,
            initial_rms_log,
            rms_log: rms(&residual),
            mean_absolute_percent: 100. * residual.iter().map(|r| r.exp_m1().abs()).sum::<f64>()
                / count as f64,
            weak_local_information,
            stopped_by_budget,
            outside_linear_range: outside,
        })
    }
}
