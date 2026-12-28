//! Optional common installation response, selected independently per probe.
use super::{C, Forecast, Law, Request, Result, Vector, product, regress};
use serde::Serialize;

#[derive(Debug, Serialize)]
pub struct Adjustment {
    pub width_g: Option<f64>,
    pub unadjusted_cv_mae_um: f64,
    pub cv_mae_um: f64,
    pub training_mean_bias_um: f64,
}
#[derive(Debug, Serialize)]
pub struct Estimate {
    pub law: Law,
    pub mass_folds: usize,
    pub probe_fits: Vec<Adjustment>,
    pub forecasts: Vec<Forecast>,
}

fn extend(row: &mut Vec<C>, grams: f64, width: Option<f64>) {
    if let Some(w) = width {
        let z = grams / w;
        row.push(row[0] * (z * (1. - z).exp()));
    }
}

fn cv(rows: &[Vec<C>], readings: &[Vec<C>], levels: &[f64], folds: &[f64]) -> Result<Vec<f64>> {
    let mut errors = vec![0.; readings[0].len()];
    for &held in folds {
        let (fit, _) = regress(rows, readings, levels, Some(held))?;
        for (i, row) in rows.iter().enumerate().filter(|(i, _)| levels[*i] == held) {
            for (j, c) in fit.iter().enumerate() {
                errors[j] += (product(row, c) - readings[i][j]).abs();
            }
        }
    }
    for e in &mut errors {
        *e /= (levels.len() - 1) as f64;
    }
    Ok(errors)
}

impl Request {
    pub fn analyze_probes(&self) -> Result<Estimate> {
        let base = self.analyze()?;
        let mut rows = vec![];
        let mut levels = vec![];
        let mut readings = vec![];
        for t in &self.calibration {
            levels.push(t.masses_g[0].magnitude + t.masses_g[1].magnitude);
            rows.push(self.response(t.masses_g, self.reference_rpm, base.law)?.row);
            readings.push(
                t.readings
                    .iter()
                    .map(|z| z.value())
                    .collect::<Result<Vec<_>>>()?,
            );
        }
        let mut folds: Vec<_> = levels.iter().copied().filter(|x| *x > 0.).collect();
        folds.sort_by(f64::total_cmp);
        folds.dedup();
        let scores = cv(&rows, &readings, &levels, &folds)?;
        let mut probe_fits: Vec<_> = scores
            .iter()
            .map(|&score| Adjustment {
                width_g: None,
                unadjusted_cv_mae_um: score,
                cv_mae_um: score,
                training_mean_bias_um: 0.,
            })
            .collect();
        let (mut fit, _) = regress(&rows, &readings, &levels, None)?;
        for frac in [0.125, 0.25, 0.5] {
            let width = frac * folds[folds.len() - 1];
            let mut augmented = rows.clone();
            for (row, &g) in augmented.iter_mut().zip(&levels) {
                extend(row, g, Some(width));
            }
            // A rank-deficient optional basis cannot justify a correction.
            let Ok(errors) = cv(&augmented, &readings, &levels, &folds) else {
                continue;
            };
            let (trial, _) = regress(&augmented, &readings, &levels, None)?;
            for (j, adj) in probe_fits.iter_mut().enumerate() {
                if errors[j] + 1e-12 < (0.9 * scores[j]).min(adj.cv_mae_um) {
                    adj.width_g = Some(width);
                    adj.cv_mae_um = errors[j];
                    fit[j].clone_from(&trial[j]);
                }
            }
        }
        for (j, adj) in probe_fits.iter_mut().enumerate() {
            for (i, r) in rows.iter().enumerate() {
                let mut row = r.clone();
                extend(&mut row, levels[i], adj.width_g);
                adj.training_mean_bias_um +=
                    (product(&row, &fit[j]).abs() - readings[i][j].abs()) / rows.len() as f64;
            }
        }
        let mut forecasts = base.forecasts;
        for (t, out) in self.targets.iter().zip(&mut forecasts) {
            let r = self.response(t.masses_g, t.rpm, base.law)?;
            for (j, adj) in probe_fits.iter().enumerate() {
                if adj.width_g.is_some() {
                    let mut row = r.row.clone();
                    extend(
                        &mut row,
                        t.masses_g[0].magnitude.max(t.masses_g[1].magnitude),
                        adj.width_g,
                    );
                    out.probes[j] = Vector::from(product(&row, &fit[j]));
                    if !out.probes[j].magnitude.is_finite() {
                        return Err("nonfinite probe forecast".into());
                    }
                }
            }
        }
        Ok(Estimate {
            law: base.law,
            mass_folds: base.mass_folds,
            probe_fits,
            forecasts,
        })
    }
}
