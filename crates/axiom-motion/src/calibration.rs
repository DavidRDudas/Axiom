//! Infer axial friction from paired radial and axial readings at one test condition.
//! Geometry and instrument assumptions are in docs/algorithms/calibration.md.
use super::Result;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::f64::consts::PI;

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "snake_case")]
pub enum Sensor {
    SplitN,
    NormalN,
    PressureMpa {
        bore_mm: f64,
        length_mm: f64,
    },
    HoopMicrostrain {
        bore_mm: f64,
        length_mm: f64,
        outer_mm: f64,
        modulus_mpa: f64,
    },
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Target {
    pub id: String,
    pub radial: f64,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pair {
    pub id: String,
    pub radial: f64,
    pub release_n: f64,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Calibration {
    pub sensor: Sensor,
    pub target: Target,
    pub references: Vec<Pair>,
    #[serde(default)]
    pub radial_error: f64,
    #[serde(default)]
    pub release_error_n: f64,
}

#[derive(Serialize)]
pub struct Contribution {
    pub id: String,
    pub normal_load_n: f64,
    pub friction: f64,
}

#[derive(Serialize)]
pub struct Estimate {
    pub contributions: Vec<Contribution>,
    pub median_friction: f64,
    pub friction_bounds: [f64; 2],
    pub normal_load_n: f64,
    pub mean_pressure_mpa: Option<f64>,
    pub release_n: f64,
    pub reading_bounds_n: [f64; 2],
    pub reference_range_n: [f64; 2],
    pub warnings: Vec<&'static str>,
}

struct Scale {
    normal: f64,
    pressure: Option<f64>,
    assumption: &'static str,
}

impl Sensor {
    fn scale(&self) -> Result<Scale> {
        let dimension = |v| (0.1..=1e4).contains(&v);
        let (bore, length, pressure, assumption) = match *self {
            Self::NormalN => {
                return Ok(Scale {
                    normal: 1.,
                    pressure: None,
                    assumption: "INTEGRATED_NORMAL_LOAD",
                });
            }
            Self::SplitN => {
                return Ok(Scale {
                    normal: PI,
                    pressure: None,
                    assumption: "UNIFORM_HALF_CYLINDER",
                });
            }
            Self::PressureMpa { bore_mm, length_mm } => {
                (bore_mm, length_mm, 1., "UNIFORM_CONTACT_PRESSURE")
            }
            Self::HoopMicrostrain {
                bore_mm,
                length_mm,
                outer_mm,
                modulus_mpa,
            } => {
                if !dimension(outer_mm)
                    || !dimension(bore_mm)
                    || outer_mm <= bore_mm
                    || !(1.0..=1e6).contains(&modulus_mpa)
                {
                    return Err("use an elastic sleeve with outer diameter larger than bore and valid modulus".into());
                }
                // Lame hoop stress at the free outside surface, sigma_z = 0.
                let p = modulus_mpa * 1e-6 * (outer_mm - bore_mm) * (outer_mm + bore_mm)
                    / (2. * bore_mm * bore_mm);
                (bore_mm, length_mm, p, "OPEN_END_ELASTIC_SLEEVE")
            }
        };
        if !dimension(bore) || !dimension(length) {
            return Err("bore and contact length must be 0.1 to 10000 mm".into());
        }
        Ok(Scale {
            normal: PI * bore * length * pressure,
            pressure: Some(pressure),
            assumption,
        })
    }
}

fn median(mut values: Vec<f64>) -> f64 {
    values.sort_by(f64::total_cmp);
    let n = values.len();
    (values[(n - 1) / 2] + values[n / 2]) * 0.5
}

impl Calibration {
    pub fn predict(&self) -> Result<Estimate> {
        if !(3..=128).contains(&self.references.len())
            || !(0.0..=1e12).contains(&self.radial_error)
            || !(0.0..=1e12).contains(&self.release_error_n)
        {
            return Err(
                "provide 3 to 128 independent pairs and finite nonnegative reading errors".into(),
            );
        }
        let scale = self.sensor.scale()?;
        let mut ids = BTreeSet::new();
        let mut load = |id: &str, r: f64| -> Result<[f64; 3]> {
            if !(1..=64).contains(&id.len())
                || !id
                    .bytes()
                    .all(|x| x.is_ascii_alphanumeric() || b"-_.".contains(&x))
                || !ids.insert(id.to_ascii_lowercase())
            {
                return Err("use distinct target and reference IDs of 1 to 64 letters, digits, dot, underscore or dash".into());
            }
            let high = r + self.radial_error;
            let lo = (r - self.radial_error) * scale.normal;
            let hi = high * scale.normal;
            if !(0.001..=1e12).contains(&lo)
                || !(0.001..=1e12).contains(&hi)
                || scale.pressure.is_some_and(|p| high * p > 1e5)
                || (matches!(self.sensor, Sensor::HoopMicrostrain { .. }) && high > 1e4)
            {
                return Err(
                    "radial reading range must give positive supported loads and strains".into(),
                );
            }
            Ok([lo, r * scale.normal, hi])
        };
        let [min_n, n, max_n] = load(&self.target.id, self.target.radial)?;
        let mut contributions = Vec::new();
        let mut lower = Vec::new();
        let mut upper = Vec::new();
        let mut min_reading = f64::INFINITY;
        let mut max_reading = 0_f64;
        for pair in &self.references {
            let [lo, normal, hi] = load(&pair.id, pair.radial)?;
            let a = pair.release_n - self.release_error_n;
            let b = pair.release_n + self.release_error_n;
            if !(0.001..=1e12).contains(&a) || !(0.001..=1e12).contains(&b) || b > 2. * lo {
                return Err("each reference needs positive release and friction no higher than two over the reading range".into());
            }
            lower.push(a / hi);
            upper.push(b / lo);
            min_reading = min_reading.min(pair.radial);
            max_reading = max_reading.max(pair.radial);
            contributions.push(Contribution {
                id: pair.id.clone(),
                normal_load_n: normal,
                friction: pair.release_n / normal,
            });
        }
        contributions.sort_by(|a, b| {
            a.friction
                .total_cmp(&b.friction)
                .then_with(|| a.id.cmp(&b.id))
        });
        let median_friction = median(contributions.iter().map(|r| r.friction).collect());
        let friction_bounds = [median(lower), median(upper)];
        let mut warnings = vec![
            scale.assumption,
            "CONDITIONAL_ON_RADIAL_READING",
            "READING_ERRORS_ONLY",
        ];
        if !(min_reading..=max_reading).contains(&self.target.radial) {
            warnings.push("OUTSIDE_REFERENCE_LOADS");
        }
        Ok(Estimate {
            median_friction,
            friction_bounds,
            normal_load_n: n,
            mean_pressure_mpa: scale.pressure.map(|p| p * self.target.radial),
            release_n: median_friction * n,
            reading_bounds_n: [min_n * friction_bounds[0], max_n * friction_bounds[1]],
            reference_range_n: [
                n * contributions[0].friction,
                n * contributions[contributions.len() - 1].friction,
            ],
            warnings,
            contributions,
        })
    }
}
