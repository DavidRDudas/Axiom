//! Centred mechanisms only. Distance and load ranges are independent of meshes.
//! See docs/algorithms/tolerance.md for units, coverage and stopping rules.
use super::{Drive, Outcome, PI, TAU, geometry};
use serde::Serialize;
use std::ops::{Add, Mul, Neg};

#[derive(Clone, Copy, Debug, Serialize)]
pub struct Witness {
    pub angle_rad: f64,
    pub crank_mm: f64,
    pub rod_mm: Option<f64>,
    pub slider_kg: f64,
    pub resistance_n: f64,
    pub torque_nm: f64,
    pub side_n: f64,
}

#[derive(Debug, Serialize)]
pub struct Assessment {
    pub outcome: Outcome,
    pub cells: usize,
    pub probes: usize,
    pub witness: Option<Witness>,
    // No partial maxima are published as full-cycle limits.
    pub bounds: Option<Bounds>,
}

#[derive(Default, Debug, Serialize)]
pub struct Bounds {
    pub torque_nm: f64,
    pub side_n: f64,
    pub guide_moment_nm: f64,
}

#[derive(Clone, Copy, Debug)]
struct Range(f64, f64);
impl Range {
    fn radius(self) -> f64 {
        (self.1 - self.0) * 0.5
    }
    fn middle(self) -> f64 {
        (self.0 + self.1) * 0.5
    }
    fn abs_max(self) -> f64 {
        self.0.abs().max(self.1.abs())
    }
    fn around(mid: f64, radius: f64) -> Self {
        Self((mid - radius).next_down(), (mid + radius).next_up())
    }
    fn positive_recip(self) -> Self {
        debug_assert!(self.0 > 0.);
        Self(self.1.recip().next_down(), self.0.recip().next_up())
    }
    fn sqrt(self) -> Self {
        debug_assert!(self.0 > 0.);
        Self(self.0.sqrt().next_down(), self.1.sqrt().next_up())
    }
    fn constant(x: f64) -> Self {
        Self(x, x)
    }
}
impl Add for Range {
    type Output = Self;
    fn add(self, b: Self) -> Self {
        Self((self.0 + b.0).next_down(), (self.1 + b.1).next_up())
    }
}
impl Neg for Range {
    type Output = Self;
    fn neg(self) -> Self {
        Self(-self.1, -self.0)
    }
}
impl Mul for Range {
    type Output = Self;
    fn mul(self, b: Self) -> Self {
        let [p, q, r, s] = [self.0 * b.0, self.0 * b.1, self.1 * b.0, self.1 * b.1];
        Self(
            p.min(q).min(r).min(s).next_down(),
            p.max(q).max(r).max(s).next_up(),
        )
    }
}

#[derive(Clone, Copy)]
struct Cell {
    // theta, crank radius and rod pitch in SI
    axes: [Range; 3],
    depth: u8,
}

impl Cell {
    fn split(self) -> [Self; 2] {
        let [t, r, l] = self.axes;
        let mut dim = 0;
        let mut width = t.radius();
        for (j, x) in [(1, r), (2, l)] {
            if x.0 > 0. && x.radius() > width * x.0 {
                width = x.radius() / x.0;
                dim = j;
            }
        }
        let mut halves = [self; 2];
        let mid = self.axes[dim].middle();
        halves[0].axes[dim].1 = mid;
        halves[1].axes[dim].0 = mid;
        halves[0].depth += 1;
        halves[1].depth += 1;
        halves
    }
    fn bounds(self, d: Drive, mass: Range, load: Range) -> Bounds {
        let [t, r, l] = self.axes;
        let (s, c) = t.middle().sin_cos();
        // Unit Lipschitz constant plus slack for rounded angles and libm.
        let sn = Range::around(s, t.radius() + 1e-13);
        let cs = Range::around(c, t.radius() + 1e-13);
        let (v, a, slope) = if d.scotch_yoke {
            (-r * sn, -r * cs, Range::constant(0.))
        } else {
            let k = r * l.positive_recip();
            let u = k * sn;
            let sec = (Range::constant(1.) + -(u * u)).sqrt().positive_recip();
            let z = u * sec;
            (
                -r * sn + -(z * r * cs),
                -r * cs + z * r * sn + -(r * k * cs * cs * sec * sec * sec),
                -z,
            )
        };
        // A centred mechanism with L>r reverses only at multiples of pi.
        // The initial partition puts those angles on cell boundaries.
        let resistance = if t.middle() < PI { -load } else { load };
        let w = Range::around(TAU / d.request.duration(), 1e-12);
        let force = mass * w * w * a + Range::constant(d.request.drag_ns_m) * w * v + resistance;
        let pad = |x: f64| x * (1. + 1e-11) + 1e-11;
        let torque_nm = pad((force * v).abs_max());
        Bounds {
            torque_nm,
            side_n: if d.scotch_yoke {
                0.
            } else {
                pad((force * slope).abs_max())
            },
            guide_moment_nm: if d.scotch_yoke { torque_nm } else { 0. },
        }
    }
}

impl Drive {
    /// Change only the true pitches. Rail and bed geometry belong to the caller.
    pub fn with_pitches(mut self, r_mm: f64, l_mm: f64) -> Option<Self> {
        if self.request.offset_mm != 0.
            || !(22.0..=77.).contains(&r_mm)
            || (if self.scotch_yoke {
                l_mm != 0.
            } else {
                !(r_mm + 10.0..=502.).contains(&l_mm)
            })
        {
            return None;
        }
        self.crank_m = r_mm * 0.001;
        self.rod_m = l_mm * 0.001;
        self.min_x_m = self.rod_m - self.crank_m;
        self.max_x_m = self.rod_m + self.crank_m;
        self.stroke_m = 2. * self.crank_m;
        Some(self)
    }

    /// Range check over an entire turn and independent pitch and load variation.
    /// For the yoke the caller supplies min(torque limit, guide moment limit).
    pub fn test_tolerances(
        self,
        dr_mm: f64,
        dl_mm: f64,
        variation_pct: f64,
        remaining: &mut usize,
    ) -> Result<Assessment, String> {
        let q = self.request;
        q.validate()?;
        if q.offset_mm != 0.
            || !(0.0..=1.).contains(&dr_mm)
            || !(0.0..=1.).contains(&dl_mm)
            || !(0.0..=50.).contains(&variation_pct)
            || self.scotch_yoke && dl_mm != 0.
            || !self.scotch_yoke && self.rod_m <= self.crank_m + 0.01
        {
            return Err("invalid centred tolerance domain".into());
        }
        let variation = variation_pct / 100.;
        let mass = Range::around(q.slider_kg, q.slider_kg * variation);
        let load = Range::around(
            q.resistance_n + q.guide_friction_n,
            q.resistance_n * variation,
        );
        let r = Range::around(self.crank_m, dr_mm * 0.001);
        let l = if self.scotch_yoke {
            Range::constant(0.)
        } else {
            Range::around(self.rod_m, dl_mm * 0.001)
        };
        let mut result = Assessment {
            outcome: Outcome::Unresolved,
            cells: 0,
            probes: 0,
            witness: None,
            bounds: None,
        };
        let mut upper = Bounds::default();
        let mut stack = Vec::new();
        let charge = |left: &mut usize| -> Result<(), String> {
            *left = left.checked_sub(1).ok_or("tolerance budget exhausted")?;
            Ok(())
        };
        let mut unknown = false;
        for i in 0..512 {
            let theta = Range(TAU * i as f64 / 512., TAU * (i + 1) as f64 / 512.);
            stack.push(Cell {
                axes: [theta, r, l],
                depth: 0,
            });
            while let Some(cell) = stack.pop() {
                if result.cells >= 65536 {
                    return Ok(result);
                }
                charge(remaining)?;
                result.cells += 1;
                let b = cell.bounds(self, mass, load);
                if b.torque_nm <= q.max_torque_nm && b.side_n <= q.max_side_n {
                    upper.torque_nm = upper.torque_nm.max(b.torque_nm);
                    upper.side_n = upper.side_n.max(b.side_n);
                    upper.guide_moment_nm = upper.guide_moment_nm.max(b.guide_moment_nm);
                    continue;
                }
                // An interval straddling the limit is not evidence of failure.
                // Probe physical dimensions within this cell, then subdivide.
                let [angle, radius, length] = cell.axes;
                let t = angle.middle();
                for radius_m in [radius.0.next_up(), radius.1.next_down()] {
                    for rod_m in if self.scotch_yoke {
                        [0., 0.]
                    } else {
                        [length.0.next_up(), length.1.next_down()]
                    } {
                        let mut actual = self;
                        actual.crank_m = radius_m;
                        actual.rod_m = rod_m;
                        for m in [1. - variation, 1. + variation] {
                            for f in [1. - variation, 1. + variation] {
                                charge(remaining)?;
                                result.probes += 1;
                                actual.request.slider_kg = q.slider_kg * m;
                                actual.request.resistance_n = q.resistance_n * f;
                                let p = actual.sample(t);
                                let torque_nm = p.torque_nm.abs();
                                let side_n = p.guide_reaction_n.abs();
                                if torque_nm > q.max_torque_nm + 1e-10
                                    || side_n > q.max_side_n + 1e-9
                                {
                                    result.outcome = Outcome::Exceeded;
                                    result.witness = Some(Witness {
                                        angle_rad: t,
                                        crank_mm: 1000. * radius_m,
                                        rod_mm: (!self.scotch_yoke).then_some(1000. * rod_m),
                                        slider_kg: actual.request.slider_kg,
                                        resistance_n: actual.request.resistance_n,
                                        torque_nm,
                                        side_n,
                                    });
                                    return Ok(result);
                                }
                            }
                        }
                        if self.scotch_yoke {
                            break;
                        }
                    }
                }
                if cell.depth >= 24 {
                    unknown = true;
                } else {
                    let [a, b] = cell.split();
                    stack.push(b);
                    stack.push(a);
                }
            }
        }
        if !unknown {
            result.bounds = Some(upper);
            result.outcome = Outcome::WithinLimits;
        }
        Ok(result)
    }
}

/// Independent of packaging rules. Indicator reads zero at outer dead centre.
/// For fixed angle travel increases with radius and decreases with rod length.
pub fn indicator_mm(crank_mm: f64, rod_mm: Option<f64>, angle_deg: f64) -> Option<f64> {
    if !(0.01..=10000.).contains(&crank_mm)
        || !angle_deg.is_finite()
        || rod_mm.is_some_and(|l| !l.is_finite() || l <= crank_mm || l > 100000.)
    {
        return None;
    }
    let l = rod_mm.unwrap_or_default();
    let x = geometry(crank_mm, l, 0., angle_deg.to_radians())[0];
    Some(crank_mm + l - x)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drive::Requirements;
    fn input() -> Requirements {
        Requirements {
            stroke_mm: 80.,
            offset_mm: 0.,
            slider_kg: 2.,
            resistance_n: 100.,
            guide_friction_n: 0.,
            drag_ns_m: 6.,
            max_torque_nm: 5.1,
            max_side_n: 32.,
            max_rod_mm: 500,
            speed_rpm: 180.,
        }
    }
    #[test]
    fn guide_friction_does_not_vary_with_external_load() {
        let q = Requirements {
            guide_friction_n: 3.,
            max_torque_nm: 5.4,
            ..input()
        };
        let d = q.size(166).unwrap();
        let work = d.work(8192).unwrap();
        assert!((work.guide_friction_j - 0.48).abs() < 1e-10);
        assert!((work.load_j - 16.).abs() < 1e-10);
        let w = d
            .test_tolerances(0.25, 0.35, 10., &mut 2_000_000)
            .unwrap()
            .witness
            .unwrap();
        assert!((w.resistance_n - 110.).abs() < 1e-10);
        let mut actual = d.with_pitches(w.crank_mm, w.rod_mm.unwrap()).unwrap();
        actual.request.slider_kg = w.slider_kg;
        actual.request.resistance_n = w.resistance_n;
        assert!((actual.sample(w.angle_rad).guide_reaction_n.abs() - w.side_n).abs() < 1e-9);
        assert!(w.side_n > 32.);
        assert_eq!(
            q.size(167)
                .unwrap()
                .test_tolerances(0.25, 0.35, 10., &mut 2_000_000)
                .unwrap()
                .outcome,
            Outcome::WithinLimits
        );
    }
    #[test]
    fn side_failure_replays_at_witness() {
        let d = input().size(162).unwrap();
        let mut budget = 2_000_000;
        let nominal = d.test_tolerances(0., 0., 10., &mut budget).unwrap();
        assert_eq!(nominal.outcome, Outcome::WithinLimits);
        let result = d.test_tolerances(0.25, 0.35, 10., &mut budget).unwrap();
        assert_eq!(result.outcome, Outcome::Exceeded);
        assert!(result.bounds.is_none());
        let w = result.witness.unwrap();
        let mut actual = d.with_pitches(w.crank_mm, w.rod_mm.unwrap()).unwrap();
        actual.request.resistance_n = w.resistance_n;
        actual.request.slider_kg = w.slider_kg;
        assert!((actual.sample(w.angle_rad).guide_reaction_n.abs() - w.side_n).abs() < 1e-10);
        assert!(w.side_n > 32.);
        assert!(d.test_tolerances(0.25, 0.35, 10., &mut 1).is_err());
        assert!(d.test_tolerances(1.01, 0., 0., &mut budget).is_err());
    }
    #[test]
    fn ranges_cover_interior_dimensions_and_independent_loads() {
        let q = input();
        for d in [q.yoke().unwrap(), q.size(165).unwrap()] {
            let dl = if d.scotch_yoke { 0. } else { 0.35 };
            let b = d
                .test_tolerances(0.25, dl, 10., &mut 2_000_000)
                .unwrap()
                .bounds
                .unwrap();
            for i in 0..20017 {
                let f = |j: i32| f64::from((i * j) % 97) / 48. - 1.;
                let mut actual = d
                    .with_pitches(40. + f(41) * 0.25, d.rod_m * 1000. + dl * f(67))
                    .unwrap();
                actual.request.slider_kg = 2. + 0.2 * f(37);
                actual.request.resistance_n = 100. + 10. * f(53);
                let t = TAU * (f64::from(i) + 0.37) / 20017.;
                let p = actual.sample(t);
                assert!(p.torque_nm.abs() <= b.torque_nm);
                assert!(p.guide_reaction_n.abs() <= b.side_n);
                assert!(p.guide_moment_nm.unwrap_or_default().abs() <= b.guide_moment_nm);
                let measured = indicator_mm(
                    actual.crank_m * 1000.,
                    (!d.scotch_yoke).then_some(actual.rod_m * 1000.),
                    t.to_degrees(),
                )
                .unwrap();
                assert!((measured - (actual.max_x_m - p.x_m) * 1000.).abs() < 1e-9);
            }
        }
    }
    #[test]
    fn equality_does_not_turn_uncertainty_into_a_proof() {
        let q = Requirements {
            slider_kg: 0.001,
            speed_rpm: 1.,
            drag_ns_m: 0.,
            max_torque_nm: 4.,
            ..input()
        };
        let result = q
            .yoke()
            .unwrap()
            .test_tolerances(0., 0., 0., &mut 2_000_000)
            .unwrap();
        assert_eq!(result.outcome, Outcome::Unresolved);
        assert!(result.bounds.is_none() && result.witness.is_none());
    }
}
