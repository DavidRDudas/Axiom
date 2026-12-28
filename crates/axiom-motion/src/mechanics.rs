//! Quasistatic lost motion and dimensional checks. See docs/algorithms/shaft.md.
use super::{Joint, Kind, Part, Result, V};
use serde::{Deserialize, Serialize};

/// Transverse backlash at the operating pitch circle of a zero-shift,
/// nominally zero-lash pair of involute spur gears (equal pressure angle).
pub fn spur_gap_mm(nominal_mm: f64, actual_mm: f64, pressure_deg: f64) -> Result<f64> {
    if !(0.001..=1e6).contains(&nominal_mm)
        || !(nominal_mm..=1.1 * nominal_mm).contains(&actual_mm)
        || !(1.0..=60.).contains(&pressure_deg)
    {
        return Err("invalid spur gear centre distance or reference angle".into());
    }
    let a = pressure_deg.to_radians();
    let aw = (a.cos() * nominal_mm / actual_mm).acos();
    Ok((2. * actual_mm * ((aw.tan() - aw) - (a.tan() - a))).max(0.))
}

/// Radial gap including the two independent diametral half-tolerances.
/// Radii are lower/upper envelopes of the actual two mating surfaces.
pub fn radial_gap_mm(
    pin: [f64; 2],
    bore: [f64; 2],
    shaft_tol: f64,
    bore_tol: f64,
) -> Result<[f64; 2]> {
    for ([lo, hi], t) in [(pin, shaft_tol), (bore, bore_tol)] {
        if !(0.0..=1e5).contains(&t) || !(lo > t / 2. && lo <= hi && hi <= 1e6) {
            return Err("invalid shaft or bore envelope".into());
        }
    }
    let variation = (shaft_tol + bore_tol) / 2.;
    Ok([bore[0] - pin[1] - variation, bore[1] - pin[0] + variation])
}

/// Elastic baseline for equal-material solid pin and thick hub.
/// Not a strength rating. Negative gap is radial interference.
pub fn elastic_withdrawal_n(
    gap_mm: f64,
    diameter_mm: f64,
    outer_mm: f64,
    length_mm: f64,
    modulus_mpa: f64,
    friction: f64,
) -> Result<f64> {
    if !gap_mm.is_finite()
        || !(0. < diameter_mm && diameter_mm < outer_mm && outer_mm <= 1e6)
        || !(0. < length_mm && length_mm <= 1e6 && modulus_mpa > 0. && modulus_mpa <= 1e7)
        || !(0.0..=2.).contains(&friction)
        || gap_mm.abs() >= diameter_mm / 2.
    {
        return Err("invalid elastic comparison dimensions or material".into());
    }
    let pressure =
        (-gap_mm).max(0.) * modulus_mpa / diameter_mm * (1. - (diameter_mm / outer_mm).powi(2));
    Ok(std::f64::consts::PI * diameter_mm * length_mm * friction * pressure)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ShaftFit {
    pub sleeve: String,
    pub shaft_diameter_tol_mm: f64,
    pub bore_diameter_tol_mm: f64,
    pub min_gap_mm: f64,
    pub max_gap_mm: f64,
    pub min_wall_mm: f64,
    pub min_engagement_mm: f64,
}
#[derive(Serialize, Debug)]
pub struct FitReport {
    pub sleeve: String,
    pub pilot_radius_mm: [f64; 2],
    pub bore_radius_mm: [f64; 2],
    pub radial_gap_mm: [f64; 2],
    pub wall_lower_mm: f64,
    pub shoulder_land_mm: f64,
    pub engagement_mm: f64,
}

// A wall band is a set of vertical triangles. Project every facet onto
// its supporting line in XZ. The perpendicular distance bounds every
// point from below. The largest vertex radius bounds it from above.
#[derive(Default)]
struct Band {
    lo: f64,
    hi: f64,
    wind: f64,
}
impl Band {
    fn add(&mut self, p: [V; 3], distance: f64, y: f64) {
        self.lo = if self.hi == 0. {
            distance
        } else {
            self.lo.min(distance)
        };
        for v in p {
            self.hi = self.hi.max(v.x.hypot(v.z));
        }
        // Oriented section at an interior height. Count shared vertices
        // half-open so a triangulation edge contributes once.
        let (mut up, mut down) = (None, None);
        for (a, b) in [(p[0], p[1]), (p[1], p[2]), (p[2], p[0])] {
            if (a.y > y) != (b.y > y) {
                let cut = a + (b - a) * ((y - a.y) / (b.y - a.y));
                if b.y > a.y {
                    up = Some(cut)
                } else {
                    down = Some(cut)
                }
            }
        }
        if let (Some(a), Some(b)) = (up, down) {
            self.wind += (a.x * b.z - a.z * b.x).atan2(a.x * b.x + a.z * b.z);
        }
    }
    fn radii(&self) -> Result<[f64; 2]> {
        if !(self.lo > GUARD && (self.wind.abs() - std::f64::consts::TAU).abs() < 1e-7) {
            return Err("SHAFT_PROFILE: expected one closed wall around the hinge axis".into());
        }
        Ok([self.lo - GUARD, self.hi + GUARD])
    }
}
const GUARD: f64 = 1e-7; // mm, budget for transformations and plane classification

impl ShaftFit {
    pub(crate) fn check(&self, parts: &[Part], joint: &Joint, pivot: &str) -> Result<FitReport> {
        if joint.kind != Kind::Hinge
            || joint.axis.y.abs() != 1.
            || joint.axis.x != 0.
            || joint.axis.z != 0.
            || joint.members.len() != 2
            || !joint.members.contains(&self.sleeve)
            || self.sleeve == pivot
            || !joint.members.iter().any(|name| name == pivot)
            || !(self.min_gap_mm >= 0.
                && self.min_gap_mm <= self.max_gap_mm
                && self.max_gap_mm <= 1e5
                && self.min_wall_mm > 0.
                && self.min_engagement_mm > 0.)
        {
            return Err(
                "SHAFT_SPEC: expected a vertical hinge with a stepped pivot and one sleeve".into(),
            );
        }
        let mesh = |name: &str| {
            &parts
                .iter()
                .find(|p| p.name == name)
                .expect("bound joint member")
                .mesh
        };
        let arm = mesh(&self.sleeve);
        let bounds = arm.bounds().ok_or("SHAFT_PROFILE: missing sleeve")?;
        let bottom = bounds.min.y;
        let height = (bounds.max.y - bottom) * 1000.;
        let shaft = mesh(pivot);
        let step = shaft.bounds().ok_or("SHAFT_PROFILE: missing pilot")?;
        let top = (step.max.y - bottom) * 1000.;
        let base = (step.min.y - bottom) * 1000.;
        let length = top.min(height) - GUARD;
        if !(base < -GUARD && length >= self.min_engagement_mm) {
            return Err("SHAFT_LENGTH: insufficient pilot engagement or missing shoulder".into());
        }
        let mut pilot = Band::default();
        let mut bore = Band::default();
        let mut outside = Band::default();
        let mut shoulder = Band::default();
        let mut seated = false;
        let origin = V::new(joint.origin.x, bottom, joint.origin.z);
        for (part, is_arm) in [(shaft, false), (arm, true)] {
            let stats = part.inspect();
            if stats.components != 1
                || stats.genus != Some(i64::from(is_arm))
                || stats.triangles > 8192
            {
                return Err("SHAFT_TOPOLOGY: need one solid pilot and a single through bore, up to 8192 triangles each".into());
            }
            for tri in part.triangles() {
                let p = tri.map(|i| (part.positions()[i as usize] - origin) * 1000.);
                let [a, b, c] = p;
                let n = (b - a).cross(c - a).normalize();
                let lo = a.y.min(b.y).min(c.y);
                let hi = a.y.max(b.y).max(c.y);
                if !n.is_finite() || p.iter().any(|v| v.abs().max_element() > 1e5) {
                    return Err("SHAFT_PRECISION: invalid face or scale".into());
                }
                if hi - lo <= GUARD && n.y.abs() > 0.99999999 {
                    if !is_arm && lo.abs() <= GUARD && hi.abs() <= GUARD && n.y > 0. {
                        seated = true;
                    } else if !((lo - if is_arm { 0. } else { base }).abs() <= GUARD && n.y < 0.
                        || (hi - if is_arm { height } else { top }).abs() <= GUARD && n.y > 0.)
                    {
                        return Err(
                            "SHAFT_SEAT: unsupported step, blind hole or misplaced shoulder".into(),
                        );
                    }
                    continue;
                }
                let d = |v: V| n.x * v.x + n.z * v.z;
                let dist = d(a);
                if n.y.abs() > 1e-9
                    || !(dist.abs() > GUARD
                        && (d(b) - dist).abs() <= GUARD
                        && (d(c) - dist).abs() <= GUARD)
                {
                    return Err(
                        "SHAFT_PROFILE: need straight, axis-visible pilot, bore and outer walls"
                            .into(),
                    );
                }
                let (band, level) = if is_arm {
                    (
                        if dist < 0. { &mut bore } else { &mut outside },
                        height / 2.,
                    )
                } else if dist > 0. && lo >= -GUARD {
                    (&mut pilot, top / 2.)
                } else if dist > 0. && hi <= GUARD {
                    (&mut shoulder, base / 2.)
                } else {
                    return Err(
                        "SHAFT_SEAT: a stepped solid shaft must end its shoulder at the sleeve"
                            .into(),
                    );
                };
                band.add(p, dist.abs(), level);
            }
        }
        let pin = pilot.radii()?;
        let hole = bore.radii()?;
        let gap = radial_gap_mm(
            pin,
            hole,
            self.shaft_diameter_tol_mm,
            self.bore_diameter_tol_mm,
        )?;
        let inner = hole[1] + self.bore_diameter_tol_mm / 2.;
        let wall = outside.radii()?[0] - inner;
        let land = wall.min(shoulder.radii()?[0] - inner);
        if !seated || land <= 0. || wall < self.min_wall_mm {
            return Err(format!(
                "SHAFT_WALL: inadequate shoulder or wall on {} ({wall:.6} mm)",
                self.sleeve
            ));
        }
        if gap[0] <= 0. || gap[0] < self.min_gap_mm || gap[1] > self.max_gap_mm {
            return Err(format!(
                "SHAFT_GAP: {} radial gap [{:.6}, {:.6}] mm outside required positive [{}, {}] mm",
                self.sleeve, gap[0], gap[1], self.min_gap_mm, self.max_gap_mm
            ));
        }
        Ok(FitReport {
            sleeve: self.sleeve.clone(),
            pilot_radius_mm: pin,
            bore_radius_mm: hole,
            radial_gap_mm: gap,
            wall_lower_mm: wall,
            shoulder_land_mm: land,
            engagement_mm: length,
        })
    }
}

/// Play operator on a piecewise-linear, ordered driver. Starts on the
/// positive travel flank. A reversal can stop short of engaging the other
/// flank. Keep the previous output through these nested minor loops.
pub(crate) fn follow(driver: &[[f64; 2]], k: f64, width: f64) -> Result<Vec<[f64; 2]>> {
    let mut keys = vec![[0., 0.]];
    let mut last: f64 = 0.;
    for pair in driver.windows(2) {
        let [start, a] = pair[0];
        let [end, b] = pair[1];
        let (u, v) = (a * k.abs(), b * k.abs());
        if !u.is_finite() || !v.is_finite() {
            return Err("nonfinite rack angle".into());
        }
        let next = last.clamp(v, v + width);
        if next != last {
            let contact = if next > last { last } else { last - width };
            let f = (contact - u) / (v - u);
            if f > 0. && f < 1. {
                let t = start + (end - start) * f;
                if t as f32 > start as f32 && (t as f32) < end as f32 {
                    keys.push([t, last * k.signum()]);
                } else if (contact - u).abs().min((contact - v).abs()) > 1e-10 {
                    return Err("rack take-up is too close to another key for playback".into());
                }
            }
        }
        keys.push([end, next * k.signum()]);
        last = next;
    }
    Ok(keys)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn nested_play_and_signed_takeup() {
        let input = [
            [0., 0.],
            [1., 10.],
            [2., 8.],
            [3., 9.],
            [4., 4.],
            [5., 5.],
            [6., 10.],
        ];
        let expected = [
            [0., 0.],
            [1., 10.],
            [2., 10.],
            [3., 10.],
            [3.4, 10.],
            [4., 7.],
            [5., 7.],
            [5.4, 7.],
            [6., 10.],
        ];
        for k in [-1., 1.] {
            let out = follow(&input, k, 3.).unwrap();
            assert_eq!(out.len(), expected.len());
            for (sample, [t, y]) in out.iter().zip(expected) {
                assert!((sample[0] - t).abs() < 1e-12);
                assert_eq!(sample[1], y * k);
            }
        }
        assert_eq!(follow(&input, 1., 0.).unwrap(), input);
    }
    #[test]
    fn gear_and_diameter_envelopes() {
        assert!(spur_gap_mm(132., 132., 20.).unwrap() < 1e-10);
        let slope = spur_gap_mm(132., 132.000001, 20.).unwrap() * 1e6;
        assert!((slope - 2. * 20f64.to_radians().tan()).abs() < 1e-6);
        assert!(spur_gap_mm(150., 140., 20.).is_err());
        let [low, high] = radial_gap_mm([4.; 2], [4.025; 2], 0.01, 0.02).unwrap();
        assert!((low - 0.01).abs() < 1e-12 && (high - 0.04).abs() < 1e-12);
        assert!(radial_gap_mm([1., 0.9], [2.; 2], 0., 0.).is_err());
        assert_eq!(
            elastic_withdrawal_n(low, 8., 20., 15., 200000., 0.1).unwrap(),
            0.
        );
        assert!(elastic_withdrawal_n(-0.006, 8., 20., 15., 200000., 0.1).unwrap() > 4700.);
    }
}
