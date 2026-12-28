//! Position and ideal load transmission for planar linkages, independent of meshes.
//! See docs/algorithms/solver.md for the branch convention and error bounds.
use glam::DVec2 as V;
mod slider;
pub use slider::{SliderLoop, SliderPose, slider_crank};

/// Axial coordinate of a centred Scotch yoke, in metres.
pub fn yoke_position(crank: f64, angle: f64) -> Result<f64, ClosureError> {
    if crank.is_finite() && crank > 0. && angle.is_finite() {
        Ok(crank * angle.cos())
    } else {
        Err(ClosureError::Invalid)
    }
}

/// The block follows the crank pin but stays parallel to the slot.
#[derive(Debug, Clone, Copy)]
pub struct YokeLoop {
    pub radius: f64,
    start: f64,
    origin: f64,
}
impl YokeLoop {
    pub fn from_rest(tip: V, block: V, slot: V) -> Result<Self, ClosureError> {
        let radius = tip.length();
        let start = tip.to_angle();
        let origin = yoke_position(radius, start)?;
        if !block.is_finite()
            || !slot.is_finite()
            || tip.distance(block) > 1e-10
            || (origin - slot.x).abs() > 1e-10
            || radius < 1e-9
        {
            return Err(ClosureError::Invalid);
        }
        Ok(Self {
            radius,
            start,
            origin,
        })
    }
    pub fn changes(self, drive: f64) -> Result<[f64; 2], ClosureError> {
        Ok([
            -drive,
            yoke_position(self.radius, self.start + drive)? - self.origin,
        ])
    }
    pub fn transmission(self, drive: f64) -> Transmission {
        Transmission {
            input_arm_m: -self.radius * (self.start + drive).sin(),
            output_projection: 1.,
        }
    }
}

/// A two-force rod. Positive axial force is compression. Output projection
/// is a signed lever arm in metres for a rocker, dimensionless for a guide.
#[derive(Clone, Copy, Debug)]
pub struct Transmission {
    pub input_arm_m: f64,
    pub output_projection: f64,
}
impl Transmission {
    pub fn ratio(self) -> f64 {
        self.input_arm_m / self.output_projection
    }
    /// Return (rod compression in N, required drive torque in N m).
    pub fn balance(self, demand: f64) -> Result<[f64; 2], ClosureError> {
        let rod = demand / self.output_projection;
        let input = rod * self.input_arm_m;
        if !rod.is_finite() || !input.is_finite() {
            return Err(ClosureError::Precision);
        }
        Ok([rod, input])
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Branch {
    Left,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClosureError {
    Invalid,
    Unreachable,
    Singular,
    Precision,
}

#[derive(Debug, Clone, Copy)]
pub struct Pose {
    /// Absolute angles in radians measured from the fixed ground link.
    pub coupler: f64,
    pub rocker: f64,
    pub closure_error_m: f64,
}

/// Ground pivots are at (0,0) and (ground,0). The input crank starts at the
/// first pivot. Branch is the side of the directed line from its moving tip
/// to the second ground pivot on which the remaining joint must lie.
pub fn four_bar(
    ground: f64,
    crank: f64,
    coupler: f64,
    rocker: f64,
    drive: f64,
    branch: Branch,
) -> Result<Pose, ClosureError> {
    let lengths = [ground, crank, coupler, rocker];
    if !drive.is_finite() || lengths.iter().any(|&x| !x.is_finite() || x <= 0.) {
        return Err(ClosureError::Invalid);
    }
    let scale = lengths.into_iter().fold(0_f64, f64::max);
    let [g, a, b, c] = lengths.map(|v| v / scale);
    let guard = 64. * f64::EPSILON;
    if [g, a, b, c].into_iter().any(|v| v <= guard) {
        return Err(ClosureError::Precision);
    }
    let delta = V::new(g, 0.) - V::from_angle(drive) * a;
    let d = delta.length();
    let inner = d - (b - c).abs();
    let outer = b + c - d;
    if inner < -guard || outer < -guard {
        return Err(ClosureError::Unreachable);
    }
    if d <= guard || inner <= guard || outer <= guard {
        return Err(ClosureError::Singular);
    }
    let u = delta / d;
    let along = 0.5 * (d + (b - c) * (b + c) / d);
    let height = ((b + c + d) * outer * inner * (d + (b - c).abs())).sqrt() / (2. * d);
    let side = match branch {
        Branch::Left => 1.,
        Branch::Right => -1.,
    };
    let link = along * u + side * height * u.perp();
    let arm = link - delta;
    let coupler = link.y.atan2(link.x);
    let rocker = arm.y.atan2(arm.x);
    // Reconstruct from the published angles. Avoid accepting an ill-scaled
    // result solely because the components were normalized.
    let from_tip = V::from_angle(coupler) * b;
    let from_base = V::from_angle(rocker) * c;
    let error = (from_tip - from_base - delta).length();
    let closure_error_m = error * scale;
    if !error.is_finite()
        || error > 4. * guard
        || closure_error_m > 1e-9
        || side * u.perp_dot(from_tip) <= 0.
    {
        return Err(ClosureError::Precision);
    }
    Ok(Pose {
        coupler,
        rocker,
        closure_error_m,
    })
}

/// Fixed ground pivots at the origin and (ground, 0). The solved rest
/// geometry selects the branch once, independently of playback order.
#[derive(Clone, Copy, Debug)]
pub struct PlanarLoop {
    ground: f64,
    crank: f64,
    bar: f64,
    arm: f64,
    start: f64,
    branch: Branch,
    rest: Pose,
}

impl PlanarLoop {
    pub fn transmission(&self, drive: f64) -> Result<Transmission, ClosureError> {
        let theta = self.start + drive;
        let p = four_bar(
            self.ground,
            self.crank,
            self.bar,
            self.arm,
            theta,
            self.branch,
        )?;
        let projection = (p.coupler - p.rocker).sin();
        if projection.abs() <= 1e-8 {
            return Err(ClosureError::Singular);
        }
        Ok(Transmission {
            input_arm_m: self.crank * (p.coupler - theta).sin(),
            output_projection: self.arm * projection,
        })
    }
    pub fn from_rest(ground: f64, tip: V, pin: V) -> Result<Self, ClosureError> {
        let base = V::new(ground, 0.);
        let crank = tip.length();
        let bar = pin.distance(tip);
        let arm = pin.distance(base);
        let start = tip.to_angle();
        let branch = if (base - tip).perp_dot(pin - tip) > 0. {
            Branch::Left
        } else {
            Branch::Right
        };
        let rest = four_bar(ground, crank, bar, arm, start, branch)?;
        if (tip + bar * V::from_angle(rest.coupler)).distance(pin) > 1e-10
            || (base + arm * V::from_angle(rest.rocker)).distance(pin) > 1e-10
        {
            return Err(ClosureError::Precision);
        }
        Ok(Self {
            ground,
            crank,
            bar,
            arm,
            start,
            branch,
            rest,
        })
    }

    /// Local hinge changes in radians. The coupler is a child of the
    /// input crank, whereas the output rotates relative to ground.
    pub fn changes(&self, drive: f64) -> Result<[f64; 2], ClosureError> {
        let p = four_bar(
            self.ground,
            self.crank,
            self.bar,
            self.arm,
            self.start + drive,
            self.branch,
        )?;
        Ok([
            p.coupler - self.rest.coupler - drive,
            p.rocker - self.rest.rocker,
        ])
    }

    /// Upper bounds on |d(local angle)/d(input)| for a whole input span.
    /// A triangle with a vanishing transmission angle has no finite bound.
    pub fn gains(&self, drive: f64, excursion: f64) -> Result<[f64; 2], ClosureError> {
        if !drive.is_finite() || !excursion.is_finite() || excursion < 0. {
            return Err(ClosureError::Invalid);
        }
        let scale = self.ground.max(self.crank).max(self.bar).max(self.arm);
        let [g, a, b, c] = [self.ground, self.crank, self.bar, self.arm].map(|l| l / scale);
        let d = (V::new(g, 0.) - a * V::from_angle(self.start + drive)).length();
        // The crank tip moves by at most its arc length. Include roundoff
        // in the enclosure, including for unwrapped multi-turn angles.
        let guard = 256. * f64::EPSILON * (1. + drive.abs() + excursion);
        let reach = a * excursion.min(2.) + guard;
        let lo = (d - reach).max((g - a).abs() - guard);
        let hi = (d + reach).min(g + a + guard);
        if lo <= (b - c).abs() + guard || hi >= b + c - guard {
            return Err(ClosureError::Singular);
        }
        // cos(transmission) is monotonic in d, so the minimum sine
        // occurs at an endpoint. Use the same factored area as four_bar.
        let sin = |x: f64| {
            ((b + c + x) * (b + c - x) * (x - (b - c).abs()) * (x + (b - c).abs())).sqrt()
                / (2. * b * c)
        };
        let lower = sin(lo).min(sin(hi)) - guard;
        if !lower.is_finite() || lower <= 0. {
            return Err(ClosureError::Precision);
        }
        Ok([1. + a / (b * lower), a / (c * lower)])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::PI;

    #[test]
    fn both_branches_close_and_preserve_orientation_across_a_full_turn() {
        for degrees in -180..=180 {
            let t = (degrees as f64).to_radians();
            let tip = 0.046 * V::from_angle(t);
            let fixed = V::new(0.16, 0.);
            for (branch, sign) in [(Branch::Left, 1.), (Branch::Right, -1.)] {
                let pose = four_bar(0.16, 0.046, 0.146, 0.096, t, branch).unwrap();
                let p = tip + 0.146 * V::from_angle(pose.coupler);
                let q = fixed + 0.096 * V::from_angle(pose.rocker);
                assert!(p.distance(q) < 1e-14 && pose.closure_error_m < 1e-14);
                assert!(sign * (fixed - tip).perp_dot(p - tip) > 0.);
            }
        }
    }

    #[test]
    fn parallelogram_angles_and_singular_or_impossible_assemblies() {
        for scale in [1e-7, 1., 1e4] {
            let pose =
                four_bar(2. * scale, scale, 2. * scale, scale, PI / 3., Branch::Left).unwrap();
            assert!(pose.coupler.abs() < 1e-14 && (pose.rocker - PI / 3.).abs() < 1e-14);
        }
        let error = |g, b, c| four_bar(g, 1., b, c, 0., Branch::Left).unwrap_err();
        assert_eq!(error(1., 1., 1.), ClosureError::Singular);
        assert_eq!(error(3., 1., 1.), ClosureError::Singular);
        assert_eq!(error(2., 2., 1.), ClosureError::Singular);
        assert_eq!(error(2., 3., 1.), ClosureError::Unreachable);
        assert_eq!(error(4., 1., 1.), ClosureError::Unreachable);
        assert_eq!(error(2., 1., 0.), ClosureError::Invalid);
        assert_eq!(error(f64::NAN, 1., 1.), ClosureError::Invalid);
        assert_eq!(error(1e20, 1., 1.), ClosureError::Precision);
        assert!(four_bar(3. - 1e-9, 1., 1., 1., 0., Branch::Left).is_ok());
    }
}
