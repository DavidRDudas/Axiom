//! A crank and connecting rod driving a pin along the line y = offset.
use super::{ClosureError, Transmission, V};

#[derive(Clone, Copy, Debug)]
pub struct SliderPose {
    pub position_m: f64,
    pub rod_angle: f64,
}

/// The positive branch places the pin ahead of the crank tip along +X.
pub fn slider_crank(
    crank: f64,
    rod: f64,
    offset: f64,
    angle: f64,
    positive: bool,
) -> Result<SliderPose, ClosureError> {
    if !(crank > 0. && rod > 0.) || ![crank, rod, offset, angle].into_iter().all(f64::is_finite) {
        return Err(ClosureError::Invalid);
    }
    let scale = crank.max(rod).max(offset.abs());
    let eps = 64. * f64::EPSILON;
    let [a, b, h] = [crank, rod, offset].map(|x| x / scale);
    if a.min(b) <= eps {
        return Err(ClosureError::Precision);
    }
    let tip = a * V::from_angle(angle);
    let y = h - tip.y;
    let margin = b - y.abs();
    if margin < -eps {
        return Err(ClosureError::Unreachable);
    }
    if margin <= eps {
        return Err(ClosureError::Singular);
    }
    let dx = (margin * (b + y.abs())).sqrt() * if positive { 1. } else { -1. };
    let rod_angle = y.atan2(dx);
    let position_m = (tip.x + dx) * scale;
    let err = (tip + b * V::from_angle(rod_angle)).distance(V::new(position_m / scale, h));
    if !err.is_finite() || err > 4. * eps || err * scale > 1e-9 {
        return Err(ClosureError::Precision);
    }
    Ok(SliderPose {
        position_m,
        rod_angle,
    })
}

#[derive(Clone, Copy, Debug)]
pub struct SliderLoop {
    crank: f64,
    rod: f64,
    offset: f64,
    start: f64,
    positive: bool,
    rest: SliderPose,
}
impl SliderLoop {
    pub fn from_rest(tip: V, pin: V) -> Result<Self, ClosureError> {
        let crank = tip.length();
        let rod = pin.distance(tip);
        let start = tip.to_angle();
        let positive = pin.x > tip.x;
        let rest = slider_crank(crank, rod, pin.y, start, positive)?;
        if (rest.position_m - pin.x).abs() > 1e-10 {
            return Err(ClosureError::Precision);
        }
        Ok(Self {
            crank,
            rod,
            start,
            positive,
            rest,
            offset: pin.y,
        })
    }
    fn pose(&self, drive: f64) -> Result<SliderPose, ClosureError> {
        slider_crank(
            self.crank,
            self.rod,
            self.offset,
            self.start + drive,
            self.positive,
        )
    }
    /// Relative rod turn (rad), and slider displacement from rest (m).
    pub fn changes(&self, drive: f64) -> Result<[f64; 2], ClosureError> {
        let p = self.pose(drive)?;
        Ok([
            p.rod_angle - self.rest.rod_angle - drive,
            p.position_m - self.rest.position_m,
        ])
    }
    pub fn transmission(&self, drive: f64) -> Result<Transmission, ClosureError> {
        let p = self.pose(drive)?;
        let projection = p.rod_angle.cos();
        if projection.abs() <= 1e-8 {
            return Err(ClosureError::Singular);
        }
        Ok(Transmission {
            input_arm_m: self.crank * (p.rod_angle - (self.start + drive)).sin(),
            output_projection: projection,
        })
    }
    /// Bound |d(local angle)/d(theta)| and |d(stroke)/d(theta)| over a span.
    pub fn gains(&self, drive: f64, excursion: f64) -> Result<[f64; 2], ClosureError> {
        if !drive.is_finite() || !excursion.is_finite() || excursion < 0. {
            return Err(ClosureError::Invalid);
        }
        let guard = 256. * f64::EPSILON * (1. + drive.abs() + excursion);
        let a = self.crank / self.rod;
        let h = self.offset / self.rod;
        let y = ((h - a * (self.start + drive).sin()).abs() + a * excursion.min(2.))
            .min(h.abs() + a)
            + guard * (1. + a + h.abs());
        if y >= 1. {
            return Err(ClosureError::Singular);
        }
        let min_cos = ((1. - y) * (1. + y)).sqrt();
        Ok([1. + a / min_cos, self.crank / min_cos])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn load_ratios_match_finite_differences_on_both_branches() {
        for sign in [false, true] {
            let pin = slider_crank(0.042, 0.125, 0.013, 0., sign).unwrap();
            let s =
                SliderLoop::from_rest(V::new(0.042, 0.), V::new(pin.position_m, 0.013)).unwrap();
            for i in -180..=180 {
                let angle = (i as f64).to_radians();
                let t = s.transmission(angle).unwrap();
                let eps = 1e-5;
                let v = (s.changes(angle + eps).unwrap()[1] - s.changes(angle - eps).unwrap()[1])
                    / (2. * eps);
                assert!((v - t.ratio()).abs() < 1e-10);
                let [force, torque] = t.balance(125.).unwrap();
                assert!((force * t.output_projection - 125.).abs() < 1e-12);
                assert!((torque - 125. * v).abs() < 1e-8);
                assert!(t.ratio().abs() <= s.gains(angle, 0.01).unwrap()[1]);
            }
        }
    }
    #[test]
    fn refuses_tangent_unreachable_and_unsafe_spans() {
        assert!(matches!(
            slider_crank(1., 1., 1., 0., true),
            Err(ClosureError::Singular)
        ));
        assert!(matches!(
            slider_crank(1., 1., 2., 0., true),
            Err(ClosureError::Unreachable)
        ));
        let s = SliderLoop::from_rest(V::X, V::new(1.5, 0.)).unwrap();
        assert!(s.gains(0., std::f64::consts::PI).is_err());
    }
}
