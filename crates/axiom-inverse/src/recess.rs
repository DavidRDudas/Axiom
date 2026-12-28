//! Local, experimental tool inference. The housing and wall profile are unknown.
use super::*;
mod confidence;
mod discover;
mod plate;
pub use confidence::{Confidence, PlaneEstimate, SplitCheck};
pub use discover::RecessSet;
pub use plate::{Bore, Opening, Plate};

#[derive(Debug, Serialize)]
pub struct Recess {
    pub entry_m: V,
    pub confidence: Confidence,
    pub planes: PlaneEstimate,
    pub outward: V,
    pub radius_m: f64,
    pub depth_m: f64,
    pub tolerance_m: f64,
    pub observed_points: usize,
    pub floor_samples: usize,
    pub floor_inliers: usize,
    pub floor_band_samples: usize,
    pub floor_band_offset_m: f64,
    pub floor_mad_m: f64,
    pub transitions: usize,
    pub rim_inliers: usize,
    pub side_arc_points: usize,
    pub side_transitions: usize,
    pub rim_sectors: usize,
    pub rim_viewpoints: usize,
    pub radial_mad_m: f64,
    pub shoulder_mad_m: f64,
    pub annulus_samples: usize,
    pub annulus_inliers: usize,
    pub annulus_offset_m: f64,
    #[serde(skip)]
    pub source: String,
}

fn median(mut a: Vec<f64>) -> f64 {
    a.sort_unstable_by(f64::total_cmp);
    (a[(a.len() - 1) / 2] + a[a.len() / 2]) * 0.5
}
fn radial(p: V) -> f64 {
    p.x.hypot(p.z)
}
fn sector(p: V) -> u16 {
    let a = p.z.atan2(p.x).rem_euclid(std::f64::consts::TAU);
    1 << ((a * 16. / std::f64::consts::TAU) as usize % 16)
}
#[derive(Clone, Copy)]
struct Edge {
    mid: V,
    upper: V,
    wall: bool,
    eye: V,
}
// Minimize radial residuals using a bounded number of Huber-weighted
// Gauss-Newton steps. Unknowns are the two centre coordinates and radius.
fn circle(edges: &[Edge], mut c: V, t: f64) -> Result<(V, f64)> {
    let mut r = median(edges.iter().map(|e| radial(e.mid - c)).collect());
    for _ in 0..8 {
        let mut a = DMat3::ZERO;
        let mut b = V::ZERO;
        for e in edges {
            let q = e.mid - c;
            let d = radial(q);
            if d < t {
                continue;
            }
            let error = d - r;
            let j = V::new(q.x / d, q.z / d, 1.);
            let weight = t / error.abs().max(t);
            a += DMat3::from_cols(j * j.x, j * j.y, j) * weight;
            b += j * (error * weight);
        }
        if a.determinant() <= 1e-8 * a.z_axis.z.powi(3) {
            return Err("ill-conditioned rim observations".into());
        }
        let delta = a.inverse() * b;
        c += V::new(delta.x, 0., delta.y);
        r += delta.z;
    }
    if !c.is_finite() || !r.is_finite() || r < 4. * t {
        return Err("unresolved circle at this tolerance".into());
    }
    Ok((c, r))
}

// An oblique ray may hit a side wall before the shoulder. Only switch
// to direct radial observations when the arc is independently resolved.
fn wall_arc(
    scan: &Scan,
    frame: DMat3,
    c: V,
    r: f64,
    levels: [f64; 2],
    edges: &mut [Edge],
) -> Option<(V, f64, usize)> {
    let t = scan.cloud().tolerance_m;
    let [floor, top] = levels;
    let between = |p: V| p.y > floor + 2. * t && p.y < top - 2. * t;
    let mut arc = Vec::new();
    for pix in &scan.pixels {
        let q = frame.transpose() * pix.p;
        if between(q) && (radial(q - c) - r).abs() <= 2. * t {
            arc.push(Edge {
                mid: q,
                upper: q,
                eye: pix.eye,
                wall: true,
            });
        }
    }
    if arc.len() < 32 {
        return None;
    }
    arc.sort_by(|a, b| order(&a.mid, &b.mid).then(order(&a.eye, &b.eye)));
    let (u, s) = circle(&arc, c, t).ok()?;
    if radial(u - c) > t || (s - r).abs() > t {
        return None;
    }
    let mut sectors = 0u16;
    let mut eyes = vec![];
    let mut lower = 0;
    let mut upper = 0;
    for e in &arc {
        if (radial(e.mid - u) - s).abs() > 0.5 * t {
            continue;
        }
        sectors |= sector(e.mid - u);
        if !eyes.contains(&e.eye) {
            eyes.push(e.eye);
        }
        if e.mid.y < (floor + top) * 0.5 {
            lower += 1
        } else {
            upper += 1
        }
    }
    if sectors.count_ones() < 8
        || eyes.len() < 4
        || lower.min(upper) < 8
        || (lower + upper) * 5 < 4 * arc.len()
    {
        return None;
    }
    for e in edges {
        if between(e.upper) && (radial(e.upper - u) - s).abs() <= 0.5 * t {
            e.mid = e.upper;
            e.wall = true;
        }
    }
    Some((u, s, lower + upper))
}

impl Scan {
    /// Estimate the deepest circular step near the centre of balanced,
    /// near-normal crops. Emit an editable removal volume only.
    pub fn infer_recess(&self) -> Result<Recess> {
        self.cloud().validate_samples(4096)?;
        self.fit_region(self.recess_frame()?, None)
    }

    fn recess_frame(&self) -> Result<DMat3> {
        let mut cameras = self.cameras.clone();
        cameras.sort_by(|a, b| order(&a.0, &b.0));
        let axis = (-cameras.iter().map(|v| v.1).sum::<V>()).normalize_or_zero();
        if cameras.len() < 4
            || cameras.iter().any(|v| -axis.dot(v.1) < 0.90)
            || cameras.windows(2).any(|w| w[0].0 == w[1].0)
        {
            return Err("need four or more distinct near-normal cameras".into());
        }
        Ok(orientation::cylinder_frame(axis))
    }

    fn fit_region(&self, frame: DMat3, region: Option<(V, f64)>) -> Result<Recess> {
        let cloud = self.cloud();
        let t = cloud.tolerance_m;
        let axis = frame.y_axis;
        let local = |v| frame.transpose() * v;
        let mut p: Vec<V> = cloud
            .points
            .iter()
            .copied()
            .map(local)
            .filter(|q| region.is_none_or(|(seed, r)| radial(*q - seed) <= 1.8 * r + 2. * t))
            .collect();
        if p.len() < 128 {
            return Err("need at least 128 observed pixels".into());
        }
        let seed = region.map(|v| v.0).unwrap_or_else(|| {
            V::new(
                median(p.iter().map(|q| q.x).collect()),
                0.,
                median(p.iter().map(|q| q.z).collect()),
            )
        });
        p.sort_by(|a, b| {
            radial(*a - seed)
                .total_cmp(&radial(*b - seed))
                .then(order(a, b))
        });
        let count = (p.len() / 20).max(16);
        let floor = median(p[..count].iter().map(|q| q.y).collect());
        let mut edges = vec![];
        for pix in &self.pixels {
            let a = local(pix.p);
            if (a.y - floor).abs() > 2. * t
                || region.is_some_and(|(_, r)| radial(a - seed) > 1.5 * r)
            {
                continue;
            }
            for b in pix.neighbors.iter().flatten().copied().map(local) {
                if b.y - a.y > 6. * t
                    && radial(b - a) <= cloud.link_m
                    && region.is_none_or(|(_, r)| {
                        (0.45 * r..=1.45 * r).contains(&radial((a + b) * 0.5 - seed))
                    })
                {
                    edges.push(Edge {
                        mid: (a + b) * 0.5,
                        upper: b,
                        wall: false,
                        eye: pix.eye,
                    });
                }
            }
        }
        if edges.len() < 24 {
            return Err("need at least 24 measured floor-to-shoulder transitions".into());
        }
        edges.sort_by(|a, b| {
            order(&a.mid, &b.mid)
                .then(order(&a.eye, &b.eye))
                .then(a.upper.y.total_cmp(&b.upper.y))
        });
        let shoulder = median(edges.iter().map(|e| e.upper.y).collect());
        let (c, r) = circle(&edges, seed, t)?;
        let (c, r, side_arc_points) =
            wall_arc(self, frame, c, r, [floor, shoulder], &mut edges).unwrap_or((c, r, 0));
        let side_transitions = edges.iter().filter(|e| e.wall).count();
        if edges.len() - side_transitions < 16 {
            return Err("insufficient direct shoulder transitions".into());
        }
        let shoulder = if side_transitions > 0 {
            median(
                edges
                    .iter()
                    .filter(|e| !e.wall)
                    .map(|e| e.upper.y)
                    .collect(),
            )
        } else {
            shoulder
        };
        if radial(c - seed) > 0.5 * r {
            return Err("recess is not centred in the crop".into());
        }
        let interior: Vec<_> = p.iter().filter(|q| radial(**q - c) < 0.65 * r).collect();
        if interior.len() < 32 {
            return Err("insufficient observed floor".into());
        }
        let bottom = median(interior.iter().map(|q| q.y).collect());
        let initial_bottom = bottom;
        let initial_shoulder = shoulder;
        let estimate = confidence::estimate(self, frame, c, r, bottom, shoulder, t);
        let bottom = estimate.floor;
        let shoulder = estimate.shoulder;
        let depth = shoulder - bottom;
        let mut floor_mask = 0u16;
        let mut central = 0;
        let mut floor_inliers = 0;
        for q in &interior {
            if (q.y - bottom).abs() <= 2. * t {
                floor_inliers += 1;
                let v = **q - c;
                floor_mask |= sector(v);
                if radial(v) < r * 0.25 {
                    central += 1
                }
            }
        }
        if central < 4
            || floor_mask.count_ones() < 12
            || floor_inliers * 5 < 4 * interior.len()
            || depth <= 6. * t
        {
            return Err("missing or inconsistent central floor observations".into());
        }
        let mut mask = 0u16;
        let mut views = Vec::<(V, u16)>::new();
        let mut inliers = 0;
        for e in &edges {
            let v = e.mid - c;
            if (radial(v) - r).abs() <= 2. * t && (e.wall || (e.upper.y - shoulder).abs() <= 2. * t)
            {
                mask |= sector(v);
                inliers += 1;
                if let Some((_, bits)) = views.iter_mut().find(|(eye, _)| *eye == e.eye) {
                    *bits |= sector(v)
                } else {
                    views.push((e.eye, sector(v)))
                }
            }
        }
        let origins: Vec<_> = views
            .iter()
            .filter(|(_, m)| m.count_ones() >= 4)
            .map(|v| v.0)
            .collect();
        let spread = origins
            .iter()
            .any(|a| origins.iter().any(|b| radial(local(*a - *b)) > r));
        if mask.count_ones() < 12 || inliers * 3 < edges.len() * 2 || origins.len() < 4 || !spread {
            return Err(
                "insufficient angular or multi-view support for a circular shoulder".into(),
            );
        }
        // A sloped opening can give a clean circular jump at the floor.
        // Look beyond the jump for continued support at shoulder height.
        let mut offsets = vec![];
        let mut annulus_mask = 0u16;
        let mut annulus_inliers = 0;
        for q in &p {
            let v = *q - c;
            if (t..=2. * t).contains(&(radial(v) - r)) {
                offsets.push(q.y - shoulder);
                if (q.y - shoulder).abs() <= 2. * t {
                    annulus_mask |= sector(v);
                    annulus_inliers += 1;
                }
            }
        }
        let annulus_samples = offsets.len();
        if annulus_samples < 24 || annulus_mask.count_ones() < 12 {
            return Err("insufficient observations beyond the rim".into());
        }
        let annulus_offset_m = median(offsets);
        if annulus_inliers * 5 < 4 * annulus_samples || annulus_offset_m.abs() > t {
            return Err(format!(
                "inconsistent shoulder beyond the rim, {annulus_inliers}/{annulus_samples} supported, median offset {annulus_offset_m} m"
            ));
        }
        // This floor band contributed to neither fitted plane. A systematic
        // rise towards the rim is incompatible with a level-bottom tool.
        let band: Vec<_> = p
            .iter()
            .filter(|q| (0.65 * r..0.8 * r).contains(&radial(**q - c)))
            .map(|q| q.y - bottom)
            .collect();
        let floor_band_samples = band.len();
        if floor_band_samples < 12 {
            return Err("insufficient outer floor observations".into());
        }
        let floor_band_offset_m = median(band);
        if floor_band_offset_m.abs() > t {
            return Err(format!(
                "inconsistent outer floor, median offset {floor_band_offset_m} m"
            ));
        }
        let floor_mad_m = median(
            interior
                .iter()
                .map(|q| (q.y - estimate.floor).abs())
                .collect(),
        );
        let radial_mad_m = median(
            edges
                .iter()
                .map(|e| (radial(e.mid - c) - r).abs())
                .collect(),
        );
        let shoulder_mad_m = median(
            edges
                .iter()
                .filter(|e| !e.wall)
                .map(|e| (e.upper.y - estimate.shoulder).abs())
                .collect(),
        );
        let confidence = estimate.confidence(
            &edges,
            c,
            t,
            [
                floor_inliers as f64 / interior.len() as f64,
                inliers as f64 / edges.len() as f64,
                annulus_inliers as f64 / annulus_samples as f64,
            ],
            [
                floor_mad_m.max(floor_band_offset_m.abs()),
                radial_mad_m,
                shoulder_mad_m,
            ],
        );
        let planes = PlaneEstimate {
            initial_entry_m: frame * V::new(c.x, initial_shoulder, c.z),
            initial_depth_m: initial_shoulder - initial_bottom,
            floor_shift_m: bottom - initial_bottom,
            shoulder_shift_m: shoulder - initial_shoulder,
            used: estimate.used,
        };
        let entry = frame * V::new(c.x, shoulder, c.z);
        let angles = orientation::angles(frame);
        let source = format!(
            "# Local cylindrical removal volume only. Wall profile and housing unknown.\n\
param radius = {}\nparam depth = {}\n\
tool = cylinder(radius, depth, 96) | translate(0, -depth / 2, 0) | rotate({}deg,0deg,{}deg) | translate({},{},{})\n",
            metres(r),
            metres(depth),
            angles.x,
            angles.z,
            metres(entry.x),
            metres(entry.y),
            metres(entry.z)
        );
        Ok(Recess {
            entry_m: entry,
            outward: axis,
            radius_m: r,
            depth_m: depth,
            tolerance_m: t,
            observed_points: p.len(),
            floor_samples: interior.len(),
            floor_inliers,
            floor_band_samples,
            floor_band_offset_m,
            floor_mad_m,
            confidence,
            planes,
            transitions: edges.len(),
            rim_inliers: inliers,
            side_arc_points,
            side_transitions,
            rim_sectors: mask.count_ones() as usize,
            rim_viewpoints: origins.len(),
            annulus_samples,
            annulus_inliers,
            annulus_offset_m,
            radial_mad_m,
            shoulder_mad_m,
            source,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const REAL: &str = include_str!("../../../artifacts/m10/real/05-fit.json");

    #[test]
    fn disjoint_views_measure_repeatability_without_certifying_a_pose() {
        let a = Scan::parse(REAL).unwrap().infer_recess().unwrap();
        let mut doc: serde_json::Value = serde_json::from_str(REAL).unwrap();
        for (i, view) in doc["views"].as_array_mut().unwrap().iter_mut().enumerate() {
            for v in view["depth_mm"].as_array_mut().unwrap() {
                if i >= 4 && v.as_f64().unwrap() > 0. {
                    *v = (v.as_f64().unwrap() + 1.5).into()
                }
            }
        }
        let b = Scan::parse(&doc.to_string())
            .unwrap()
            .infer_recess()
            .unwrap();
        assert!(a.planes.used && a.confidence.split.as_ref().unwrap().views == [4, 4]);
        assert!(b.confidence.repeatability < a.confidence.repeatability);
        assert!(b.confidence.score < a.confidence.score && !b.confidence.registration_verified);
        let mut shifted: serde_json::Value = serde_json::from_str(REAL).unwrap();
        for view in shifted["views"].as_array_mut().unwrap() {
            let x = &mut view["origin_m"][0];
            *x = (x.as_f64().unwrap() + 0.03).into();
        }
        let c = Scan::parse(&shifted.to_string())
            .unwrap()
            .infer_recess()
            .unwrap();
        assert!((c.entry_m - a.entry_m - V::X * 0.03).length() < 1e-10);
        assert!((c.confidence.score - a.confidence.score).abs() < 1e-9);
    }

    #[test]
    fn floor_curvature_and_wide_input_have_separate_checks() {
        let curved = Scan::parse(include_str!(
            "../../../artifacts/m10/arrays/16-local-06.json"
        ))
        .unwrap();
        assert!(curved.infer_recess().unwrap_err().contains("outer floor"));
        let wide = include_str!("../../../artifacts/m10/arrays/08-wide-00.json");
        assert!(Scan::parse(wide).is_err());
        let scan = Scan::parse_recesses(wide).unwrap();
        assert!(scan.infer_recess().is_err());
        assert!(scan.infer_detailed().is_err());
        let result = scan.infer_recesses().unwrap();
        assert_eq!(result.features.len(), 4);
        assert!(result.minimum_lateral_clearance_m > 0.018);
        assert!(
            result
                .features
                .iter()
                .all(|f| f.confidence.score >= result.score)
        );
        let mut doc: serde_json::Value = serde_json::from_str(wide).unwrap();
        doc["views"].as_array_mut().unwrap().reverse();
        let rev = Scan::parse_recesses(&doc.to_string())
            .unwrap()
            .infer_recesses()
            .unwrap();
        assert_eq!(result.source, rev.source);
        assert_eq!(result.score, rev.score);
    }

    #[test]
    fn measured_step_is_invariant_to_camera_order_and_scale() {
        let fit = Scan::parse(REAL).unwrap().infer_recess().unwrap();
        assert!((fit.depth_m - 0.031).abs() < 0.002 && (fit.radius_m - 0.016).abs() < 0.002);
        let mut input: serde_json::Value = serde_json::from_str(REAL).unwrap();
        input["views"].as_array_mut().unwrap().reverse();
        let infer =
            |v: &serde_json::Value| Scan::parse(&v.to_string()).unwrap().infer_recess().unwrap();
        assert_eq!(fit.source, infer(&input).source);
        for view in input["views"].as_array_mut().unwrap() {
            for name in ["origin_m", "depth_mm"] {
                for v in view[name].as_array_mut().unwrap() {
                    *v = (v.as_f64().unwrap() * 2.).into();
                }
            }
        }
        input["tolerance_m"] = 0.004.into();
        input["link_m"] = 0.026.into();
        let scaled = infer(&input);
        assert!(scaled.entry_m.distance(fit.entry_m * 2.) < 1e-10);
        assert!((scaled.radius_m - 2. * fit.radius_m).abs() < 1e-10);
        assert!((scaled.depth_m - 2. * fit.depth_m).abs() < 1e-10);
    }

    #[test]
    fn unknown_floor_and_repeated_camera_are_not_evidence() {
        let mut input: serde_json::Value = serde_json::from_str(REAL).unwrap();
        let v = input["views"][0].clone();
        let mut duplicated = input.clone();
        duplicated["views"] = serde_json::Value::Array(vec![v; 8]);
        let rejected =
            |v: &serde_json::Value| Scan::parse(&v.to_string()).unwrap().infer_recess().is_err();
        assert!(rejected(&duplicated));
        for view in input["views"].as_array_mut().unwrap() {
            for (i, mm) in view["depth_mm"]
                .as_array_mut()
                .unwrap()
                .iter_mut()
                .enumerate()
            {
                if (4..18).contains(&(i / 22)) && (4..18).contains(&(i % 22)) {
                    *mm = 0.into();
                }
            }
        }
        assert!(rejected(&input));
    }

    #[test]
    fn a_round_transition_without_a_level_shoulder_is_rejected() {
        let tapered = Scan::parse(include_str!("../../../artifacts/m10/real/14-fit.json")).unwrap();
        assert!(
            tapered
                .infer_recess()
                .unwrap_err()
                .contains("inconsistent shoulder")
        );
    }
}
