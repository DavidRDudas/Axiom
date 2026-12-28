//! Static shaft retention estimates. See docs/algorithms/retention.md.
//! The axial coupon law never supplies friction for the sizing screen.
use super::Result;
use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

/// Local axial breakaway law for a fixed geometry, process and test method.
/// Each reference is [diametral interference in µm, measured force in N].
#[derive(Debug, Serialize)]
pub struct AxialLaw {
    reference_um: f64,
    reference_n: f64,
    exponent: f64,
    upper_um: f64,
}

impl AxialLaw {
    pub fn calibrate([[x, a], [y, b]]: [[f64; 2]; 2]) -> Result<Self> {
        if !(valid_um(x) && valid_um(y) && y > x && 0. < a && a < b && b <= 1e10) {
            return Err("expected two increasing, positive interference and force pairs".into());
        }
        let exponent = (b / a).ln() / (y / x).ln();
        if !(0. < exponent && exponent <= 2.) {
            return Err("ill-conditioned axial calibration or unsupported exponent".into());
        }
        Ok(Self {
            reference_um: x,
            reference_n: a,
            exponent,
            upper_um: y,
        })
    }

    /// Returns force and whether the estimate extrapolates past the two references.
    pub fn predict(&self, um: f64) -> Result<(f64, bool)> {
        if !valid_um(um) {
            return Err("expected positive diametral interference in micrometres".into());
        }
        Ok((
            self.reference_n * (um / self.reference_um).powf(self.exponent),
            um < self.reference_um || um > self.upper_um,
        ))
    }
}

fn valid_um(x: f64) -> bool {
    (1e-4..=1e4).contains(&x)
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Retention {
    pub diameter_mm: f64,
    pub outer_mm: f64,
    pub length_mm: f64,
    pub interference_um: f64,
    /// Combined diametral half-range for shaft and bore.
    pub tolerance_um: f64,
    pub shaft_rz_um: f64,
    pub hub_rz_um: f64,
    pub modulus_mpa: f64,
    pub poisson: f64,
    pub yield_mpa: f64,
    /// User-supplied bounds for static friction.
    pub friction: [f64; 2],
    pub axial_n: f64,
    pub torque_nm: f64,
    pub factor: f64,
    /// Free span of solid shaft between load and hub.
    pub span_mm: f64,
    pub play_deg: f64,
    pub max_length_mm: f64,
}

#[derive(Debug, Serialize)]
pub struct Screen {
    pub length_mm: f64,
    pub axial_limit_n: [f64; 2],
    pub torque_limit_nm: [f64; 2],
    pub required_n: f64,
    pub grip_margin_n: f64,
    pub yield_screen_mpa: f64,
    pub flags: Vec<&'static str>,
}

#[derive(Debug, Serialize)]
pub struct Estimate {
    pub smoothing_um: f64,
    pub effective_interference_um: [f64; 2],
    pub pressure_mpa: [f64; 2],
    pub shaft_twist_deg: f64,
    pub reversal_span_deg: f64,
    pub current: Screen,
    pub proposed: Option<Screen>,
    pub length_trials: usize,
}

impl Retention {
    pub fn estimate(&self) -> Result<Estimate> {
        let d = self.diameter_mm;
        let outer = self.outer_mm;
        let [low, high] = self.friction;
        if !((0.1..=1e4).contains(&d)
            && outer >= 1.001 * d
            && outer <= 1e5
            && (0.1..=1e4).contains(&self.length_mm)
            && (self.length_mm..=1e4).contains(&self.max_length_mm)
            && valid_um(self.interference_um)
            && (0.0..=1e4).contains(&self.tolerance_um)
            && self.interference_um + self.tolerance_um <= d * 20.)
        {
            return Err("invalid shaft, hub, engagement limits or diametral interference (maximum 2% of diameter)".into());
        }
        if !((0.0..=1e3).contains(&self.shaft_rz_um)
            && (0.0..=1e3).contains(&self.hub_rz_um)
            && (100.0..=1e6).contains(&self.modulus_mpa)
            && (0.0..0.5).contains(&self.poisson)
            && (1.0..=self.modulus_mpa).contains(&self.yield_mpa)
            && (0.0..=2.).contains(&low)
            && (low..=2.).contains(&high))
        {
            return Err(
                "invalid roughness, modulus, Poisson ratio, yield stress or friction bounds".into(),
            );
        }
        if !(self.axial_n.abs() <= 1e9
            && self.torque_nm.abs() <= 1e8
            && (1.0..=100.).contains(&self.factor)
            && (0.0..=1e5).contains(&self.span_mm)
            && (0.0..=180.).contains(&self.play_deg))
        {
            return Err("invalid force, torque, design factor, free span or angular play".into());
        }

        // The high side allows no smoothing credit, including for the yield screen.
        let smoothing_um = 0.4 * (self.shaft_rz_um + self.hub_rz_um);
        let interference = [
            self.interference_um - self.tolerance_um - smoothing_um,
            self.interference_um + self.tolerance_um,
        ];
        let q = (d / outer).powi(2);
        let pressure =
            interference.map(|u| u.max(0.) * 0.001 * self.modulus_mpa * (1. - q) / (2. * d));
        let force = self.axial_n.abs() * self.factor;
        let moment = self.torque_nm.abs() * 1000. * self.factor;
        let required_n = force.hypot(2. * moment / d);
        let g = self.modulus_mpa / (2. * (1. + self.poisson));
        let twist =
            (self.torque_nm * 1000. * self.span_mm / (g * (PI * d.powi(4) / 32.))).to_degrees();

        // Upper estimate from adding von Mises norms of fit, section loads
        // and uniform interface traction. No stress concentrations included.
        let hoop = (1. + q) / (1. - q);
        let section = |diam: f64, inner: f64| {
            let normal = 4. * force / (PI * (diam * diam - inner * inner));
            let shear = 16. * moment * diam / (PI * (diam.powi(4) - inner.powi(4)));
            normal.hypot(3f64.sqrt() * shear)
        };
        let shaft = pressure[1] + section(d, 0.);
        let hub = pressure[1] * (1. + hoop + hoop * hoop).sqrt() + section(outer, d);
        let assess = |length_mm: f64| {
            let area = PI * d * length_mm;
            let axial_limit_n = [area * pressure[0] * low, area * pressure[1] * high];
            let torque_limit_nm = axial_limit_n.map(|f| f * d / 2000.);
            let grip_margin_n = axial_limit_n[0] - required_n;
            let yield_screen_mpa = shaft.max(hub) + 3f64.sqrt() * required_n / area;
            let mut flags = Vec::new();
            if interference[0] <= 0. {
                flags.push("POSSIBLE_CLEARANCE");
            }
            if low == 0. {
                flags.push("ZERO_MIN_FRICTION");
            }
            if grip_margin_n < 0. {
                flags.push("SLIP");
            }
            if yield_screen_mpa >= self.yield_mpa {
                flags.push("YIELD_RISK");
            }
            Screen {
                length_mm,
                axial_limit_n,
                torque_limit_nm,
                required_n,
                grip_margin_n,
                yield_screen_mpa,
                flags,
            }
        };
        let current = assess(self.length_mm);
        let mut proposed = None;
        let mut length_trials = 0;
        // Monotone in length. Find the first longer 0.1 mm grid point
        // satisfying both screens, never rounding past the user cap.
        if !current.flags.is_empty() {
            let mut a = (self.length_mm * 10.).floor() as u32 + 1;
            let mut b = (self.max_length_mm * 10.).ceil() as u32;
            while a <= b {
                let mid = a + (b - a) / 2;
                let length = f64::from(mid) / 10.;
                if length > self.max_length_mm {
                    b = mid - 1;
                    continue;
                }
                let trial = assess(length);
                length_trials += 1;
                if trial.flags.is_empty() {
                    proposed = Some(trial);
                    b = mid - 1;
                } else {
                    a = mid + 1;
                }
            }
        }
        Ok(Estimate {
            smoothing_um,
            effective_interference_um: interference,
            pressure_mpa: pressure,
            shaft_twist_deg: twist,
            reversal_span_deg: self.play_deg + 2. * twist.abs(),
            current,
            proposed,
            length_trials,
        })
    }
}
