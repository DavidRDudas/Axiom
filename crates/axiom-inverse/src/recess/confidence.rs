use super::*;
#[derive(Debug, Serialize)]
pub struct Confidence {
    /// Heuristic evidence quality. A common registration bias can escape it.
    pub score: f64,
    pub support: f64,
    pub precision: f64,
    pub repeatability: f64,
    pub paired_views: usize,
    pub split: Option<SplitCheck>,
    pub registration_verified: bool,
}
#[derive(Debug, Serialize)]
pub struct SplitCheck {
    pub views: [usize; 2],
    pub center_difference_m: f64,
    pub radius_difference_m: f64,
    pub depth_difference_m: f64,
    pub shoulder_difference_m: f64,
    pub axis_difference_deg: f64,
}
#[derive(Debug, Serialize)]
pub struct PlaneEstimate {
    pub initial_depth_m: f64,
    pub initial_entry_m: V,
    pub floor_shift_m: f64,
    pub shoulder_shift_m: f64,
    pub used: bool,
}
#[derive(Clone, Copy)]
struct SupportView {
    eye: V,
    forward: V,
    floor: f64,
    shoulder: f64,
}
pub(super) struct Estimate {
    pub(super) floor: f64,
    pub(super) shoulder: f64,
    pub(super) used: bool,
    views: Vec<SupportView>,
}
// Fit parallel planes along the shared capture axis. Discard mixed pixels
// beyond the original inlier band and give every supported eye equal weight.
pub(super) fn estimate(
    scan: &Scan,
    frame: DMat3,
    c: V,
    r: f64,
    bottom: f64,
    top: f64,
    t: f64,
) -> Estimate {
    let mut views = vec![];
    for &(eye, forward) in &scan.cameras {
        let mut floor = vec![];
        let mut shoulder = vec![];
        for pix in scan.pixels.iter().filter(|p| p.eye == eye) {
            let q = frame.transpose() * pix.p;
            let d = radial(q - c);
            if d < 0.65 * r && (q.y - bottom).abs() <= 2. * t {
                floor.push(q.y);
            }
            if (t..=2.5 * t).contains(&(d - r)) && (q.y - top).abs() <= 2. * t {
                shoulder.push(q.y);
            }
        }
        if floor.len() >= 4 && shoulder.len() >= 4 {
            views.push(SupportView {
                eye,
                forward,
                floor: median(floor),
                shoulder: median(shoulder),
            });
        }
    }
    views.sort_by(|a, b| {
        b.forward
            .dot(-frame.y_axis)
            .total_cmp(&a.forward.dot(-frame.y_axis))
            .then(order(&a.eye, &b.eye))
    });
    let n = views.len() as f64;
    let mut result = Estimate {
        floor: bottom,
        shoulder: top,
        used: false,
        views,
    };
    if n >= 4. {
        let floor = result.views.iter().map(|v| v.floor).sum::<f64>() / n;
        let shoulder = result.views.iter().map(|v| v.shoulder).sum::<f64>() / n;
        if (floor - bottom).abs() <= t && (shoulder - top).abs() <= t && shoulder - floor > 6. * t {
            result.floor = floor;
            result.shoulder = shoulder;
            result.used = true;
        }
    }
    result
}
impl Estimate {
    // Split on incidence rather than frame order. Refit the circles on
    // disjoint observations with the same detected region and coordinate frame.
    fn split(&self, edges: &[Edge], c: V, t: f64) -> Option<SplitCheck> {
        let fit = |cams: &[SupportView]| {
            let selected: Vec<_> = edges
                .iter()
                .copied()
                .filter(|e| cams.iter().any(|v| v.eye == e.eye))
                .collect();
            let sectors = selected.iter().fold(0u16, |m, e| m | sector(e.mid - c));
            if cams.len() < 2 || selected.len() < 12 || sectors.count_ones() < 8 {
                return None;
            }
            let (center, r) = circle(&selected, c, t).ok()?;
            let n = cams.len() as f64;
            let h = cams.iter().map(|v| v.shoulder).sum::<f64>() / n;
            let depth = cams.iter().map(|v| v.shoulder - v.floor).sum::<f64>() / n;
            let axis = cams.iter().map(|v| v.forward).sum::<V>().normalize();
            Some((center, r, h, depth, axis))
        };
        let (a, b) = self.views.split_at(self.views.len() / 2);
        let (ca, ra, ha, da, na) = fit(a)?;
        let (cb, rb, hb, db, nb) = fit(b)?;
        Some(SplitCheck {
            views: [a.len(), b.len()],
            center_difference_m: radial(ca - cb),
            radius_difference_m: (ra - rb).abs(),
            depth_difference_m: (da - db).abs(),
            shoulder_difference_m: (ha - hb).abs(),
            axis_difference_deg: na.angle_between(nb).to_degrees(),
        })
    }
    pub(super) fn confidence(
        &self,
        edges: &[Edge],
        c: V,
        t: f64,
        evidence: [f64; 3],
        mad: [f64; 3],
    ) -> Confidence {
        let split = self.split(edges, c, t);
        let support = evidence.into_iter().fold(1., f64::min);
        let precision = 1. / (1. + mad.into_iter().fold(0., f64::max) / t);
        let repeatability = split.as_ref().map_or(0., |s| {
            let d = s
                .center_difference_m
                .max(s.radius_difference_m)
                .max(s.depth_difference_m)
                .max(s.shoulder_difference_m)
                .max((self.shoulder - self.floor) * s.axis_difference_deg.to_radians().sin().abs());
            1. / (1. + (d / t).powi(2))
        });
        let score = (support * precision * repeatability).cbrt();
        Confidence {
            score,
            support,
            precision,
            repeatability,
            paired_views: self.views.len(),
            split,
            registration_verified: false,
        }
    }
}
