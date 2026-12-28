//! Multi-speed inverse problem on the unloaded linear beam. All six
//! unknowns are complex and share one shaft-angle reference.
use super::beam::N;
use super::{
    Beam, C, Coefficients, DISK, Duplex, Harmonic, PI, Result, Sources, Unbalance, from_fn,
    harmonic, polar, valid,
};
use crate::spindle::response::{Matrix, balance::Qr};
use serde::Serialize;

#[derive(Debug, Serialize)]
pub struct Influence {
    pub rpm: f64,
    /// First index is the probe, second is the excitation plane.
    pub um_per_g_mm: [[[f64; 2]; 2]; 2],
    pub um_per_um_bow: [[[f64; 2]; 2]; 2],
}

#[derive(Debug, Serialize)]
pub struct Calibration {
    pub residual: [Unbalance; 2],
    pub bow: [Harmonic; 2],
    pub runout: [Harmonic; 2],
    pub influence: Vec<Influence>,
    pub fit_rms_um: f64,
    pub max_mismatch_um: f64,
    pub independent_fractions: Vec<f64>,
    pub gain_per_um: Vec<f64>,
    pub max_balance_residual: f64,
}

fn observation(z: C) -> Harmonic {
    Harmonic {
        peak_um: z.abs(),
        phase_deg: if z.abs() < 1e-12 {
            0.
        } else {
            z.1.atan2(z.0).to_degrees()
        },
    }
}

impl Beam<'_> {
    fn response(&self, w: f64, c: &Coefficients) -> Result<([C; 2], f64)> {
        let mut matrix = Matrix::new(N);
        for i in 0..N {
            for j in i.saturating_sub(7)..(i + 8).min(N) {
                matrix.directed(
                    i,
                    j,
                    C(
                        self.k[i][j] - w * w * self.m[i][j],
                        w * (self.d[i][j] + w * self.g[i][j]),
                    ),
                );
            }
        }
        let mut f = self.bow_load(c);
        for (i, &p) in DISK.iter().enumerate() {
            f[p] += c[i] * (w * w * 1e-6);
        }
        for p in (0..N).step_by(4) {
            f[p + 1] = f[p] * C(0., -1.);
        }
        let (x, error) = matrix.solve(f.to_vec())?;
        Ok((from_fn(|i| x[DISK[i]] * 1e6 + c[4 + i]), error))
    }
}

impl Duplex {
    /// Steady 1× X readings without the trial weights. Intended for
    /// reproducible calibration checks and linear response comparisons.
    pub fn baseline(&self, rpm: f64) -> Result<[Harmonic; 2]> {
        if !valid(rpm, 60., 120000.) || self.bearings.iter().any(|b| b.radial.hertz_n_mm15 != 0.) {
            return Err("baseline requires a valid speed and linear supports".into());
        }
        let (c, _) = self.identify()?;
        Ok(Beam::new(self, false)?
            .response(rpm * PI / 30., &c)?
            .0
            .map(observation))
    }

    pub(super) fn identify(&self) -> Result<(Coefficients, Option<Calibration>)> {
        let mut c = [C::default(); 6];
        let obs = match &self.sources {
            Sources::Known {
                residual,
                bow,
                runout,
            } => {
                for i in 0..2 {
                    let v = residual[i];
                    if !valid(v.g_mm, 0., 1e7) || !valid(v.phase_deg, -360., 360.) {
                        return Err("invalid residual magnitude or angle".into());
                    }
                    c[i] = polar(v.g_mm, v.phase_deg);
                    c[i + 2] = harmonic(bow[i])?;
                    c[i + 4] = harmonic(runout[i])?;
                }
                return Ok((c, None));
            }
            Sources::Identify { observations } => observations,
        };
        if !(4..=64).contains(&obs.len())
            || obs.windows(2).any(|p| p[1].rpm <= p[0].rpm)
            || obs.iter().any(|o| !valid(o.rpm, 60., 120000.))
        {
            return Err("need 4..64 increasing baseline speeds in 60..120000 rpm".into());
        }
        if self.bearings.iter().any(|b| b.radial.hertz_n_mm15 != 0.) {
            return Err(
                "identification requires linear mounts. Hertz contact prevents superposition"
                    .into(),
            );
        }
        let beam = Beam::new(self, false)?;
        let mut rows = Vec::new();
        let mut target = Vec::new();
        let mut influence = Vec::new();
        let mut max_balance_residual = 0_f64;
        for o in obs {
            let mut columns = [[C::default(); 2]; 4];
            for (j, col) in columns.iter_mut().enumerate() {
                let mut unit = [C::default(); 6];
                unit[j] = C(1., 0.);
                let (x, res) = beam.response(o.rpm * PI / 30., &unit)?;
                max_balance_residual = max_balance_residual.max(res);
                *col = x;
            }
            let block = |offset: usize| {
                from_fn(|i| {
                    from_fn(|j: usize| {
                        let z = columns[offset + j][i];
                        [z.0, z.1]
                    })
                })
            };
            influence.push(Influence {
                rpm: o.rpm,
                um_per_g_mm: block(0),
                um_per_um_bow: block(2),
            });
            for i in 0..2 {
                let mut row = vec![C::default(); 6];
                for j in 0..4 {
                    row[j] = columns[j][i];
                }
                row[4 + i] = C(1., 0.);
                rows.push(row);
                target.push(harmonic(o.probe_x[i])?);
            }
        }
        let qr = Qr::new(&rows)?;
        if qr.independence.iter().any(|&x| x < 1e-5) {
            return Err(
                "poor separation of bow, imbalance and probe error across these speeds".into(),
            );
        }
        c.copy_from_slice(&qr.solve(&target));
        if c.iter()
            .enumerate()
            .any(|(i, z)| !valid(z.abs(), 0., if i < 2 { 1e7 } else { 1e5 }))
        {
            return Err("fitted source outside duplex range".into());
        }
        let mut sum = 0.;
        let mut max = 0_f64;
        for (r, &t) in rows.iter().zip(&target) {
            let e = r.iter().zip(c).fold(-t, |s, (a, b)| s + *a * b).abs();
            sum += e * e;
            max = max.max(e);
        }
        let fit = Calibration {
            residual: from_fn(|i| Unbalance {
                g_mm: c[i].abs(),
                phase_deg: observation(c[i]).phase_deg,
            }),
            bow: from_fn(|i| observation(c[2 + i])),
            runout: from_fn(|i| observation(c[4 + i])),
            fit_rms_um: (sum / target.len() as f64).sqrt(),
            max_mismatch_um: max,
            independent_fractions: qr.independence,
            gain_per_um: qr.gain,
            max_balance_residual,
            influence,
        };
        Ok((c, Some(fit)))
    }
}
