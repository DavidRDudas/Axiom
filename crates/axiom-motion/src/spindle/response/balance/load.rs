//! First-harmonic, common bending mode with attached masses. Angle zero is
//! the shaft trigger. All trials share one speed, shaft datum and hole radius.
pub mod probe;
use super::{C, Qr, Result, Vector, product, valid};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Law {
    pub stiffness: f64,
    pub damping: f64,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Trial {
    pub masses_g: [Vector; 2],
    /// Absolute, slow-roll corrected 1x peak displacement in micrometres.
    pub readings: Vec<Vector>,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Target {
    pub id: String,
    pub rpm: f64,
    pub masses_g: [Vector; 2],
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    pub machine_id: String,
    pub probes: Vec<String>,
    pub reference_rpm: f64,
    pub radius_mm: f64,
    pub scale_g_mm: f64,
    pub mode_rpm: f64,
    pub modal_mass_g: f64,
    pub damping_ratio: f64,
    pub candidates: Vec<Law>,
    pub calibration: Vec<Trial>,
    pub targets: Vec<Target>,
}
#[derive(Debug, Serialize)]
pub struct Forecast {
    pub id: String,
    pub rpm: f64,
    pub mass_ratio: f64,
    pub resultant_g_mm: f64,
    pub modal_amplitude: f64,
    /// Local stiffness/mass frequency at the solution, not a sweep maximum.
    pub effective_mode_rpm: f64,
    pub effective_damping_ratio: f64,
    pub transfer: Vector,
    pub probes: Vec<Vector>,
    pub outside_trial_resultant: bool,
}
#[derive(Debug, Serialize)]
pub struct Estimate {
    pub law: Law,
    pub mass_folds: usize,
    pub cv_rms_um: f64,
    pub candidate_cv_rms_um: Vec<Option<f64>>,
    pub training_rms_um: f64,
    pub forecasts: Vec<Forecast>,
}

struct Response {
    row: Vec<C>,
    amplitude: f64,
    mass: f64,
    resultant: f64,
    stiffness: f64,
    loss: f64,
}

// Solve x |a + b x|^2 = force^2, x = squared normalized modal amplitude.
// Positive damping bounds every root. Check the cubic extrema before
// bisecting so a folded response is never silently assigned a branch.
fn harmonic(a: C, b: C, force: f64) -> Result<f64> {
    let f2 = force * force;
    if f2 == 0. || b.norm2() == 0. {
        return Ok(f2 / a.norm2());
    }
    let residual = |x: f64| x * (a + b * x).norm2() - f2;
    let p = 3. * b.norm2();
    let q = 2. * (a.0 * b.0 + a.1 * b.1);
    let disc = q * q - p * a.norm2();
    if q < 0. && disc >= 0. {
        let d = -q + disc.sqrt();
        let tol = f2 * 1e-10;
        if residual(a.norm2() / d) >= -tol && residual(d / p) <= tol {
            return Err("multiple harmonic roots near resonance, branch unresolved".into());
        }
    }
    let (mut lo, mut hi) = (0., f2 / (a.1 * a.1));
    for _ in 0..80 {
        let mid = 0.5 * (lo + hi);
        if residual(mid) < 0. {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    if residual(hi).abs() > 1e-8 * f2 {
        return Err("harmonic residual outside tolerance".into());
    }
    Ok(hi)
}

fn regress(
    rows: &[Vec<C>],
    readings: &[Vec<C>],
    levels: &[f64],
    omit: Option<f64>,
) -> Result<(Vec<Vec<C>>, f64)> {
    let keep = |i: usize| Some(levels[i]) != omit;
    let design: Vec<_> = (0..rows.len())
        .filter(|&i| keep(i))
        .map(|i| rows[i].clone())
        .collect();
    let qr = Qr::new(&design)?;
    let mut error = 0.;
    let mut coefficients = vec![];
    for j in 0..readings[0].len() {
        let rhs: Vec<_> = (0..rows.len())
            .filter(|&i| keep(i))
            .map(|i| readings[i][j])
            .collect();
        let fit = qr.solve(&rhs);
        for (i, row) in rows.iter().enumerate() {
            if omit.is_none() || !keep(i) {
                error += (product(row, &fit) - readings[i][j]).norm2();
            }
        }
        coefficients.push(fit);
    }
    Ok((coefficients, error))
}

impl Request {
    fn response(&self, masses: [Vector; 2], rpm: f64, law: Law) -> Result<Response> {
        let scale = self.radius_mm / self.scale_g_mm;
        let u = masses[0].value()? * scale;
        let v = masses[1].value()? * scale;
        let mass = (masses[0].magnitude + masses[1].magnitude) / self.modal_mass_g;
        let r = rpm / self.mode_rpm;
        if !valid(rpm, 1., 1e6) || !valid(r, 0.05, 3.) || mass > 0.1 || u.abs().max(v.abs()) > 10. {
            return Err("speed or added weight outside load model bounds".into());
        }
        let a = C(1. - (1. + mass) * r * r, 2. * self.damping_ratio * r);
        let b = C(law.stiffness, law.damping * r);
        let resultant = (u + v).abs();
        let x = harmonic(a, b, resultant * r * r)?;
        let stiffness = 1. + law.stiffness * x;
        let loss = 2. * self.damping_ratio + law.damping * x;
        if !valid(stiffness, 0.2, 5.) || loss > 2. {
            return Err("effective stiffness or loss outside load model bounds".into());
        }
        let h = C(r * r, 0.) / (a + b * x);
        // Each plane has a general real-linear angle mapping, retaining both
        // possible angle senses. Fit the residual background jointly.
        let row = vec![h, h * u, h * C(u.0, -u.1), h * v, h * C(v.0, -v.1)];
        Ok(Response {
            row,
            amplitude: x.sqrt(),
            mass,
            resultant: resultant * self.scale_g_mm,
            stiffness,
            loss,
        })
    }

    pub fn analyze(&self) -> Result<Estimate> {
        let label =
            |s: &str| !s.trim().is_empty() && s.len() <= 96 && !s.chars().any(char::is_control);
        let n = self.probes.len();
        if !label(&self.machine_id)
            || !(1..=8).contains(&n)
            || self.probes.iter().any(|s| !label(s))
            || self.probes.iter().collect::<BTreeSet<_>>().len() != n
            || !valid(self.mode_rpm, 1., 1e6)
            || !valid(self.modal_mass_g, 1., 1e9)
            || !valid(self.radius_mm, 0.01, 1e4)
            || !valid(self.scale_g_mm, 1e-4, 1e7)
            || !valid(self.damping_ratio, 0.002, 0.5)
            || !(1..=32).contains(&self.candidates.len())
            || !(1..=128).contains(&self.targets.len())
            || !(7..=128).contains(&self.calibration.len())
        {
            return Err("invalid load study, modal data or work budget".into());
        }
        let mut levels = vec![];
        let mut readings = vec![];
        let mut baseline = 0;
        for trial in &self.calibration {
            let [u, v] = trial.masses_g;
            u.value()?;
            v.value()?;
            if u.magnitude * v.magnitude > 0. || trial.readings.len() != n {
                return Err("expected isolated calibration and one reading per probe".into());
            }
            let level = u.magnitude + v.magnitude;
            baseline += usize::from(level == 0.);
            levels.push(level);
            readings.push(
                trial
                    .readings
                    .iter()
                    .map(|z| z.value())
                    .collect::<Result<Vec<_>>>()?,
            );
        }
        let mut folds: Vec<_> = levels.iter().copied().filter(|x| *x > 0.).collect();
        folds.sort_by(f64::total_cmp);
        folds.dedup();
        if baseline != 1 || !(3..=24).contains(&folds.len()) {
            return Err("need one baseline and 3..24 distinct isolated mass levels".into());
        }
        let dof = n * (levels.len() - 1);
        let mut scores = vec![];
        let mut best = None;
        let mut minimum = f64::INFINITY;
        for &law in &self.candidates {
            if !valid(law.stiffness, -0.1, 0.1) || !valid(law.damping, 0., 0.1) {
                return Err("invalid load law".into());
            }
            let rows = self
                .calibration
                .iter()
                .map(|t| {
                    self.response(t.masses_g, self.reference_rpm, law)
                        .map(|r| r.row)
                })
                .collect::<Result<Vec<_>>>();
            let Ok(rows) = rows else {
                scores.push(None);
                continue;
            };
            let mut ss = 0.;
            for &level in &folds {
                ss += regress(&rows, &readings, &levels, Some(level))?.1;
            }
            let score = (ss / dof as f64).sqrt();
            scores.push(Some(score));
            if score < minimum {
                minimum = score;
                best = Some((law, rows));
            }
        }
        let (law, rows) = best.ok_or("no unique admissible calibration response")?;
        let (fit, ss) = regress(&rows, &readings, &levels, None)?;
        let mut forecasts = vec![];
        let mut ids = BTreeSet::new();
        for t in &self.targets {
            if !label(&t.id) || !ids.insert(&t.id) || t.masses_g.iter().any(|m| m.magnitude <= 0.) {
                return Err("need a unique target id and positive masses on both disks".into());
            }
            let r = self
                .response(t.masses_g, t.rpm, law)
                .map_err(|e| format!("{}: {e}", t.id))?;
            let probes: Vec<_> = fit
                .iter()
                .map(|f| Vector::from(product(&r.row, f)))
                .collect();
            if probes.iter().any(|z| !z.magnitude.is_finite()) {
                return Err("nonfinite load forecast".into());
            }
            forecasts.push(Forecast {
                id: t.id.clone(),
                rpm: t.rpm,
                mass_ratio: r.mass,
                resultant_g_mm: r.resultant,
                effective_mode_rpm: self.mode_rpm * (r.stiffness / (1. + r.mass)).sqrt(),
                effective_damping_ratio: r.loss / (2. * (r.stiffness * (1. + r.mass)).sqrt()),
                modal_amplitude: r.amplitude,
                transfer: Vector::from(r.row[0]),
                probes,
                outside_trial_resultant: r.resultant
                    > folds[folds.len() - 1] * self.radius_mm * (1. + 1e-12),
            });
        }
        Ok(Estimate {
            law,
            mass_folds: folds.len(),
            cv_rms_um: minimum,
            candidate_cv_rms_um: scores,
            training_rms_um: (ss / (levels.len() * n) as f64).sqrt(),
            forecasts,
        })
    }
}
