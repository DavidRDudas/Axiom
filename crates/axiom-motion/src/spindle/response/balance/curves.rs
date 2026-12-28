//! Global response curves from isolated load increments. The reference
//! for a trial may precede a change of the underlying balance state.
use super::{C, Qr, Result, Vector, angle, bridge::Mode, product, qr::norm, sweep::Sample, valid};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Convention {
    Lead,
    Lag,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Basis {
    pub constant: bool,
    pub modes: Vec<Mode>,
    /// Ridge penalty on response coefficients after column normalization.
    pub ridge: f64,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Reference {
    pub rpm: f64,
    pub readings: Vec<Sample>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Trial {
    /// Index of the contemporaneous no-trial record, also specifies rpm.
    pub reference: usize,
    pub addition: Vector,
    pub readings: Vec<Sample>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Plane {
    pub label: String,
    pub basis: Basis,
    pub conjugate: bool,
    pub trials: Vec<Trial>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Target {
    pub id: String,
    pub rpm: f64,
    pub weights: Vec<Vector>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Curves {
    pub machine_id: String,
    pub sensor_unit: String,
    pub weight_unit: String,
    pub convention: Convention,
    pub separation_rpm: f64,
    pub max_extension_rpm: f64,
    pub references: Vec<Reference>,
    /// Indices of records describing the rotor before the new additions.
    pub rotor_indices: Vec<usize>,
    pub rotor_basis: Basis,
    pub planes: Vec<Plane>,
    pub targets: Vec<Target>,
}

#[derive(Debug, Serialize)]
pub struct Calibration {
    pub label: String,
    pub rpm_span: [f64; 2],
    pub observations: usize,
    pub terms: usize,
    pub independence: Vec<f64>,
    pub coefficients: Vec<Vec<Vector>>,
    pub fit_rms: Vec<f64>,
}
#[derive(Debug, Serialize)]
pub struct Reading {
    pub rotor: Vector,
    pub increments: Vec<Vector>,
    pub magnitude: f64,
    pub phase_deg: Option<f64>,
    pub reading_radius: f64,
    pub phase_half_width_deg: f64,
}
#[derive(Debug, Serialize)]
pub struct Forecast {
    pub id: String,
    pub rpm: f64,
    pub nearest_training_rpm_distance: f64,
    pub extension_rpm: Vec<f64>,
    pub outside_weight_range: Vec<bool>,
    pub absolute_reading_gain: f64,
    pub probes: Vec<Reading>,
}
#[derive(Debug, Serialize)]
pub struct Report {
    pub fixed_speed: bool,
    pub calibration: Vec<Calibration>,
    pub forecasts: Vec<Forecast>,
}

fn conj(z: C) -> C {
    C(z.0, -z.1)
}
fn label(s: &str) -> bool {
    !s.trim().is_empty() && s.len() <= 80 && !s.chars().any(char::is_control)
}
fn validate(samples: &[Sample], n: usize) -> Result<()> {
    if samples.len() != n {
        return Err("inconsistent probe order or count".into());
    }
    for p in samples {
        p.value.value()?;
        if !valid(p.radius, 0., 1e7) {
            return Err("invalid absolute reading radius".into());
        }
    }
    Ok(())
}
impl Basis {
    fn check(&self, fixed: bool) -> Result<()> {
        if !valid(self.ridge, 0., 10.)
            || self.modes.len() > 6
            || (fixed && (!self.constant || !self.modes.is_empty()))
            || (!fixed && self.modes.is_empty())
            || self
                .modes
                .iter()
                .any(|m| !valid(m.rpm, 0.01, 1e6) || !valid(m.damping_ratio, 1e-5, 2.))
        {
            return Err("need 1..6 valid modes per speed curve or a constant at one speed".into());
        }
        Ok(())
    }
    fn row(&self, rpm: f64, phase: Convention, w: C, asymmetric: bool) -> Vec<C> {
        let mut columns = Vec::new();
        if self.constant {
            columns.push(C(1., 0.));
        }
        for m in &self.modes {
            let r = rpm / m.rpm;
            let h = C(r * r, 0.) / C(1. - r * r, 2. * m.damping_ratio * r);
            columns.push(match phase {
                Convention::Lead => h,
                Convention::Lag => conj(h),
            });
        }
        let mut x: Vec<_> = columns.iter().map(|&a| a * w).collect();
        if asymmetric {
            x.extend(columns.iter().map(|&a| a * conj(w)));
        }
        x
    }
}

// One row is a raw reference or the difference of a trial and its
// reference. Preserve indices so shared reading errors cancel exactly.
struct Row {
    rpm: f64,
    x: Vec<C>,
    positive: usize,
    negative: Option<usize>,
}
struct Fit {
    report: Calibration,
    indices: Vec<(usize, Option<usize>)>,
    columns: Vec<Vec<C>>,
    coefficients: Vec<Vec<C>>,
}
impl Fit {
    fn new(label: &str, rows: Vec<Row>, raw: &[&[Sample]], ridge: f64) -> Result<Self> {
        let mut design: Vec<_> = rows.iter().map(|r| r.x.clone()).collect();
        // Test the measured design before adding the ridge rows.
        let observed = Qr::limited(&design, 14).map_err(|e| format!("{label}: {e}"))?;
        let terms = design[0].len();
        let independence = observed.independence.clone();
        let qr = if ridge == 0. {
            observed
        } else {
            for i in 0..terms {
                let mut penalty = vec![C::default(); terms];
                let column = rows.iter().map(|r| r.x[i]).collect::<Vec<_>>();
                penalty[i] = C(ridge.sqrt() * norm(&column), 0.);
                design.push(penalty);
            }
            Qr::limited(&design, 14)?
        };
        let mut coefficients = Vec::new();
        let mut fit_rms = Vec::new();
        for j in 0..raw[0].len() {
            let mut rhs = vec![C::default(); design.len()];
            for (z, r) in rhs.iter_mut().zip(&rows) {
                *z = raw[r.positive][j].value.value()?;
                if let Some(k) = r.negative {
                    *z -= raw[k][j].value.value()?;
                }
            }
            let c = qr.solve(&rhs);
            let err = rows
                .iter()
                .zip(&rhs)
                .map(|(r, &z)| (product(&r.x, &c) - z).norm2())
                .sum::<f64>();
            fit_rms.push((err / rows.len() as f64).sqrt());
            coefficients.push(c);
        }
        let columns = (0..rows.len())
            .map(|i| {
                let mut unit = vec![C::default(); design.len()];
                unit[i] = C(1., 0.);
                qr.solve(&unit)
            })
            .collect();
        let lo = rows.iter().map(|r| r.rpm).fold(f64::INFINITY, f64::min);
        let hi = rows.iter().map(|r| r.rpm).fold(0., f64::max);
        let report = Calibration {
            label: label.into(),
            rpm_span: [lo, hi],
            observations: rows.len(),
            terms,
            independence,
            fit_rms,
            coefficients: coefficients
                .iter()
                .map(|c| c.iter().copied().map(Vector::from).collect())
                .collect(),
        };
        Ok(Self {
            report,
            columns,
            indices: rows.iter().map(|r| (r.positive, r.negative)).collect(),
            coefficients,
        })
    }
    fn apply(&self, x: &[C], gains: &mut [C]) -> Vec<C> {
        for (&(pos, neg), col) in self.indices.iter().zip(&self.columns) {
            let h = product(x, col);
            gains[pos] += h;
            if let Some(k) = neg {
                gains[k] -= h;
            }
        }
        self.coefficients.iter().map(|c| product(x, c)).collect()
    }
}
impl Curves {
    pub fn analyze(&self) -> Result<Report> {
        let n = self.references.first().map_or(0, |r| r.readings.len());
        if ![&self.machine_id, &self.sensor_unit, &self.weight_unit]
            .iter()
            .all(|s| label(s))
            || !(1..=8).contains(&n)
            || !(2..=3).contains(&self.planes.len())
            || !(1..=128).contains(&self.references.len())
            || !(1..=128).contains(&self.targets.len())
            || self.rotor_indices.len() > self.references.len()
            || !valid(self.separation_rpm, 0., 1e6)
            || !valid(self.max_extension_rpm, 0., 1e6)
        {
            return Err(
                "require labels, 2..3 planes, 1..8 probes and 1..128 references and targets".into(),
            );
        }
        let fixed = self.separation_rpm == 0.;
        let mut raw = Vec::new();
        for r in &self.references {
            validate(&r.readings, n)?;
            if !valid(r.rpm, 0.01, 1e6)
                || (fixed && (r.rpm != self.references[0].rpm || self.max_extension_rpm != 0.))
            {
                return Err("zero separation is only for one fixed speed".into());
            }
            raw.push(r.readings.as_slice());
        }
        self.rotor_basis.check(fixed)?;
        let mut used = BTreeSet::new();
        let mut rows = Vec::new();
        for &i in &self.rotor_indices {
            if !used.insert(i) || i >= raw.len() {
                return Err("duplicate or invalid rotor reference".into());
            }
            let rpm = self.references[i].rpm;
            rows.push(Row {
                rpm,
                x: self.rotor_basis.row(rpm, self.convention, C(1., 0.), false),
                positive: i,
                negative: None,
            });
        }
        let mut fits = vec![Fit::new("rotor", rows, &raw, self.rotor_basis.ridge)?];
        let mut labels = BTreeSet::from(["rotor"]);
        let mut limits = Vec::new();
        for plane in &self.planes {
            if !label(&plane.label)
                || !labels.insert(&plane.label)
                || plane.trials.len() > 128
                || raw.len() + plane.trials.len() > 384
            {
                return Err(
                    "require distinct plane names and at most 128 trials each, 384 total readings"
                        .into(),
                );
            }
            plane.basis.check(fixed)?;
            let mut rows = Vec::new();
            let mut limit = 0_f64;
            for t in &plane.trials {
                let Some(r) = self.references.get(t.reference) else {
                    return Err("unknown trial reference".into());
                };
                used.insert(t.reference);
                validate(&t.readings, n)?;
                let w = t.addition.value()?;
                if w.abs() == 0. {
                    return Err("empty isolated trial".into());
                }
                limit = limit.max(w.abs());
                rows.push(Row {
                    rpm: r.rpm,
                    x: plane.basis.row(r.rpm, self.convention, w, plane.conjugate),
                    positive: raw.len(),
                    negative: Some(t.reference),
                });
                raw.push(&t.readings);
            }
            fits.push(Fit::new(&plane.label, rows, &raw, plane.basis.ridge)?);
            limits.push(limit);
        }
        if used.len() != self.references.len() {
            return Err("unassigned calibration record".into());
        }
        if !fixed
            && fits
                .iter()
                .any(|f| f.report.rpm_span[0] == f.report.rpm_span[1])
        {
            return Err("need multiple speeds for every independent response".into());
        }
        let mut ids = BTreeSet::new();
        let mut forecasts = Vec::new();
        for t in &self.targets {
            let rpm = t.rpm;
            if !valid(rpm, 0.01, 1e6)
                || !label(&t.id)
                || !ids.insert(&t.id)
                || t.weights.len() != self.planes.len()
                || t.weights.iter().filter(|w| w.magnitude > 0.).count() < 2
            {
                return Err(
                    "unique IDs and a combined load on at least two planes are required".into(),
                );
            }
            let distance = self
                .references
                .iter()
                .map(|r| (rpm - r.rpm).abs())
                .fold(f64::INFINITY, f64::min);
            let extension: Vec<_> = fits
                .iter()
                .map(|f| {
                    let [a, b] = f.report.rpm_span;
                    (rpm - rpm.clamp(a, b)).abs()
                })
                .collect();
            if distance < self.separation_rpm
                || extension.iter().any(|&e| e > self.max_extension_rpm)
            {
                return Err(
                    "speed overlaps calibration or exceeds a source extension budget".into(),
                );
            }
            let mut gains = vec![C::default(); raw.len()];
            let base = fits[0].apply(
                &self.rotor_basis.row(rpm, self.convention, C(1., 0.), false),
                &mut gains,
            );
            let mut terms = Vec::new();
            let mut outside = Vec::new();
            for (i, (p, w)) in self.planes.iter().zip(&t.weights).enumerate() {
                let row = p.basis.row(rpm, self.convention, w.value()?, p.conjugate);
                terms.push(fits[i + 1].apply(&row, &mut gains));
                outside.push(w.magnitude > limits[i] * (1. + 1e-12));
            }
            let mut probes = Vec::new();
            for (j, &b) in base.iter().enumerate() {
                let z = terms.iter().fold(b, |s, c| s + c[j]);
                let a = z.abs();
                let r = gains
                    .iter()
                    .zip(&raw)
                    .map(|(g, row)| g.abs() * row[j].radius)
                    .sum::<f64>();
                if !a.is_finite() || !r.is_finite() {
                    return Err("non-finite response".into());
                }
                let resolved = a > r && a > 1e-12;
                probes.push(Reading {
                    rotor: Vector::from(b),
                    increments: terms.iter().map(|c| Vector::from(c[j])).collect(),
                    magnitude: a,
                    phase_deg: resolved.then(|| angle(z)),
                    reading_radius: r,
                    phase_half_width_deg: if resolved {
                        (r / a).asin().to_degrees()
                    } else {
                        180.
                    },
                });
            }
            forecasts.push(Forecast {
                id: t.id.clone(),
                rpm,
                probes,
                nearest_training_rpm_distance: distance,
                extension_rpm: extension,
                outside_weight_range: outside,
                absolute_reading_gain: gains.iter().map(|g| g.abs()).sum(),
            });
        }
        Ok(Report {
            fixed_speed: fixed,
            calibration: fits.into_iter().map(|f| f.report).collect(),
            forecasts,
        })
    }
}
