//! Sizing and inverse dynamics of a right-hand slider-crank or centred Scotch yoke.
//! SI calculations, no mesh dependency. See docs/algorithms/drive.md.
use serde::{Deserialize, Serialize};
use std::f64::consts::{PI, TAU};
pub mod tolerance;
pub mod transmission;

fn zero(v: &f64) -> bool {
    *v == 0.
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Requirements {
    pub stroke_mm: f64,
    #[serde(default)]
    pub offset_mm: f64,
    pub speed_rpm: f64,
    pub resistance_n: f64,
    /// Measured sliding friction. The separate external load may vary.
    #[serde(default, skip_serializing_if = "zero")]
    pub guide_friction_n: f64,
    pub slider_kg: f64,
    #[serde(default)]
    pub drag_ns_m: f64,
    pub max_torque_nm: f64,
    pub max_side_n: f64,
    pub max_rod_mm: u32,
}

#[derive(Debug, Clone, Copy, Serialize)]
#[non_exhaustive]
pub struct Drive {
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub scotch_yoke: bool,
    pub crank_m: f64,
    pub rod_m: f64,
    pub min_x_m: f64,
    pub max_x_m: f64,
    pub stroke_m: f64,
    pub request: Requirements,
}
#[derive(Debug, Clone, Serialize)]
pub struct Sample {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub slot_force_n: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub guide_moment_nm: Option<f64>,
    pub angle_rad: f64,
    pub x_m: f64,
    pub speed_m_s: f64,
    pub acceleration_m_s2: f64,
    pub torque_nm: f64,
    pub rod_compression_n: f64,
    pub guide_reaction_n: f64,
    pub ground_reaction_n: [f64; 2],
    pub kinetic_j: f64,
}
#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    Exceeded,
    Unresolved,
    WithinLimits,
}
#[derive(Debug, Clone, Serialize)]
pub struct Trial {
    pub rod_mm: u32,
    pub crank_mm: f64,
    pub stroke_mm: f64,
    pub samples: usize,
    pub peak_torque_nm: f64,
    pub peak_side_n: f64,
    pub peak_torque_at_rad: f64,
    pub peak_side_at_rad: f64,
    pub torque_upper_nm: f64,
    pub side_upper_n: f64,
    pub outcome: Outcome,
}
#[derive(Debug, Serialize)]
pub struct Work {
    pub intervals: usize,
    pub input_j: f64,
    pub load_j: f64,
    #[serde(skip_serializing_if = "zero")]
    pub guide_friction_j: f64,
    pub drag_j: f64,
    pub cycle_error_j: f64,
    pub max_partial_error_j: f64,
    pub max_kinetic_j: f64,
}

impl Requirements {
    pub fn validate(self) -> Result<(), String> {
        for (name, value, lo, hi) in [
            ("stroke_mm", self.stroke_mm, 48., 150.),
            ("offset_mm", self.offset_mm, -60., 60.),
            ("speed_rpm", self.speed_rpm, 1., 1200.),
            ("resistance_n", self.resistance_n, 0., 10000.),
            ("guide_friction_n", self.guide_friction_n, 0., 10000.),
            ("slider_kg", self.slider_kg, 0.001, 100.),
            ("drag_ns_m", self.drag_ns_m, 0., 1000.),
            ("max_torque_nm", self.max_torque_nm, 0.001, 10000.),
            ("max_side_n", self.max_side_n, 0.001, 100000.),
            ("max_rod_mm", self.max_rod_mm as f64, 1., 500.),
        ] {
            if !(lo..=hi).contains(&value) {
                return Err(format!("{name} must be in {lo}..={hi}"));
            }
        }
        Ok(())
    }
    pub fn duration(self) -> f64 {
        60. / self.speed_rpm
    }
    /// Centred straight slot. The slot normal is parallel to the output axis.
    /// The yoke has no rod. The guide resists an in-plane couple.
    pub fn yoke(self) -> Option<Drive> {
        self.validate().ok()?;
        if self.offset_mm != 0. {
            return None;
        }
        let r = self.stroke_mm * 0.0005;
        Some(Drive {
            scotch_yoke: true,
            crank_m: r,
            rod_m: 0.,
            min_x_m: -r,
            max_x_m: r,
            stroke_m: 2. * r,
            request: self,
        })
    }
    /// Minimum possible peak from the dissipated work of the external load.
    pub fn torque_floor(self) -> f64 {
        (self.resistance_n + self.guide_friction_n) * self.stroke_mm * 0.001 / PI
    }
    /// Solve x_max - x_min = stroke with both dead centres on +X.
    pub fn size(self, rod_mm: u32) -> Option<Drive> {
        self.validate().ok()?;
        if rod_mm > self.max_rod_mm {
            return None;
        }
        let l = f64::from(rod_mm) * 0.001;
        let h = self.offset_mm * 0.001;
        let s = self.stroke_mm * 0.0005;
        if l <= s || h * h >= l * l - s * s {
            return None;
        }
        let r = s * (1. - h * h / (l * l - s * s)).sqrt();
        // Fixed hub, guide rim and crank envelope. Selected designs also
        // undergo full solid checks.
        if r < 0.023 || l <= r + h.abs() {
            return None;
        }
        let min = ((l - r).powi(2) - h * h).sqrt();
        let max = ((l + r).powi(2) - h * h).sqrt();
        if min - r < 0.048 - 1e-14 || (max - min - 2. * s).abs() > 1e-12 {
            return None;
        }
        Some(Drive {
            scotch_yoke: false,
            crank_m: r,
            rod_m: l,
            min_x_m: min,
            max_x_m: max,
            stroke_m: max - min,
            request: self,
        })
    }
}

// Shared by the sizing model and measurements on independent rigs. The latter
// need not fit the envelope of Axiom's stock guide and hubs.
fn geometry(r: f64, l: f64, h: f64, t: f64) -> [f64; 5] {
    let (sn, cs) = t.sin_cos();
    if l == 0. {
        return [r * cs, -r * sn, -r * cs, 0., 0.];
    }
    let u = h - r * sn;
    let d = ((l - u) * (l + u)).sqrt();
    let xp = -r * sn + u * r * cs / d;
    let xpp = -r * cs - u * r * sn / d - l * l * (r * cs).powi(2) / d.powi(3);
    [r * cs + d, xp, xpp, u / d, l / d]
}
impl Drive {
    // Return x and its first two angular derivatives, guide slope and 1/cos.
    fn geometry(self, t: f64) -> [f64; 5] {
        geometry(self.crank_m, self.rod_m, self.request.offset_mm * 0.001, t)
    }
    pub fn sample(self, t: f64) -> Sample {
        let [x, v, a, slope, sec] = self.geometry(t);
        let q = self.request;
        let w = TAU / q.duration();
        let speed = v * w;
        let acceleration = a * w * w;
        // At rest the sign of the resistive load is set-valued. Use the
        // zero value in the trace and cover both limits in the interval test.
        let sign = if v.abs() < 1e-14 { 0. } else { v.signum() };
        let f = q.slider_kg * acceleration
            + q.drag_ns_m * speed
            + (q.resistance_n + q.guide_friction_n) * sign;
        Sample {
            slot_force_n: self.scotch_yoke.then_some(f),
            guide_moment_nm: self.scotch_yoke.then_some(-f * v),
            angle_rad: t,
            x_m: x,
            speed_m_s: speed,
            acceleration_m_s2: acceleration,
            torque_nm: f * v,
            rod_compression_n: f * sec,
            guide_reaction_n: -f * slope,
            ground_reaction_n: [f, f * slope],
            kinetic_j: 0.5 * q.slider_kg * speed * speed,
        }
    }

    /// Centre samples plus a derivative enclosure over every half-cell.
    /// A witnessed exceedance, an inconclusive bound and acceptance differ.
    fn assess(self, n: usize) -> Trial {
        let (r, l, q) = (self.crank_m, self.rod_m, self.request);
        let w = TAU / q.duration();
        let (v, a, j, slope, slope_rate) = if self.scotch_yoke {
            (r, r, r, 0., 0.)
        } else {
            let u = r + q.offset_mm.abs() * 0.001;
            let d = ((l - u) * (l + u)).sqrt();
            let k = l * l / d.powi(3);
            let v = r * (1. + u / d);
            let a = v + k * r * r;
            // d(u/d)/du = l²/d³. Bound the third angular derivative of x
            // using the minimum d and |u'|, |u''|, |u'''| <= r.
            let j = v + 3. * k * r * r + 3. * k * u * r.powi(3) / (d * d);
            (v, a, j, u / d, k * r)
        };
        let inertia = q.slider_kg * w * w;
        let drag = q.drag_ns_m * w;
        let df = inertia * j + drag * a;
        let opposing = q.resistance_n + q.guide_friction_n;
        let fmax = opposing + inertia * a + drag * v;
        let dt = PI / n as f64;
        let inflate = |x: f64| x * (1. + 1e-11) + 1e-11;
        let torque_pad = inflate(dt * (df * v + fmax * a));
        let side_pad = if self.scotch_yoke {
            0.
        } else {
            inflate(dt * (df * slope + fmax * slope_rate))
        };
        let mut trial = Trial {
            rod_mm: (l * 1000.).round() as u32,
            crank_mm: 1000. * r,
            stroke_mm: self.stroke_m * 1000.,
            samples: n,
            peak_torque_nm: 0.,
            peak_side_n: 0.,
            peak_torque_at_rad: 0.,
            peak_side_at_rad: 0.,
            torque_upper_nm: 0.,
            side_upper_n: 0.,
            outcome: Outcome::Unresolved,
        };
        for i in 0..n {
            let t = (i as f64 + 0.5) * 2. * dt;
            let [_, xp, xpp, slope, _] = self.geometry(t);
            let smooth = inertia * xpp + drag * xp;
            let f = smooth + opposing * xp.signum();
            let torque = (xp * f).abs();
            let side = if xp.abs() > 1e-14 {
                (f * slope).abs()
            } else {
                0.
            };
            if torque > trial.peak_torque_nm {
                trial.peak_torque_nm = torque;
                trial.peak_torque_at_rad = t;
            }
            if side > trial.peak_side_n {
                trial.peak_side_n = side;
                trial.peak_side_at_rad = t;
            }
            // Torque is continuous at a reversal. Side force can jump, so
            // bound both signs whenever the velocity interval includes 0.
            let both = if xp.abs() <= inflate(a * dt) {
                (smooth.abs() + opposing) * slope.abs()
            } else {
                side
            };
            trial.side_upper_n = trial.side_upper_n.max(both + side_pad);
        }
        trial.torque_upper_nm = trial.peak_torque_nm + torque_pad;
        trial.outcome = if trial.peak_torque_nm > q.max_torque_nm
            || trial.peak_side_n > q.max_side_n
        {
            Outcome::Exceeded
        } else if trial.torque_upper_nm <= q.max_torque_nm && trial.side_upper_n <= q.max_side_n {
            Outcome::WithinLimits
        } else {
            Outcome::Unresolved
        };
        trial
    }

    /// Refine candidates near a threshold. Count all evaluations, including retries.
    pub fn test(self, remaining: &mut usize) -> Result<Trial, String> {
        let mut n = 1024;
        loop {
            *remaining = remaining
                .checked_sub(n)
                .ok_or("drive evaluation budget exhausted")?;
            let trial = self.assess(n);
            if trial.outcome != Outcome::Unresolved || n >= 65536 {
                return Ok(trial);
            }
            n *= 4;
        }
    }

    /// Integrate signed work using midpoint torques. Independently compare
    /// the accumulated work with changes of kinetic energy at every grid edge.
    pub fn work(self, intervals: usize) -> Result<Work, String> {
        if !(16..=65536).contains(&intervals) {
            return Err("work needs 16..65536 intervals".into());
        }
        let dt = self.request.duration() / intervals as f64;
        let angle = TAU / intervals as f64;
        let start = self.sample(0.);
        let mut prev = start.x_m;
        let mut a = Work {
            intervals,
            input_j: 0.,
            load_j: 0.,
            guide_friction_j: 0.,
            drag_j: 0.,
            cycle_error_j: 0.,
            max_partial_error_j: 0.,
            max_kinetic_j: start.kinetic_j,
        };
        let mut measured = 0.;
        for i in 0..intervals {
            let p = self.sample((i as f64 + 0.5) * angle);
            let end = self.sample((i + 1) as f64 * angle);
            a.input_j += p.torque_nm * angle;
            a.drag_j += self.request.drag_ns_m * p.speed_m_s.powi(2) * dt;
            measured += (self.request.resistance_n + self.request.guide_friction_n)
                * (end.x_m - prev).abs();
            prev = end.x_m;
            a.max_kinetic_j = a.max_kinetic_j.max(end.kinetic_j);
            let error = a.input_j - measured - a.drag_j - (end.kinetic_j - start.kinetic_j);
            a.max_partial_error_j = a.max_partial_error_j.max(error.abs());
        }
        a.load_j = 2. * self.stroke_m * self.request.resistance_n;
        a.guide_friction_j = 2. * self.stroke_m * self.request.guide_friction_n;
        a.cycle_error_j = (a.input_j - a.load_j - a.guide_friction_j - a.drag_j).abs();
        Ok(a)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn example() -> Requirements {
        Requirements {
            stroke_mm: 80.,
            offset_mm: 12.,
            speed_rpm: 180.,
            resistance_n: 100.,
            guide_friction_n: 0.,
            slider_kg: 2.,
            drag_ns_m: 6.,
            max_torque_nm: 4.7,
            max_side_n: 32.,
            max_rod_mm: 260,
        }
    }

    #[test]
    fn yoke_slot_force_balances_couple_through_reversals() {
        assert!(example().yoke().is_none());
        let q = Requirements {
            offset_mm: 0.,
            ..example()
        };
        let d = q.yoke().unwrap();
        let bound = d.assess(1024);
        for i in -7999..=7999 {
            let t = TAU * f64::from(i) / 3977.;
            let p = d.sample(t);
            let f = p.slot_force_n.unwrap();
            assert_eq!(p.guide_reaction_n, 0.);
            assert_eq!(p.rod_compression_n, 0.);
            assert!((p.guide_moment_nm.unwrap() - f * d.crank_m * t.sin()).abs() < 1e-12);
            assert_eq!(p.guide_moment_nm.unwrap(), -p.torque_nm);
            assert!(p.torque_nm.abs() <= bound.torque_upper_nm);
            assert!((p.speed_m_s * d.request.duration() / TAU + d.crank_m * t.sin()).abs() < 1e-14);
        }
        assert!(d.work(16384).unwrap().cycle_error_j < 2e-7);
    }
    #[test]
    fn tight_limit_does_not_become_a_false_pass() {
        let d = example().size(195).unwrap();
        let mut tiny = 1023;
        assert!(d.test(&mut tiny).is_err());
        let mut budget = 200_000;
        let mut q = d.request;
        let tight = d.assess(65536);
        q.max_torque_nm = (tight.torque_upper_nm + tight.peak_torque_nm) / 2.;
        let trial = q.size(195).unwrap().test(&mut budget).unwrap();
        assert_eq!(trial.outcome, Outcome::Unresolved);
        assert_eq!(budget, 200000 - 1024 - 4096 - 16384 - 65536);
        q.max_torque_nm = 4.3;
        assert_eq!(
            q.size(195).unwrap().test(&mut budget).unwrap().outcome,
            Outcome::Exceeded
        );
        assert!(q.size(80).is_none() && q.size(261).is_none());
    }
    #[test]
    fn angular_derivatives_and_signs_cover_reversals() {
        for (h, s, b, rate) in [
            (0., 48., 96, 400.),
            (-60., 120., 253, 1100.),
            (12., 80., 195, 180.),
            (60., 150., 450, 1.),
        ] {
            let q = Requirements {
                stroke_mm: s,
                offset_mm: h,
                max_rod_mm: b,
                speed_rpm: rate,
                ..example()
            };
            let d = q.size(b).unwrap();
            let bounded = d.assess(1024);
            let omega = TAU / q.duration();
            for i in 0..10007 {
                let t = TAU * (i as f64 + 0.379) / 10007.;
                let p = d.sample(t);
                let (a, c) = (d.sample(t - 1e-5), d.sample(t + 1e-5));
                assert!((p.speed_m_s - (c.x_m - a.x_m) * omega / 2e-5).abs() < 1e-8);
                assert!(
                    (p.acceleration_m_s2 - (c.speed_m_s - a.speed_m_s) * omega / 2e-5).abs() < 1e-6
                );
                assert!(p.torque_nm.abs() <= bounded.torque_upper_nm);
                assert!(p.guide_reaction_n.abs() <= bounded.side_upper_n);
                let [fx, fy] = p.ground_reaction_n;
                assert!((fy + p.guide_reaction_n).abs() < 1e-12);
                let torque = d.crank_m * (t.cos() * fy - t.sin() * fx);
                assert!((p.torque_nm - torque).abs() < 1e-9);
            }
            assert!((d.stroke_m * 1000. - s).abs() < 1e-9);
        }
    }
    #[test]
    fn coasting_cycle_conserves_energy_and_returns_power() {
        let q = Requirements {
            resistance_n: 0.,
            drag_ns_m: 0.,
            ..example()
        };
        let d = q.size(190).unwrap();
        let w = d.work(16384).unwrap();
        assert!(w.cycle_error_j < 1e-11 && w.max_partial_error_j < 1e-7);
        assert!(w.max_kinetic_j > 0.5);
        assert!((0..360).any(|a| d.sample(f64::from(a).to_radians()).torque_nm < -0.1));
        assert!(d.work(0).is_err());
    }
}
