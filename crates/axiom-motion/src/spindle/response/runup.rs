//! Disk bending relative to two moving journals. All integration is in SI.
//! Positive rotor angle goes from the load axis X towards Y.
use super::{PI, Result, Unbalance, valid};
use serde::{Deserialize, Serialize};
use std::array::from_fn;

type Vector = [f64; 6]; // disk X,Y then left and right bearing X,Y
type Matrix = [Vector; 6];
const TAU: f64 = 2. * PI;

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Weight {
    pub mass_g: f64,
    pub radius_mm: f64,
    pub angle_deg: f64,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Bearing {
    pub mass_kg: f64,
    pub mount_n_mm: f64,
    pub damping_ns_m: f64,
    pub gap_um: f64,
    /// Additional radial reaction in N at 1 mm of compression.
    pub hertz_n_mm15: f64,
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Harmonic {
    pub peak_um: f64,
    pub phase_deg: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Runup {
    /// Effective mass without the added weights.
    pub disk_kg: f64,
    pub span_fraction: f64,
    pub bending_n_mm: f64,
    pub damping_ns_m: f64,
    pub gravity_m_s2: f64,
    pub bearings: [Bearing; 2],
    pub residual: Unbalance,
    pub weights: Vec<Weight>,
    pub bow: Harmonic,
    /// Geometric/electrical error of the X probe, once and twice per turn.
    pub runout: [Harmonic; 2],
    pub start_rpm: f64,
    pub end_rpm: f64,
    pub lead_turns: usize,
    pub ramp_turns: usize,
    pub hold_turns: usize,
    pub steps_per_turn: usize,
}

#[derive(Debug, Serialize)]
pub struct Phasor {
    pub peak: f64,
    pub phase_deg: Option<f64>,
}

#[derive(Debug, Serialize)]
pub struct Turn {
    pub turn: usize,
    pub end_s: f64,
    pub mean_rpm: f64,
    pub end_rpm: f64,
    pub disk_x_um: Phasor,
    pub probe_x_um: Phasor,
    pub probe_2x_um: Phasor,
    pub bearing_x_m_s2: [Phasor; 2],
    pub peak_bearing_radius_um: [f64; 2],
    pub engaged_steps: [usize; 2],
}

#[derive(Clone, Debug, Serialize)]
pub struct Sample {
    pub time_s: f64,
    pub angle_deg: f64,
    pub disk_um: [f64; 2],
    pub probe_x_um: f64,
    pub bearing_um: [[f64; 2]; 2],
}

#[derive(Debug, Serialize)]
pub struct Estimate {
    pub loaded_disk_kg: f64,
    pub imbalance_xy_g_mm: [f64; 2],
    pub acceleration_rad_s2: f64,
    pub steps: usize,
    pub max_residual_n: f64,
    pub max_iterations: usize,
    pub peak_disk_turn: usize,
    pub peak_probe_turn: usize,
    pub contact_changes: [usize; 2],
    pub turns: Vec<Turn>,
    pub peak_disk_orbit: Vec<Sample>,
}

fn polar(r: f64, phase: f64) -> [f64; 2] {
    let (s, c) = phase.to_radians().sin_cos();
    [r * c, r * s]
}

#[derive(Default, Clone, Copy)]
pub(super) struct Order([f64; 2]);

impl Order {
    pub(super) fn add(&mut self, x: f64, (s, c): (f64, f64)) {
        self.0[0] += x * c;
        self.0[1] -= x * s;
    }
    pub(super) fn finish(self, n: usize) -> Phasor {
        let [a, b] = self.0;
        let peak = 2. * a.hypot(b) / n as f64;
        Phasor {
            peak,
            phase_deg: (peak > 1e-10).then(|| b.atan2(a).to_degrees()),
        }
    }
}

impl Bearing {
    pub(super) fn check(self) -> bool {
        valid(self.mass_kg, 0.001, 1e4)
            && valid(self.mount_n_mm, 0., 1e8)
            && valid(self.damping_ns_m, 0., 1e6)
            && valid(self.hertz_n_mm15, 0., 1e9)
            && valid(self.gap_um, 0., 1e4)
            && self.mount_n_mm + self.hertz_n_mm15 > 0.
    }
    // Secant and excess radial tangent of the additional contact, N/m.
    pub(super) fn contact(self, r: f64) -> (f64, f64) {
        let overlap = r * 1e3 - self.gap_um * 1e-3;
        if overlap <= 0. || self.hertz_n_mm15 == 0. {
            return (0., 0.);
        }
        let h = self.hertz_n_mm15 * overlap.sqrt();
        let k = h * overlap / r;
        (k, 1500. * h - k)
    }
    fn static_offset(self, load: f64) -> Result<f64> {
        if load == 0. {
            return Ok(0.);
        }
        let (mut lo, mut hi) = (0., 0.05);
        let force = |r| r * (self.mount_n_mm * 1e3 + self.contact(r).0);
        if force(hi) < load {
            return Err("static bearing travel exceeds 50 mm".into());
        }
        for _ in 0..70 {
            let r = (lo + hi) * 0.5;
            if force(r) < load { lo = r } else { hi = r }
        }
        Ok(hi)
    }
}

struct Model<'a> {
    q: &'a Runup,
    mass: Vector,
    shape: [f64; 3],
    imbalance: [f64; 2],
    bow: [f64; 2],
}

#[derive(Clone, Copy, Default)]
struct State {
    x: Vector,
    v: Vector,
    a: Vector,
}

// Positive definite effective tangent. Eliminate without forming an inverse.
fn solve(mut a: Matrix, mut b: Vector) -> Result<Vector> {
    for i in 0..6 {
        if !a[i][i].is_finite() || a[i][i] <= 0. {
            return Err("singular transient tangent".into());
        }
        for j in i + 1..6 {
            let f = a[j][i] / a[i][i];
            for k in i + 1..6 {
                a[j][k] -= f * a[i][k];
            }
            b[j] -= f * b[i];
        }
    }
    for i in (0..6).rev() {
        for j in i + 1..6 {
            b[i] -= a[i][j] * b[j];
        }
        b[i] /= a[i][i];
    }
    Ok(b)
}

impl Model<'_> {
    fn initial(&self) -> Result<State> {
        let mut state = State::default();
        let g = self.q.gravity_m_s2;
        state.x[0] = self.mass[0] * g / (1e3 * self.q.bending_n_mm) + self.bow[0] * 1e-6;
        state.x[1] = self.bow[1] * 1e-6;
        for (i, b) in self.q.bearings.iter().enumerate() {
            let share = -self.shape[i + 1];
            let x = b.static_offset(g * (b.mass_kg + share * self.mass[0]))?;
            state.x[2 * i + 2] = x;
            state.x[0] += share * x;
        }
        Ok(state)
    }

    // Residual M a + internal - external, and its derivative with respect
    // to endpoint acceleration with dx/da = beta and dv/da = gamma.
    fn system(&self, z: &State, spin: (f64, f64, f64), beta: f64, gamma: f64) -> (Vector, Matrix) {
        let (theta, w, alpha) = spin;
        let (s, c) = theta.sin_cos();
        let rotate = |[x, y]: [f64; 2]| [x * c - y * s, x * s + y * c];
        let u = rotate(self.imbalance);
        let bow = rotate(self.bow);
        let mut r = from_fn(|i| {
            self.mass[i] * (z.a[i] - if i % 2 == 0 { self.q.gravity_m_s2 } else { 0. })
        });
        let mut d = [[0.; 6]; 6];
        for (i, row) in d.iter_mut().enumerate() {
            row[i] = self.mass[i];
        }
        r[0] -= 1e-6 * (w * w * u[0] + alpha * u[1]);
        r[1] -= 1e-6 * (w * w * u[1] - alpha * u[0]);
        let k = self.q.bending_n_mm * 1e3;
        let loss = self.q.damping_ns_m;
        for (axis, offset) in bow.iter().enumerate() {
            let mut force = -k * offset * 1e-6;
            for (i, a) in self.shape.iter().enumerate() {
                let p = 2 * i + axis;
                force += a * (k * z.x[p] + loss * z.v[p]);
            }
            for (i, a) in self.shape.iter().enumerate() {
                let p = 2 * i + axis;
                r[p] += a * force;
                for (j, b) in self.shape.iter().enumerate() {
                    d[p][2 * j + axis] += a * b * (beta * k + gamma * loss);
                }
            }
        }
        for (i, b) in self.q.bearings.iter().enumerate() {
            let p = 2 * i + 2;
            let radius = z.x[p].hypot(z.x[p + 1]);
            let (kc, extra) = b.contact(radius);
            let rate = b.mount_n_mm * 1e3 + kc;
            for j in p..p + 2 {
                r[j] += rate * z.x[j] + b.damping_ns_m * z.v[j];
                d[j][j] += beta * rate + gamma * b.damping_ns_m;
                if extra > 0. {
                    for h in p..p + 2 {
                        d[j][h] += beta * extra * (z.x[j] / radius) * (z.x[h] / radius);
                    }
                }
            }
        }
        (r, d)
    }

    fn advance(
        &self,
        z: &mut State,
        spin: (f64, f64, f64),
        dt: f64,
        out: &mut Estimate,
    ) -> Result<()> {
        let gamma = dt * 0.5;
        let beta = gamma * gamma;
        let old = *z;
        for it in 1..=18 {
            for j in 0..6 {
                let sum = old.a[j] + z.a[j];
                z.x[j] = old.x[j] + dt * old.v[j] + beta * sum;
                z.v[j] = old.v[j] + gamma * sum;
                if !valid(z.x[j], -0.05, 0.05) {
                    return Err("transient travel exceeded 50 mm or became nonfinite".into());
                }
            }
            let (r, d) = self.system(z, spin, beta, gamma);
            let norm = r.iter().map(|x| x.abs()).fold(0., f64::max);
            // Always correct the predictor. Reusing a tiny acceleration below
            // the stopping tolerance can drift away from static equilibrium.
            if it > 1 && norm <= 1e-7 && r.iter().all(|x| x.is_finite()) {
                out.max_residual_n = out.max_residual_n.max(norm);
                out.max_iterations = out.max_iterations.max(it);
                return Ok(());
            }
            let delta = solve(d, r)?;
            for (a, b) in z.a.iter_mut().zip(delta) {
                *a -= b;
            }
        }
        Err("transient equilibrium failed after 18 iterations, increase steps_per_turn".into())
    }
}

impl Runup {
    fn validate(&self) -> Result<usize> {
        if self.lead_turns > 1000
            || self.ramp_turns > 1000
            || self.hold_turns > 1000
            || !(32..=2048).contains(&self.steps_per_turn)
        {
            return Err("require up to 1000 turns and 32..2048 steps per turn".into());
        }
        let turns = self.lead_turns + self.ramp_turns + self.hold_turns;
        if !(1..=1000).contains(&turns)
            || turns * self.steps_per_turn > 512000
            || (self.ramp_turns == 0 && self.start_rpm != self.end_rpm)
            || ![self.start_rpm, self.end_rpm]
                .iter()
                .all(|&w| valid(w, 60., 120000.))
        {
            return Err("require 60..120000 rpm, a ramp for speed changes, 1..1000 turns and at most 512000 steps".into());
        }
        if !valid(self.disk_kg, 0.001, 1e4)
            || !valid(self.span_fraction, 0.001, 0.999)
            || !valid(self.bending_n_mm, 0.001, 1e8)
            || !valid(self.damping_ns_m, 0., 1e6)
            || !valid(self.gravity_m_s2, 0., 100.)
            || !self.bearings.iter().all(|b| b.check())
        {
            return Err("invalid disk, span, bending, load or bearing data".into());
        }
        let angle = |v| valid(v, -360., 360.);
        if !valid(self.residual.g_mm, 0., 1e7)
            || !angle(self.residual.phase_deg)
            || self.weights.len() > 32
            || !self.weights.iter().all(|w| {
                valid(w.mass_g, 0., 1e5) && valid(w.radius_mm, 0., 1e4) && angle(w.angle_deg)
            })
            || ![self.bow, self.runout[0], self.runout[1]]
                .iter()
                .all(|h| valid(h.peak_um, 0., 1e4) && angle(h.phase_deg))
        {
            return Err(
                "invalid unbalance, weight, bow or runout. Limit 32 weights and +/-360 degrees"
                    .into(),
            );
        }
        Ok(turns)
    }

    pub fn analyze(&self) -> Result<Estimate> {
        let turns = self.validate()?;
        let n = self.steps_per_turn;
        let mut mass = self.disk_kg;
        let mut u = polar(self.residual.g_mm, self.residual.phase_deg);
        for a in &self.weights {
            mass += a.mass_g * 1e-3;
            let p = polar(a.mass_g * a.radius_mm, a.angle_deg);
            u[0] += p[0];
            u[1] += p[1];
        }
        let model = Model {
            q: self,
            mass: from_fn(|j| {
                if j < 2 {
                    mass
                } else {
                    self.bearings[j / 2 - 1].mass_kg
                }
            }),
            shape: [1., self.span_fraction - 1., -self.span_fraction],
            imbalance: u,
            bow: polar(self.bow.peak_um, self.bow.phase_deg),
        };
        let mut z = model.initial()?;
        let w0 = self.start_rpm * PI / 30.;
        let w1 = self.end_rpm * PI / 30.;
        let alpha = if self.ramp_turns > 0 {
            (w1 * w1 - w0 * w0) / (2. * TAU * self.ramp_turns as f64)
        } else {
            0.
        };
        let mut out = Estimate {
            loaded_disk_kg: mass,
            imbalance_xy_g_mm: u,
            acceleration_rad_s2: alpha,
            steps: turns * n,
            max_residual_n: 0.,
            max_iterations: 0,
            peak_disk_turn: 1,
            peak_probe_turn: 1,
            contact_changes: [0; 2],
            turns: Vec::with_capacity(turns),
            peak_disk_orbit: vec![],
        };
        let mut now = 0.;
        let mut w = w0;
        let mut engaged: [bool; 2] = from_fn(|i| self.bearings[i].contact(z.x[2 * i + 2]).0 > 0.);
        let stride = n.div_ceil(128);
        let mut orbit = Vec::new();
        for turn in 0..turns {
            let start = now;
            let mut order = [Order::default(); 5];
            let mut peak = [0_f64; 2];
            let mut count = [0; 2];
            let ramp = (self.lead_turns..self.lead_turns + self.ramp_turns).contains(&turn);
            let accel = if ramp { alpha } else { 0. };
            // Restart acceleration on the correct side of a discontinuity
            // in tangential forcing. Position and velocity are continuous.
            if turn == 0 || turn == self.lead_turns || turn == self.lead_turns + self.ramp_turns {
                z.a = [0.; 6];
                let (r, _) = model.system(&z, (0., w, accel), 0., 0.);
                z.a = from_fn(|i| -r[i] / model.mass[i]);
            }
            orbit.clear();
            for step in 1..=n {
                let phase = TAU * step as f64 / n as f64;
                let next = if ramp {
                    let t = ((turn - self.lead_turns) as f64 + step as f64 / n as f64)
                        / self.ramp_turns as f64;
                    ((1. - t) * w0 * w0 + t * w1 * w1).sqrt()
                } else {
                    w
                };
                let dt = 2. * TAU / (n as f64 * (w + next));
                model
                    .advance(&mut z, (phase, next, accel), dt, &mut out)
                    .map_err(|e| format!("turn {} step {step}: {e}", turn + 1))?;
                w = next;
                now += dt;
                let disk = [1e6 * z.x[0], 1e6 * z.x[1]];
                let mut probe = disk[0];
                for (j, h) in self.runout.iter().enumerate() {
                    probe += h.peak_um * ((j + 1) as f64 * phase + h.phase_deg.to_radians()).cos();
                }
                let sc = phase.sin_cos();
                order[0].add(disk[0], sc);
                order[1].add(probe, sc);
                order[2].add(probe, (2. * phase).sin_cos());
                let mut xy = [[0.; 2]; 2];
                for i in 0..2 {
                    let p = 2 * i + 2;
                    order[3 + i].add(z.a[p], sc);
                    xy[i] = [1e6 * z.x[p], 1e6 * z.x[p + 1]];
                    let radius = z.x[p].hypot(z.x[p + 1]);
                    peak[i] = peak[i].max(1e6 * radius);
                    let on = self.bearings[i].contact(radius).0 > 0.;
                    if on != engaged[i] {
                        out.contact_changes[i] += 1;
                        engaged[i] = on;
                    }
                    count[i] += usize::from(on);
                }
                if step % stride == 0 || step == n {
                    orbit.push(Sample {
                        time_s: now,
                        angle_deg: phase.to_degrees(),
                        disk_um: disk,
                        probe_x_um: probe,
                        bearing_um: xy,
                    });
                }
            }
            let row = Turn {
                turn: turn + 1,
                end_s: now,
                mean_rpm: 60. / (now - start),
                end_rpm: w * 30. / PI,
                disk_x_um: order[0].finish(n),
                probe_x_um: order[1].finish(n),
                probe_2x_um: order[2].finish(n),
                bearing_x_m_s2: [order[3].finish(n), order[4].finish(n)],
                peak_bearing_radius_um: peak,
                engaged_steps: count,
            };
            if turn == 0 || row.disk_x_um.peak > out.turns[out.peak_disk_turn - 1].disk_x_um.peak {
                out.peak_disk_turn = turn + 1;
                out.peak_disk_orbit.clone_from(&orbit);
            }
            if turn == 0 || row.probe_x_um.peak > out.turns[out.peak_probe_turn - 1].probe_x_um.peak
            {
                out.peak_probe_turn = turn + 1;
            }
            out.turns.push(row);
        }
        Ok(out)
    }
}
