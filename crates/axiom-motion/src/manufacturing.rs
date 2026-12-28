//! Stateful fit estimates on a sampled bore. See docs/algorithms/manufacturing.md.
use super::{Result, breakaway::Elastic};
use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

#[derive(Clone, Copy, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Method {
    Press,
    Shrink,
}

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Cycle {
    pub dwell_hours: f64,
    pub measured_press_n: Option<f64>,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Process {
    pub method: Method,
    pub diameter_mm: f64,
    pub inner_mm: f64,
    pub outer_mm: f64,
    pub length_mm: f64,
    pub bore_min_mm: f64,
    pub bore_max_mm: f64,
    pub taper_um: f64,
    pub shaft: Elastic,
    pub hub: Elastic,
    pub initial_ra_um: f64,
    pub floor_ra_um: f64,
    pub flatten_mm: f64,
    pub loss_factor: f64,
    pub pressure_cap_mpa: Option<f64>,
    pub friction_initial: f64,
    pub friction_run_in: f64,
    pub run_in_mm: f64,
    pub breakaway_multiplier: f64,
    pub gain_per_log_hour: f64,
    pub relaxation_per_log_hour: f64,
    pub pressure_exponent: f64,
    pub slices: usize,
    pub sectors: usize,
    pub cycles: Vec<Cycle>,
    /// Other first insertions, [model peak, measured peak] in N, for the same setup.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reference_peaks_n: Vec<[f64; 2]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deformation: Option<Deformation>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub age_curve: Option<AgeCurve>,
}

/// An explicit surface allowance replaces the running-in allowance.
/// Recovery occurs after withdrawal, before the next installation.
#[derive(Clone, Copy, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields, default)]
pub struct Deformation {
    pub seating_um: f64,
    pub ovality_fraction: f64,
    pub recoverable_fraction: f64,
    pub recovery_time_hours: f64,
    pub unloaded_hours: f64,
}

/// Separate empirical comparison for matching specimens with a common test age.
#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct AgeCurve {
    pub hours: f64,
    /// Sorted [net seated diametral overlap in µm, aged axial force in N].
    pub points: Vec<[f64; 2]>,
}

#[derive(Serialize)]
pub struct AgeEstimate {
    pub seated_um: f64,
    pub bracket_um: [f64; 2],
    pub extrapolated: bool,
    pub release_n: f64,
}

impl AgeCurve {
    fn validate(&self) -> Result<()> {
        if !(0.001..=1e7).contains(&self.hours)
            || !(3..=128).contains(&self.points.len())
            || self
                .points
                .iter()
                .any(|[u, f]| !(0.001..=2e5).contains(u) || !(0.001..=1e12).contains(f))
            || self.points.windows(2).any(|w| w[1][0] - w[0][0] < 1e-6)
        {
            return Err("age_curve needs a positive reference age and 3–128 increasing [net overlap µm, aged force N] pairs".into());
        }
        Ok(())
    }

    fn estimate(&self, x: f64, hours: f64, fresh: f64) -> Option<AgeEstimate> {
        // Bracket the seated interference. Limit extension to one endpoint spacing.
        if hours > self.hours || x <= 0. || fresh <= 0. {
            return None;
        }
        let points = &self.points;
        let i = points
            .partition_point(|p| p[0] < x)
            .clamp(1, points.len() - 1);
        let [a, fa] = points[i - 1];
        let [b, fb] = points[i];
        let t = (x - a) / (b - a);
        // Allow rounding from summing patch pressures at the interval endpoints.
        if !(-1.000000001..=2.000000001).contains(&t) {
            return None;
        }
        let endpoint = fa + t * (fb - fa);
        if endpoint <= 0. {
            return None;
        }
        let w = hours.ln_1p() / self.hours.ln_1p();
        Some(AgeEstimate {
            seated_um: x,
            bracket_um: [a, b],
            extrapolated: !(-1e-9..=1. + 1e-9).contains(&t),
            release_n: fresh * (1. - w) + endpoint * w,
        })
    }
}

#[derive(Serialize)]
pub struct InstallationFit {
    pub slope: f64,
    pub offset_n: f64,
    pub training_range_n: [f64; 2],
    pub estimated_peak_n: Option<f64>,
    pub extrapolated: bool,
}

#[derive(Serialize)]
pub struct Prediction {
    pub installation_fit: Option<InstallationFit>,
    pub compliance_um_per_mpa: f64,
    pub cycles: Vec<History>,
    pub warnings: Vec<&'static str>,
}

#[derive(Default, Serialize)]
pub struct History {
    /// [inserted mm, sliding N] at each grid boundary, empty for a thermal fit.
    pub press_curve: Vec<[f64; 2]>,
    pub peak_press_n: Option<f64>,
    pub sliding_work_j: Option<f64>,
    pub seated_mean_mpa: f64,
    pub aged_mean_mpa: f64,
    pub max_pressure_mpa: f64,
    pub contact_fraction: f64,
    pub mean_elastic_um: f64,
    pub mean_static_friction: Option<f64>,
    pub release_n: f64,
    pub conditioned_release_n: Option<f64>,
    pub measured_to_model: Option<f64>,
    pub after_ra_um: f64,
    pub permanent_relief_um: f64,
    pub seating_um: f64,
    pub ovality_set_um: f64,
    pub recoverable_um: f64,
    pub recovered_this_cycle_um: f64,
    pub residual_after_rest_um: f64,
    pub fresh_release_n: f64,
    pub age_estimate: Option<AgeEstimate>,
    pub flattened_um: f64,
    pub indentation_um: f64,
    pub relaxation_um: f64,
    /// Area-averaged pressure along each principal bore direction at breakaway.
    pub sector_mpa: Vec<f64>,
}

struct Patch {
    overlap: f64,
    ra: f64,
    mu: f64,
    indentation: f64,
    relaxation: f64,
    temporary: f64,
    seating: f64,
    ovality_set: f64,
}

impl Patch {
    fn flattening(&self, p: &Process) -> f64 {
        p.loss_factor * (p.initial_ra_um - self.ra)
    }

    fn net(&self, p: &Process) -> f64 {
        (self.overlap
            - self.indentation
            - self.relaxation
            - self.flattening(p)
            - self.temporary
            - self.seating
            - self.ovality_set)
            .max(0.)
    }

    fn slide(&mut self, p: &Process, distance: f64) {
        let net = self.net(p);
        if net <= 0. {
            return;
        }
        // End running-in at loss of contact, even inside a grid increment.
        let possible = p.loss_factor * (self.ra - p.floor_ra_um);
        let travel = if possible > net {
            distance.min(-p.flatten_mm * (-net / possible).ln_1p())
        } else {
            distance
        };
        self.ra = p.floor_ra_um + (self.ra - p.floor_ra_um) * (-travel / p.flatten_mm).exp();
        self.mu = p.friction_run_in + (self.mu - p.friction_run_in) * (-travel / p.run_in_mm).exp();
    }
}

impl Process {
    fn validate(&self) -> Result<()> {
        let d = self.diameter_mm;
        let half = self.taper_um.abs() / 2000.;
        let m = self.deformation.unwrap_or_default();
        if !((0.0..=20. * d).contains(&m.seating_um)
            && (0.0..=1.).contains(&m.ovality_fraction)
            && (0.0..=1.).contains(&m.recoverable_fraction)
            && (0.0..=1e7).contains(&m.recovery_time_hours)
            && (0.0..=1e7).contains(&m.unloaded_hours)
            && (m.recoverable_fraction == 0. || m.recovery_time_hours > 0.)
            && (m.seating_um == 0. || self.loss_factor == 0.))
        {
            return Err("invalid deformation fractions, recovery times or seating allowance. Positive seating requires zero loss_factor and recovery requires a positive time constant".into());
        }
        if let Some(age) = &self.age_curve {
            age.validate()?;
        }
        if !((1.0..=1e4).contains(&d)
            && (0.0..=0.99 * d).contains(&self.inner_mm)
            && (1.01 * d..=100. * d).contains(&self.outer_mm)
            && (0.1..=1e4).contains(&self.length_mm)
            && self.bore_min_mm <= self.bore_max_mm
            && self.bore_min_mm - half >= 0.98 * d
            && self.bore_max_mm + half <= (1.02 * d).min(self.outer_mm - 0.001 * d))
        {
            return Err(
                "invalid sleeve or bore dimensions including taper (limit ±2% of diameter)".into(),
            );
        }
        for m in [self.shaft, self.hub] {
            if !((100.0..=1e6).contains(&m.modulus_mpa)
                && (0.0..0.5).contains(&m.poisson)
                && m.yield_mpa
                    .is_none_or(|y| (1.0..=m.modulus_mpa).contains(&y)))
            {
                return Err("invalid modulus, Poisson ratio or yield stress".into());
            }
        }
        if !((0.0..=1000.).contains(&self.initial_ra_um)
            && (0.0..=self.initial_ra_um).contains(&self.floor_ra_um)
            && (0.0..=10.).contains(&self.loss_factor)
            && self
                .pressure_cap_mpa
                .is_none_or(|v| (0.001..=1e6).contains(&v))
            && [self.flatten_mm, self.run_in_mm]
                .iter()
                .all(|v| (0.001..=1e6).contains(v))
            && [self.friction_initial, self.friction_run_in]
                .iter()
                .all(|v| (0.0..=2.).contains(v))
            && (0.0..=5.).contains(&self.breakaway_multiplier)
            && (0.0..=2.).contains(&self.gain_per_log_hour)
            && (0.0..=10.).contains(&self.relaxation_per_log_hour)
            && (0.0..=5.).contains(&self.pressure_exponent))
        {
            return Err("invalid roughness, running-in, pressure cap or aging parameters".into());
        }
        if !((8..=64).contains(&self.slices)
            && (16..=128).contains(&self.sectors)
            && self.sectors.is_multiple_of(4)
            && (1..=16).contains(&self.cycles.len()))
        {
            return Err("use 8–64 slices, 16–128 sectors in multiples of four, 1–16 cycles".into());
        }
        for cycle in &self.cycles {
            if !((0.0..=1e7).contains(&cycle.dwell_hours)
                && cycle
                    .measured_press_n
                    .is_none_or(|v| self.method == Method::Press && (0.001..=1e12).contains(&v)))
            {
                return Err(
                    "invalid dwell or observed press peak (positive, press fits only)".into(),
                );
            }
        }
        Ok(())
    }

    // Keep fixture calibration separate from the constitutive model. The current
    // measured peak is deliberately absent from the fit and from this argument.
    fn installation_fit(&self, peak: Option<f64>) -> Result<Option<InstallationFit>> {
        let pairs = &self.reference_peaks_n;
        if pairs.is_empty() {
            return Ok(None);
        }
        if !(3..=128).contains(&pairs.len())
            || pairs.iter().flatten().any(|v| !(0.001..=1e12).contains(v))
        {
            return Err("provide 3–128 positive [modeled, measured] reference peaks in N".into());
        }
        let Some(x) = peak else {
            return Err("installation references require a press fit".into());
        };
        let avg = |i: usize| pairs.iter().map(|p| p[i]).sum::<f64>() / pairs.len() as f64;
        let (mx, my) = (avg(0), avg(1));
        let lo = pairs.iter().map(|p| p[0]).fold(f64::INFINITY, f64::min);
        let hi = pairs.iter().map(|p| p[0]).fold(0., f64::max);
        if hi - lo < 0.001_f64.max(hi * 1e-6) {
            return Err("reference peaks do not span a resolvable range".into());
        }
        let slope = pairs.iter().map(|[a, b]| (a - mx) * (b - my)).sum::<f64>()
            / pairs.iter().map(|[a, _]| (a - mx).powi(2)).sum::<f64>();
        if slope <= 0. {
            return Err("reference peaks need a positive fitted slope".into());
        }
        let offset_n = my - slope * mx;
        let estimate = offset_n + slope * x;
        let estimated_peak_n = (x >= 0.001 && estimate > 0.).then_some(estimate);
        Ok(Some(InstallationFit {
            slope,
            offset_n,
            training_range_n: [lo, hi],
            estimated_peak_n,
            extrapolated: x < lo || x > hi,
        }))
    }

    pub fn predict(&self) -> Result<Prediction> {
        self.validate()?;
        let d = self.diameter_mm;
        let k = |r: f64| (1. + r * r) / (1. - r * r);
        let ks = k(self.inner_mm / d);
        let kh = k(d / self.outer_mm);
        let compliance = 1000.
            * d
            * ((ks - self.shaft.poisson) / self.shaft.modulus_mpa
                + (kh + self.hub.poisson) / self.hub.modulus_mpa);
        let dz = self.length_mm / self.slices as f64;
        let area = PI * d * dz / self.sectors as f64;
        let n = self.slices * self.sectors;
        let mut grid = Vec::with_capacity(n);
        let m = self.deformation.unwrap_or_default();
        let recover = if m.recovery_time_hours > 0. {
            -(-m.unloaded_hours / m.recovery_time_hours).exp_m1()
        } else {
            0.
        };
        let mut max_pressure = 0_f64;
        for row in 0..self.slices {
            let z = (row as f64 + 0.5) / self.slices as f64 - 0.5;
            for j in 0..self.sectors {
                let phase = 4. * PI * (j as f64 + 0.5) / self.sectors as f64;
                let bore = self.bore_min_mm
                    + (self.bore_max_mm - self.bore_min_mm) * (1. + phase.cos()) * 0.5;
                let overlap = (d - bore) * 1000. - self.taper_um * z;
                let seating = m.seating_um.min(overlap.max(0.));
                let peak = (overlap - seating).max(0.) / compliance;
                max_pressure = max_pressure.max(peak);
                grid.push(Patch {
                    overlap,
                    ra: self.initial_ra_um,
                    mu: self.friction_initial,
                    indentation: self
                        .pressure_cap_mpa
                        .map_or(0., |cap| (overlap - seating - cap * compliance).max(0.)),
                    seating,
                    temporary: 0.,
                    ovality_set: 0.,
                    relaxation: 0.,
                });
            }
        }
        let mut warnings = vec![];
        let shaft_factor = if self.inner_mm == 0. { 1. } else { ks + 1. };
        if self
            .shaft
            .yield_mpa
            .is_some_and(|y| max_pressure * shaft_factor >= y)
            || self
                .hub
                .yield_mpa
                .is_some_and(|y| max_pressure * (kh * kh + kh + 1.).sqrt() >= y)
        {
            warnings.push("ELASTIC_YIELD_SCREEN");
        }
        if self.pressure_cap_mpa.is_some_and(|cap| max_pressure > cap) {
            warnings.push("PERMANENT_INDENTATION");
        }
        let mut cycles = Vec::new();
        for &cycle in &self.cycles {
            let mut out = History {
                sector_mpa: vec![0.; self.sectors],
                ..History::default()
            };
            if self.method == Method::Press {
                self.insert(&mut grid, &mut out, area / compliance, dz);
            }
            let log = cycle.dwell_hours.ln_1p();
            let gain = self.breakaway_multiplier * (1. + self.gain_per_log_hour * log);
            for (i, cell) in grid.iter_mut().enumerate() {
                let start = cell.net(self) / compliance;
                let creep = self.relaxation_per_log_hour
                    * log
                    * (start / 100.).powf(self.pressure_exponent);
                let aged = start / (1. + creep);
                let lost = (start - aged) * compliance;
                cell.relaxation += lost * (1. - m.recoverable_fraction);
                cell.temporary += lost * m.recoverable_fraction;
                out.fresh_release_n += start * area * cell.mu * self.breakaway_multiplier;
                out.max_pressure_mpa = out.max_pressure_mpa.max(start);
                out.seated_mean_mpa += start / n as f64;
                out.aged_mean_mpa += aged / n as f64;
                out.sector_mpa[i % self.sectors] += aged / self.slices as f64;
                if aged > 0. {
                    out.contact_fraction += 1.;
                    out.release_n += aged * area * cell.mu * gain;
                }
                // Return through the entrance. A thermal fit also slides on removal.
                let travel = self.length_mm - (i / self.sectors) as f64 * dz - 0.5 * dz;
                cell.slide(self, travel);
                // Only the first withdrawal can bed the initial tight lobes.
                // Do not debit the same geometry on subsequent insertions.
                if cycles.is_empty() && m.ovality_fraction > 0. {
                    let z = ((i / self.sectors) as f64 + 0.5) / self.slices as f64 - 0.5;
                    let loose = (d - self.bore_max_mm) * 1000. - self.taper_um * z;
                    let excess = (cell.overlap - loose.max(0.)).max(0.);
                    cell.ovality_set = (m.ovality_fraction * excess).min(cell.net(self));
                }
                let recovered = cell.temporary * recover;
                cell.temporary -= recovered;
                out.recovered_this_cycle_um += recovered / n as f64;
                out.recoverable_um += cell.temporary / n as f64;
                out.seating_um += cell.seating / n as f64;
                out.ovality_set_um += cell.ovality_set / n as f64;
                out.after_ra_um += cell.ra / n as f64;
                out.flattened_um += cell.flattening(self) / n as f64;
                out.indentation_um += cell.indentation / n as f64;
                out.relaxation_um += cell.relaxation / n as f64;
            }
            out.contact_fraction /= n as f64;
            out.permanent_relief_um = out.flattened_um
                + out.indentation_um
                + out.relaxation_um
                + out.seating_um
                + out.ovality_set_um;
            out.residual_after_rest_um = out.permanent_relief_um + out.recoverable_um;
            if let Some(curve) = &self.age_curve
                && out.contact_fraction == 1.
            {
                out.age_estimate = curve.estimate(
                    out.seated_mean_mpa * compliance,
                    cycle.dwell_hours,
                    out.fresh_release_n,
                );
            }
            out.mean_elastic_um = out.aged_mean_mpa * compliance;
            if out.aged_mean_mpa > 0. {
                out.mean_static_friction =
                    Some(out.release_n / (out.aged_mean_mpa * area * n as f64));
            }
            if let (Some(observed), Some(peak)) = (cycle.measured_press_n, out.peak_press_n) {
                if peak >= 0.001 {
                    let ratio = observed / peak;
                    out.measured_to_model = Some(ratio);
                    out.conditioned_release_n = Some(out.release_n * ratio);
                    if !(0.5..=2.).contains(&ratio) && !warnings.contains(&"PRESS_MISMATCH") {
                        warnings.push("PRESS_MISMATCH");
                    }
                } else if !warnings.contains(&"NO_PRESS_SIGNAL") {
                    warnings.push("NO_PRESS_SIGNAL");
                }
            }
            cycles.push(out);
        }
        if cycles.iter().any(|c| c.contact_fraction < 1.) {
            warnings.push("INCOMPLETE_CONTACT");
        }
        if cycles
            .iter()
            .any(|c| c.mean_static_friction.is_some_and(|v| v > 2. + 1e-10))
        {
            warnings.push("HIGH_EFFECTIVE_FRICTION");
        }
        if let Some(curve) = &self.age_curve {
            if cycles.iter().any(|c| c.age_estimate.is_none()) {
                warnings.push("AGE_REFERENCE_UNAVAILABLE");
            }
            if cycles
                .iter()
                .any(|c| c.age_estimate.as_ref().is_some_and(|a| a.extrapolated))
            {
                warnings.push("AGE_REFERENCE_EXTRAPOLATION");
            }
            if self
                .cycles
                .iter()
                .any(|c| c.dwell_hours > 0. && c.dwell_hours < curve.hours)
            {
                warnings.push("AGE_TIME_INTERPOLATION");
            }
        }
        let installation_fit = self.installation_fit(cycles[0].peak_press_n)?;
        if let Some(fit) = &installation_fit {
            if fit.extrapolated {
                warnings.push("PEAK_EXTRAPOLATION");
            }
            if fit.estimated_peak_n.is_none() {
                warnings.push("NO_PEAK_ESTIMATE");
            }
        }
        Ok(Prediction {
            installation_fit,
            compliance_um_per_mpa: compliance,
            cycles,
            warnings,
        })
    }

    fn insert(&self, grid: &mut [Patch], out: &mut History, scale: f64, dz: f64) {
        let (mut last, mut work, mut peak) = (0., 0., 0_f64);
        out.press_curve.push([0., 0.]);
        for step in 1..=self.slices {
            let mut force = 0.;
            for (i, cell) in grid[..step * self.sectors].iter_mut().enumerate() {
                cell.slide(
                    self,
                    if i / self.sectors == step - 1 {
                        0.5 * dz
                    } else {
                        dz
                    },
                );
                force += cell.net(self) * cell.mu * scale;
            }
            peak = peak.max(force);
            work += 0.5 * (force + last) * dz / 1000.;
            out.press_curve.push([step as f64 * dz, force]);
            last = force;
        }
        out.peak_press_n = Some(peak);
        out.sliding_work_j = Some(work);
    }
}
