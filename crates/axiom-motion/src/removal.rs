//! Axial removal from either the fit solver or a supplied compression curve.
//! See docs/algorithms/removal.md for the contact and reference assumptions.
use super::{Result, manufacturing::Process};
use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Removal {
    pub contact: Contact,
    /// Independent tests [integrated normal load N, measured axial release N].
    #[serde(default)]
    pub references: Vec<[f64; 2]>,
    #[serde(default)]
    pub reference_weight: f64,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Contact {
    Fit(Box<Process>),
    Compression(Compression),
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Compression {
    pub free_mm: f64,
    pub bore_mm: f64,
    pub length_mm: f64,
    pub static_friction: f64,
    /// [diametral strain fraction, mean pressure MPa] at the requested state.
    pub curve: Vec<[f64; 2]>,
}

#[derive(Serialize)]
pub struct Estimate {
    pub warnings: Vec<&'static str>,
    pub reference_median: Option<f64>,
    pub cycles: Vec<Force>,
}

#[derive(Serialize)]
pub struct Force {
    pub strain: Option<f64>,
    pub mean_pressure_mpa: f64,
    pub contact_fraction: f64,
    pub normal_load_n: f64,
    /// Reaction on one half-cylinder. Only defined for uniform pressure.
    pub split_reaction_n: Option<f64>,
    pub original_friction: Option<f64>,
    pub effective_friction: Option<f64>,
    pub original_release_n: f64,
    pub release_n: f64,
    /// Range over supplied coefficients plus the prior, not a confidence interval.
    pub sensitivity_n: [f64; 2],
}

impl Compression {
    fn evaluate(&self) -> Result<Force> {
        if !((0.1..=1e4).contains(&self.free_mm)
            && (0.1..=1e4).contains(&self.bore_mm)
            && (0.1..=1e4).contains(&self.length_mm)
            && (0.0..=2.).contains(&self.static_friction)
            && (2..=128).contains(&self.curve.len())
            && self.curve[0] == [0., 0.]
            && self
                .curve
                .iter()
                .all(|[x, p]| (0.0..=0.8).contains(x) && (0.0..=1e5).contains(p))
            && self
                .curve
                .windows(2)
                .all(|w| w[1][0] - w[0][0] >= 1e-9 && w[1][1] >= w[0][1]))
        {
            return Err("invalid compression contact. Use positive dimensions, friction 0–2 and 2–128 ascending [strain, MPa] points from [0,0] with nondecreasing pressure".into());
        }
        let x = ((self.free_mm - self.bore_mm) / self.free_mm).max(0.);
        let i = self.curve.partition_point(|v| v[0] < x).max(1);
        if i == self.curve.len() {
            return Err("strain beyond supplied pressure curve".into());
        }
        let [a, lo] = self.curve[i - 1];
        let [b, hi] = self.curve[i];
        let p = lo + (x - a) / (b - a) * (hi - lo);
        let side = p * self.bore_mm * self.length_mm;
        let normal = PI * side;
        let force = normal * self.static_friction;
        let mu = (p > 0.).then_some(self.static_friction);
        Ok(Force {
            strain: Some(x),
            mean_pressure_mpa: p,
            contact_fraction: if p > 0. { 1. } else { 0. },
            normal_load_n: normal,
            split_reaction_n: Some(side),
            original_friction: mu,
            effective_friction: mu,
            original_release_n: force,
            release_n: force,
            sensitivity_n: [force; 2],
        })
    }
}

impl Removal {
    pub fn predict(&self) -> Result<Estimate> {
        let weight = self.reference_weight;
        if !(0.0..=1.).contains(&weight)
            || self.references.len() > 128
            || (!self.references.is_empty() && self.references.len() < 3)
            || (weight > 0. && self.references.is_empty())
        {
            return Err("provide 3–128 independent normal and release load pairs for a reference weight in [0,1]".into());
        }
        let mut ratios = Vec::new();
        for &[n, f] in &self.references {
            if !(0.001..=1e12).contains(&n) || !(0.001..=1e12).contains(&f) || f > 2. * n {
                return Err(
                    "reference loads must be positive and release/normal must not exceed two"
                        .into(),
                );
            }
            ratios.push(f / n);
        }
        ratios.sort_by(f64::total_cmp);
        let mid = ratios.len() / 2;
        let median =
            (!ratios.is_empty()).then(|| (ratios[mid] + ratios[(ratios.len() - 1) / 2]) / 2.);
        let (mut cycles, mut warnings) = match &self.contact {
            Contact::Fit(p) => {
                if p.age_curve.is_some()
                    || !p.reference_peaks_n.is_empty()
                    || p.cycles.iter().any(|c| c.measured_press_n.is_some())
                {
                    return Err(
                        "use an unconditioned fit without age references or observed press peaks"
                            .into(),
                    );
                }
                let prediction = p.predict()?;
                let area = PI * p.diameter_mm * p.length_mm;
                let forces = prediction
                    .cycles
                    .iter()
                    .map(|c| Force {
                        strain: None,
                        mean_pressure_mpa: c.aged_mean_mpa,
                        contact_fraction: c.contact_fraction,
                        normal_load_n: area * c.aged_mean_mpa,
                        split_reaction_n: None,
                        original_friction: c.mean_static_friction,
                        effective_friction: c.mean_static_friction,
                        original_release_n: c.release_n,
                        release_n: c.release_n,
                        sensitivity_n: [c.release_n; 2],
                    })
                    .collect();
                (forces, prediction.warnings)
            }
            Contact::Compression(p) => (vec![p.evaluate()?], vec!["EMPIRICAL_PRESSURE_CURVE"]),
        };
        if let Some(mu) = median {
            if weight > 0. {
                warnings.push("FRICTION_TRANSFER");
            }
            for c in &mut cycles {
                if let Some(prior) = c.original_friction {
                    let n = c.normal_load_n;
                    c.sensitivity_n = [
                        c.original_release_n.min(n * ratios[0]),
                        c.original_release_n.max(n * ratios[ratios.len() - 1]),
                    ];
                    if weight > 0. {
                        if prior <= 0. {
                            return Err("friction transfer needs positive nominal friction".into());
                        }
                        let blended = ((1. - weight) * prior.ln() + weight * mu.ln()).exp();
                        c.effective_friction = Some(blended);
                        c.release_n = n * blended;
                    }
                }
            }
        }
        if cycles.iter().any(|c| c.normal_load_n == 0.) {
            warnings.push("NO_NORMAL_LOAD");
        }
        Ok(Estimate {
            warnings,
            reference_median: median,
            cycles,
        })
    }
}
