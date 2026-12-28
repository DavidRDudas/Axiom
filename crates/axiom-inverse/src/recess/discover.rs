//! Propose circular depressions in a median height grid. All final
//! measurements use the original registered returns.
use super::*;
use std::collections::BTreeMap;

const MAX_REGIONS: usize = 32;
const MAX_TOOLS: usize = 12;
const SPOKES: usize = 16;
const STEPS: usize = 16;
#[derive(Debug, Serialize)]
pub struct RecessSet {
    pub features: Vec<Recess>,
    pub grid_pitch_m: f64,
    pub candidate_regions: usize,
    pub rejected_regions: Vec<String>,
    pub score: f64,
    pub minimum_lateral_clearance_m: f64,
    #[serde(skip)]
    pub source: String,
}
struct Candidate {
    center: V,
    radius: f64,
    merit: f64,
}

fn regions(pts: &[V], frame: DMat3, pitch: f64, t: f64) -> Result<Vec<Candidate>> {
    let mut samples = BTreeMap::<(i64, i64), Vec<f64>>::new();
    for &world in pts {
        let p = frame.transpose() * world;
        let key = ((p.x / pitch).round() as i64, (p.z / pitch).round() as i64);
        samples.entry(key).or_default().push(p.y);
    }
    let heights: BTreeMap<_, _> = samples.into_iter().map(|(k, h)| (k, median(h))).collect();
    let offsets: [[(i64, i64); STEPS]; SPOKES] = std::array::from_fn(|i| {
        let (s, c) = (std::f64::consts::TAU * i as f64 / SPOKES as f64).sin_cos();
        std::array::from_fn(|j| {
            let r = (j + 1) as f64;
            ((r * c).round() as i64, (r * s).round() as i64)
        })
    });
    let mut proposals = vec![];
    for (&(x, z), &h) in &heights {
        let mut distances = vec![];
        for ray in &offsets {
            for &(dx, dz) in ray {
                if heights
                    .get(&(x + dx, z + dz))
                    .is_some_and(|y| *y > h + 6. * t)
                {
                    distances.push(((dx as f64).hypot(dz as f64) - 0.5) * pitch);
                    break;
                }
            }
        }
        if distances.len() < 12 {
            continue;
        }
        let r = median(distances.clone());
        if r < 3.5 * t {
            continue;
        }
        let consistent = distances
            .iter()
            .filter(|d| (**d - r).abs() <= pitch.max(r * 0.25))
            .count();
        if consistent < 12 {
            continue;
        }
        let deviation = distances
            .iter()
            .map(|d| (d - r).abs().min(2. * pitch))
            .sum::<f64>();
        let merit = consistent as f64 - deviation / (SPOKES as f64 * pitch);
        proposals.push(Candidate {
            center: V::new(x as f64 * pitch, h, z as f64 * pitch),
            radius: r,
            merit,
        });
    }
    proposals.sort_by(|a, b| {
        b.merit
            .total_cmp(&a.merit)
            .then(order(&a.center, &b.center))
    });
    let mut distinct = vec![];
    for q in proposals {
        if distinct
            .iter()
            .any(|p: &Candidate| radial(q.center - p.center) < 0.8 * p.radius.max(q.radius))
        {
            continue;
        }
        if distinct.len() == MAX_REGIONS {
            return Err("more than 32 candidate regions, crop the scan".into());
        }
        distinct.push(q);
    }
    Ok(distinct)
}

impl Scan {
    /// Discover multiple disjoint circular steps with a common capture axis.
    pub fn infer_recesses(&self) -> Result<RecessSet> {
        let cloud = self.cloud();
        cloud.validate_samples(65536)?;
        let frame = self.recess_frame()?;
        let t = cloud.tolerance_m;
        let pitch = 1.5 * t;
        let candidates = regions(&cloud.points, frame, pitch, t)?;
        let candidate_regions = candidates.len();
        let mut rejected_regions = vec![];
        let mut features = vec![];
        for p in candidates {
            match self.fit_region(frame, Some((p.center, p.radius))) {
                Ok(tool) => features.push(tool),
                Err(msg) => rejected_regions.push(msg),
            }
        }
        if features.len() < 2 {
            return Err(format!(
                "found {} supported recesses in {candidate_regions} regions, need at least two",
                features.len()
            ));
        }
        if features.len() > MAX_TOOLS {
            return Err("more than 12 supported recesses".into());
        }
        features.sort_by(|a, b| order(&a.entry_m, &b.entry_m));
        let mut minimum_lateral_clearance_m = f64::INFINITY;
        let mut score = 1f64;
        let angles = orientation::angles(frame);
        let mut source = String::from(
            "# Local cylindrical removal volumes. Housing and wall profiles unknown.\n",
        );
        for (i, f) in features.iter().enumerate() {
            for other in &features[..i] {
                let gap = radial(frame.transpose() * (f.entry_m - other.entry_m))
                    - f.radius_m
                    - other.radius_m;
                if gap <= t {
                    return Err("ambiguous overlapping recess candidates".into());
                }
                minimum_lateral_clearance_m = minimum_lateral_clearance_m.min(gap);
            }
            score = score.min(f.confidence.score);
            writeln!(
                source,
                "param radius{i} = {}\nparam depth{i} = {}",
                metres(f.radius_m),
                metres(f.depth_m)
            )
            .unwrap();
            for (name, value) in ["x", "y", "z"].into_iter().zip(f.entry_m.to_array()) {
                writeln!(source, "param entry{i}_{name} = {}", metres(value)).unwrap();
            }
            writeln!(
                source,
                "tool{i} = cylinder(radius{i}, depth{i}, 96) | translate(0, -depth{i} / 2, 0) \
                 | rotate({}deg,0deg,{}deg) | translate(entry{i}_x,entry{i}_y,entry{i}_z)",
                angles.x, angles.z
            )
            .unwrap();
        }
        Ok(RecessSet {
            features,
            candidate_regions,
            rejected_regions,
            grid_pitch_m: pitch,
            score,
            minimum_lateral_clearance_m,
            source,
        })
    }
}
