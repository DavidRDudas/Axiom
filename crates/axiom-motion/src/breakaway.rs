//! Axial push-out and pull-out on a solid shaft and open annulus.
//! Local elastic slice model at impending full sliding, not a design rating.
//! See docs/algorithms/breakaway.md for the boundary conditions.
use super::Result;
use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Elastic {
    pub modulus_mpa: f64,
    pub poisson: f64,
    pub yield_mpa: Option<f64>,
}

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Loading {
    Push,
    Pull,
}

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Support {
    OppositeEnd,
    SameEnd,
}

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Ranges {
    pub effective_um: [f64; 2],
    pub friction: [f64; 2],
}

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Breakaway {
    pub diameter_mm: f64,
    pub outer_mm: f64,
    pub length_mm: f64,
    /// Net diametral interference, with any smoothing already deducted.
    pub effective_um: f64,
    pub shaft: Elastic,
    pub hub: Elastic,
    pub friction: f64,
    pub loading: Loading,
    pub support: Support,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ranges: Option<Ranges>,
}

#[derive(Serialize)]
pub struct Slice {
    pub from_free_end_mm: f64,
    pub pressure_mpa: f64,
    pub shaft_n: f64,
    pub hub_n: f64,
    pub shear_mpa: f64,
}

#[derive(Serialize)]
pub struct Prediction {
    pub uniform_mpa: f64,
    pub uniform_n: f64,
    pub force_n: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub force_range_n: Option<[f64; 2]>,
    pub shaft_vm_mpa: f64,
    pub hub_vm_mpa: f64,
    pub flags: Vec<&'static str>,
    pub profile: Vec<Slice>,
}

// Continuous extension of (exp(x)-1)/x keeps the zero-Poisson limit exact.
fn exprel(x: f64) -> f64 {
    if x == 0. { 1. } else { x.exp_m1() / x }
}

impl Breakaway {
    pub fn predict(&self) -> Result<Prediction> {
        let (d, outer, len) = (self.diameter_mm, self.outer_mm, self.length_mm);
        if !((0.1..=1e4).contains(&d)
            && (1.001 * d..=1e5).contains(&outer)
            && (0.1..=1e4).contains(&len)
            && (0.0..=20. * d).contains(&self.effective_um)
            && (0.0..=2.).contains(&self.friction))
        {
            return Err("invalid diameters, contact length, net overlap (0 to 2% of diameter), or static friction".into());
        }
        let (s, h) = (self.shaft, self.hub);
        for m in [s, h] {
            if !((100.0..=1e6).contains(&m.modulus_mpa)
                && (0.0..0.5).contains(&m.poisson)
                && m.yield_mpa
                    .is_none_or(|v| (1.0..=m.modulus_mpa).contains(&v)))
            {
                return Err("invalid Young's modulus, Poisson ratio or yield stress".into());
            }
        }
        let a = PI * d * d / 4.;
        let b = PI * (outer * outer - d * d) / 4.;
        let hoop = 1. + 2. * a / b;
        let compliance = (1. - s.poisson) / s.modulus_mpa + (hoop + h.poisson) / h.modulus_mpa;
        let uniform_mpa = self.effective_um / (1000. * d * compliance);
        let ks = s.poisson / (s.modulus_mpa * a * compliance);
        let kh = h.poisson / (h.modulus_mpa * b * compliance);
        let sign = match self.loading {
            Loading::Pull => 1.,
            Loading::Push => -1.,
        };
        let opposite = matches!(self.support, Support::OppositeEnd);
        let contact = PI * d * len * self.friction;
        let z = -sign * contact * (ks + kh);
        if z.abs() > 20. {
            return Err("axial coupling outside numerical range, limit |exponent| to 20".into());
        }
        // F(x) starts at zero at the free end of the shaft. The hub
        // reaction contributes to the starting pressure only for far support.
        let ratio = exprel(z);
        let denominator = match (self.support, self.loading) {
            (Support::SameEnd, _) => 1.,
            (Support::OppositeEnd, Loading::Push) => 1. + kh * contact * ratio,
            (Support::OppositeEnd, Loading::Pull) => z.exp() + ks * contact * ratio,
        };
        let p_start = uniform_mpa / denominator;
        let force_n = contact * p_start * ratio;
        if !(denominator > 0. && force_n.is_finite()) {
            return Err("axial equilibrium could not be resolved".into());
        }
        let mut shaft_vm_mpa: f64 = 0.;
        let mut hub_vm_mpa: f64 = 0.;
        let mut profile = Vec::with_capacity(9);
        for i in 0..=8 {
            let t = f64::from(i) / 8.;
            let pressure_mpa = p_start * (z * t).exp();
            let shaft_n = sign * contact * p_start * t * exprel(z * t);
            let hub_n = if opposite {
                sign * force_n - shaft_n
            } else {
                -shaft_n
            };
            let shear_mpa = self.friction * pressure_mpa;
            let vm = |hoop_stress: f64, axial: f64| {
                let radial = -pressure_mpa;
                (0.5 * ((hoop_stress - radial).powi(2)
                    + (axial - radial).powi(2)
                    + (hoop_stress - axial).powi(2))
                    + 3. * shear_mpa.powi(2))
                .sqrt()
            };
            // Affine in transmitted force before taking the stress norm.
            // Convexity places its maximum at one of the two endpoints.
            shaft_vm_mpa = shaft_vm_mpa.max(vm(-pressure_mpa, shaft_n / a));
            hub_vm_mpa = hub_vm_mpa.max(vm(hoop * pressure_mpa, hub_n / b));
            profile.push(Slice {
                from_free_end_mm: t * len,
                pressure_mpa,
                shaft_n,
                hub_n,
                shear_mpa,
            });
        }
        let mut flags = vec![];
        if uniform_mpa == 0. {
            flags.push("NO_INTERFERENCE");
        }
        if self.friction == 0. {
            flags.push("NO_FRICTION");
        }
        for (limit, vm, risk, missing) in [
            (
                s.yield_mpa,
                shaft_vm_mpa,
                "SHAFT_YIELD_RISK",
                "SHAFT_YIELD_UNKNOWN",
            ),
            (
                h.yield_mpa,
                hub_vm_mpa,
                "HUB_YIELD_RISK",
                "HUB_YIELD_UNKNOWN",
            ),
        ] {
            match limit {
                Some(y) if vm >= y => flags.push(risk),
                None => flags.push(missing),
                _ => (),
            }
        }
        // Force is linear in positive overlap and nondecreasing in friction.
        // Stress and the profile remain nominal, without a range claim.
        let force_range_n = if let Some(limits) = self.ranges {
            let [u0, u1] = limits.effective_um;
            let [m0, m1] = limits.friction;
            if !(u0..=u1).contains(&self.effective_um) || !(m0..=m1).contains(&self.friction) {
                return Err("bounds must include nominal net overlap and friction".into());
            }
            let corner = |effective_um, friction| {
                Self {
                    effective_um,
                    friction,
                    ranges: None,
                    ..*self
                }
                .predict()
                .map(|p| p.force_n)
            };
            Some([corner(u0, m0)?, corner(u1, m1)?])
        } else {
            None
        };
        Ok(Prediction {
            uniform_mpa,
            uniform_n: contact * uniform_mpa,
            force_n,
            force_range_n,
            shaft_vm_mpa,
            hub_vm_mpa,
            flags,
            profile,
        })
    }
}
