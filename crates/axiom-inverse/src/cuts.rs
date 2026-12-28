//! Cylindrical cuts. Fit side samples separately from any flat floor.
use super::*;

#[derive(Debug, Default, Serialize)]
pub struct Patch {
    pub points: usize,
    pub quadrant_mask: u8,
}
impl Patch {
    pub(super) fn add(&mut self, x: f64, z: f64) {
        self.points += 1;
        self.quadrant_mask |= 1 << (u8::from(x >= 0.) + 2 * u8::from(z >= 0.));
    }
    fn supported(&self) -> bool {
        self.points >= 4 && self.quadrant_mask.count_ones() >= 3
    }
}

#[derive(Debug, Serialize)]
pub struct CenterSupport {
    pub floor_radial_m: Option<f64>,
    pub back_radial_m: Option<f64>,
    pub limit_m: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub possible_pilot_radius_m: Option<f64>,
}
impl CenterSupport {
    fn supported(&self) -> bool {
        self.possible_pilot_radius_m.is_none()
            && [self.floor_radial_m, self.back_radial_m]
                .into_iter()
                .all(|r| r.is_some_and(|d| d <= self.limit_m))
    }
    // A small through hole may be narrower than the spacing limit. Matching
    // circular gaps on both faces warrant abstention even without a wall.
    fn check_rings(&mut self, local: impl Iterator<Item = V>, end: f64, back: f64, band: f64) {
        let (Some(a), Some(b)) = (self.floor_radial_m, self.back_radial_m) else {
            return;
        };
        if a.min(b) <= 2. * band || (a - b).abs() > band {
            return;
        }
        let mut floor = Patch::default();
        let mut rear = Patch::default();
        for q in local {
            let rho = q.x.hypot(q.z);
            if (q.y - end).abs() <= band && rho <= a + band {
                floor.add(q.x, q.z)
            }
            if (q.y - back).abs() <= band && rho <= b + band {
                rear.add(q.x, q.z)
            }
        }
        if [floor, rear]
            .iter()
            .all(|patch| patch.points >= 6 && patch.supported())
        {
            self.possible_pilot_radius_m = Some((a + b) * 0.5);
        }
    }
}

#[derive(Debug, Serialize)]
pub struct CutEvidence {
    pub entry: Patch,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub entry_transitions: Option<Patch>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exit_transitions: Option<Patch>,
    pub wall_points: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pilot_wall_points: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pilot_viewpoints: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pilot_distribution: Option<Patch>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exit: Option<Patch>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub floor: Option<Patch>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub centers: Option<CenterSupport>,
}
impl CutEvidence {
    pub(super) fn supported(&self) -> bool {
        (self.entry.supported()
            || self
                .entry_transitions
                .as_ref()
                .is_some_and(Patch::supported))
            && self.wall_points >= 12
            && self.pilot_wall_points.is_none_or(|n| {
                n >= 12
                    || (n >= 6
                        && self.pilot_viewpoints.is_some_and(|v| v >= 2)
                        && self
                            .pilot_distribution
                            .as_ref()
                            .is_some_and(Patch::supported))
            })
            && (self.exit.as_ref().is_none_or(Patch::supported)
                || self.exit_transitions.as_ref().is_some_and(Patch::supported))
            && self.floor.as_ref().is_none_or(Patch::supported)
            && self.centers.as_ref().is_none_or(CenterSupport::supported)
    }
}
impl Model {
    // Check the finished fit, including changes made by shared-array fitting.
    pub(super) fn cut_evidence(
        &self,
        points: &[V],
        cloud: &Cloud,
        scan: Option<&Scan>,
    ) -> Option<CutEvidence> {
        let band = 2. * cloud.tolerance_m;
        let (r, [x, z], depth, pilot) = match self.feature? {
            Feature::Difference {
                radius_m,
                offset_xz_m,
            } => (radius_m, offset_xz_m, None, None),
            Feature::Pocket {
                radius_m,
                offset_xz_m,
                depth_m,
                through_radius_m,
            } => (radius_m, offset_xz_m, Some(depth_m), through_radius_m),
            Feature::Union { .. } => return None,
        };
        let mut e = CutEvidence {
            entry: Patch::default(),
            entry_transitions: None,
            exit_transitions: None,
            pilot_viewpoints: None,
            pilot_distribution: None,
            wall_points: 0,
            pilot_wall_points: pilot.map(|_| 0),
            exit: (depth.is_none() || pilot.is_some()).then(Patch::default),
            floor: depth.map(|_| Patch::default()),
            centers: (depth.is_some() && pilot.is_none()).then_some(CenterSupport {
                floor_radial_m: None,
                back_radial_m: None,
                limit_m: r.min(cloud.link_m) * 0.5 + band,
                possible_pilot_radius_m: None,
            }),
        };
        let top = self.size.y * 0.5;
        let end = top - depth.unwrap_or(self.size.y);
        let local = points
            .iter()
            .map(|&p| self.frame.transpose() * (p - self.center) - V::new(x, 0., z));
        let mut sparse = vec![];
        let mut distribution = Patch::default();
        for (q, p) in local.clone().zip(points) {
            let (u, v) = (q.x, q.z);
            let rho = u.hypot(v);
            // A ring alone may be an annular shoulder with an unseen pilot.
            // Look for material near the axis on each plane independently.
            if let Some(c) = &mut e.centers {
                if (q.y - end).abs() <= band {
                    c.floor_radial_m = Some(c.floor_radial_m.map_or(rho, |d| d.min(rho)));
                }
                if (q.y + top).abs() <= band {
                    c.back_radial_m = Some(c.back_radial_m.map_or(rho, |d| d.min(rho)));
                }
            }
            if (rho - r).abs() <= band {
                if (q.y - top).abs() <= band {
                    e.entry.add(u, v);
                } else if q.y > end + band && q.y < top {
                    e.wall_points += 1;
                }
            }
            if (rho - pilot.unwrap_or(r)).abs() <= band
                && let Some(exit) = &mut e.exit
            {
                if (q.y + top).abs() <= band {
                    exit.add(u, v)
                } else if q.y < end - band
                    && q.y > -top
                    && let Some(n) = &mut e.pilot_wall_points
                {
                    *n += 1;
                    if scan.is_some() && *n < 12 {
                        sparse.push(*p);
                        distribution.add(q.x, q.z);
                    }
                }
            }
            if rho < r - band
                && pilot.is_none_or(|b| rho > b + band)
                && (q.y - end).abs() <= band
                && let Some(floor) = &mut e.floor
            {
                floor.add(u, v);
            }
        }
        if let Some(c) = &mut e.centers {
            c.check_rings(local, end, -top, band)
        }
        if let Some(scan) = scan {
            if e.pilot_wall_points.is_some_and(|n| n < 12) {
                e.pilot_viewpoints = Some(scan.viewpoints(&sparse));
                e.pilot_distribution = Some(distribution);
            }
            let offset = V::new(x, 0., z);
            if !e.entry.supported() {
                e.entry_transitions = Some(scan.rim(self, points, offset, r, 1.));
            }
            if e.exit.as_ref().is_some_and(|p| !p.supported()) {
                e.exit_transitions = Some(scan.rim(self, points, offset, pilot.unwrap_or(r), -1.));
            }
        }
        Some(e)
    }
}

// Centred algebraic circle in the plane perpendicular to local Y.
fn circle(wall: &[V], half: V, tol: f64) -> Option<(f64, [f64; 2])> {
    if wall.len() < 12 {
        return None;
    }
    let mean = wall.iter().sum::<V>() / wall.len() as f64;
    let (mut xx, mut zz, mut xz, mut a, mut b) = (0., 0., 0., 0., 0.);
    for &p in wall {
        let d = p - mean;
        let r2 = d.x * d.x + d.z * d.z;
        xx += d.x * d.x;
        zz += d.z * d.z;
        xz += d.x * d.z;
        a += d.x * r2;
        b += d.z * r2;
    }
    let det = xx * zz - xz * xz;
    if det <= 1e-8 * xx * zz {
        return None;
    }
    let x = mean.x + (a * zz - b * xz) / (2. * det);
    let z = mean.z + (b * xx - a * xz) / (2. * det);
    let r = wall.iter().map(|p| (p.x - x).hypot(p.z - z)).sum::<f64>() / wall.len() as f64;
    if r <= 2. * tol || (half.x - x.abs()).min(half.z - z.abs()) < r + 2. * tol {
        return None;
    }
    Some((r, [x, z]))
}

pub(super) fn propose(pts: &[V], base: Model, tol: f64, calibrated: bool, out: &mut Vec<Model>) {
    let h = base.size * 0.5;
    let inner: Vec<_> = pts
        .iter()
        .copied()
        .filter(|p| (h - p.abs()).min_element() > 2. * tol)
        .collect();
    if inner.len() < 12 {
        return;
    }
    let lo = inner.iter().map(|p| p.y).fold(f64::INFINITY, f64::min);
    let hi = inner.iter().map(|p| p.y).fold(f64::NEG_INFINITY, f64::max);
    if hi - lo >= 0.25 * base.size.y
        && let Some((radius_m, offset_xz_m)) = circle(&inner, h, tol)
    {
        out.push(Model {
            feature: Some(Feature::Difference {
                radius_m,
                offset_xz_m,
            }),
            ..base
        });
    }
    // An observed floor is an extremum of the interior samples. Try both
    // directions, mapping the opening to +Y with a proper rotation.
    for (edge, sign) in [(lo, 1.), (hi, -1.)] {
        let (floor, wall): (Vec<_>, Vec<_>) = inner
            .iter()
            .copied()
            .partition(|p| (p.y - edge).abs() <= 2. * tol);
        if floor.len() < 4 {
            continue;
        }
        let Some((radius_m, [x, z])) = circle(&wall, h, tol) else {
            continue;
        };
        let depth_m = h.y - sign * floor.iter().map(|p| p.y).sum::<f64>() / floor.len() as f64;
        if depth_m <= 4. * tol || base.size.y - depth_m <= 2. * tol {
            continue;
        }
        out.push(Model {
            frame: base.frame * DMat3::from_diagonal(V::new(1., sign, sign)),
            feature: Some(Feature::Pocket {
                radius_m,
                depth_m,
                through_radius_m: None,
                offset_xz_m: [x, z * sign],
            }),
            ..base
        });
    }
    out.extend(counterbore(&inner, base, tol, calibrated));
}

// Find a shoulder between two independently supported cylindrical walls.
// Its larger opening defines +Y. Recheck the common centre on all samples.
fn counterbore(inner: &[V], base: Model, tol: f64, calibrated: bool) -> Option<Model> {
    if inner.len() < if calibrated { 26 } else { 32 } {
        return None;
    }
    let seam = feature::layer(inner.iter().map(|p| p.y).collect(), tol)?;
    let (a, b): (Vec<_>, Vec<_>) = inner
        .iter()
        .copied()
        .filter(|p| (p.y - seam).abs() > 2. * tol)
        .partition(|p| p.y > seam);
    let h = base.size * 0.5;
    // Only a calibrated scan can independently verify the pilot's exit
    // and view diversity. With few observations estimate one radius at
    // the axis of the larger opening, never an unconstrained second centre.
    let estimate = |wall: &[V], outer: (f64, [f64; 2])| {
        let (large, [x, z]) = outer;
        if !calibrated || !(6..12).contains(&wall.len()) {
            return None;
        }
        let radius = wall.iter().map(|p| (p.x - x).hypot(p.z - z)).sum::<f64>() / wall.len() as f64;
        (radius > 2. * tol && radius + 4. * tol < large).then_some((radius, [x, z]))
    };
    let ((r, [x, z]), (s, [u, v])) = match (circle(&a, h, tol), circle(&b, h, tol)) {
        (Some(a), Some(b)) => (a, b),
        (Some(wide), None) => (wide, estimate(&b, wide)?),
        (None, Some(wide)) => (estimate(&a, wide)?, wide),
        (None, None) => return None,
    };
    if (x - u).hypot(z - v) > 2. * tol || (r - s).abs() <= 4. * tol || h.y - seam.abs() <= 4. * tol
    {
        return None;
    }
    let sign = (r - s).signum();
    Some(Model {
        frame: base.frame * DMat3::from_diagonal(V::new(1., sign, sign)),
        feature: Some(Feature::Pocket {
            radius_m: r.max(s),
            through_radius_m: Some(r.min(s)),
            depth_m: h.y - sign * seam,
            offset_xz_m: [(x + u) * 0.5, (z + v) * 0.5 * sign],
        }),
        ..base
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_paired_distributed_rims_veto_a_small_gap() {
        let mut c = CenterSupport {
            floor_radial_m: Some(0.003),
            back_radial_m: Some(0.003),
            limit_m: 0.007,
            possible_pilot_radius_m: None,
        };
        let ring = |y| {
            (0..8).map(move |i| {
                let (s, c) = (i as f64 * std::f64::consts::FRAC_PI_4).sin_cos();
                V::new(c * 0.003, y, s * 0.003)
            })
        };
        c.check_rings(
            ring(0.).chain(std::iter::repeat_n(V::new(0.003, -0.02, 0.), 8)),
            0.,
            -0.02,
            0.0005,
        );
        assert!(c.supported());
        c.check_rings(ring(0.).chain(ring(-0.02)), 0., -0.02, 0.0005);
        assert!(!c.supported());
        assert_eq!(c.possible_pilot_radius_m, Some(0.003));
    }
}
