//! Short, flooded plain journals. Equilibrium and linearized oil-film
//! impedance are recomputed at each supplied operating point.
use super::{C, Frame, Matrix, PI, Response, Result, valid};
use serde::{Deserialize, Serialize};

type Pair = [[f64; 2]; 2];

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Journal {
    pub length_mm: f64,
    pub radial_clearance_um: f64,
    pub viscosity_mpa_s: f64,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Point {
    pub rpm: f64,
    pub load_n: f64,
    pub journal: Journal,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Case {
    /// Scale the applied radial disk loads only. Gravity is unchanged.
    pub load_factor: f64,
    pub journals: [Journal; 2],
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Operating {
    Journal {
        diameter_mm: f64,
        points: Vec<Point>,
    },
    Rotor {
        response: Box<Response>,
        cases: Vec<Case>,
    },
}

#[derive(Debug, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Estimate {
    Journal {
        points: Vec<Equilibrium>,
    },
    Rotor {
        cases: Vec<Vec<Sample>>,
        outside_linear_range: bool,
    },
}

#[derive(Debug, Serialize)]
pub struct Sample {
    pub bearings: [Equilibrium; 2],
    pub frame: Frame,
}

#[derive(Clone, Copy, Debug, Serialize)]
pub struct Equilibrium {
    pub rpm: f64,
    pub load_n: f64,
    pub capacity_number: f64,
    pub eccentricity_ratio: f64,
    pub attitude_deg: f64,
    /// +x along the applied load, +y in the direction of positive rotation.
    pub offset_um: [f64; 2],
    pub min_film_um: f64,
    pub stiffness_n_m: Pair,
    pub damping_ns_m: Pair,
    pub load_residual_n: f64,
}

fn rotate(b: Pair, cos: f64, sin: f64) -> Pair {
    let q = [[cos, -sin], [sin, cos]];
    std::array::from_fn(|i| {
        std::array::from_fn(|j| {
            q[i][0] * (b[0][0] * q[j][0] + b[0][1] * q[j][1])
                + q[i][1] * (b[1][0] * q[j][0] + b[1][1] * q[j][1])
        })
    })
}

impl Journal {
    pub fn resolve(self, diameter_mm: f64, rpm: f64, load_n: f64) -> Result<Equilibrium> {
        let c = self.radial_clearance_um * 1e-6;
        let d = diameter_mm * 1e-3;
        let l = self.length_mm * 1e-3;
        let mu = self.viscosity_mpa_s * 1e-3;
        let omega = rpm * PI / 30.;
        if !valid(diameter_mm, 1., 1000.)
            || !valid(self.length_mm, 0.05 * diameter_mm, 0.5 * diameter_mm)
            || !valid(
                self.radial_clearance_um,
                0.05 * diameter_mm,
                5. * diameter_mm,
            )
            || !valid(self.viscosity_mpa_s, 0.1, 2000.)
            || !valid(rpm, 1., 1e6)
            || !valid(load_n, 0.001, 1e8)
        {
            return Err("invalid journal. Require L/D 0.05..0.5, radial clearance 0.05..5 um per mm diameter, positive viscosity, rpm and load".into());
        }
        let a = mu * omega * d * l.powi(3) / (8. * c * c);
        let support = |e: f64| {
            let g = 1. - e * e;
            let r = 4. * a * e * e / (g * g);
            let t = PI * a * e / (g * g.sqrt());
            (r, t, r.hypot(t))
        };
        let (mut lo, mut hi) = (1e-6, 0.995);
        if !valid(load_n, support(lo).2, support(hi).2) {
            return Err("journal equilibrium outside eccentricity ratio 0.000001..0.995".into());
        }
        for _ in 0..60 {
            let e = 0.5 * (lo + hi);
            if support(e).2 < load_n {
                lo = e
            } else {
                hi = e
            }
        }
        let e = 0.5 * (lo + hi);
        let (r, t, w) = support(e);
        let g = 1. - e * e;
        // In the rotating eccentricity basis the balancing load is (r,-t).
        // The second column differentiates the basis with respect to angle.
        let f = 1. / (c * e);
        let k = [
            [2. * r * f * (1. + e * e) / g, t * f],
            [-t * f * (1. + 2. * e * e) / g, r * f],
        ];
        let b = 2. * f / omega;
        let damping = [[t * b * (1. + 2. * e * e) / g, -r * b], [-r * b, t * b]];
        let (cos, sin) = (r / w, t / w);
        if (w - load_n).abs() > 1e-10 * load_n {
            return Err("journal force balance did not converge".into());
        }
        Ok(Equilibrium {
            rpm,
            load_n,
            capacity_number: a / (PI * load_n),
            eccentricity_ratio: e,
            attitude_deg: t.atan2(r).to_degrees(),
            offset_um: [
                e * self.radial_clearance_um * cos,
                e * self.radial_clearance_um * sin,
            ],
            min_film_um: self.radial_clearance_um * (1. - e),
            stiffness_n_m: rotate(k, cos, sin),
            damping_ns_m: rotate(damping, cos, sin),
            load_residual_n: w - load_n,
        })
    }
}

impl Equilibrium {
    pub(super) fn couple(&self, d: &mut Matrix, seat: usize, housing: usize, omega: f64) {
        for i in 0..2 {
            for j in 0..2 {
                let z = C(self.stiffness_n_m[i][j], omega * self.damping_ns_m[i][j]);
                // The beam stores the transverse phasor multiplied by i.
                // Transform both the displacement and the equation, preserving
                // the two different cross terms in this nonsymmetric block.
                let v = match (i, j) {
                    (0, 1) => C(z.1, -z.0),
                    (1, 0) => C(-z.1, z.0),
                    _ => z,
                };
                d.directed(seat + i, seat + j, v);
                d.directed(housing + i, housing + j, v);
                d.directed(seat + i, housing + j, -v);
                d.directed(housing + i, seat + j, -v);
            }
        }
    }
}

impl Operating {
    pub fn analyze(&self) -> Result<Estimate> {
        match self {
            Self::Journal {
                diameter_mm,
                points,
            } => {
                if !(1..=128).contains(&points.len()) {
                    return Err("expected 1..128 journal points".into());
                }
                let points = points
                    .iter()
                    .enumerate()
                    .map(|(i, p)| {
                        p.journal
                            .resolve(*diameter_mm, p.rpm, p.load_n)
                            .map_err(|e| format!("point {}: {e}", i + 1))
                    })
                    .collect::<Result<_>>()?;
                Ok(Estimate::Journal { points })
            }
            Self::Rotor { response: q, cases } => {
                q.validate()?;
                let m = &q.machine;
                let s = q.sweep;
                if m.drive_n_mm.unwrap_or_default() > 0.
                    || m.bearings
                        .iter()
                        .any(|b| b.contact.is_some() || b.tilt_nm_rad != 0.)
                {
                    return Err("oil-film rotor requires two freely tilting mounts without parallel contact or drive restraint".into());
                }
                if s.from_rpm < 1.
                    || !(1..=16).contains(&cases.len())
                    || s.samples * cases.len() > 1024
                {
                    return Err(
                        "require at least 1 rpm, 1..16 rotor cases and at most 1024 total samples"
                            .into(),
                    );
                }
                // Gravity reactions are statically determinate. Changing the
                // applied load leaves the mass, beam and gyroscopic terms intact.
                let model = q.assemble_model(m, [None; 2], true)?;
                let mut outside = false;
                let mut results = Vec::with_capacity(cases.len());
                for (i, case) in cases.iter().enumerate() {
                    if !valid(case.load_factor, 0., 1e4) {
                        return Err(format!("case {}: invalid load factor", i + 1));
                    }
                    let mut loaded = m.clone();
                    for disk in &mut loaded.disks {
                        disk.radial_n *= case.load_factor;
                        if disk.radial_n > 1e7 {
                            return Err(format!("case {}: excessive applied disk load", i + 1));
                        }
                    }
                    let (force, _, right) = loaded.support_loads(model.shaft_kg);
                    let loads = [force - right, right];
                    let mut samples = Vec::with_capacity(s.samples);
                    for h in 0..s.samples {
                        let rpm = s.from_rpm
                            + (s.to_rpm - s.from_rpm) * (h as f64 / (s.samples - 1) as f64);
                        let context = |e: String| format!("case {}, sample {}: {e}", i + 1, h + 1);
                        let at = |j: usize| {
                            case.journals[j]
                                .resolve(m.diameter_mm, rpm, loads[j])
                                .map_err(|e| context(format!("bearing {}: {e}", j + 1)))
                        };
                        let bearings = [at(0)?, at(1)?];
                        let frame = model.harmonic(q, rpm, Some(&bearings)).map_err(context)?;
                        outside |= frame.outside_linear_range;
                        samples.push(Sample { bearings, frame });
                    }
                    results.push(samples);
                }
                Ok(Estimate::Rotor {
                    cases: results,
                    outside_linear_range: outside,
                })
            }
        }
    }
}
