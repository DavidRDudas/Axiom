//! Synchronous displacements due to isolated additions, after vector subtraction
//! of the contemporaneous baseline. One calibration across all target speeds.
use super::{C, Qr, Result, Vector, angle, product, valid};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    Auto,
    Lead,
    Lag,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Rotation {
    Infer,
    Same,
    Opposite,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Trial {
    pub rpm: f64,
    pub addition: Vector,
    pub readings: Vec<Vector>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Disk {
    pub label: String,
    pub rotation: Rotation,
    pub trials: Vec<Trial>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Target {
    pub id: String,
    pub rpm: f64,
    pub weights: [Vector; 2],
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    pub machine_id: String,
    pub probes: Vec<String>,
    pub phase: Phase,
    pub mode_rpm: Vec<f64>,
    pub damping_ratios: Vec<f64>,
    pub separation_rpm: f64,
    pub max_extension_rpm: f64,
    pub disks: [Disk; 2],
    pub targets: Vec<Target>,
}
#[derive(Debug, Serialize)]
pub struct AngleEvidence {
    pub rotation: Option<Rotation>,
    pub declared: bool,
    pub pairs: usize,
    pub same_error: Option<f64>,
    pub opposite_error: Option<f64>,
}
#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Shape {
    Modal,
    Background,
    Slope,
}
#[derive(Clone, Copy, Debug, Serialize)]
pub struct Pole {
    pub rpm: f64,
    pub damping_ratio: f64,
    pub shape: Shape,
}
#[derive(Debug, Serialize)]
pub struct Channel {
    pub pole: Pole,
    pub coefficients: Vec<Vector>,
    pub held_speed_rms_um: f64,
    pub bracketed: bool,
    pub on_grid_edge: bool,
}
#[derive(Debug, Serialize)]
pub struct Calibration {
    pub label: String,
    pub angles: AngleEvidence,
    pub span_rpm: [f64; 2],
    pub max_g_mm: f64,
    pub channels: Vec<Channel>,
}
#[derive(Debug, Serialize)]
pub struct Reading {
    pub increments: [Vector; 2],
    pub magnitude: f64,
    pub phase_deg: Option<f64>,
}
#[derive(Debug, Serialize)]
pub struct Forecast {
    pub id: String,
    pub rpm: f64,
    pub nearest_training_rpm_distance: f64,
    pub extension_rpm: [f64; 2],
    pub outside_weight_range: [bool; 2],
    pub probes: Vec<Reading>,
}
#[derive(Debug, Serialize)]
pub struct Report {
    pub phase: Phase,
    pub lead_cv_relative_rms: f64,
    pub lag_cv_relative_rms: f64,
    pub compensated_displacement_um: bool,
    pub calibration: Vec<Calibration>,
    pub forecasts: Vec<Forecast>,
}
fn label(v: &str) -> bool {
    !v.trim().is_empty() && v.len() <= 80 && !v.chars().any(char::is_control)
}
fn collinear(a: Vector, b: Vector) -> bool {
    (a.phase_deg - b.phase_deg).to_radians().sin().abs() < 1e-8
}
fn load(v: Vector, rot: Option<Rotation>) -> Result<C> {
    let w = v.value()?;
    Ok(if rot == Some(Rotation::Opposite) {
        C(w.0, -w.1)
    } else {
        w
    })
}
impl Disk {
    fn angles(&self) -> Result<AngleEvidence> {
        // In each same-speed pair compare the responses transported by +delta
        // and -delta. A modal phase convention cannot determine this sign.
        let mut errors = [0.; 2];
        let mut energy = 0.;
        let mut pairs = 0;
        for (i, t) in self.trials.iter().enumerate() {
            for u in &self.trials[..i] {
                if u.rpm != t.rpm || collinear(u.addition, t.addition) {
                    continue;
                }
                pairs += 1;
                for (x, y) in t.readings.iter().zip(&u.readings) {
                    let (x, y) = (x.value()?, y.value()?);
                    energy += x.norm2() * u.addition.magnitude.powi(2)
                        + y.norm2() * t.addition.magnitude.powi(2);
                    for (r, e) in [Rotation::Same, Rotation::Opposite]
                        .into_iter()
                        .zip(&mut errors)
                    {
                        *e += (x * load(u.addition, Some(r))? - y * load(t.addition, Some(r))?)
                            .norm2();
                    }
                }
            }
        }
        let [same, opposite] = errors.map(|e| (energy > 0.).then(|| (e / energy).sqrt()));
        let declared = self.rotation != Rotation::Infer;
        let rotation = if declared {
            Some(self.rotation)
        } else if let (Some(a), Some(b)) = (same, opposite) {
            if a.min(b) > 0.25 || a.min(b) >= 0.8 * a.max(b) {
                return Err("conflicting or weak angular trials".into());
            }
            Some(if a < b {
                Rotation::Same
            } else {
                Rotation::Opposite
            })
        } else {
            if self
                .trials
                .iter()
                .any(|t| !collinear(t.addition, self.trials[0].addition))
            {
                return Err(
                    "need informative same-speed angle pairs or an explicit rotation".into(),
                );
            }
            None
        };
        if declared && let (Some(a), Some(b)) = (same, opposite) {
            let (chosen, other) = if self.rotation == Rotation::Same {
                (a, b)
            } else {
                (b, a)
            };
            if other <= 0.25 && other < 0.8 * chosen {
                return Err("declared rotation contradicts angular trials".into());
            }
        }
        Ok(AngleEvidence {
            rotation,
            declared,
            pairs,
            same_error: same,
            opposite_error: opposite,
        })
    }
}
impl Pole {
    fn row(self, n: f64, phase: Phase, w: C) -> Vec<C> {
        let r = n / self.rpm;
        let s = if phase == Phase::Lag { -1. } else { 1. };
        let h = C(r * r, 0.) / C(1. - r * r, s * 2. * self.damping_ratio * r);
        match self.shape {
            Shape::Modal => vec![h * w],
            Shape::Background => vec![h * w, w * (r * r)],
            Shape::Slope => vec![h * w, h * w * r],
        }
    }
}
struct Data {
    speeds: Vec<f64>,
    loads: Vec<C>,
    readings: Vec<Vec<C>>,
    fold: Vec<usize>,
    angles: AngleEvidence,
}
struct Selected {
    scores: Vec<f64>,
    poles: Vec<Pole>,
    relative: f64,
}
impl Request {
    fn prepare(&self, disk: &Disk) -> Result<Data> {
        let ts = &disk.trials;
        if !label(&disk.label) || !(8..=64).contains(&ts.len()) {
            return Err("require 8..64 compensated trials per disk".into());
        }
        let mut speeds = Vec::new();
        let mut readings = Vec::new();
        for t in ts {
            if !valid(t.rpm, 1., 1e6)
                || !valid(t.addition.magnitude, 1e-6, 1e7)
                || t.readings.len() != self.probes.len()
            {
                return Err("invalid speed, addition or probe count".into());
            }
            t.addition.value()?;
            speeds.push(t.rpm);
            readings.push(
                t.readings
                    .iter()
                    .map(|v| v.value())
                    .collect::<Result<Vec<_>>>()?,
            );
        }
        speeds.sort_by(f64::total_cmp);
        speeds.dedup();
        if speeds.len() < 8 {
            return Err("require eight distinct speeds per disk".into());
        }
        let angles = disk.angles()?;
        let loads = ts
            .iter()
            .map(|t| load(t.addition, angles.rotation))
            .collect::<Result<_>>()?;
        let fold = ts
            .iter()
            .map(|t| speeds.partition_point(|x| *x < t.rpm) % 4)
            .collect();
        Ok(Data {
            speeds,
            loads,
            readings,
            fold,
            angles,
        })
    }
    fn select(&self, disk: &Disk, data: &Data, phase: Phase) -> Result<Selected> {
        let m = self.probes.len();
        let mut scores = vec![f64::INFINITY; m];
        let mut poles = vec![
            Pole {
                rpm: self.mode_rpm[0],
                damping_ratio: self.damping_ratios[0],
                shape: Shape::Modal
            };
            m
        ];
        let mut energies = vec![0.; m];
        for row in &data.readings {
            for (e, v) in energies.iter_mut().zip(row) {
                *e += v.norm2()
            }
        }
        if energies.iter().any(|e| *e <= 1e-20) {
            return Err("unexcited channel in calibration".into());
        }
        for &rpm in &self.mode_rpm {
            for &damping_ratio in &self.damping_ratios {
                for shape in [Shape::Modal, Shape::Background, Shape::Slope] {
                    let pole = Pole {
                        rpm,
                        damping_ratio,
                        shape,
                    };
                    let design: Vec<_> = disk
                        .trials
                        .iter()
                        .zip(&data.loads)
                        .map(|(t, &w)| pole.row(t.rpm, phase, w))
                        .collect();
                    let mut err = vec![0.; m];
                    for held in 0..4 {
                        let keep = |i: &usize| data.fold[*i] != held;
                        let rows: Vec<_> = (0..design.len())
                            .filter(keep)
                            .map(|i| design[i].clone())
                            .collect();
                        let qr = Qr::new(&rows)?;
                        for (j, e) in err.iter_mut().enumerate() {
                            let b: Vec<_> = (0..design.len())
                                .filter(keep)
                                .map(|i| data.readings[i][j])
                                .collect();
                            let c = qr.solve(&b);
                            for (i, row) in design.iter().enumerate() {
                                if data.fold[i] == held {
                                    *e += (product(row, &c) - data.readings[i][j]).norm2()
                                }
                            }
                        }
                    }
                    for j in 0..m {
                        if err[j] < scores[j] {
                            scores[j] = err[j];
                            poles[j] = pole
                        }
                    }
                }
            }
        }
        let relative = scores.iter().zip(energies).map(|(e, n)| e / n).sum::<f64>() / m as f64;
        if !relative.is_finite() {
            return Err("nonfinite validation score".into());
        }
        Ok(Selected {
            scores,
            poles,
            relative,
        })
    }
    pub fn analyze(&self) -> Result<Report> {
        let range = |x: &[f64], min, max| {
            !x.is_empty()
                && x.iter().all(|&v| valid(v, min, max))
                && x.windows(2).all(|v| v[0] < v[1])
        };
        if !label(&self.machine_id)
            || self.disks[0].label == self.disks[1].label
            || !(1..=8).contains(&self.probes.len())
            || self.probes.iter().any(|s| !label(s))
            || self.probes.iter().collect::<BTreeSet<_>>().len() != self.probes.len()
            || !(1..=128).contains(&self.targets.len())
            || !valid(self.separation_rpm, 0.01, 1e6)
            || !valid(self.max_extension_rpm, 0., 1e6)
            || !range(&self.mode_rpm, 1., 1e6)
            || !range(&self.damping_ratios, 0.001, 2.)
            || self
                .mode_rpm
                .len()
                .saturating_mul(self.damping_ratios.len())
                > 512
        {
            return Err("need distinct labels, 1..8 probes, 1..128 targets, positive speed gap, increasing grid of at most 512 pole pairs".into());
        }
        let data = [self.prepare(&self.disks[0])?, self.prepare(&self.disks[1])?];
        let mut ids = BTreeSet::new();
        let mut forecasts = Vec::new();
        for t in &self.targets {
            if !valid(t.rpm, 1., 1e6)
                || !label(&t.id)
                || !ids.insert(&t.id)
                || t.weights.iter().all(|w| w.magnitude == 0.)
            {
                return Err("require unique named targets with positive speed and a load".into());
            }
            let mut distance = f64::INFINITY;
            let mut extension_rpm = [0.; 2];
            let mut outside_weight_range = [false; 2];
            for (i, d) in data.iter().enumerate() {
                let w = t.weights[i];
                w.value()?;
                let ts = &self.disks[i].trials;
                if d.angles.rotation.is_none() && w.magnitude > 0. && !collinear(w, ts[0].addition)
                {
                    return Err("unresolved weight direction: provide a same-speed trial at a different angle or declare rotation".into());
                }
                for &n in &d.speeds {
                    distance = distance.min((n - t.rpm).abs());
                }
                let last = d.speeds[d.speeds.len() - 1];
                extension_rpm[i] = (t.rpm - t.rpm.clamp(d.speeds[0], last)).abs();
                outside_weight_range[i] = ts.iter().all(|x| x.addition.magnitude < w.magnitude);
            }
            if distance < self.separation_rpm
                || extension_rpm.iter().any(|&n| n > self.max_extension_rpm)
            {
                return Err("target overlaps training speeds or exceeds extension budget".into());
            }
            forecasts.push(Forecast {
                id: t.id.clone(),
                rpm: t.rpm,
                nearest_training_rpm_distance: distance,
                extension_rpm,
                outside_weight_range,
                probes: Vec::new(),
            });
        }
        let select = |p| -> Result<_> {
            Ok([
                self.select(&self.disks[0], &data[0], p)?,
                self.select(&self.disks[1], &data[1], p)?,
            ])
        };
        let lead = select(Phase::Lead)?;
        let lag = select(Phase::Lag)?;
        let a = ((lead[0].relative + lead[1].relative) / 2.).sqrt();
        let b = ((lag[0].relative + lag[1].relative) / 2.).sqrt();
        let phase = match self.phase {
            Phase::Auto if a.min(b) >= 0.95 * a.max(b) || a.max(b) < 1e-10 => {
                return Err("ambiguous phase winding: declare the instrument convention".into());
            }
            Phase::Auto if a < b => Phase::Lead,
            Phase::Auto => Phase::Lag,
            p => p,
        };
        let fits = if phase == Phase::Lead { lead } else { lag };
        let mut calibration = Vec::new();
        let mut contributions =
            vec![vec![[C::default(); 2]; self.probes.len()]; self.targets.len()];
        for (i, d) in data.into_iter().enumerate() {
            let disk = &self.disks[i];
            let span_rpm = [d.speeds[0], d.speeds[d.speeds.len() - 1]];
            let max_g_mm = disk
                .trials
                .iter()
                .map(|t| t.addition.magnitude)
                .fold(0., f64::max);
            let mut channels = Vec::new();
            for (j, &pole) in fits[i].poles.iter().enumerate() {
                let rows: Vec<_> = disk
                    .trials
                    .iter()
                    .zip(&d.loads)
                    .map(|(t, &w)| pole.row(t.rpm, phase, w))
                    .collect();
                let rhs: Vec<_> = d.readings.iter().map(|row| row[j]).collect();
                let c = Qr::new(&rows)?.solve(&rhs);
                for (t, probes) in self.targets.iter().zip(&mut contributions) {
                    let w = load(t.weights[i], d.angles.rotation)?;
                    probes[j][i] = product(&pole.row(t.rpm, phase, w), &c);
                }
                let edge = |v: &[f64], x| v[0] == x || v[v.len() - 1] == x;
                channels.push(Channel {
                    pole,
                    coefficients: c.into_iter().map(Vector::from).collect(),
                    held_speed_rms_um: (fits[i].scores[j] / rows.len() as f64).sqrt(),
                    bracketed: pole.rpm > span_rpm[0] && pole.rpm < span_rpm[1],
                    on_grid_edge: edge(&self.mode_rpm, pole.rpm)
                        || edge(&self.damping_ratios, pole.damping_ratio),
                });
            }
            calibration.push(Calibration {
                label: disk.label.clone(),
                angles: d.angles,
                span_rpm,
                max_g_mm,
                channels,
            });
        }
        for (f, values) in forecasts.iter_mut().zip(contributions) {
            for pair in values {
                let z = pair[0] + pair[1];
                let magnitude = z.abs();
                let scale = pair[0].abs() + pair[1].abs();
                if !scale.is_finite() || !magnitude.is_finite() {
                    return Err("nonfinite predicted response".into());
                }
                f.probes.push(Reading {
                    increments: pair.map(Vector::from),
                    magnitude,
                    phase_deg: (magnitude > 1e-12 * scale.max(1.)).then(|| angle(z)),
                });
            }
        }
        Ok(Report {
            phase,
            lead_cv_relative_rms: a,
            lag_cv_relative_rms: b,
            compensated_displacement_um: true,
            calibration,
            forecasts,
        })
    }
}
