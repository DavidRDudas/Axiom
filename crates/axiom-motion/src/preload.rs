//! Same-product, different-lot forecasts from prior installation tests.
use super::Result;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Procedure {
    SnugSteel,
    Skidmore,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Forecast {
    pub assembly: String,
    pub reference_lot: String,
    pub target_lot: String,
    pub procedure: Procedure,
    /// Increasing [weeks outdoors before final installation, group mean in kN].
    pub history: Vec<[f64; 2]>,
    pub weeks: Vec<f64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub other_lots: Vec<History>,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct History {
    pub id: String,
    pub history: Vec<[f64; 2]>,
}

#[derive(Serialize)]
pub struct Point {
    pub weeks: f64,
    pub preload_kn: f64,
    pub fresh_kn: f64,
    pub interpolated_kn: f64,
    pub lot_span_kn: [f64; 2],
}

#[derive(Serialize)]
pub struct Prediction {
    pub lots: usize,
    pub log_slope_per_week: f64,
    pub intercept_kn: f64,
    pub estimates: Vec<Point>,
    pub warnings: Vec<&'static str>,
}

impl Forecast {
    pub fn predict(&self) -> Result<Prediction> {
        fn label(s: &str) -> bool {
            !s.is_empty()
                && s.len() <= 96
                && s.trim() == s
                && s.bytes().all(|b| b.is_ascii_graphic() || b == b' ')
        }
        if !label(&self.reference_lot)
            || !label(&self.target_lot)
            || !label(&self.assembly)
            || self.reference_lot.eq_ignore_ascii_case(&self.target_lot)
        {
            return Err("use an assembly description and two distinct lot IDs".into());
        }
        let h = &self.history;
        if !(3..=128).contains(&h.len())
            || h[0][0] != 0.
            || h.iter()
                .any(|[t, f]| !(0.0..=520.).contains(t) || !(0.001..=1e6).contains(f))
            || h.windows(2).any(|w| w[1][0] - w[0][0] < 1e-6)
        {
            return Err("history requires 3 to 128 increasing [weeks, positive kN] rows starting at zero weeks".into());
        }
        if !(1..=128).contains(&self.weeks.len())
            || self
                .weeks
                .iter()
                .any(|t| !(0.0..=h[h.len() - 1][0]).contains(t))
        {
            return Err("request 1 to 128 exposure times within reference support".into());
        }
        if self.other_lots.len() > 15 {
            return Err("at most 16 lots per procedure".into());
        }
        let mut ids = std::collections::BTreeSet::from([
            self.target_lot.to_ascii_lowercase(),
            self.reference_lot.to_ascii_lowercase(),
        ]);
        let mut histories = vec![h];
        for lot in &self.other_lots {
            if !label(&lot.id)
                || !ids.insert(lot.id.to_ascii_lowercase())
                || lot.history.len() != h.len()
                || lot
                    .history
                    .iter()
                    .zip(h)
                    .any(|(p, v)| p[0] != v[0] || !(0.001..=1e6).contains(&p[1]))
            {
                return Err("use independent lot IDs and the same exposure grid for every positive kN history".into());
            }
            histories.push(&lot.history);
        }
        histories.sort_by(|a, b| {
            a.iter()
                .zip(b.iter())
                .map(|(u, v)| u[1].total_cmp(&v[1]))
                .find(|v| !v.is_eq())
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        let lots = histories.len();
        let mut pooled = h.clone();
        if lots > 1 {
            for (i, p) in pooled.iter_mut().enumerate() {
                p[1] = (histories.iter().map(|v| v[i][1].ln()).sum::<f64>() / lots as f64).exp();
            }
        }
        let h = &pooled;
        let count = h.len() as f64;
        let center = h.iter().map(|p| p[0]).sum::<f64>() / count;
        let log_center = h.iter().map(|p| p[1].ln()).sum::<f64>() / count;
        let variance = h.iter().map(|p| (p[0] - center).powi(2)).sum::<f64>();
        let slope = h
            .iter()
            .map(|p| (p[0] - center) * (p[1].ln() - log_center))
            .sum::<f64>()
            / variance;
        let b = slope.min(0.);
        let a = log_center - b * center;
        let estimates = self
            .weeks
            .iter()
            .map(|&t| {
                let i = h.partition_point(|v| v[0] < t).max(1);
                let ([x, y], [u, v]) = (h[i - 1], h[i]);
                let mut span = [f64::INFINITY, 0_f64];
                for history in &histories {
                    let lo = history[i - 1][1];
                    let value = lo + (history[i][1] - lo) * ((t - x) / (u - x));
                    span = [span[0].min(value), span[1].max(value)];
                }
                Point {
                    lot_span_kn: span,
                    weeks: t,
                    preload_kn: (a + b * t).exp(),
                    fresh_kn: h[0][1],
                    interpolated_kn: y + (v - y) * ((t - x) / (u - x)),
                }
            })
            .collect();
        let mut warnings = vec![
            "SAME_PRODUCT_AND_PROCEDURE_REQUIRED",
            "GROUP_MEAN_ONLY",
            "PRE_INSTALLATION_EXPOSURE",
        ];
        if slope > 0. {
            warnings.push("POSITIVE_TREND_CLAMPED");
        }
        Ok(Prediction {
            lots,
            log_slope_per_week: b,
            intercept_kn: a.exp(),
            estimates,
            warnings,
        })
    }
}
