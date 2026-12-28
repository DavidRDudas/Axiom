use super::{C, Coefficients, DISK, Duplex, Estimate, Result, SEAT, valid};
use crate::spindle::{Bearing, Inertia, Machine, Pencil};
use std::array::from_fn;

pub(super) const N: usize = 16;
pub(super) type Vector = [f64; N];
type Mat = [Vector; N];
const ZERO: Mat = [[0.; N]; N];

#[derive(Default)]
pub(super) struct State {
    pub x: Vector,
    v: Vector,
    a: Vector,
}

pub(super) struct Beam<'a> {
    pub m: Mat,
    pub k: Mat,
    pub d: Mat,
    pub g: Mat,
    pub loaded_kg: [f64; 2],
    q: &'a Duplex,
    bow: [Vector; 2],
    load: Vector,
}

// Node interactions reach only the next station. Positive symmetric
// part (mass + damping + springs), with skew gyroscopic velocity terms.
fn solve(mut a: Mat, mut b: Vector) -> Result<Vector> {
    for i in 0..N {
        if !a[i][i].is_finite() || a[i][i] <= 0. {
            return Err("invalid duplex tangent pivot".into());
        }
        let end = (i + 8).min(N);
        for j in i + 1..end {
            let f = a[j][i] / a[i][i];
            if f == 0. {
                continue;
            }
            for k in i + 1..end {
                a[j][k] -= f * a[i][k];
            }
            b[j] -= f * b[i];
        }
    }
    for i in (0..N).rev() {
        for j in i + 1..(i + 8).min(N) {
            b[i] -= a[i][j] * b[j];
        }
        b[i] /= a[i][i];
        if !b[i].is_finite() {
            return Err("nonfinite duplex solve".into());
        }
    }
    Ok(b)
}

// Condensed force for a unit bow ordinate at either disk. Condense only
// the unloaded shaft's slopes. Dynamic slopes stay in the full system.
fn bow_basis(k: &Mat, index: usize) -> Result<Vector> {
    let mut a = ZERO;
    let mut b = [0.; N];
    for i in 0..N {
        if i % 4 < 2 {
            a[i][i] = 1.;
            b[i] = if i == index { 1. } else { 0. };
        } else {
            a[i] = k[i];
        }
    }
    let u = solve(a, b)?;
    Ok(from_fn(|i| {
        if i % 4 == 0 {
            k[i].iter().zip(u).map(|(v, w)| v * w).sum()
        } else {
            0.
        }
    }))
}

impl<'a> Beam<'a> {
    pub fn new(q: &'a Duplex, added: bool) -> Result<Self> {
        if !valid(q.shaft_loss_s, 0., 0.1)
            || !valid(q.gravity_m_s2, 0., 100.)
            || q.bearings.iter().any(|b| {
                !b.radial.check()
                    || b.radial.mount_n_mm < 0.01
                    || !valid(b.transverse_n_mm, 0.01, 1e8)
                    || b.tilt_nm_rad.iter().any(|&x| !valid(x, 0., 1e9))
            })
        {
            return Err("invalid support, damping or gravity for two-plane shaft".into());
        }
        let nodes = [0., q.disks[0].at_mm, q.disks[1].at_mm, q.span_mm];
        if nodes.windows(2).any(|r| r[1] - r[0] < 0.01 * q.span_mm) {
            return Err(
                "order both disks between the bearings with at least 1% span separation".into(),
            );
        }
        let shaft = Machine {
            length_mm: q.span_mm,
            diameter_mm: q.diameter_mm,
            modulus_mpa: q.modulus_mpa,
            density_kg_m3: q.density_kg_m3,
            drive_n_mm: None,
            disks: q.disks.to_vec(),
            inertia: if q.spinning {
                Inertia::Spinning
            } else {
                Inertia::Rotary
            },
            speeds_rpm: vec![],
            ceiling_rpm: 120000.,
            elements: 4,
            bearings: from_fn(|i| Bearing {
                at_mm: nodes[3 * i],
                stiffness_n_mm: q.bearings[i].radial.mount_n_mm,
                tilt_nm_rad: 0.,
                contact: None,
                housing_kg: None,
            }),
        };
        // Share machine validation and exact Hermite section integrals.
        shaft.grid()?;
        let mut p = Pencil::new(8, false);
        let mut gravity = [0.; 8];
        shaft.assemble(&nodes, &mut p, &mut gravity);
        let mut loaded_kg = q.disks.map(|d| d.mass_kg);
        for (i, weights) in q.weights.iter().enumerate() {
            let id = DISK[i] / 2;
            if weights.len() > 32 {
                return Err("at most 32 weights per disk".into());
            }
            for t in weights {
                if !valid(t.mass_g, 0., 1e5)
                    || !valid(t.radius_mm, 0., q.disks[i].outer_mm / 2.)
                    || !valid(t.angle_deg, -360., 360.)
                {
                    return Err("invalid mass, angle or radius outside disk".into());
                }
                if added {
                    let m = t.mass_g * 1e-3;
                    let polar = m * (t.radius_mm * 1e-3).powi(2);
                    p.mass.add(id, id, m);
                    p.mass.add(id + 1, id + 1, 0.5 * polar);
                    if q.spinning {
                        p.gyro.add(id + 1, id + 1, polar);
                    }
                    loaded_kg[i] += m;
                    gravity[id] += 9.80665 * m;
                }
            }
            gravity[id] -= q.disks[i].radial_n;
        }
        let mut load = [0.; N];
        let (mut m, mut k, mut d, mut g) = (ZERO, ZERO, ZERO, ZERO);
        for i in 0..8 {
            load[2 * i] = gravity[i] * q.gravity_m_s2 / 9.80665;
            for j in 0..8 {
                for x in 0..2 {
                    let (r, c) = (2 * i + x, 2 * j + x);
                    m[r][c] = p.mass.get(i, j);
                    k[r][c] = p.k.get(i, j);
                    d[r][c] = q.shaft_loss_s * k[r][c];
                }
                g[2 * i][2 * j + 1] = p.gyro.get(i, j);
                g[2 * i + 1][2 * j] = -p.gyro.get(i, j);
            }
        }
        let bow = [bow_basis(&k, DISK[0])?, bow_basis(&k, DISK[1])?];
        for i in 0..2 {
            load[DISK[i]] += q.disks[i].radial_n;
            let seat = q.bearings[i];
            let b = seat.radial;
            let id = SEAT[i];
            load[id] += q.gravity_m_s2 * b.mass_kg;
            for x in 0..2 {
                let j = id + x;
                k[j][j] += 1e3 * [b.mount_n_mm, seat.transverse_n_mm][x];
                k[j + 2][j + 2] += seat.tilt_nm_rad[x];
                d[j][j] += b.damping_ns_m;
                m[j][j] += b.mass_kg;
            }
        }
        Ok(Self {
            m,
            k,
            d,
            g,
            bow,
            loaded_kg,
            load,
            q,
        })
    }

    pub fn bow_load(&self, c: &Coefficients) -> [C; N] {
        from_fn(|j| {
            if j % 4 == 0 {
                (c[2] * self.bow[0][j] + c[3] * self.bow[1][j]) * 1e-6
            } else {
                C::default()
            }
        })
    }

    pub fn force(&self, c: &Coefficients, bow: &[C; N], ph: C, w: f64, alpha: f64) -> Vector {
        let mut f = self.load;
        for j in (0..N).step_by(4) {
            let z = bow[j] * ph;
            f[j] += z.0;
            f[j + 1] += z.1;
        }
        for (i, &j) in DISK.iter().enumerate() {
            let z = c[i] * ph * C(w * w, -alpha) * 1e-6;
            f[j] += z.0;
            f[j + 1] += z.1;
        }
        f
    }

    fn contacts(&self, x: &Vector, r: &mut Vector, a: &mut Mat, scale: f64) {
        for (i, &j) in SEAT.iter().enumerate() {
            let b = self.q.bearings[i].radial;
            if b.hertz_n_mm15 == 0. {
                continue;
            }
            let radius = x[j].hypot(x[j + 1]);
            let (k, dk) = b.contact(radius);
            if k == 0. {
                continue;
            }
            for row in j..j + 2 {
                r[row] += k * x[row];
                a[row][row] += scale * k;
                for col in j..j + 2 {
                    a[row][col] += scale * dk * (x[row] / radius) * (x[col] / radius);
                }
            }
        }
    }

    fn accept(x: &Vector, r: &Vector, it: usize, out: &mut Estimate) -> Result<bool> {
        let mut error = [0_f64; 2];
        for (i, &v) in r.iter().enumerate() {
            if !v.is_finite() || !x[i].is_finite() {
                return Err("nonfinite state".into());
            }
            let k = (i % 4) / 2;
            error[k] = error[k].max(v.abs());
        }
        if error[0] > 1e-7 || error[1] > 1e-8 {
            return Ok(false);
        }
        let mut maxima = [0_f64; 2];
        for (i, v) in x.as_chunks::<2>().0.iter().enumerate() {
            maxima[i % 2] = maxima[i % 2].max(v[0].hypot(v[1]));
        }
        if maxima[0] > 0.05 || maxima[1] > 0.05 {
            return Err("displacement above 50 mm or slope above 0.05 rad".into());
        }
        out.max_residual_n = out.max_residual_n.max(error[0]);
        out.max_moment_residual_nm = out.max_moment_residual_nm.max(error[1]);
        out.max_displacement_um = out.max_displacement_um.max(maxima[0] * 1e6);
        out.max_slope_rad = out.max_slope_rad.max(maxima[1]);
        out.max_iterations = out.max_iterations.max(it);
        Ok(true)
    }

    pub fn equilibrate(&self, z: &mut State, bow: &[C; N], out: &mut Estimate) -> Result<()> {
        let f = self.force(&[C::default(); 6], bow, C(1., 0.), 0., 0.);
        z.x = solve(self.k, f)?;
        for it in 1..=24 {
            let mut a = self.k;
            let mut r: Vector =
                from_fn(|i| self.k[i].iter().zip(z.x).fold(-f[i], |s, (a, x)| s + a * x));
            self.contacts(&z.x, &mut r, &mut a, 1.);
            if Self::accept(&z.x, &r, it, out)? {
                return Ok(());
            }
            let dx = solve(a, r)?;
            for (v, d) in z.x.iter_mut().zip(dx) {
                *v -= d;
            }
        }
        Err("duplex static contact equilibrium did not converge".into())
    }

    pub fn restart(&self, z: &mut State, f: Vector, w: f64) -> Result<()> {
        let mut r = f.map(|x| -x);
        for (i, value) in r.iter_mut().enumerate() {
            for j in 0..N {
                *value += self.k[i][j] * z.x[j] + (self.d[i][j] + w * self.g[i][j]) * z.v[j];
            }
        }
        let mut scratch = ZERO;
        self.contacts(&z.x, &mut r, &mut scratch, 0.);
        z.a = solve(self.m, r.map(|x| -x))?;
        Ok(())
    }

    pub fn step(
        &self,
        z: &mut State,
        f: Vector,
        w: f64,
        dt: f64,
        out: &mut Estimate,
    ) -> Result<()> {
        let gamma = 0.5 * dt;
        let beta = gamma * gamma;
        let xp: Vector = from_fn(|i| z.x[i] + dt * z.v[i] + beta * z.a[i]);
        let vp: Vector = from_fn(|i| z.v[i] + gamma * z.a[i]);
        let mut a = ZERO;
        let mut b = f.map(|x| -x);
        for i in 0..N {
            for j in i.saturating_sub(7)..(i + 8).min(N) {
                let d = self.d[i][j] + w * self.g[i][j];
                a[i][j] = self.m[i][j] + gamma * d + beta * self.k[i][j];
                b[i] += self.k[i][j] * xp[j] + d * vp[j];
            }
        }
        // Average-acceleration predictor with an exact contact tangent.
        // z.a is seeded by the previous endpoint, never accepted uncorrected.
        for it in 1..=18 {
            z.x = from_fn(|i| xp[i] + beta * z.a[i]);
            let mut r = b;
            for (i, v) in r.iter_mut().enumerate() {
                for j in i.saturating_sub(7)..(i + 8).min(N) {
                    *v += a[i][j] * z.a[j];
                }
            }
            let mut tangent = a;
            self.contacts(&z.x, &mut r, &mut tangent, beta);
            if it > 1 && Self::accept(&z.x, &r, it, out)? {
                z.v = from_fn(|i| vp[i] + gamma * z.a[i]);
                return Ok(());
            }
            let correction = solve(tangent, r)?;
            for (acc, delta) in z.a.iter_mut().zip(correction) {
                *acc -= delta;
            }
        }
        Err("duplex contact iteration limit at 18 corrections".into())
    }
}
