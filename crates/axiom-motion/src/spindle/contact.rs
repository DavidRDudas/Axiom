//! Load-dependent bearing contact about a fixed radial load direction.
use super::{PI, Result, valid};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Contact {
    Installed(super::Installed),
    Sleeve {
        gap_mm: f64,
        width_mm: f64,
        foundation_n_mm3: f64,
    },
    Balls {
        gap_mm: f64,
        count: u32,
        half_pitch: bool,
        coefficient: f64,
    },
}

#[derive(Clone, Copy, Debug, Serialize)]
pub struct Patch {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub installed: Option<super::State>,
    pub offset_mm: f64,
    pub resolved_n: f64,
    pub radial_n_mm: f64,
    pub transverse_n_mm: f64,
    pub peak_mpa: Option<f64>,
    pub arc_deg: Option<f64>,
    pub loaded_balls: Option<u32>,
    pub peak_ball_n: Option<f64>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BearingTest {
    pub diameter_mm: f64,
    pub contact: Contact,
    pub loads_n: Vec<f64>,
}
impl BearingTest {
    pub fn curve(&self) -> Result<Vec<Patch>> {
        if self.loads_n.is_empty()
            || self.loads_n.len() > 128
            || self.loads_n.windows(2).any(|w| w[1] <= w[0])
        {
            return Err("expected 1..128 strictly increasing bearing loads".into());
        }
        self.loads_n
            .iter()
            .map(|&f| self.contact.resolve(self.diameter_mm, f))
            .collect()
    }
}

impl Contact {
    fn at(self, d: f64, x: f64) -> Patch {
        match self {
            Self::Installed(_) => unreachable!("installed bearing has its own force solve"),
            Self::Sleeve {
                gap_mm: g,
                width_mm: w,
                foundation_n_mm3: k,
            } => {
                let a = (g / x).min(1.).acos();
                let sc = a.sin() * a.cos();
                // Closed-form integral of projected unilateral foundation pressure.
                let z = k * w * d * 0.5;
                let force = z * x * (a - sc);
                Patch {
                    offset_mm: x,
                    resolved_n: force,
                    radial_n_mm: z * (a + sc),
                    transverse_n_mm: force / x,
                    installed: None,
                    peak_mpa: Some(k * (x - g).max(0.)),
                    arc_deg: Some(2. * a.to_degrees()),
                    loaded_balls: None,
                    peak_ball_n: None,
                }
            }
            Self::Balls {
                gap_mm: g,
                count,
                half_pitch,
                coefficient: k,
            } => {
                let mut loaded = 0;
                let (mut f, mut radial, mut transverse, mut peak) = (0., 0., 0., 0_f64);
                // The two cage orientations are mirror symmetric around the load.
                for j in 0..count {
                    let angle =
                        2. * PI * (j as f64 + if half_pitch { 0.5 } else { 0. }) / (count as f64);
                    let (s, c) = angle.sin_cos();
                    let delta = x * c - g;
                    if delta <= 0. || c <= 1e-14 {
                        continue;
                    }
                    let tangent = k * delta.sqrt();
                    let q = tangent * delta;
                    peak = peak.max(q);
                    f += q * c;
                    radial += 1.5 * tangent * c * c;
                    transverse += 1.5 * tangent * s * s;
                    loaded += 1;
                }
                Patch {
                    offset_mm: x,
                    resolved_n: f,
                    radial_n_mm: radial,
                    transverse_n_mm: transverse,
                    installed: None,
                    peak_mpa: None,
                    arc_deg: None,
                    loaded_balls: Some(loaded),
                    peak_ball_n: Some(peak),
                }
            }
        }
    }
    pub fn resolve(self, diameter_mm: f64, load_n: f64) -> Result<Patch> {
        let ok = match self {
            Self::Installed(q) => return q.resolve(diameter_mm, load_n),
            Self::Sleeve {
                gap_mm,
                width_mm,
                foundation_n_mm3,
            } => {
                valid(gap_mm, 0., 2.)
                    && valid(width_mm, 0.1, 1000.)
                    && valid(foundation_n_mm3, 1., 1e9)
            }
            Self::Balls {
                gap_mm,
                count,
                coefficient,
                ..
            } => {
                valid(gap_mm, 0., 2.) && (3..=128).contains(&count) && valid(coefficient, 1., 1e12)
            }
        };
        if !ok || !valid(diameter_mm, 1., 1000.) || !valid(load_n, 1e-6, 1e8) {
            return Err("invalid or unloaded bearing contact".into());
        }
        let mut lo = 0.;
        let mut hi = diameter_mm * 0.1;
        for _ in 0..72 {
            let mid = (lo + hi) * 0.5;
            if self.at(diameter_mm, mid).resolved_n >= load_n {
                hi = mid
            } else {
                lo = mid
            }
        }
        let p = self.at(diameter_mm, hi);
        if (p.resolved_n - load_n).abs() > 1e-7 * load_n.max(1.) {
            return Err("bearing load outside small displacement range".into());
        }
        Ok(p)
    }
}
