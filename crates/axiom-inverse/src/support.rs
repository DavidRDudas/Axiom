//! Reverse samples test whether a candidate predicts unsupported surfaces.
use super::*;
use std::f64::consts::TAU;

#[derive(Debug, Default, Clone, Copy, Serialize)]
pub struct Coverage {
    pub probes: usize,
    pub max_gap_m: f64,
    pub limit_m: f64,
    pub excess_mse_m2: f64,
}
fn faces(h: V, offset: V, points: &mut Vec<V>) {
    for axis in 0..3 {
        for sign in [-1., 1.] {
            for i in -2..=2 {
                for j in -2..=2 {
                    let mut v = V::ZERO;
                    v[axis] = sign;
                    v[(axis + 1) % 3] = i as f64 * 0.5;
                    v[(axis + 2) % 3] = j as f64 * 0.5;
                    points.push(v * h + offset);
                }
            }
        }
    }
}
fn wall(r: f64, h: f64, x: f64, z: f64, caps: bool, points: &mut Vec<V>) {
    for k in 0..16 {
        let (s, c) = (TAU * k as f64 / 16.).sin_cos();
        for i in -2..=2 {
            points.push(V::new(x + r * c, h * i as f64 / 2., z + r * s));
        }
        if caps {
            for y in [-h, h] {
                points.push(V::new(0.5 * r * c, y, 0.5 * r * s))
            }
        }
    }
    if caps {
        points.extend([V::Y * h, -V::Y * h])
    }
}
impl Model {
    pub(super) fn coverage(
        &self,
        pts: &[V],
        link: f64,
        tol: f64,
        budget: &mut usize,
    ) -> Result<Coverage> {
        let mut probes = Vec::with_capacity(300);
        let h = self.size * 0.5;
        let extent = match self.kind {
            Kind::Box => {
                faces(h, V::ZERO, &mut probes);
                match self.feature {
                    Some(Feature::Union {
                        dimensions_m,
                        offset_xz_m: [x, z],
                    }) => {
                        let b = dimensions_m * 0.5;
                        faces(b, V::new(x, h.y + b.y, z), &mut probes);
                    }
                    Some(Feature::Difference {
                        radius_m,
                        offset_xz_m: [x, z],
                    }) => wall(radius_m, h.y, x, z, false, &mut probes),
                    Some(Feature::Pocket {
                        radius_m: r,
                        depth_m: d,
                        through_radius_m: pilot,
                        offset_xz_m: [x, z],
                    }) => {
                        let floor = V::new(x, h.y - d, z);
                        probes.push(floor);
                        for k in 0..16 {
                            let (s, c) = (TAU * k as f64 / 16.).sin_cos();
                            let dir = V::new(c, 0., s);
                            probes.push(floor + dir * (0.5 * (r + pilot.unwrap_or_default())));
                            for j in 0..=4 {
                                let t = j as f64 / 4.;
                                probes.push(floor + dir * r + V::Y * (d * t));
                                if let Some(b) = pilot {
                                    probes.push(floor + dir * b - V::Y * ((2. * h.y - d) * t));
                                }
                            }
                        }
                    }
                    None => {}
                }
                if let Some(f) = self.feature {
                    probes
                        .retain(|&p| feature::distance(p, h, f) <= self.size.max_element() * 1e-10);
                }
                self.size.max_element()
            }
            Kind::Cylinder => {
                wall(self.size.x, h.y, 0., 0., true, &mut probes);
                (2. * self.size.x).max(self.size.y)
            }
            Kind::Sphere => {
                for k in 0..96 {
                    let y = (2. * k as f64 + 1.) / 96. - 1.;
                    let r = (1. - y * y).sqrt();
                    let (s, c) = (k as f64 * 2.399963229728653).sin_cos();
                    probes.push(V::new(r * c, y, r * s) * self.size.x);
                }
                2. * self.size.x
            }
        };
        *budget = budget
            .checked_sub(probes.len() * pts.len())
            .ok_or("inverse support budget exceeded")?;
        let limit = link.min(0.4 * extent) + 2. * tol;
        let mut max = 0f64;
        let mut sum = 0.;
        for &q in &probes {
            let point = self.center + self.frame * q;
            let d = pts
                .iter()
                .map(|p| point.distance_squared(*p))
                .fold(f64::INFINITY, f64::min)
                .sqrt();
            max = max.max(d);
            sum += (d - std::f64::consts::FRAC_1_SQRT_2 * link).max(0.).powi(2);
        }
        Ok(Coverage {
            probes: probes.len(),
            max_gap_m: max,
            limit_m: limit,
            excess_mse_m2: sum / probes.len() as f64,
        })
    }
}
