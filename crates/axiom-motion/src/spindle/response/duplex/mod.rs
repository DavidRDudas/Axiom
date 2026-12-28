//! Two disk stations on a shared cubic beam. X follows gravity, Y follows
//! positive rotation. Each station carries X,Y and both transverse slopes.
mod beam;
mod identify;

use super::runup::{Bearing, Harmonic, Order, Phasor, Weight};
use super::{C, PI, Result, Unbalance, valid};
use crate::spindle::Disk;
use beam::{Beam, State};
pub use identify::{Calibration, Influence};
use serde::{Deserialize, Serialize};
use std::array::from_fn;

const TAU: f64 = 2. * PI;
const DISK: [usize; 2] = [4, 8];
const SEAT: [usize; 2] = [0, 12];

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Seat {
    pub radial: Bearing,
    pub transverse_n_mm: f64,
    pub tilt_nm_rad: [f64; 2],
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Observation {
    pub rpm: f64,
    /// Once-per-turn X phasors at the two disks, with no added weights.
    pub probe_x: [Harmonic; 2],
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Sources {
    Known {
        residual: [Unbalance; 2],
        bow: [Harmonic; 2],
        runout: [Harmonic; 2],
    },
    Identify {
        observations: Vec<Observation>,
    },
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Schedule {
    pub start_rpm: f64,
    pub end_rpm: f64,
    pub lead_turns: usize,
    pub ramp_turns: usize,
    pub hold_turns: usize,
    pub steps_per_turn: usize,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Duplex {
    pub span_mm: f64,
    pub diameter_mm: f64,
    pub modulus_mpa: f64,
    pub density_kg_m3: f64,
    pub shaft_loss_s: f64,
    pub gravity_m_s2: f64,
    pub spinning: bool,
    pub disks: [Disk; 2],
    pub bearings: [Seat; 2],
    pub sources: Sources,
    pub weights: [Vec<Weight>; 2],
    #[serde(default)]
    pub second_runout: [Harmonic; 2],
    pub schedule: Schedule,
}

#[derive(Debug, Serialize)]
pub struct Motion {
    pub x_um: Phasor,
    pub y_um: Phasor,
}

#[derive(Debug, Serialize)]
pub struct Turn {
    pub turn: usize,
    pub mean_rpm: f64,
    pub end_s: f64,
    pub disks: [Motion; 2],
    pub bearings: [Motion; 2],
    pub probe_x_um: [Phasor; 2],
    pub probe_2x_um: [Phasor; 2],
    pub engaged_steps: [usize; 2],
}

#[derive(Debug, Serialize)]
pub struct Estimate {
    pub calibration: Option<Calibration>,
    pub loaded_kg: [f64; 2],
    pub imbalance_xy_g_mm: [[f64; 2]; 2],
    pub acceleration_rad_s2: f64,
    pub steps: usize,
    pub max_residual_n: f64,
    pub max_moment_residual_nm: f64,
    pub max_iterations: usize,
    pub max_slope_rad: f64,
    pub max_displacement_um: f64,
    pub peak_probe_turns: [usize; 2],
    pub turns: Vec<Turn>,
}

fn polar(mag: f64, deg: f64) -> C {
    let (s, c) = deg.to_radians().sin_cos();
    C(c * mag, s * mag)
}

fn harmonic(h: Harmonic) -> Result<C> {
    if !valid(h.peak_um, 0., 1e5) || !valid(h.phase_deg, -360., 360.) {
        return Err("invalid amplitude or phase in duplex measurement".into());
    }
    Ok(polar(h.peak_um, h.phase_deg))
}

// Two residuals (g mm), two bow ordinates (um), two probe errors (um).
type Coefficients = [C; 6];

impl Schedule {
    fn check(self) -> Result<usize> {
        if ![self.start_rpm, self.end_rpm]
            .iter()
            .all(|&x| valid(x, 60., 120000.))
            || self.lead_turns > 4096
            || self.ramp_turns > 4096
            || self.hold_turns > 4096
            || !(32..=2048).contains(&self.steps_per_turn)
            || (self.start_rpm != self.end_rpm && self.ramp_turns == 0)
        {
            return Err(
                "require 60..120000 rpm, a ramp for changes and 32..2048 steps per turn".into(),
            );
        }
        let turns = self.lead_turns + self.ramp_turns + self.hold_turns;
        if !(1..=4096).contains(&turns) || turns * self.steps_per_turn > 2097152 {
            return Err("duplex budget is 1..4096 turns and 2097152 steps".into());
        }
        Ok(turns)
    }
}

impl Duplex {
    pub fn analyze(&self) -> Result<Estimate> {
        let s = self.schedule;
        let total = s.check()?;
        let n = s.steps_per_turn;
        let (mut coefs, calibration) = self.identify()?;
        let second = [
            harmonic(self.second_runout[0])?,
            harmonic(self.second_runout[1])?,
        ];
        let beam = Beam::new(self, true)?;
        for (i, weights) in self.weights.iter().enumerate() {
            for w in weights {
                coefs[i] += polar(w.mass_g * w.radius_mm, w.angle_deg);
            }
        }
        let w0 = s.start_rpm * PI / 30.;
        let w1 = s.end_rpm * PI / 30.;
        let alpha = if s.ramp_turns == 0 {
            0.
        } else {
            (w1 * w1 - w0 * w0) / (2. * TAU * s.ramp_turns as f64)
        };
        let mut out = Estimate {
            calibration,
            loaded_kg: beam.loaded_kg,
            imbalance_xy_g_mm: from_fn(|i| [coefs[i].0, coefs[i].1]),
            acceleration_rad_s2: alpha,
            steps: n * total,
            max_residual_n: 0.,
            max_moment_residual_nm: 0.,
            max_iterations: 0,
            max_displacement_um: 0.,
            max_slope_rad: 0.,
            peak_probe_turns: [1, 1],
            turns: Vec::with_capacity(total),
        };
        let mut z = State::default();
        let bow = beam.bow_load(&coefs);
        let mut w = w0;
        let mut time = 0.;
        // Static start includes gravity, radial loads and bow. Excitation
        // switches on with finite speed, so lead turns matter.
        beam.equilibrate(&mut z, &bow, &mut out)?;
        for turn in 0..total {
            let begin = time;
            let ramp = (s.lead_turns..s.lead_turns + s.ramp_turns).contains(&turn);
            let acc = if ramp { alpha } else { 0. };
            if turn == 0 || turn == s.lead_turns || turn == s.lead_turns + s.ramp_turns {
                beam.restart(&mut z, beam.force(&coefs, &bow, C(1., 0.), w, acc), w)?;
            }
            let mut order = [Order::default(); 12];
            let mut engaged_steps = [0; 2];
            for j in 1..=n {
                let next = if ramp {
                    let u =
                        ((turn - s.lead_turns) as f64 + j as f64 / n as f64) / s.ramp_turns as f64;
                    ((1. - u) * w0 * w0 + u * w1 * w1).sqrt()
                } else {
                    w
                };
                let dt = 2. * TAU / (n as f64 * (w + next));
                let (sin, cos) = (TAU * j as f64 / n as f64).sin_cos();
                let ph = C(cos, sin);
                let f = beam.force(&coefs, &bow, ph, next, acc);
                beam.step(&mut z, f, next, dt, &mut out)
                    .map_err(|e| format!("duplex turn {} step {j}: {e}", turn + 1))?;
                time += dt;
                w = next;
                for i in 0..2 {
                    let p = DISK[i];
                    let seat = SEAT[i];
                    let sc = (sin, cos);
                    order[6 * i].add(z.x[p] * 1e6, sc);
                    order[6 * i + 1].add(z.x[p + 1] * 1e6, sc);
                    order[6 * i + 2].add(z.x[seat] * 1e6, sc);
                    order[6 * i + 3].add(z.x[seat + 1] * 1e6, sc);
                    let twice = ph * ph;
                    let reading = z.x[p] * 1e6 + (coefs[4 + i] * ph).0 + (second[i] * twice).0;
                    order[6 * i + 4].add(reading, sc);
                    order[6 * i + 5].add(reading, (twice.1, twice.0));
                    let r = z.x[seat].hypot(z.x[seat + 1]);
                    engaged_steps[i] += usize::from(self.bearings[i].radial.contact(r).0 > 0.);
                }
            }
            let motion = |p: usize| Motion {
                x_um: order[p].finish(n),
                y_um: order[p + 1].finish(n),
            };
            let row = Turn {
                turn: turn + 1,
                mean_rpm: 60. / (time - begin),
                end_s: time,
                disks: from_fn(|i| motion(i * 6)),
                bearings: from_fn(|i| motion(i * 6 + 2)),
                probe_x_um: from_fn(|i| order[i * 6 + 4].finish(n)),
                probe_2x_um: from_fn(|i| order[i * 6 + 5].finish(n)),
                engaged_steps,
            };
            for (i, peak) in out.peak_probe_turns.iter_mut().enumerate() {
                if turn == 0 || row.probe_x_um[i].peak > out.turns[*peak - 1].probe_x_um[i].peak {
                    *peak = turn + 1;
                }
            }
            out.turns.push(row);
        }
        Ok(out)
    }
}
