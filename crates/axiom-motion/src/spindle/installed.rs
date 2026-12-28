//! Loaded rolling contact with a compliant outer race. Mirror-symmetric
//! cage phases decouple cosine (radial) and sine (transverse) increments.
use super::{PI, Patch, Result, valid};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Race {
    pub mean_diameter_mm: f64,
    pub width_mm: f64,
    pub thickness_mm: f64,
    pub modulus_mpa: f64,
    /// Distributed backing under a local radial displacement, N/mm³.
    pub backing_n_mm3: f64,
    pub harmonics: usize,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Film {
    /// Combined layer at both contacts, before compression at this operating point.
    pub thickness_um: f64,
    pub area_mm2: f64,
    pub bulk_mpa: f64,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Installed {
    pub count: u32,
    pub half_pitch: bool,
    pub coefficient: f64,
    pub gap_mm: f64,
    pub pitch_mm: f64,
    pub interference_um: f64,
    pub inner_minus_outer_k: f64,
    pub expansion_per_k: f64,
    pub race: Option<Race>,
    pub film: Option<Film>,
}

#[derive(Clone, Copy, Debug, Serialize)]
pub struct State {
    pub thermal_closure_um: f64,
    pub working_gap_um: f64,
    pub preload_per_ball_n: f64,
    pub max_race_motion_um: f64,
    pub min_film_um: Option<f64>,
    pub iterations: usize,
    pub residual_n: f64,
}

impl Race {
    fn stiffness(self, pitch: f64) -> Result<Vec<f64>> {
        let r = self.mean_diameter_mm / 2.;
        let t = self.thickness_mm;
        let w = self.width_mm;
        if !valid(self.mean_diameter_mm, pitch, 2000.)
            || !valid(w, 0.1, 1000.)
            || !valid(t, 0.01, 0.3 * r)
            || !valid(self.modulus_mpa, 100., 1e6)
            || !valid(self.backing_n_mm3, 0., 1e9)
            || !(2..=16).contains(&self.harmonics)
            || self.mean_diameter_mm - t <= pitch
        {
            return Err("invalid outer race, thickness, backing or harmonic budget".into());
        }
        let foundation = PI * r * w * self.backing_n_mm3;
        let bending = PI * self.modulus_mpa * w * t.powi(3) / (12. * r.powi(3));
        // Uniform breathing. First harmonic is rigid translation already
        // represented by the pedestal. Remaining modes are inextensional.
        let mut k = vec![0., 2. * (PI * self.modulus_mpa * w * t / r + foundation)];
        for n in 2..=self.harmonics {
            k.push(foundation + bending * ((n * n - 1) as f64).powi(2));
        }
        Ok(k)
    }
}

struct Direction {
    radial: Vec<f64>,
    transverse: Vec<f64>,
}
struct Balance {
    residual: Vec<f64>,
    hessian: Vec<Vec<f64>>,
    tangents: Vec<f64>,
    peak: f64,
    max_motion: f64,
}
impl Balance {
    fn error(&self) -> f64 {
        self.residual.iter().map(|x| x.abs()).fold(0., f64::max)
    }
}

// Cholesky factorization of the small positive tangent system.
fn solve(mut a: Vec<Vec<f64>>, mut rhs: Vec<f64>) -> Result<Vec<f64>> {
    for i in 0..a.len() {
        for j in 0..=i {
            let v = a[i][j] - (0..j).map(|l| a[i][l] * a[j][l]).sum::<f64>();
            if i == j {
                if v <= 0. || !v.is_finite() {
                    return Err("unrestrained bearing increment".into());
                }
                a[i][j] = v.sqrt();
            } else {
                a[i][j] = v / a[j][j];
            }
        }
        rhs[i] = (rhs[i] - (0..i).map(|j| a[i][j] * rhs[j]).sum::<f64>()) / a[i][i];
    }
    for i in (0..a.len()).rev() {
        rhs[i] = (rhs[i] - (i + 1..a.len()).map(|j| a[j][i] * rhs[j]).sum::<f64>()) / a[i][i];
    }
    Ok(rhs)
}
fn tangent(k: &[f64], directions: &[Direction], weights: &[f64], lateral: bool) -> Vec<Vec<f64>> {
    let mut a = vec![vec![0.; k.len()]; k.len()];
    for (i, &v) in k.iter().enumerate() {
        a[i][i] = v;
    }
    for (d, &weight) in directions.iter().zip(weights) {
        let basis = if lateral { &d.transverse } else { &d.radial };
        for (i, &bi) in basis.iter().enumerate() {
            for (j, &bj) in basis[..=i].iter().enumerate() {
                a[i][j] += weight * bi * bj;
            }
        }
    }
    a
}
fn condensed(a: Vec<Vec<f64>>) -> Result<f64> {
    let mut unit = vec![0.; a.len()];
    unit[0] = 1.;
    let compliance = solve(a, unit)?[0];
    if !compliance.is_finite() || compliance <= 0. {
        return Err("invalid bearing compliance".into());
    }
    Ok(1. / compliance)
}

impl Installed {
    fn compression(self, q: f64) -> f64 {
        self.film.map_or(0., |f| {
            0.001 * f.thickness_um * (-(-q / (f.area_mm2 * f.bulk_mpa)).exp_m1())
        })
    }
    // Resolve indentation and constant-bulk-modulus film shortening in series.
    fn law(self, delta: f64) -> (f64, f64) {
        if delta <= 0. {
            return (0., 0.);
        }
        let mut x = delta;
        if self.film.is_some() {
            let (mut lo, mut hi) = (0., delta);
            for _ in 0..48 {
                x = (lo + hi) / 2.;
                if x + self.compression(self.coefficient * x * x.sqrt()) > delta {
                    hi = x
                } else {
                    lo = x
                }
            }
        }
        let rate = self.coefficient * x.sqrt();
        let q = rate * x;
        let extra = self.film.map_or(0., |f| {
            let force = f.area_mm2 * f.bulk_mpa;
            f.thickness_um * 0.001 * (-q / force).exp() / force
        });
        (q, 1. / (1. / (1.5 * rate) + extra))
    }
    fn balance(
        self,
        directions: &[Direction],
        k: &[f64],
        u: &[f64],
        gap: f64,
        load: f64,
    ) -> Balance {
        let mut residual = k.iter().zip(u).map(|(a, b)| a * b).collect::<Vec<_>>();
        residual[0] = -load;
        let mut tangents = Vec::with_capacity(directions.len());
        let (mut peak, mut max_motion) = (0_f64, 0_f64);
        for d in directions {
            let motion = -u[1..]
                .iter()
                .zip(&d.radial[1..])
                .map(|(a, b)| a * b)
                .sum::<f64>();
            let (q, t) = self.law(u[0] * d.radial[0] - gap - motion);
            peak = peak.max(q);
            max_motion = max_motion.max(motion.abs());
            tangents.push(t);
            for (r, &a) in residual.iter_mut().zip(&d.radial) {
                *r += q * a
            }
        }
        let hessian = tangent(k, directions, &tangents, false);
        Balance {
            residual,
            hessian,
            tangents,
            peak,
            max_motion,
        }
    }
    pub(super) fn resolve(self, d: f64, load: f64) -> Result<Patch> {
        if !(3..=64).contains(&self.count)
            || !valid(self.coefficient, 1., 1e10)
            || !valid(d, 1., 1000.)
            || !valid(load, 1e-4, 1e8)
            || !valid(self.gap_mm, 0., 2.)
            || !valid(self.pitch_mm, d + 0.001, 2000.)
            || !valid(self.interference_um, 0., 500.)
            || !valid(self.inner_minus_outer_k, -200., 200.)
            || !valid(self.expansion_per_k, 0., 0.0001)
            || self.film.is_some_and(|f| {
                !valid(f.thickness_um, 0.001, 20.)
                    || !valid(f.bulk_mpa, 1., 1e5)
                    || !valid(f.area_mm2, 0.001, 1000.)
            })
        {
            return Err("invalid installed bearing, preload, temperature or film".into());
        }
        let thermal = 0.5 * self.pitch_mm * self.expansion_per_k * self.inner_minus_outer_k;
        let gap = self.gap_mm
            - thermal
            - self.interference_um * 0.001
            - self.film.map_or(0., |f| 0.001 * f.thickness_um);
        if gap.abs() > 0.02 * d {
            return Err("working clearance outside installed contact model".into());
        }
        let k = match self.race {
            Some(r) => r.stiffness(self.pitch_mm)?,
            None => vec![0.],
        };
        let angles = (0..self.count)
            .map(|j| {
                let a = 2. * PI * (j as f64 + if self.half_pitch { 0.5 } else { 0. })
                    / self.count as f64;
                let mut radial = vec![a.cos()];
                let mut transverse = vec![a.sin()];
                for n in 1..k.len() {
                    let phase = if n == 1 { 0. } else { a * n as f64 };
                    radial.push(-phase.cos());
                    transverse.push(-phase.sin());
                }
                Direction { radial, transverse }
            })
            .collect::<Vec<_>>();
        // At zero external force the balls have equal force. Only uniform
        // and integer multiples of the ball count contribute at their seats.
        let compliance = k
            .iter()
            .enumerate()
            .skip(1)
            .filter(|(n, _)| *n == 1 || *n % self.count as usize == 0)
            .map(|(_, v)| self.count as f64 / v)
            .sum::<f64>();
        let mut preload = 0.;
        if gap < 0. {
            let mut hi = self.coefficient * (-gap).powf(1.5);
            for _ in 0..60 {
                let mid = (hi + preload) / 2.;
                if (mid / self.coefficient).powf(2. / 3.) + self.compression(mid) + compliance * mid
                    > -gap
                {
                    hi = mid
                } else {
                    preload = mid
                }
            }
        }
        let mut u = vec![0.; k.len()];
        for j in 1..k.len() {
            u[j] = -preload * angles.iter().map(|v| v.radial[j]).sum::<f64>() / k[j];
        }
        u[0] = (gap.max(0.) + (load / self.coefficient).powf(2. / 3.)) / angles[0].radial[0];
        let mut b = self.balance(&angles, &k, &u, gap, load);
        for iterations in 1..=50 {
            let error = b.error();
            if error <= 1e-9 * load.max(1.) {
                if !valid(u[0], 1e-15, d * 0.1)
                    || self
                        .race
                        .is_some_and(|r| b.max_motion > 0.1 * r.thickness_mm)
                {
                    return Err("excessive ring deflection or offset".into());
                }
                let transverse = tangent(&k, &angles, &b.tangents, true);
                return Ok(Patch {
                    offset_mm: u[0],
                    resolved_n: load + b.residual[0],
                    radial_n_mm: condensed(b.hessian)?,
                    // A single ball on the load axis is a valid radial test.
                    // The machine solver separately requires lateral restraint.
                    transverse_n_mm: if transverse[0][0] == 0. {
                        0.
                    } else {
                        condensed(transverse)?
                    },
                    peak_mpa: None,
                    arc_deg: None,
                    loaded_balls: Some(b.tangents.iter().filter(|&&t| t > 0.).count() as u32),
                    peak_ball_n: Some(b.peak),
                    installed: Some(State {
                        thermal_closure_um: thermal * 1000.,
                        working_gap_um: gap * 1000.,
                        preload_per_ball_n: preload,
                        max_race_motion_um: b.max_motion * 1000.,
                        min_film_um: self
                            .film
                            .map(|f| f.thickness_um * (-b.peak / (f.area_mm2 * f.bulk_mpa)).exp()),
                        iterations,
                        residual_n: error,
                    }),
                });
            }
            let step = solve(b.hessian.clone(), b.residual.clone())?;
            let mut alpha = 1.;
            let mut improved = false;
            for _ in 0..24 {
                let trial = u
                    .iter()
                    .zip(&step)
                    .map(|(v, x)| v - alpha * x)
                    .collect::<Vec<_>>();
                let candidate = self.balance(&angles, &k, &trial, gap, load);
                if candidate.error() < error {
                    u = trial;
                    b = candidate;
                    improved = true;
                    break;
                }
                alpha *= 0.5;
            }
            if !improved {
                break;
            }
        }
        Err("installed contact equilibrium did not converge".into())
    }
}
