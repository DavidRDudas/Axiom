//! Optional test of an already fitted solid against separate registered views.
//! Geometry queries come from the caller. No withheld point affects the fit.
use super::*;

#[derive(Serialize)]
pub struct ViewCheck {
    pub overlapping_rays: usize,
    pub early_hits: usize,
    pub complete_windows: usize,
    pub conflicts: usize,
    pub first_pixel: Option<[usize; 2]>,
    pub largest_min_gap_m: Option<f64>,
}
#[derive(Serialize)]
pub struct DepthCheck {
    pub gap_m: f64,
    pub views: Vec<ViewCheck>,
    pub tested_views: usize,
    pub conflicts: usize,
}

impl Scan {
    /// Compare the first model hit with the measured axial depth. A measured
    /// return in front of the model may simply be an occluder. A coherent
    /// group of model hits in front of measured space is a contradiction.
    pub fn check_views(
        &self,
        extra: &Scan,
        mut hit: impl FnMut(V, V) -> Result<Option<f64>>,
    ) -> Result<DepthCheck> {
        extra.cloud().validate_samples(65536)?;
        let gap_m = self.cloud().tolerance_m * 5.;
        let mut views = Vec::new();
        let mut eyes = Vec::new();
        for frame in &extra.frames {
            let eye = frame.origin_m;
            if self.cameras.iter().any(|c| c.0 == eye) || eyes.contains(&eye) {
                return Err("depth check requires separate camera locations".into());
            }
            eyes.push(eye);
            let mut delta = vec![f64::NEG_INFINITY; frame.depth_mm.len()];
            let mut v = ViewCheck {
                overlapping_rays: 0,
                early_hits: 0,
                complete_windows: 0,
                conflicts: 0,
                first_pixel: None,
                largest_min_gap_m: None,
            };
            for i in frame.indices() {
                let z = frame.depth_mm[i] / 1000.;
                let ray = frame.direction(i);
                if let Some(depth) = hit(eye, ray)? {
                    delta[i] = z - depth;
                    v.overlapping_rays += 1;
                    v.early_hits += usize::from(delta[i] > gap_m);
                }
            }
            for y in 1..frame.height - 1 {
                for x in 1..frame.width - 1 {
                    let mut least = f64::INFINITY;
                    for row in y - 1..=y + 1 {
                        let k = row * frame.width + x;
                        for &d in &delta[k - 1..=k + 1] {
                            least = least.min(d);
                        }
                    }
                    if least.is_finite() {
                        v.complete_windows += 1;
                    }
                    if least > gap_m {
                        v.conflicts += 1;
                        v.first_pixel.get_or_insert([x, y]);
                        v.largest_min_gap_m = Some(v.largest_min_gap_m.unwrap_or(0.).max(least));
                    }
                }
            }
            views.push(v);
        }
        Ok(DepthCheck {
            gap_m,
            tested_views: views.iter().filter(|v| v.complete_windows >= 24).count(),
            conflicts: views.iter().map(|v| v.conflicts).sum(),
            views,
        })
    }
}

#[test]
fn independent_depth_respects_unknowns_occluders_and_view_identity() {
    let frame = |x| {
        serde_json::json!({"origin_m":[x,0,0],"right":[1,0,0],"down":[0,1,0],"forward":[0,0,1],
        "width":7,"height":7,"cx":3,"cy":3,"fx":9,"fy":9,"depth_mm":vec![500;49]})
    };
    let scan = |views| {
        Scan::parse_recesses(
            &serde_json::json!({"views":views,"link_m":0.01,
        "tolerance_m":0.002,"penalty_m2":0})
            .to_string(),
        )
        .unwrap()
    };
    let original = scan(vec![frame(0)]);
    let mut other = scan(vec![frame(1), frame(2)]);
    let check = |s: &Scan, z| original.check_views(s, |_, _| Ok(Some(z)));
    assert!(check(&original, 0.5).is_err());
    assert_eq!(check(&other, 0.6).unwrap().conflicts, 0);
    assert_eq!(check(&other, 0.495).unwrap().conflicts, 0);
    let result = check(&other, 0.45).unwrap();
    assert_eq!((result.conflicts, result.tested_views), (50, 2));
    other.frames[0].depth_mm[24] = 0.;
    let partial = check(&other, 0.45).unwrap();
    assert_eq!((partial.conflicts, partial.tested_views), (41, 1));
    assert_eq!(
        original
            .check_views(&other, |_, _| Ok(None))
            .unwrap()
            .tested_views,
        0
    );
    assert!(
        original
            .check_views(&other, |_, _| Err("budget".into()))
            .is_err()
    );
}
