//! Observation stations, pre-contact beam dynamics and incremental sleeve wear.
use super::*;

/// Piecewise linear transfer from the disk to a sensor, with fixed bearings.
/// Explicitly opt in on a rig that specifies this measurement convention.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Stations {
    pub span_mm: f64,
    pub disk_mm: f64,
    pub probe_mm: f64,
}
impl Stations {
    pub fn linear_scale(self) -> Result<f64> {
        if !valid(self.span_mm, 1., 1e5)
            || !valid(self.disk_mm, 0.001, self.span_mm - 0.001)
            || !valid(self.probe_mm, 0., self.span_mm)
        {
            return Err("disk must be inside span and probe on span".into());
        }
        Ok(if self.probe_mm <= self.disk_mm {
            self.probe_mm / self.disk_mm
        } else {
            (self.span_mm - self.probe_mm) / (self.span_mm - self.disk_mm)
        })
    }
    pub(super) fn observe(self, rig: RunUp, per_turn: u32) -> Result<Value> {
        let scale = self.linear_scale()?;
        let disk = rig.integrate(per_turn, &mut 2_000_000)?;
        Ok(json!({"disk":disk,"probe_radius_mm":disk.radius_mm*scale,
            "probe_end_mm":disk.end_mm*scale,"scale":scale,"projection":"linear_to_pins"}))
    }
}

/// First bending frequency of a simply supported, distributed-mass shaft with
/// a point disk. No measured frequencies or support fitting enter the solve.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Beam {
    pub diameter_mm: f64,
    pub span_mm: f64,
    pub disk_mm: f64,
    pub disk_kg: f64,
    pub modulus_mpa: f64,
    pub density_kg_m3: f64,
}
impl Beam {
    pub fn critical_rpm(self, modes: usize) -> Result<f64> {
        if !valid(self.diameter_mm, 0.1, 500.)
            || !valid(self.span_mm, 5. * self.diameter_mm, 1e5)
            || !valid(self.disk_mm, 0., self.span_mm)
            || !valid(self.disk_kg, 0., 1e4)
            || !valid(self.modulus_mpa, 1., 1e6)
            || !valid(self.density_kg_m3, 1., 3e4)
            || !(1..=256).contains(&modes)
        {
            return Err("invalid pinned beam dimensions, material, disk or mode budget".into());
        }
        let d = self.diameter_mm * 0.001;
        let l = self.span_mm * 0.001;
        let line_mass = self.density_kg_m3 * PI * d * d / 4.;
        let ei = self.modulus_mpa * 1e6 * PI * d.powi(4) / 64.;
        let bare = 30. / PI * (PI / l).powi(2) * (ei / line_mass).sqrt();
        let ratio = 2. * self.disk_kg / (line_mass * l);
        let x = self.disk_mm.min(self.span_mm - self.disk_mm) / self.span_mm;
        if ratio == 0. || x == 0. {
            return Ok(bare);
        }
        // Point receptance in a sine basis, with lambda = (omega/omega1)^2.
        // It increases strictly up to the first pole. Evaluate below that pole.
        let terms: Vec<_> = (1..=modes)
            .map(|j| {
                let n = j as f64;
                (n.powi(4), (PI * n * x).sin().powi(2))
            })
            .collect();
        let (mut left, mut right) = (0., 1.);
        for _ in 0..90 {
            let mid = (left + right) * 0.5;
            if mid == left || mid == right {
                break;
            }
            let sum = terms
                .iter()
                .map(|&(pole, weight)| weight / (pole - mid))
                .sum::<f64>();
            if ratio * mid * sum < 1. {
                left = mid
            } else {
                right = mid
            }
        }
        Ok(bare * ((left + right) * 0.5).sqrt())
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Bedding {
    pub initial_multiple: f64,
    pub decay_m: f64,
}
impl Bedding {
    pub(super) fn validate(self) -> Result<()> {
        if !valid(self.initial_multiple, 1., 1e4) || !valid(self.decay_m, 1e-6, 1e10) {
            return Err(
                "bedding requires initial multiple >= 1 and positive decay distance".into(),
            );
        }
        Ok(())
    }
    /// Extra equivalent sliding distance at steady K. Integrate the excess
    /// exactly, so subdividing a constant-load segment cannot restart bedding.
    pub(super) fn extra(self, start: f64, length: f64) -> f64 {
        (self.initial_multiple - 1.)
            * self.decay_m
            * (-start / self.decay_m).exp()
            * -(-length / self.decay_m).exp_m1()
    }
    pub(super) fn history(
        self,
        k: f64,
        area: f64,
        prior: f64,
        blocks: &[[f64; 2]],
    ) -> Result<Value> {
        self.validate()?;
        if !valid(k, 0., 1.)
            || !valid(area, 1e-6, 1e8)
            || !valid(prior, 0., 1e12)
            || !(1..=256).contains(&blocks.len())
            || blocks
                .iter()
                .any(|&[force, s]| !valid(force, 0., 1e9) || !valid(s, 0., 1e12))
        {
            return Err("invalid rate, projected area, prior distance or wear blocks".into());
        }
        let (mut start, mut volume, mut steady) = (prior, 0., 0.);
        let mut profile = Vec::with_capacity(blocks.len());
        for &[force, s] in blocks {
            let base = wear_volume(k, force, s);
            let excess = wear_volume(k, force, self.extra(start, s));
            volume += base + excess;
            steady += base;
            start += s;
            profile.push(
                json!({"distance_m":start,"depth_mm":volume/area,"increment_mm":(base+excess)/area,
                "rate_mm3_nm":k*(1.+(self.initial_multiple-1.)*(-start/self.decay_m).exp())}),
            );
        }
        Ok(
            json!({"volume_mm3":volume,"depth_mm":volume/area,"steady_mm":steady/area,
            "bedding_mm":(volume-steady)/area,"profile":profile}),
        )
    }
}
