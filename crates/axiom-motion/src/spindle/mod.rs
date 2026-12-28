//! Undamped bending modes of a uniform shaft with annular disks and
//! independent resilient bearing stations. All assembly is in SI units.
mod band;
mod contact;
mod housing;
mod installed;
pub mod modal;
pub mod response;
use super::Result;
use band::Pencil;
pub use contact::{BearingTest, Contact, Patch};
pub use housing::Housing;
pub use installed::{Film, Installed, Race, State};
use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

fn valid(x: f64, lo: f64, hi: f64) -> bool {
    (lo..=hi).contains(&x)
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Inertia {
    Point,
    Rotary,
    Spinning,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Disk {
    pub at_mm: f64,
    pub mass_kg: f64,
    pub outer_mm: f64,
    pub thickness_mm: f64,
    pub radial_n: f64,
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Bearing {
    pub at_mm: f64,
    pub stiffness_n_mm: f64,
    pub tilt_nm_rad: f64,
    pub contact: Option<Contact>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub housing_kg: Option<f64>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Machine {
    pub length_mm: f64,
    pub diameter_mm: f64,
    pub modulus_mpa: f64,
    pub density_kg_m3: f64,
    pub bearings: [Bearing; 2],
    /// Lateral restraint of the drive coupling at station zero, in N/mm.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub drive_n_mm: Option<f64>,
    pub disks: Vec<Disk>,
    pub inertia: Inertia,
    pub speeds_rpm: Vec<f64>,
    pub ceiling_rpm: f64,
    pub elements: usize,
}
#[derive(Clone, Copy, Debug, Serialize)]
pub struct Support {
    pub reaction_n: f64,
    pub moment_nm: f64,
    pub radial_n_mm: f64,
    pub transverse_n_mm: f64,
    pub displacement_mm: f64,
    pub contact: Option<Patch>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub housing: Option<Housing>,
}
#[derive(Clone, Copy, Debug, Serialize)]
pub struct Station {
    pub polar_kg_m2: f64,
    pub diametral_kg_m2: f64,
    pub sag_mm: f64,
    pub slope_rad: f64,
}
#[derive(Clone, Copy, Debug, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Spectrum {
    Circular {
        forward_rpm: [Option<f64>; 2],
        backward_rpm: [Option<f64>; 2],
    },
    Coupled {
        ordered_rpm: [Option<f64>; 2],
    },
}
#[derive(Clone, Copy, Debug, Serialize)]
pub struct Sample {
    pub spin_rpm: f64,
    pub whirl: Spectrum,
}
#[derive(Debug, Serialize)]
pub struct Report {
    pub elements: usize,
    pub shaft_kg: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub drive_reaction_n: Option<f64>,
    pub bearings: [Support; 2],
    pub disks: Vec<Station>,
    pub force_residual_n: f64,
    pub moment_residual_nm: f64,
    pub critical: Spectrum,
    pub campbell: Vec<Sample>,
}

fn dof(nodes: &[f64], at: f64) -> usize {
    2 * nodes
        .iter()
        .position(|&x| x == at)
        .expect("mesh includes stations")
}
impl Machine {
    fn grid(&self) -> Result<Vec<f64>> {
        let l = self.length_mm;
        let d = self.diameter_mm;
        if !valid(d, 1., 1000.)
            || !valid(l, 5. * d, 50000.)
            || !valid(self.modulus_mpa, 100., 1e6)
            || !valid(self.density_kg_m3, 10., 30000.)
            || !(4..=80).contains(&self.elements)
            || self.disks.len() > 8
            || self.speeds_rpm.len() > 24
            || !valid(self.ceiling_rpm, 1., 1e6)
            || self.speeds_rpm.iter().any(|&s| !valid(s, 0., 1e6))
            || self.speeds_rpm.windows(2).any(|p| p[0] >= p[1])
        {
            return Err("invalid shaft, speed order or calculation budget".into());
        }
        if let Some(k) = self.drive_n_mm
            && !valid(k, 0., 1e10)
        {
            return Err("invalid drive stiffness".into());
        }
        let [left, right] = self.bearings;
        if !valid(right.at_mm - left.at_mm, l * 0.05, l)
            || self.bearings.iter().any(|b| {
                !valid(b.at_mm, 0., l)
                    || !valid(b.stiffness_n_mm, 0.01, 1e10)
                    || !valid(b.tilt_nm_rad, 0., 1e12)
                    || b.housing_kg.is_some_and(|m| !valid(m, 1e-5, 1e6))
            })
        {
            return Err("invalid or unordered bearing supports".into());
        }
        if self.bearings.iter().any(|b| b.contact.is_some())
            && (self.bearings.iter().any(|b| b.tilt_nm_rad != 0.)
                || self.drive_n_mm.unwrap_or_default() > 0.)
        {
            return Err(
                "load-dependent contact requires freely tilting seats and no drive restraint"
                    .into(),
            );
        }
        let mut stations = vec![0., l, left.at_mm, right.at_mm];
        for disk in &self.disks {
            if !valid(disk.at_mm, 0., l)
                || !valid(disk.radial_n, 0., 1e7)
                || !valid(disk.mass_kg, 1e-5, 1e5)
                || !valid(disk.outer_mm, d + 0.001, 10000.)
                || !valid(disk.thickness_mm, 0.001, l)
            {
                return Err("invalid disk station, dimensions, mass or load".into());
            }
            stations.push(disk.at_mm);
        }
        stations.sort_by(f64::total_cmp);
        stations.dedup();
        let mut nodes = vec![0.];
        for pair in stations.windows(2) {
            let width = pair[1] - pair[0];
            if width < 0.001 * l {
                return Err("distinct stations must be separated by 0.1% of shaft length".into());
            }
            let count = (width / l * self.elements as f64).ceil() as usize;
            for j in 1..count {
                nodes.push(pair[0] + width * (j as f64 / count as f64))
            }
            nodes.push(pair[1])
        }
        Ok(nodes)
    }

    fn assemble(&self, nodes: &[f64], p: &mut Pencil, f: &mut [f64]) -> (f64, Vec<Station>) {
        let d = self.diameter_mm / 1000.;
        let line_mass = self.density_kg_m3 * PI * d * d / 4.;
        let i = PI * d.powi(4) / 64.;
        let ei = self.modulus_mpa * 1e6 * i;
        let rotary = self.inertia != Inertia::Point;
        let spin = self.inertia == Inertia::Spinning;
        // Cubic Hermite beam, consistent translational mass and distributed weight.
        for (e, ends) in nodes.windows(2).enumerate() {
            let h = (ends[1] - ends[0]) / 1000.;
            let h2 = h * h;
            let bending = [
                [12., 6. * h, -12., 6. * h],
                [6. * h, 4. * h2, -6. * h, 2. * h2],
                [-12., -6. * h, 12., -6. * h],
                [6. * h, 2. * h2, -6. * h, 4. * h2],
            ];
            let mass = [
                [156., 22. * h, 54., -13. * h],
                [22. * h, 4. * h2, 13. * h, -3. * h2],
                [54., 13. * h, 156., -22. * h],
                [-13. * h, -3. * h2, -22. * h, 4. * h2],
            ];
            let slope = [
                [36., 3. * h, -36., 3. * h],
                [3. * h, 4. * h2, -3. * h, -h2],
                [-36., -3. * h, 36., -3. * h],
                [3. * h, -h2, -3. * h, 4. * h2],
            ];
            for a in 0..4 {
                let row = 2 * e + a;
                f[row] += 9.80665 * line_mass * h * [0.5, h / 12., 0.5, -h / 12.][a];
                for b in 0..=a {
                    let col = 2 * e + b;
                    let j = self.density_kg_m3 * i * slope[a][b] / (30. * h);
                    p.k.add(row, col, ei * bending[a][b] / h.powi(3));
                    p.mass.add(
                        row,
                        col,
                        line_mass * h * mass[a][b] / 420. + if rotary { j } else { 0. },
                    );
                    if spin {
                        p.gyro.add(row, col, 2. * j)
                    }
                }
            }
        }
        let mut stations = vec![];
        for disk in &self.disks {
            let id = dof(nodes, disk.at_mm);
            let polar = disk.mass_kg * ((disk.outer_mm / 1000.).powi(2) + d * d) / 8.;
            let diametral = 0.5 * polar + disk.mass_kg * (disk.thickness_mm / 1000.).powi(2) / 12.;
            p.mass.add(id, id, disk.mass_kg);
            if rotary {
                p.mass.add(id + 1, id + 1, diametral)
            }
            if spin {
                p.gyro.add(id + 1, id + 1, polar)
            }
            f[id] += disk.mass_kg * 9.80665 + disk.radial_n;
            stations.push(Station {
                polar_kg_m2: polar,
                diametral_kg_m2: diametral,
                sag_mm: 0.,
                slope_rad: 0.,
            });
        }
        (line_mass * self.length_mm / 1000., stations)
    }

    fn support_loads(&self, shaft_kg: f64) -> (f64, f64, f64) {
        let force = shaft_kg * 9.80665
            + self
                .disks
                .iter()
                .map(|d| d.mass_kg * 9.80665 + d.radial_n)
                .sum::<f64>();
        let moment = shaft_kg * 9.80665 * self.length_mm / 2000.
            + self
                .disks
                .iter()
                .map(|d| (d.mass_kg * 9.80665 + d.radial_n) * d.at_mm / 1000.)
                .sum::<f64>();
        let [a, b] = self.bearings.map(|s| s.at_mm / 1000.);
        let right = (moment - force * a) / (b - a);
        (force, moment, right)
    }

    pub fn analyze(&self) -> Result<Report> {
        let nodes = self.grid()?;
        let n = nodes.len() * 2;
        let mut p = Pencil::new(n, false);
        let mut f = vec![0.; n];
        let (shaft_kg, mut disks) = self.assemble(&nodes, &mut p, &mut f);
        let (force, moment, right) = self.support_loads(shaft_kg);
        if let Some(k) = self.drive_n_mm {
            p.k.add(0, 0, 1000. * k);
        }
        let mut static_k = p.k.clone();
        let mut supports = [Support {
            reaction_n: 0.,
            moment_nm: 0.,
            radial_n_mm: 0.,
            transverse_n_mm: 0.,
            displacement_mm: 0.,
            contact: None,
            housing: None,
        }; 2];
        for (j, s) in self.bearings.iter().enumerate() {
            let i = dof(&nodes, s.at_mm);
            let out = &mut supports[j];
            let load = [force - right, right][j].abs();
            let base = s.stiffness_n_mm;
            let secant = if let Some(c) = s.contact {
                let patch = c.resolve(self.diameter_mm, load)?;
                if patch.transverse_n_mm < 1e-6 {
                    return Err("contact has no transverse restraint at this load".into());
                }
                out.contact = Some(patch);
                let series = |stiffness: f64| 1. / (1. / base + 1. / stiffness);
                out.radial_n_mm = series(patch.radial_n_mm);
                out.transverse_n_mm = series(patch.transverse_n_mm);
                series(load / patch.offset_mm)
            } else {
                out.radial_n_mm = base;
                out.transverse_n_mm = base;
                base
            };
            out.housing = s.housing_kg.map(|m| Housing::new(s, out, m));
            static_k.add(i, i, 1000. * secant);
            static_k.add(i + 1, i + 1, s.tilt_nm_rad);
            p.k.add(i, i, 1000. * out.radial_n_mm);
            p.k.add(i + 1, i + 1, s.tilt_nm_rad);
        }
        let u = static_k.solve(f)?;
        let drive_reaction_n = self.drive_n_mm.map(|k| 1000. * k * u[0]);
        let mut residual = force - drive_reaction_n.unwrap_or_default();
        let mut torque = moment;
        for (out, s) in supports.iter_mut().zip(&self.bearings) {
            let i = dof(&nodes, s.at_mm);
            out.displacement_mm = u[i] * 1000.;
            out.reaction_n = out
                .contact
                .map_or(out.displacement_mm * s.stiffness_n_mm, |v| {
                    v.resolved_n.copysign(u[i])
                });
            out.moment_nm = s.tilt_nm_rad * u[i + 1];
            residual -= out.reaction_n;
            torque -= out.reaction_n * s.at_mm / 1000. + out.moment_nm;
            if let Some(patch) = out.contact {
                let expected = patch.offset_mm + patch.resolved_n / s.stiffness_n_mm;
                if (expected - out.displacement_mm.abs()).abs() > 1e-5 * expected.max(0.01) {
                    return Err("bearing contact displacement did not converge".into());
                }
            }
        }
        if !residual.is_finite()
            || !torque.is_finite()
            || residual.abs() > force * 1e-5
            || torque.abs() > 1e-5 * force * self.length_mm / 1000.
        {
            return Err("support equilibrium did not converge".into());
        }
        if u.as_chunks::<2>().0.iter().any(|v| {
            !valid(v[1].abs(), 0., 0.05) || !valid(v[0].abs(), 0., 0.05 * self.length_mm / 1000.)
        }) {
            return Err("displacement or slope outside small-deflection model".into());
        }
        for (out, disk) in disks.iter_mut().zip(&self.disks) {
            let i = dof(&nodes, disk.at_mm);
            out.sag_mm = u[i] * 1000.;
            out.slope_rad = u[i + 1];
        }
        if self.bearings.iter().any(|s| s.contact.is_some()) {
            p = paired(&p, &nodes, &self.bearings, &supports);
        }
        p = housing::expand(p, &nodes, &self.bearings, &supports);
        let limit = self.ceiling_rpm * PI / 30.;
        let spectrum = |spin: Option<f64>| -> Result<Spectrum> {
            let first = p.roots(spin, 1., limit)?;
            if p.coupled {
                Ok(Spectrum::Coupled { ordered_rpm: first })
            } else {
                let back = if self.inertia != Inertia::Spinning || spin == Some(0.) {
                    first
                } else {
                    p.roots(spin, -1., limit)?
                };
                Ok(Spectrum::Circular {
                    forward_rpm: first,
                    backward_rpm: back,
                })
            }
        };
        let critical = spectrum(None)?;
        let mut campbell = vec![];
        for &spin_rpm in &self.speeds_rpm {
            campbell.push(Sample {
                spin_rpm,
                whirl: spectrum(Some(spin_rpm * PI / 30.))?,
            })
        }
        Ok(Report {
            elements: nodes.len() - 1,
            shaft_kg,
            drive_reaction_n,
            bearings: supports,
            disks,
            force_residual_n: residual,
            moment_residual_nm: torque,
            critical,
            campbell,
        })
    }
}

// Resolve both orthogonal planes for directional contact tangents. Each
// generalized coordinate is interleaved with its quadrature counterpart.
fn paired(p: &Pencil, nodes: &[f64], seats: &[Bearing; 2], supports: &[Support; 2]) -> Pencil {
    let mut q = Pencil::new(nodes.len() * 4, true);
    for (i, j, k) in p.k.entries(4) {
        let g = p.gyro.get(i, j);
        for axis in 0..2 {
            q.k.add(2 * i + axis, 2 * j + axis, k);
            q.mass.add(2 * i + axis, 2 * j + axis, p.mass.get(i, j));
        }
        q.gyro.add(2 * i + 1, 2 * j, g);
        if i != j {
            q.gyro.add(2 * i, 2 * j + 1, g)
        }
    }
    for (s, out) in seats.iter().zip(supports) {
        let i = 2 * dof(nodes, s.at_mm) + 1;
        q.k.add(i, i, 1000. * (out.transverse_n_mm - out.radial_n_mm));
    }
    q
}
