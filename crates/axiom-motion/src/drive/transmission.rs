//! Ordered, quasistatic indicator motion with a clearance and a frictional
//! spring-slider in series. See docs/algorithms/backlash.md.
use super::geometry;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Default, Debug, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct Transmission {
    pub angle_zero_deg: f64,
    pub guide_offset_mm: f64,
    pub datum_mm: f64,
    /// Total flank-to-flank free travel.
    pub play_mm: f64,
    pub friction_n: f64,
    pub stiffness_n_per_mm: Option<f64>,
}

#[derive(Clone, Copy)]
pub struct Rig {
    pub crank_mm: f64,
    pub rod_mm: Option<f64>,
}
#[derive(Clone, Copy, Debug)]
pub struct Position {
    pub input_mm: f64,
    pub predicted_mm: f64,
    pub spring_force_n: f64,
}

impl Transmission {
    pub fn half_band_mm(self) -> f64 {
        0.5 * self.play_mm + self.friction_n / self.stiffness_n_per_mm.unwrap_or(1.)
    }
    fn validate(self) -> Result<(), String> {
        if !(-360.0..=360.).contains(&self.angle_zero_deg)
            || !(-10000.0..=10000.).contains(&self.guide_offset_mm)
            || !(-10000.0..=10000.).contains(&self.datum_mm)
            || !(0.0..=10000.).contains(&self.play_mm)
            || !(0.0..=10000.).contains(&self.friction_n)
            || self
                .stiffness_n_per_mm
                .is_some_and(|v| !(1e-6..=1e9).contains(&v))
            || self.friction_n > 0. && self.stiffness_n_per_mm.is_none()
        {
            return Err(
                "invalid transmission or missing positive stiffness for sliding friction".into(),
            );
        }
        Ok(())
    }
}
impl Rig {
    pub fn uncertainty_mm(self, m: Transmission, dr: f64, dl: f64, da: f64) -> Result<f64, String> {
        m.validate()?;
        let h = m.guide_offset_mm.abs();
        let r = self.crank_mm + dr;
        if !(0.01..=10000.).contains(&r)
            || self.crank_mm - dr < 0.01
            || !dr.is_finite()
            || dr < 0.
            || !dl.is_finite()
            || dl < 0.
            || !(0.0..=180.).contains(&da)
            || m.half_band_mm() >= self.crank_mm - dr
        {
            return Err("invalid radius or insufficient travel to engage both flanks".into());
        }
        let Some(l) = self.rod_mm else {
            if h != 0. || dl != 0. {
                return Err("yoke requires zero rod variation and guide offset".into());
            }
            return Ok(2. * dr + r * da.to_radians());
        };
        let u = h + r;
        let shortest = l - dl;
        if !l.is_finite() || l + dl > 100000. || shortest <= u + 1e-9 {
            return Err("rod cannot complete a full turn at the requested offset".into());
        }
        // Bound variation of x_max - x(theta) over the whole path. Projection
        // onto a moving band is nonexpansive in the sup norm.
        let d = ((shortest - u) * (shortest + u)).sqrt();
        let sec = shortest / d;
        let slope = u / d;
        Ok((sec + 1. + slope) * dr + (sec - 1.) * dl + r * (1. + slope) * da.to_radians())
    }

    /// Unwrapped angles, with one preceding turn in the first direction.
    /// Include dead centres between observations, even on a sparse return.
    pub fn trace(self, m: Transmission, angles: &[f64]) -> Result<Vec<Position>, String> {
        self.uncertainty_mm(m, 0., 0., 0.)?;
        if !(1..=4096).contains(&angles.len())
            || !angles.iter().all(|x| (-36000.0..=36000.).contains(x))
        {
            return Err("expected 1..4096 unwrapped angles within +/-36000 degrees".into());
        }
        let r = self.crank_mm;
        let h = m.guide_offset_mm;
        let (outer, inner, stroke, origin) = if let Some(l) = self.rod_mm {
            let reach = |x: f64| ((x - h) * (x + h)).sqrt();
            let far = reach(l + r);
            (
                (h / (l + r)).asin().to_degrees(),
                180. + (h / (l - r)).asin().to_degrees(),
                far - reach(l - r),
                far,
            )
        } else {
            (0., 180., 2. * r, r)
        };
        let first = angles[0] + m.angle_zero_deg;
        let direction = angles
            .iter()
            .find(|&&a| a != angles[0])
            .map_or(1., |a| (*a - angles[0]).signum());
        let mut prior = first - direction * 360.;
        let mut output = 0.;
        let mut values = Vec::with_capacity(angles.len());
        let half = m.half_band_mm();
        let step = |y: f64, u: f64| y.clamp(u - half, u + half);
        for &angle in angles {
            let end = angle + m.angle_zero_deg;
            // For a span longer than a turn only the last full turn can
            // influence the result since stroke exceeds the total deadband.
            let start = prior.clamp(end - 360., end + 360.);
            let forward = start < end;
            let events = if forward {
                [(outer, 0.), (inner, stroke)]
            } else {
                [(inner, stroke), (outer, 0.)]
            };
            let base = ((start - outer) / 360.).floor() * 360.;
            for cycle in [base, base + if forward { 360. } else { -360. }] {
                for (phase, u) in events {
                    let t = phase + cycle;
                    if t > start.min(end) && t < start.max(end) {
                        output = step(output, u);
                    }
                }
            }
            let input = origin
                - geometry(
                    r,
                    self.rod_mm.unwrap_or(0.),
                    h,
                    end.rem_euclid(360.).to_radians(),
                )[0];
            output = step(output, input);
            let lag = input - output;
            let force = lag.signum()
                * (lag.abs() - m.play_mm * 0.5).max(0.)
                * m.stiffness_n_per_mm.unwrap_or(0.);
            values.push(Position {
                input_mm: input,
                predicted_mm: output + m.datum_mm,
                spring_force_n: force.clamp(-m.friction_n, m.friction_n),
            });
            prior = end;
        }
        Ok(values)
    }
}

/// Fit bounded alignment and effective lost travel. Friction and clearance
/// cannot be separated by position readings alone. The datum is profiled
/// analytically at each grid point.
pub fn calibrate(rig: Rig, readings: &[[f64; 2]]) -> Result<Vec<Fit>, String> {
    if !(4..=256).contains(&readings.len())
        || readings
            .iter()
            .any(|p| !(-100000.0..=100000.).contains(&p[1]))
    {
        return Err("calibration needs 4..256 bounded readings".into());
    }
    let angles: Vec<_> = readings.iter().map(|p| p[0]).collect();
    let mut unique: Vec<_> = angles.iter().map(|x| x.rem_euclid(360.)).collect();
    unique.sort_by(f64::total_cmp);
    unique.dedup();
    if unique.len() < 4 {
        return Err("need at least four distinct encoder positions".into());
    }
    rig.trace(Transmission::default(), &angles)?;
    let mut fits = Vec::new();
    for (model, phases, offsets, gaps) in [
        ("datum", 0, 0, 0),
        ("alignment", 20, 6, 0),
        ("alignment_and_play", 20, 6, 20),
    ] {
        let mut best = f64::INFINITY;
        let mut selected = Transmission::default();
        let mut candidates = 0;
        // Start at zero so equal residuals retain the simpler setting.
        let order = |n: i32| std::iter::once(0).chain((1..=n).flat_map(|v| [-v, v]));
        for p in order(phases) {
            for o in order(if rig.rod_mm.is_some() { offsets } else { 0 }) {
                for g in 0..=gaps {
                    let mut m = Transmission {
                        angle_zero_deg: f64::from(p) / 10.,
                        guide_offset_mm: f64::from(o) / 2.,
                        play_mm: f64::from(g) / 10.,
                        ..Transmission::default()
                    };
                    let Ok(path) = rig.trace(m, &angles) else {
                        continue;
                    };
                    candidates += 1;
                    let errors = || {
                        path.iter()
                            .zip(readings)
                            .map(|(x, obs)| obs[1] - x.predicted_mm)
                    };
                    m.datum_mm = (errors().sum::<f64>() / readings.len() as f64).clamp(-1., 1.);
                    let sse = errors().map(|e| (e - m.datum_mm).powi(2)).sum::<f64>();
                    if sse < best {
                        best = sse;
                        selected = m;
                    }
                }
            }
        }
        fits.push(Fit {
            model,
            transmission: selected,
            candidates,
            training_rmse_mm: (best / readings.len() as f64).sqrt(),
        });
    }
    Ok(fits)
}

#[derive(Serialize, Debug)]
pub struct Fit {
    pub model: &'static str,
    pub transmission: Transmission,
    pub candidates: usize,
    pub training_rmse_mm: f64,
}

#[cfg(test)]
mod tests {
    use super::*;
    const YOKE: Rig = Rig {
        crank_mm: 40.,
        rod_mm: None,
    };
    const SLIDER: Rig = Rig {
        rod_mm: Some(160.),
        ..YOKE
    };
    #[test]
    fn stick_slip_and_dwell() {
        let m = Transmission {
            play_mm: 1.,
            friction_n: 5.,
            stiffness_n_per_mm: Some(10.),
            ..Default::default()
        };
        let path = YOKE.trace(m, &[0., 90., 180., 181., 270., 360.]).unwrap();
        for (p, e) in path.iter().zip([1., 39., 79., 79., 41., 1.]) {
            assert!((p.predicted_mm - e).abs() < 1e-10);
        }
        assert_eq!(path[1].spring_force_n, 5.);
        assert_eq!(path[4].spring_force_n, -5.);
        let reverse = YOKE.trace(m, &[90., 90., 89., 90., 91.]).unwrap();
        assert!((reverse[0].predicted_mm - 41.).abs() < 1e-9);
        assert_eq!(reverse[4].spring_force_n, 0.);
    }
    #[test]
    fn sparse_returns_cross_both_offset_extrema() {
        let angles = [0.0_f64, 245., 905., -190., 45.];
        let m = Transmission {
            play_mm: 1.,
            guide_offset_mm: -2.,
            angle_zero_deg: 1.2,
            ..Default::default()
        };
        let mut dense = vec![angles[0]];
        for pair in angles.windows(2) {
            let mut a = pair[0];
            while a != pair[1] {
                a += (pair[1] - a).signum();
                dense.push(a);
            }
        }
        let fine = SLIDER.trace(m, &dense).unwrap();
        let mut index = 0;
        for (i, p) in SLIDER.trace(m, &angles).unwrap().iter().enumerate() {
            if i > 0 {
                index += (angles[i] - angles[i - 1]).abs() as usize;
            }
            assert!((p.predicted_mm - fine[index].predicted_mm).abs() < 1e-9);
        }
    }
    #[test]
    fn fits_only_the_identifiable_combined_band() {
        let m = Transmission {
            play_mm: 0.6,
            guide_offset_mm: 1.5,
            datum_mm: 0.3,
            angle_zero_deg: 0.7,
            friction_n: 2.,
            stiffness_n_per_mm: Some(10.),
        };
        let angles: Vec<_> = (0..=24)
            .chain((0..24).rev())
            .map(|i| f64::from(i) * 15.)
            .collect();
        let obs: Vec<_> = SLIDER
            .trace(m, &angles)
            .unwrap()
            .iter()
            .zip(&angles)
            .map(|(x, &a)| [a, x.predicted_mm])
            .collect();
        let fits = calibrate(SLIDER, &obs).unwrap();
        let f = &fits[2];
        assert!(f.training_rmse_mm < 1e-10);
        assert_eq!(f.candidates, 11193);
        assert_eq!(f.transmission.play_mm, 1.);
        assert_eq!(f.transmission.friction_n, 0.);
        assert_eq!(f.transmission.guide_offset_mm, 1.5);
        assert_eq!(f.transmission.angle_zero_deg, 0.7);
    }
    #[test]
    fn refuses_unreachable_and_underdetermined_inputs() {
        let m = Transmission::default();
        for invalid in [
            Transmission { play_mm: 80., ..m },
            Transmission {
                friction_n: 1.,
                ..m
            },
            Transmission {
                guide_offset_mm: 120.,
                ..m
            },
        ] {
            assert!(SLIDER.trace(invalid, &[0.]).is_err());
        }
        assert!(
            YOKE.trace(
                Transmission {
                    guide_offset_mm: 1.,
                    ..m
                },
                &[0.]
            )
            .is_err()
        );
        assert!(SLIDER.uncertainty_mm(m, 0., 120., 0.).is_err());
        assert!(calibrate(YOKE, &[[0., 0.], [90., 40.], [180., 80.], [360., 0.]]).is_err());
    }
}
