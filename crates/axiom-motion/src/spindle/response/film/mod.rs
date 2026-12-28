//! Finite-length Reynolds films, optional pressure groove and lumped
//! thermal balance. Synchronous increments freeze the bulk temperature.
mod pressure;
use super::{Frame, PI, Response, Result, operating::Equilibrium, valid};
use pressure::{Field, Mesh};
use serde::{Deserialize, Serialize};

type Pair = [[f64; 2]; 2];
const LIMIT: usize = 600_000_000;
#[derive(Default)]
struct Budget {
    updates: usize,
}
impl Budget {
    fn spend(&mut self, n: usize) -> Result<()> {
        self.updates += n;
        if self.updates > LIMIT {
            return Err("film work exceeds 600 million pressure and adjoint node updates".into());
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Feed {
    pub angle_deg: f64,
    pub pressure_kpa: f64,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Thermal {
    pub supply_c: f64,
    pub viscosity_decay_per_k: f64,
    pub clearance_change_um_k: f64,
    pub housing_w_k: f64,
    pub flow_l_min: f64,
    pub heat_capacity_j_l_k: f64,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Bearing {
    pub length_mm: f64,
    pub radial_clearance_um: f64,
    pub viscosity_mpa_s: f64,
    pub feed: Option<Feed>,
    pub thermal: Option<Thermal>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum FilmTest {
    Journal {
        diameter_mm: f64,
        rpm: f64,
        load_n: f64,
        bearing: Bearing,
        cells: usize,
    },
    Rotor {
        response: Box<Response>,
        bearings: [Bearing; 2],
        /// Optional journal sleeve diameters for film geometry only.
        journal_diameters_mm: Option<[f64; 2]>,
        cells: usize,
    },
}

#[derive(Clone, Debug, Serialize)]
pub struct State {
    pub equilibrium: Equilibrium,
    pub clearance_um: f64,
    pub viscosity_mpa_s: f64,
    pub bulk_c: Option<f64>,
    pub shear_w: f64,
    pub pressure_loss_w: f64,
    pub heat_residual_w: Option<f64>,
    pub force_residual_n: [f64; 2],
    pub peak_pressure_kpa: f64,
    pub pressure_defect: f64,
    pub pressurized_nodes: usize,
    pub field_evaluations: usize,
    pub node_updates: usize,
}
#[derive(Debug, Serialize)]
pub struct Sample {
    pub bearings: [State; 2],
    pub frame: Frame,
}
#[derive(Debug, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Estimate {
    Journal {
        state: Box<State>,
    },
    Rotor {
        samples: Vec<Sample>,
        outside_linear_range: bool,
        node_updates: usize,
    },
}

fn norm(x: [f64; 2]) -> f64 {
    x[0].hypot(x[1])
}
fn scale(a: Pair, f: f64) -> Pair {
    a.map(|row| row.map(|x| x * f))
}

impl Thermal {
    fn cooling(self) -> Result<f64> {
        let h = self.housing_w_k + self.flow_l_min * self.heat_capacity_j_l_k / 60.;
        if !valid(self.supply_c, -40., 180.)
            || !valid(self.viscosity_decay_per_k, 0., 0.12)
            || !valid(self.clearance_change_um_k, -5., 5.)
            || !valid(self.housing_w_k, 0., 1e6)
            || !valid(self.flow_l_min, 0., 1e4)
            || !valid(self.heat_capacity_j_l_k, 100., 5000.)
            || !valid(h, 0.001, 2e6)
        {
            return Err("invalid thermal data or no heat removal".into());
        }
        Ok(h)
    }
}

impl Bearing {
    fn resolve(
        self,
        diameter: f64,
        rpm: f64,
        load: f64,
        cells: usize,
        work: &mut Budget,
    ) -> Result<State> {
        let start = work.updates;
        if !matches!(cells, 32 | 64 | 128)
            || !valid(diameter, 1., 1000.)
            || !valid(self.length_mm, 0.05 * diameter, 2.5 * diameter)
            || !valid(rpm, 1., 1e6)
            || !valid(load, 0.001, 1e8)
            || self.feed.is_some_and(|v| {
                !valid(v.angle_deg, -360., 360.) || !valid(v.pressure_kpa, 0., 1e4)
            })
        {
            return Err("require 32, 64 or 128 cells, L/D 0.05..2.5, positive load and speed, groove pressure 0..10000 kPa".into());
        }
        let cooling = self.thermal.map(Thermal::cooling).transpose()?;
        let r = diameter * 0.0005;
        let length = self.length_mm * 0.001;
        let omega = rpm * PI / 30.;
        let mesh = Mesh::new(
            cells,
            r,
            length,
            self.feed.map_or(0., |v| v.angle_deg.to_radians()),
        );
        let mut rise = 0.;
        let mut previous: Option<(f64, f64)> = None;
        let mut u = [0.2, 0.2];
        let mut evaluations = 0;
        for _ in 0..15 {
            let clearance = self.radial_clearance_um
                + self.thermal.map_or(0., |t| t.clearance_change_um_k * rise);
            let viscosity = self.viscosity_mpa_s
                * self
                    .thermal
                    .map_or(1., |t| (-t.viscosity_decay_per_k * rise).exp());
            if !valid(clearance, 0.05 * diameter, 5. * diameter) || !valid(viscosity, 0.1, 2000.) {
                return Err(
                    "film clearance or viscosity outside range, including thermal change".into(),
                );
            }
            let c = clearance * 1e-6;
            let mu = viscosity * 1e-3;
            let pressure = 6. * mu * omega * (r / c).powi(2);
            let feed = self.feed.map(|s| s.pressure_kpa * 1000. / pressure);
            let fscale = mesh.area * pressure;
            let target = load / fscale;
            let residual = |v: &Field| [v.force[0] - target, v.force[1]];
            let mut field = mesh.solve(u, feed, work)?;
            evaluations += 1;
            for _ in 0..24 {
                let delta = residual(&field);
                if norm(delta) <= target * 1e-7 {
                    break;
                }
                let [[a, b], [d, e]] = field.stiffness;
                let det = a * e - b * d;
                let step = [
                    (e * delta[0] - b * delta[1]) / det,
                    (a * delta[1] - d * delta[0]) / det,
                ];
                let mut fraction = 1_f64.min(0.4 / norm(step));
                let mut accepted = false;
                for _ in 0..16 {
                    let next = [u[0] - fraction * step[0], u[1] - fraction * step[1]];
                    if norm(next) < 0.98 {
                        let trial = mesh.solve(next, feed, work)?;
                        evaluations += 1;
                        if norm(residual(&trial)) < norm(delta) {
                            field = trial;
                            u = next;
                            accepted = true;
                            break;
                        }
                    }
                    fraction *= 0.5;
                }
                if !accepted {
                    return Err(
                        "unresolved finite film equilibrium or eccentricity at least 0.98".into(),
                    );
                }
            }
            let error = residual(&field).map(|x| x * fscale);
            if !valid(norm(error), 0., load * 1e-7) {
                return Err("film force balance failed".into());
            }
            let eps = norm(u);
            let shear =
                mu * (r * omega).powi(2) * 2. * PI * r * length / (c * (1. - eps * eps).sqrt());
            // Integrate the dissipation from the same pressure flux faces,
            // including the half-length groove and the two open ends.
            let hydraulic =
                mesh.area * c.powi(3) * pressure.powi(2) * field.loss / (12. * mu * r * r);
            let generated = shear + hydraulic;
            let balance = cooling.map(|h| generated - h * rise);
            if let (Some(h), Some(b)) = (cooling, balance)
                && b.abs() > 1e-6 * generated.max(0.001)
            {
                let slope = previous.map_or(-h, |(t, x)| (b - x) / (rise - t));
                let jump = if slope.is_finite() && slope < 0. {
                    -b / slope
                } else {
                    b / h
                };
                previous = Some((rise, b));
                rise = (rise + jump.clamp(-15., 15.)).max(0.);
                if rise > 100. {
                    return Err("film bulk temperature rise exceeds 100 K".into());
                }
                continue;
            }
            let equilibrium = Equilibrium {
                rpm,
                load_n: load,
                capacity_number: mu * omega * r * length.powi(3) / (4. * c * c * PI * load),
                eccentricity_ratio: eps,
                attitude_deg: u[1].atan2(u[0]).to_degrees(),
                offset_um: u.map(|x| x * clearance),
                min_film_um: clearance * (1. - eps),
                stiffness_n_m: scale(field.stiffness, fscale / c),
                damping_ns_m: scale(field.damping, fscale / (c * omega)),
                load_residual_n: norm(field.force) * fscale - load,
            };
            return Ok(State {
                equilibrium,
                clearance_um: clearance,
                viscosity_mpa_s: viscosity,
                bulk_c: self.thermal.map(|t| t.supply_c + rise),
                shear_w: shear,
                pressure_loss_w: hydraulic,
                heat_residual_w: balance,
                force_residual_n: error,
                peak_pressure_kpa: pressure * field.peak / 1000.,
                pressure_defect: field.defect,
                pressurized_nodes: field.active,
                field_evaluations: evaluations,
                node_updates: work.updates - start,
            });
        }
        Err("film heat balance failed in 15 iterations".into())
    }
}

impl FilmTest {
    pub fn analyze(&self) -> Result<Estimate> {
        let mut work = Budget::default();
        match self {
            Self::Journal {
                diameter_mm,
                rpm,
                load_n,
                bearing,
                cells,
            } => {
                let state = bearing.resolve(*diameter_mm, *rpm, *load_n, *cells, &mut work)?;
                Ok(Estimate::Journal {
                    state: Box::new(state),
                })
            }
            Self::Rotor {
                response: q,
                bearings,
                journal_diameters_mm,
                cells,
            } => {
                q.validate()?;
                let m = &q.machine;
                let s = q.sweep;
                let diameters = journal_diameters_mm.unwrap_or([m.diameter_mm; 2]);
                if m.drive_n_mm.unwrap_or_default() > 0.
                    || m.bearings
                        .iter()
                        .any(|b| b.tilt_nm_rad != 0. || b.contact.is_some())
                    || s.from_rpm < 1.
                    || s.samples > 41
                {
                    return Err("finite film requires freely tilting mounts, no other contact or drive restraint and 3..41 positive speeds".into());
                }
                let model = q.assemble_model(m, [None; 2], true)?;
                let (force, _, right) = m.support_loads(model.shaft_kg);
                let mut samples = Vec::with_capacity(s.samples);
                let mut outside = false;
                for h in 0..s.samples {
                    let rpm =
                        s.from_rpm + (s.to_rpm - s.from_rpm) * (h as f64 / (s.samples - 1) as f64);
                    let mut at = |i: usize, load: f64| {
                        bearings[i]
                            .resolve(diameters[i], rpm, load, *cells, &mut work)
                            .map_err(|e| format!("sample {}, bearing {}: {e}", h + 1, i + 1))
                    };
                    let pair = [at(0, force - right)?, at(1, right)?];
                    let film = [pair[0].equilibrium, pair[1].equilibrium];
                    let frame = model
                        .harmonic(q, rpm, Some(&film))
                        .map_err(|e| format!("sample {}: {e}", h + 1))?;
                    outside |= frame.outside_linear_range;
                    samples.push(Sample {
                        bearings: pair,
                        frame,
                    });
                }
                Ok(Estimate::Rotor {
                    samples,
                    outside_linear_range: outside,
                    node_updates: work.updates,
                })
            }
        }
    }
}
