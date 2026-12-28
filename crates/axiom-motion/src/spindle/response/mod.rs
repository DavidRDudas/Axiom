//! Synchronous response, trial calibration and transient run-up.
pub mod balance;
mod complex;
pub mod duplex;
pub mod film;
mod identify;
pub mod operating;
pub mod runup;
use super::{Machine, PI, Patch, Pencil, Result, dof, valid};
use complex::{C, Matrix};
pub use identify::{Fit, Identification, Observation, Parameter, Variable};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Unbalance {
    pub g_mm: f64,
    pub phase_deg: f64,
}
#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Relaxation {
    pub rate_n_mm: f64,
    pub time_s: f64,
}
#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Mount {
    pub viscous_ns_m: f64,
    pub branch: Option<Relaxation>,
    /// Optional transverse spring for non-circular supports.
    pub transverse_n_mm: Option<f64>,
}
impl Mount {
    fn valid(self) -> bool {
        valid(self.viscous_ns_m, 0., 1e8)
            && self
                .branch
                .is_none_or(|b| valid(b.rate_n_mm, 0.001, 1e10) && valid(b.time_s, 1e-7, 1e4))
            && self.transverse_n_mm.is_none_or(|k| valid(k, 0.01, 1e10))
    }
    fn dynamic(self, omega: f64) -> C {
        let mut z = C(0., omega * self.viscous_ns_m);
        if let Some(b) = self.branch {
            let x = omega * b.time_s;
            z += C(x * x, x) * (1000. * b.rate_n_mm / (1. + x * x));
        }
        z
    }
}
#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Motor {
    pub mass_kg: f64,
    pub mount_n_mm: f64,
    pub mount_ns_m: f64,
    pub link_ns_m: f64,
}
#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Axis {
    Radial,
    Transverse,
}
#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Location {
    Shaft { at_mm: f64 },
    Housing { index: usize },
    Motor,
}
#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Probe {
    pub location: Location,
    pub axis: Axis,
}
#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Sweep {
    pub from_rpm: f64,
    pub to_rpm: f64,
    pub samples: usize,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Response {
    pub machine: Machine,
    pub unbalance: Vec<Unbalance>,
    pub mounts: [Mount; 2],
    pub motor: Option<Motor>,
    pub shaft_loss_s: f64,
    pub probes: Vec<Probe>,
    pub sweep: Sweep,
}
#[derive(Clone, Copy, Debug, Serialize)]
pub struct Reading {
    pub peak_to_peak_um: f64,
    pub phase_deg: Option<f64>,
}
#[derive(Clone, Debug, Serialize)]
pub struct Frame {
    pub rpm: f64,
    pub readings: Vec<Reading>,
    pub relative_residual: f64,
    pub max_shaft_peak_um: f64,
    pub contact_motion_um: [Option<f64>; 2],
    pub outside_linear_range: bool,
}
#[derive(Clone, Debug, Serialize)]
pub struct Peak {
    pub probe: usize,
    pub rpm: f64,
    pub reading: Reading,
    pub bracket_rpm: [f64; 2],
}
#[derive(Debug, Serialize)]
pub struct Trace {
    pub samples: Vec<Frame>,
    pub peaks: Vec<Peak>,
    pub omitted_brackets: usize,
    pub solves: usize,
    pub max_relative_residual: f64,
    pub outside_linear_range: bool,
}

struct Model {
    nodes: Vec<f64>,
    pencil: Pencil,
    contacts: [Option<Patch>; 2],
    shaft_kg: f64,
    size: usize,
    shaft: Vec<usize>,
    seats: [usize; 2],
    housing: [usize; 2],
}
impl Response {
    fn validate(&self) -> Result<()> {
        self.validate_loads(true)
    }
    fn validate_loads(&self, require_excitation: bool) -> Result<()> {
        let q = &self.machine;
        let s = self.sweep;
        q.grid()?;
        if !q.speeds_rpm.is_empty()
            || !(3..=801).contains(&s.samples)
            || !valid(s.from_rpm, 0., q.ceiling_rpm)
            || !valid(s.to_rpm, s.from_rpm + 0.001, q.ceiling_rpm)
            || self.unbalance.len() != q.disks.len()
            || self.unbalance.is_empty()
            || self
                .unbalance
                .iter()
                .any(|v| !valid(v.g_mm, 0., 1e7) || !valid(v.phase_deg, -360., 360.))
            || (require_excitation && !self.unbalance.iter().any(|u| u.g_mm > 0.))
            || !valid(self.shaft_loss_s, 0., 1.)
            || self.mounts.iter().any(|m| !m.valid())
        {
            return Err(
                "invalid response sweep, unbalance or damping. Use empty machine speeds_rpm".into(),
            );
        }
        if let Some(m) = self.motor
            && (!valid(m.mass_kg, 0.001, 1e6)
                || !valid(m.mount_n_mm, 0.01, 1e10)
                || !valid(m.mount_ns_m, 0., 1e8)
                || !valid(m.link_ns_m, 0., 1e8)
                || q.drive_n_mm.unwrap_or_default() <= 0.)
        {
            return Err("motor requires a positive drive_n_mm link, mass and mounting rate".into());
        }
        if !(1..=8).contains(&self.probes.len())
            || self.probes.iter().any(|p| match p.location {
                Location::Shaft { at_mm } => !valid(at_mm, 0., q.length_mm),
                Location::Housing { index } => index > 1,
                Location::Motor => self.motor.is_none(),
            })
        {
            return Err("invalid response probe".into());
        }
        Ok(())
    }
    fn prepare(&self) -> Result<Model> {
        self.prepare_loads(true)
    }
    fn prepare_loads(&self, require_excitation: bool) -> Result<Model> {
        self.validate_loads(require_excitation)?;
        let mut q = self.machine.clone();
        if let Some(m) = self.motor {
            q.drive_n_mm = q.drive_n_mm.map(|k| 1. / (1. / k + 1. / m.mount_n_mm));
        }
        let contacts = q.analyze()?.bearings.map(|s| s.contact);
        self.assemble_model(&q, contacts, false)
    }
    fn assemble_model(
        &self,
        q: &Machine,
        contacts: [Option<Patch>; 2],
        journals: bool,
    ) -> Result<Model> {
        let nodes = q.grid()?;
        let n = 2 * nodes.len();
        let mut pencil = Pencil::new(n, false);
        let (shaft_kg, _) = q.assemble(&nodes, &mut pencil, &mut vec![0.; n]);
        let mut size = if self.motor.is_some() { 2 } else { 0 };
        let mut shaft = Vec::with_capacity(nodes.len());
        let mut seats = [0; 2];
        let mut housing = [0; 2];
        for &x in &nodes {
            let base = size;
            shaft.push(base);
            size += 4;
            for (j, b) in q.bearings.iter().enumerate() {
                if b.at_mm == x {
                    seats[j] = base;
                    housing[j] = if journals || b.contact.is_some() {
                        size += 2;
                        size - 2
                    } else {
                        base
                    };
                }
            }
        }
        Ok(Model {
            nodes,
            pencil,
            contacts,
            shaft_kg,
            size,
            shaft,
            seats,
            housing,
        })
    }

    pub fn analyze(&self) -> Result<Trace> {
        let model = self.prepare()?;
        let s = self.sweep;
        let mut solves = 0;
        let mut residual = 0_f64;
        let mut outside = false;
        let mut eval = |rpm| -> Result<Frame> {
            let f = model.at(self, rpm)?;
            solves += 1;
            residual = residual.max(f.relative_residual);
            outside |= f.outside_linear_range;
            Ok(f)
        };
        let mut samples = Vec::with_capacity(s.samples);
        for i in 0..s.samples {
            samples.push(eval(
                s.from_rpm + (s.to_rpm - s.from_rpm) * (i as f64 / (s.samples - 1) as f64),
            )?);
        }
        let mut peaks = vec![];
        let mut omitted = 0;
        for probe in 0..self.probes.len() {
            let amp = |f: &Frame| f.readings[probe].peak_to_peak_um;
            let mut brackets = samples
                .windows(3)
                .filter(|w| {
                    amp(&w[1]) > 1e-10 && amp(&w[1]) > amp(&w[0]) && amp(&w[1]) >= amp(&w[2])
                })
                .collect::<Vec<_>>();
            brackets.sort_by(|a, b| amp(&b[1]).total_cmp(&amp(&a[1])));
            omitted += brackets.len().saturating_sub(6);
            for w in brackets.into_iter().take(6) {
                let mut lo = w[0].rpm;
                let mut hi = w[2].rpm;
                let bracket_rpm = [lo, hi];
                let mut best = w[1].clone();
                for _ in 0..16 {
                    let a = eval(lo + (hi - lo) / 3.)?;
                    let b = eval(hi - (hi - lo) / 3.)?;
                    if amp(&a) > amp(&b) {
                        hi = b.rpm
                    } else {
                        lo = a.rpm
                    }
                    for f in [a, b] {
                        if amp(&f) > amp(&best) {
                            best = f
                        }
                    }
                }
                peaks.push(Peak {
                    probe,
                    rpm: best.rpm,
                    reading: best.readings[probe],
                    bracket_rpm,
                });
            }
        }
        peaks.sort_by(|a, b| a.probe.cmp(&b.probe).then_with(|| a.rpm.total_cmp(&b.rpm)));
        Ok(Trace {
            samples,
            peaks,
            omitted_brackets: omitted,
            solves,
            max_relative_residual: residual,
            outside_linear_range: outside,
        })
    }
}
fn radius(x: C, v: C) -> f64 {
    // y = -i v. Sum radii of co- and counter-rotating components.
    0.5 * ((x + v).abs() + (x - v).abs())
}
impl Model {
    fn interpolate(&self, u: &[C], x: f64, axis: usize) -> C {
        let i = self.nodes.partition_point(|&v| v < x).saturating_sub(1);
        let length = self.nodes[i + 1] - self.nodes[i];
        let s = (x - self.nodes[i]) / length;
        let h = length * 0.001;
        let (a, b) = (self.shaft[i] + axis, self.shaft[i + 1] + axis);
        u[a] * ((1. - s).powi(2) * (1. + 2. * s))
            + u[a + 2] * (h * s * (1. - s).powi(2))
            + u[b] * (s * s * (3. - 2. * s))
            + u[b + 2] * (h * s * s * (s - 1.))
    }
    fn at(&self, q: &Response, rpm: f64) -> Result<Frame> {
        self.harmonic(q, rpm, None)
    }
    fn harmonic(
        &self,
        q: &Response,
        rpm: f64,
        films: Option<&[operating::Equilibrium; 2]>,
    ) -> Result<Frame> {
        let machine = &q.machine;
        let omega = rpm * PI / 30.;
        let w2 = omega * omega;
        let mut d = Matrix::new(self.size);
        let mut f = vec![C::default(); self.size];
        let index = |i: usize| self.shaft[i / 2] + 2 * (i % 2);
        for (i, j, k) in self.pencil.k.entries(4) {
            if i / 2 > j / 2 + 1 {
                continue;
            }
            let (a, b) = (index(i), index(j));
            let z = C(
                k - w2 * self.pencil.mass.get(i, j),
                omega * q.shaft_loss_s * k,
            );
            let g = C(w2 * self.pencil.gyro.get(i, j), 0.);
            d.add(a, b, z);
            d.add(a + 1, b + 1, z);
            d.add(a + 1, b, g);
            if i != j {
                d.add(a, b + 1, g);
            }
        }
        for (j, b) in machine.bearings.iter().enumerate() {
            let mount = q.mounts[j];
            for axis in 0..2 {
                let (a, h) = (self.seats[j] + axis, self.housing[j] + axis);
                let k = if axis == 0 {
                    b.stiffness_n_mm
                } else {
                    mount.transverse_n_mm.unwrap_or(b.stiffness_n_mm)
                };
                d.add(
                    h,
                    h,
                    C(1000. * k - w2 * b.housing_kg.unwrap_or_default(), 0.) + mount.dynamic(omega),
                );
                d.add(a + 2, a + 2, C(b.tilt_nm_rad, 0.));
                if let Some(p) = self.contacts[j] {
                    let rate = if axis == 0 {
                        p.radial_n_mm
                    } else {
                        p.transverse_n_mm
                    };
                    d.spring(a, h, C(1000. * rate, 0.))
                }
            }
            if let Some(pair) = films {
                pair[j].couple(&mut d, self.seats[j], self.housing[j], omega);
            }
        }
        let link = machine.drive_n_mm.unwrap_or_default() * 1000.;
        for axis in 0..2 {
            let a = self.shaft[0] + axis;
            if let Some(m) = q.motor {
                d.spring(axis, a, C(link, omega * m.link_ns_m));
                d.add(
                    axis,
                    axis,
                    C(m.mount_n_mm * 1000. - m.mass_kg * w2, omega * m.mount_ns_m),
                );
            } else {
                d.add(a, a, C(link, 0.));
            }
        }
        for (disk, e) in machine.disks.iter().zip(&q.unbalance) {
            let a = index(dof(&self.nodes, disk.at_mm));
            let (s, c) = e.phase_deg.to_radians().sin_cos();
            let force = C(c, s) * (w2 * 1e-6 * e.g_mm);
            f[a] += force;
            f[a + 1] += force;
        }
        let (u, relative_residual) = d.solve(f)?;
        let mut max_shaft_peak_um = 0_f64;
        let mut outside = false;
        for &i in &self.shaft {
            max_shaft_peak_um = max_shaft_peak_um.max(1e6 * radius(u[i], u[i + 1]));
            outside |= radius(u[i + 2], u[i + 3]) > 0.05;
        }
        outside |= max_shaft_peak_um > machine.length_mm * 50.;
        let mut contact_motion_um = [None; 2];
        for (j, v) in contact_motion_um.iter_mut().enumerate() {
            let limit = if let Some(pair) = films {
                Some(0.1 * pair[j].min_film_um)
            } else {
                self.contacts[j].map(|p| 100. * p.offset_mm)
            };
            if let Some(limit_um) = limit {
                let (a, b) = (self.seats[j], self.housing[j]);
                let motion = radius(u[a] - u[b], u[a + 1] - u[b]) * 1e6;
                *v = Some(motion);
                // Advisory only. Contact set changes can happen at smaller amplitudes.
                outside |= motion > limit_um;
            }
        }
        let readings = q
            .probes
            .iter()
            .map(|sensor| {
                let axis = usize::from(matches!(sensor.axis, Axis::Transverse));
                let value = match sensor.location {
                    Location::Shaft { at_mm } => self.interpolate(&u, at_mm, axis),
                    Location::Housing { index } => u[self.housing[index] + axis],
                    Location::Motor => u[axis],
                };
                let z = if axis == 1 {
                    C(value.1, -value.0)
                } else {
                    value
                };
                Reading {
                    peak_to_peak_um: 2e6 * z.abs(),
                    phase_deg: (z.abs() > 1e-18).then(|| z.1.atan2(z.0).to_degrees()),
                }
            })
            .collect();
        Ok(Frame {
            rpm,
            readings,
            relative_residual,
            max_shaft_peak_um,
            contact_motion_um,
            outside_linear_range: outside,
        })
    }
}
