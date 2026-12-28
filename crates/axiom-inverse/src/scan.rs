//! Unproject registered pinhole depth maps. Every valid pixel contributes
//! exactly one sample. Unknown pixels provide no positive or negative evidence.
use super::*;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Frame {
    pub(super) width: usize,
    pub(super) height: usize,
    fx: f64,
    fy: f64,
    cx: f64,
    cy: f64,
    pub(super) origin_m: V,
    right: V,
    down: V,
    pub(super) forward: V,
    pub(super) depth_mm: Vec<f64>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Input {
    registration: Option<registration::Survey>,
    views: Vec<Frame>,
    link_m: f64,
    tolerance_m: f64,
    penalty_m2: f64,
}

#[derive(Serialize)]
pub struct ScanReport {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub registration: Option<Box<Registration>>,
    pub pixels: usize,
    pub returns_per_view: Vec<usize>,
}

pub struct Scan {
    cloud: Cloud,
    pub(super) frames: Vec<Frame>,
    pub(super) pixels: Vec<Pixel>,
    pub(super) cameras: Vec<(V, V)>,
    report: ScanReport,
}
#[derive(Clone)]
pub(super) struct Pixel {
    pub(super) p: V,
    pub(super) eye: V,
    pub(super) neighbors: [Option<V>; 4],
}

// Extrema systematically inflate a block in the presence of depth noise.
// Refine a supported candidate once. Keep the cut axis and floor fixed in
// world space, and send the new candidate through the same acceptance tests.
pub(super) fn refine(mut m: Model, points: &[V], tol: f64) -> Option<Model> {
    if m.kind != Kind::Box
        || matches!(m.feature, Some(Feature::Union { .. }))
        || m.size.min_element() <= 4. * tol
    {
        return None;
    }
    let h = m.size * 0.5;
    let mut bands: [[Vec<f64>; 2]; 3] = Default::default();
    for &p in points {
        let v = m.frame.transpose() * (p - m.center);
        for i in 0..3 {
            if (v[i].abs() - h[i]).abs() <= 2. * tol {
                bands[i][usize::from(v[i] > 0.)].push(v[i]);
            }
        }
    }
    let mut delta = V::ZERO;
    for (i, pair) in bands.iter_mut().enumerate() {
        let mut faces = [0.; 2];
        for (plane, values) in faces.iter_mut().zip(pair) {
            if values.len() < 6 {
                return None;
            }
            let mid = values.len() / 2;
            let even = values.len() % 2 == 0;
            let (left, v, _) = values.select_nth_unstable_by(mid, f64::total_cmp);
            *plane = if even {
                (*v + left.iter().copied().fold(f64::NEG_INFINITY, f64::max)) * 0.5
            } else {
                *v
            };
        }
        delta[i] = (faces[1] + faces[0]) * 0.5;
        m.size[i] = faces[1] - faces[0];
    }
    m.center += m.frame * delta;
    if let Some(f) = &mut m.feature {
        let offset = match f {
            Feature::Pocket {
                offset_xz_m,
                depth_m,
                ..
            } => {
                *depth_m += delta.y + m.size.y * 0.5 - h.y;
                offset_xz_m
            }
            Feature::Difference { offset_xz_m, .. } => offset_xz_m,
            Feature::Union { .. } => return None,
        };
        offset[0] -= delta.x;
        offset[1] -= delta.z;
    }
    Some(m)
}
impl Frame {
    pub(super) fn indices(&self) -> impl Iterator<Item = usize> + '_ {
        self.depth_mm
            .iter()
            .enumerate()
            .filter_map(|(i, z)| (*z > 0.).then_some(i))
    }
    pub(super) fn local_normal(&self, i: usize, p: V, link: f64, t: f64) -> Option<V> {
        let (x, y) = (i % self.width, i / self.width);
        let mut patch = Vec::new();
        for j in y.saturating_sub(3)..=(y + 3).min(self.height - 1) {
            for k in x.saturating_sub(3)..=(x + 3).min(self.width - 1) {
                if let Some(v) = self
                    .unproject(j * self.width + k)
                    .filter(|q| q.distance(p) <= link)
                {
                    patch.push(v)
                }
            }
        }
        let mut normal = V::ZERO;
        for pass in 0..2 {
            if patch.len() < 6 {
                return None;
            }
            let [(small, n), (middle, _), (large, _)] =
                orientation::axes(orientation::covariance(&patch));
            if middle <= large * 0.045 || small > middle * 0.4 {
                return None;
            }
            normal = n * n.dot(self.origin_m - p).signum();
            if pass == 0 {
                let center = patch.iter().sum::<V>() / patch.len() as f64;
                patch.retain(|v| n.dot(*v - center).abs() <= 1.5 * t);
            }
        }
        Some(normal)
    }
    // Difference between the measured axial depth and the projected point.
    // Positive values put the query in front of the first return.
    pub(super) fn depth_difference(&self, p: V) -> Option<f64> {
        let v = p - self.origin_m;
        let z = self.forward.dot(v);
        if z <= 0. {
            return None;
        }
        let x = (self.cx + self.fx * v.dot(self.right) / z).round();
        let y = (self.cy + self.fy * v.dot(self.down) / z).round();
        if x < 0. || y < 0. || x >= self.width as f64 || y >= self.height as f64 {
            return None;
        }
        let mm = self.depth_mm[y as usize * self.width + x as usize];
        (mm > 0.).then_some(mm / 1000. - z)
    }
    pub(super) fn labels(&self, values: &mut impl Iterator<Item = char>) -> (usize, usize, String) {
        let map = self
            .depth_mm
            .iter()
            .map(|z| if *z > 0. { values.next().unwrap() } else { '.' })
            .collect();
        (self.width, self.height, map)
    }
    pub(super) fn direction(&self, i: usize) -> V {
        let x = ((i % self.width) as f64 - self.cx) / self.fx;
        let y = ((i / self.width) as f64 - self.cy) / self.fy;
        self.right * x + self.down * y + self.forward
    }
    fn unproject(&self, i: usize) -> Option<V> {
        let z = self.depth_mm[i] / 1000.;
        (z > 0.).then(|| self.origin_m + self.direction(i) * z)
    }
    fn validate(&self) -> Result<()> {
        if self.width == 0
            || self.height == 0
            || self.width.checked_mul(self.height) != Some(self.depth_mm.len())
        {
            return Err("expected width times height row-major depths".into());
        }
        let r = DMat3::from_cols(self.right, self.down, self.forward);
        if !r.is_finite()
            || !(r.transpose() * r).abs_diff_eq(DMat3::IDENTITY, 1e-6)
            || (r.determinant() - 1.).abs() > 1e-6
        {
            return Err("camera axes must form a right-handed orthonormal frame".into());
        }
        if !self.origin_m.is_finite()
            || self.origin_m.abs().max_element() > 1e4
            || ![self.fx, self.fy].iter().all(|x| (1e-6..=1e9).contains(x))
            || ![self.cx, self.cy].iter().all(|x| x.abs() <= 1e9)
        {
            return Err("invalid camera origin or intrinsics".into());
        }
        if self.depth_mm.iter().any(|x| !(0.0..=1e7).contains(x)) {
            return Err("depth_mm must be finite and nonnegative, zero means unknown".into());
        }
        Ok(())
    }
}

impl Scan {
    pub fn parse(text: &str) -> Result<Self> {
        Self::parse_limit(text, 4096)
    }
    /// Larger budget for gridded feature discovery only. Whole-object
    /// inference and the single-crop path retain their own 4096-sample limit.
    pub fn parse_recesses(text: &str) -> Result<Self> {
        Self::parse_limit(text, 65536)
    }
    fn parse_limit(text: &str, limit: usize) -> Result<Self> {
        if text.len() > 1 << 20 {
            return Err("scan exceeds 1 MiB".into());
        }
        let input: Input =
            serde_json::from_str(text).map_err(|e| format!("invalid scan JSON: {e}"))?;
        if !(1..=32).contains(&input.views.len()) {
            return Err("expected 1..32 calibrated views".into());
        }
        let mut report = ScanReport {
            registration: input
                .registration
                .map(registration::Survey::register)
                .transpose()?
                .map(Box::new),
            pixels: 0,
            returns_per_view: vec![],
        };
        let mut pixels = vec![];
        let mut cameras = vec![];
        let mut frames = input.views;
        for (j, v) in frames.iter_mut().enumerate() {
            v.validate().map_err(|e| format!("view {}: {e}", j + 1))?;
            if let Some(fit) = &report.registration {
                v.origin_m = fit.point(v.origin_m);
                for d in [&mut v.forward, &mut v.right, &mut v.down] {
                    *d = fit.rotation_columns * *d;
                }
                for z in &mut v.depth_mm {
                    *z *= fit.scale;
                }
                v.validate()
                    .map_err(|e| format!("registered view {}: {e}", j + 1))?;
            }
            report.pixels += v.depth_mm.len();
            if report.pixels > 131072 {
                return Err("scan exceeds 131072 pixels".into());
            }
            let start = pixels.len();
            for i in 0..v.depth_mm.len() {
                let Some(p) = v.unproject(i) else { continue };
                if pixels.len() == limit {
                    return Err(format!("scan exceeds {limit} observed points"));
                }
                let x = i % v.width;
                let y = i / v.width;
                let neighbors = [
                    (x > 0).then(|| i - 1),
                    (x + 1 < v.width).then(|| i + 1),
                    (y > 0).then(|| i - v.width),
                    (y + 1 < v.height).then(|| i + v.width),
                ]
                .map(|n| n.and_then(|k| v.unproject(k)));
                pixels.push(Pixel {
                    p,
                    eye: v.origin_m,
                    neighbors,
                });
            }
            report.returns_per_view.push(pixels.len() - start);
            if pixels.len() > start {
                cameras.push((v.origin_m, v.forward));
            }
        }
        let cloud = Cloud {
            points: pixels.iter().map(|r| r.p).collect(),
            link_m: input.link_m,
            tolerance_m: input.tolerance_m,
            penalty_m2: input.penalty_m2,
        };
        Ok(Self {
            cloud,
            frames,
            pixels,
            cameras,
            report,
        })
    }
    pub fn report(&self) -> &ScanReport {
        &self.report
    }
    pub fn shares_camera(&self, other: &Scan) -> bool {
        self.cameras
            .iter()
            .any(|a| other.cameras.iter().any(|b| a.0 == b.0))
    }
    pub fn cloud(&self) -> &Cloud {
        &self.cloud
    }
    // Private measured crop used only for local evidence. Its pixel subset
    // does not define an independent depth map for re-projection.
    pub(super) fn crop(&self, cameras: Vec<(V, V)>, inside: impl Fn(V) -> bool) -> Self {
        let pixels: Vec<_> = self
            .pixels
            .iter()
            .filter(|p| cameras.iter().any(|v| v.0 == p.eye) && inside(p.p))
            .cloned()
            .collect();
        let cloud = Cloud {
            points: pixels.iter().map(|p| p.p).collect(),
            link_m: self.cloud.link_m,
            tolerance_m: self.cloud.tolerance_m,
            penalty_m2: self.cloud.penalty_m2,
        };
        Self {
            cloud,
            pixels,
            cameras,
            frames: Vec::new(),
            report: ScanReport {
                registration: None,
                pixels: 0,
                returns_per_view: Vec::new(),
            },
        }
    }
    pub fn infer_detailed(&self) -> std::result::Result<Inference, Rejection> {
        self.cloud.fit(Some(self))
    }

    pub(super) fn viewpoints(&self, subset: &[V]) -> usize {
        let mut eyes = Vec::new();
        for p in &self.pixels {
            if subset.contains(&p.p) && !eyes.contains(&p.eye) {
                eyes.push(p.eye)
            }
        }
        eyes.len()
    }

    // A pixel on the face brackets the rim with a neighboring ray that
    // traversed the opening to reach a deeper observed surface.
    pub(super) fn rim(
        &self,
        model: &Model,
        points: &[V],
        offset: V,
        radius: f64,
        sign: f64,
    ) -> Patch {
        let band = 2. * self.cloud.tolerance_m;
        let h = model.size.y * 0.5;
        let local = |p: V| model.frame.transpose() * (p - model.center) - offset;
        let mut evidence = Patch::default();
        let mut sorted = points.to_vec();
        sorted.sort_by(order);
        for pixel in &self.pixels {
            let p = local(pixel.p);
            let radial = p.x.hypot(p.z) - radius;
            if (p.y * sign - h).abs() > band
                || radial < -band
                || radial > self.cloud.link_m
                || sorted.binary_search_by(|v| order(v, &pixel.p)).is_err()
            {
                continue;
            }
            let eye = local(pixel.eye);
            let above = eye.y * sign - h;
            if above <= band {
                continue;
            }
            for &n in pixel.neighbors.iter().flatten() {
                let q = local(n);
                let below = h - q.y * sign;
                if below <= band {
                    continue;
                }
                let hit = eye + (q - eye) * (above / (above + below));
                if hit.x.hypot(hit.z) < radius - band && hit.distance(p) <= self.cloud.link_m {
                    evidence.add(hit.x, hit.z);
                    break;
                }
            }
        }
        evidence
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};
    fn input() -> Value {
        json!({"link_m":0.01,"tolerance_m":0.00025,"penalty_m2":0.0,
          "views":[{"width":2,"height":2,"fx":2.0,"fy":4.0,"cx":0.5,"cy":0.5,
          "origin_m":[0,0,1],"right":[1,0,0],"down":[0,-1,0],"forward":[0,0,-1],
          "depth_mm":[1000,0,500,2000]}]})
    }
    #[test]
    fn axial_depth_and_row_edges_are_preserved() {
        let s = Scan::parse(&input().to_string()).unwrap();
        assert_eq!(s.report().returns_per_view, [3]);
        assert_eq!(s.report().pixels, 4);
        assert_eq!(
            s.cloud().points,
            [
                V::new(-0.25, 0.125, 0.),
                V::new(-0.125, -0.0625, 0.5),
                V::new(0.5, -0.25, -1.)
            ]
        );
        let [a, b, c] = s.cloud().points[..] else {
            panic!()
        };
        assert_eq!(s.pixels[0].neighbors, [None, None, None, Some(b)]);
        assert_eq!(s.pixels[1].neighbors, [None, Some(c), Some(a), None]);
        assert_eq!(s.pixels[2].neighbors, [Some(b), None, None, None]);
    }
    #[test]
    fn sparse_pilot_depends_on_calibration_and_view_diversity() {
        let raw = include_str!("../../../artifacts/m10/scans/s1-31x10-counter.views.json");
        let mut s = Scan::parse(raw).unwrap();
        assert!(s.cloud().infer().is_err());
        let r = s.infer_detailed().unwrap();
        let e = &r.fits[0].cut_evidence[0];
        assert_eq!(e.pilot_wall_points, Some(9));
        assert!(e.pilot_viewpoints.unwrap() >= 2);
        // Removing diversity must invalidate this sparse pilot, even with the
        // same XYZ, both rims and the rest of the observed geometry intact.
        for p in &mut s.pixels {
            p.eye = V::Z;
        }
        assert!(s.infer_detailed().is_err());
    }
    #[test]
    fn invalid_calibration_missing_depth_and_oversize_fail_closed() {
        for (key, value) in [
            ("width", json!(0)),
            ("height", json!(1)),
            ("fx", json!(0)),
            ("depth_mm", json!([0, -1, 0, 0])),
            ("right", json!([-1, 0, 0])),
            ("forward", json!([1, 0, 0])),
            ("down", json!([0, -2, 0])),
            ("labels", json!(["part"])),
        ] {
            let mut data = input();
            data["views"][0][key] = value;
            assert!(Scan::parse(&data.to_string()).is_err(), "{key}");
        }
        let mut data = input();
        data["views"][0]["depth_mm"] = json!([0, 0, 0, 0]);
        assert!(
            Scan::parse(&data.to_string())
                .unwrap()
                .infer_detailed()
                .is_err()
        );
        data["views"][0]["width"] = json!(4097);
        data["views"][0]["height"] = json!(1);
        data["views"][0]["depth_mm"] = json!(vec![1; 4097]);
        assert!(Scan::parse(&data.to_string()).is_err());
        data["views"][0]["width"] = json!(131073);
        data["views"][0]["depth_mm"] = json!(vec![0; 131073]);
        assert!(Scan::parse(&data.to_string()).is_err());
        let mut data = input();
        data["views"] = json!(vec![input()["views"][0].clone(); 33]);
        assert!(Scan::parse(&data.to_string()).is_err());
    }
}
