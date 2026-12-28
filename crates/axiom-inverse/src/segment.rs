//! Depth consistency and local surface orientation, independent of the
//! downstream model family. Missing returns never vote for empty space.
use super::*;
use std::collections::BTreeMap;

#[derive(Serialize)]
pub struct Segmentation {
    pub patches: Vec<SurfacePatch>,
    pub axis: V,
    pub focus_m: V,
    pub orientation_separation: f64,
    pub foreground: usize,
    pub background: usize,
    pub unresolved: usize,
    pub projection_tests: usize,
    pub counts: BTreeMap<char, usize>,
    pub views: Vec<LabelMap>,
    #[serde(skip)]
    pub(super) labels: Vec<char>,
}
#[derive(Serialize)]
pub struct LabelMap {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub patch_ids: Vec<usize>,
    pub width: usize,
    pub height: usize,
    pub labels: String,
}
pub(super) struct Votes {
    pub axial: [usize; 2],
    pub seen: usize,
    pub free: usize,
    pub agreed: usize,
}
impl Scan {
    pub(super) fn votes(&self, p: V, band: f64, axis: V) -> Votes {
        let mut v = Votes {
            axial: [0; 2],
            seen: 0,
            free: 0,
            agreed: 0,
        };
        for f in &self.frames {
            if let Some(d) = f.depth_difference(p) {
                let alignment = f.forward.dot(axis);
                if alignment.abs() > 0.9 {
                    v.axial[usize::from(alignment > 0.)] += 1;
                }
                v.seen += 1;
                v.free += usize::from(d > band);
                v.agreed += usize::from(d.abs() <= band);
            }
        }
        v
    }
    pub(super) fn label_maps(&self, labels: &[char]) -> Vec<LabelMap> {
        let mut iter = labels.iter().copied();
        self.frames
            .iter()
            .map(|f| {
                let (width, height, labels) = f.labels(&mut iter);
                LabelMap {
                    patch_ids: Vec::new(),
                    width,
                    height,
                    labels,
                }
            })
            .collect()
    }
    pub fn segment(&self) -> Result<Segmentation> {
        self.cloud().validate_samples(65536)?;
        let mut eyes = self.cameras.clone();
        eyes.sort_by(|a, b| order(&a.0, &b.0));
        if eyes.len() < 6 || eyes.windows(2).any(|v| v[0].0 == v[1].0) {
            return Err("need at least six distinct cameras".into());
        }
        let mut axes = DMat3::ZERO;
        let mut sum = V::ZERO;
        for (eye, f) in &eyes {
            let nn = DMat3::from_cols(f * f.x, f * f.y, f * f.z);
            axes += nn;
            sum += (DMat3::IDENTITY - nn) * *eye;
        }
        let normal = DMat3::IDENTITY * (eyes.len() as f64) - axes;
        if normal.determinant() < 1e-6 {
            return Err("insufficient camera parallax".into());
        }
        let focus_m = normal.inverse() * sum;
        let [_, (middle, _), (large, axis)] = orientation::axes(axes);
        let k = (0..3)
            .max_by(|&i, &j| axis[i].abs().total_cmp(&axis[j].abs()))
            .unwrap();
        let axis = axis * axis[k].signum();
        let (t, link) = (self.cloud().tolerance_m, self.cloud().link_m);
        let mut counts = BTreeMap::new();
        let mut labels = Vec::new();
        let (mut foreground, mut background, mut unresolved) = (0, 0, 0);
        let mut normals = Vec::new();
        let indices = self
            .frames
            .iter()
            .flat_map(|f| f.indices().map(move |i| (f, i)));
        for (pixel, (frame, i)) in self.pixels.iter().zip(indices) {
            let mut normal = V::ZERO;
            let v = self.votes(pixel.p, 3. * t, axis);
            // At the image border even a table can agree across many
            // cameras from one side. Require coverage from both orbits.
            let label = if v.seen < eyes.len().div_ceil(2)
                || v.agreed < 2
                || v.axial.iter().any(|&n| n < 2)
            {
                unresolved += 1;
                '?'
            } else if 4 * v.free > v.seen {
                background += 1;
                '-'
            } else {
                foreground += 1;
                normal = frame.local_normal(i, pixel.p, link, t).unwrap_or_default();
                orientation_label(normal, axis)
            };
            *counts.entry(label).or_insert(0) += 1;
            labels.push(label);
            normals.push(normal);
        }
        let (patches, index) = patches(self, &labels, &normals, link * 0.5);
        let mut ids = index.into_iter();
        let mut views = self.label_maps(&labels);
        for view in &mut views {
            view.patch_ids = view
                .labels
                .chars()
                .map(|l| if l == '.' { 0 } else { ids.next().unwrap() })
                .collect();
        }
        Ok(Segmentation {
            patches,
            axis,
            focus_m,
            orientation_separation: (large - middle) / large,
            foreground,
            background,
            unresolved,
            projection_tests: self.frames.len() * labels.len(),
            counts,
            views,
            labels,
        })
    }
}
#[derive(Serialize)]
pub struct SurfacePatch {
    pub id: usize,
    pub class: char,
    pub samples: usize,
    pub views: usize,
    pub center_m: V,
    pub normal: Option<V>,
    pub plane_rms_m: f64,
    pub lo_m: V,
    pub hi_m: V,
}

// Grow spatially connected patches with a common orientation class.
// Occupied cells keep the work bounded even on repeated coplanar samples.
type Cell = (char, i64, i64, i64);
fn patches(
    scan: &Scan,
    labels: &[char],
    normals: &[V],
    pitch: f64,
) -> (Vec<SurfacePatch>, Vec<usize>) {
    let mut cells = BTreeMap::<Cell, Vec<usize>>::new();
    for (i, p) in scan.pixels.iter().enumerate() {
        if normals[i] == V::ZERO {
            continue;
        }
        let a = (p.p / pitch).floor();
        cells
            .entry((labels[i], a.x as i64, a.y as i64, a.z as i64))
            .or_default()
            .push(i);
    }
    let sort = |indices: &mut Vec<usize>| {
        indices.sort_by(|&i, &j| {
            let a = &scan.pixels[i];
            let b = &scan.pixels[j];
            order(&a.p, &b.p).then(order(&a.eye, &b.eye))
        })
    };
    let mut means = BTreeMap::new();
    for (&k, ids) in &mut cells {
        sort(ids);
        means.insert(
            k,
            ids.iter()
                .map(|&i| normals[i])
                .sum::<V>()
                .normalize_or_zero(),
        );
    }
    let mut groups = Vec::new();
    while let Some((&seed, _)) = cells.first_key_value() {
        let mut active = vec![seed];
        let mut ids = cells.remove(&seed).unwrap();
        while let Some(key) = active.pop() {
            let (l, x, y, z) = key;
            for a in x - 1..=x + 1 {
                for b in y - 1..=y + 1 {
                    for c in z - 1..=z + 1 {
                        let next = (l, a, b, c);
                        if cells.contains_key(&next) && means[&key].dot(means[&next]) >= 0.8 {
                            ids.extend(cells.remove(&next).unwrap());
                            active.push(next)
                        }
                    }
                }
            }
        }
        if ids.len() >= 12 {
            sort(&mut ids);
            groups.push(ids);
        }
    }
    groups.sort_by_key(|p| std::cmp::Reverse(p.len()));
    let mut index = vec![0; labels.len()];
    let mut out = Vec::new();
    for ids in groups.into_iter().take(64) {
        let id = out.len() + 1;
        let mut lo_m = V::splat(f64::INFINITY);
        let mut hi_m = V::splat(f64::NEG_INFINITY);
        let mut eyes = Vec::new();
        let mut points = Vec::new();
        for &i in &ids {
            index[i] = id;
            let p = &scan.pixels[i];
            if !eyes.contains(&p.eye) {
                eyes.push(p.eye)
            }
            points.push(p.p);
            lo_m = lo_m.min(p.p);
            hi_m = hi_m.max(p.p);
        }
        let center_m = points.iter().sum::<V>() / ids.len() as f64;
        let normal = ids.iter().map(|&i| normals[i]).sum::<V>().try_normalize();
        let (residual, _) = orientation::axes(orientation::covariance(&points))[0];
        let plane_rms_m = (residual.max(0.) / ids.len() as f64).sqrt();
        out.push(SurfacePatch {
            id,
            class: labels[ids[0]],
            samples: ids.len(),
            views: eyes.len(),
            center_m,
            normal,
            plane_rms_m,
            lo_m,
            hi_m,
        })
    }
    (out, index)
}
fn orientation_label(n: V, axis: V) -> char {
    if n == V::ZERO {
        return 'E';
    }
    let c = n.dot(axis);
    if c >= 0.85 {
        'P'
    } else if c <= -0.85 {
        'N'
    } else if c.abs() <= 0.4 {
        'S'
    } else {
        'A'
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const SCAN: &str = include_str!("../../../artifacts/m10/housings/05-00.json");

    #[test]
    fn opposing_orbits_preserve_patch_membership_and_unknowns() {
        let mut data: serde_json::Value = serde_json::from_str(SCAN).unwrap();
        let a = Scan::parse_recesses(SCAN).unwrap().segment().unwrap();
        assert!(a.patches.len() > 3 && a.patches.len() <= 64);
        assert!(a.foreground > 6000 && a.background > 20000 && a.unresolved > 0);
        assert!(a.orientation_separation > 0.15);
        for (v, m) in data["views"].as_array().unwrap().iter().zip(&a.views) {
            assert_eq!(m.labels.len(), m.width * m.height);
            assert_eq!(m.patch_ids.len(), m.labels.len());
            for (i, l) in m.labels.chars().enumerate() {
                assert_eq!(l == '.', v["depth_mm"][i].as_f64() == Some(0.0));
                if let Some(id) = m.patch_ids[i].checked_sub(1) {
                    assert_eq!(a.patches[id].class, l);
                }
            }
        }
        data["views"].as_array_mut().unwrap().reverse();
        let b = Scan::parse_recesses(&data.to_string())
            .unwrap()
            .segment()
            .unwrap();
        assert_eq!((a.counts, a.axis, a.focus_m), (b.counts, b.axis, b.focus_m));
        for (f, r) in a.views.iter().zip(b.views.iter().rev()) {
            assert_eq!(f.labels, r.labels);
            assert_eq!(f.patch_ids, r.patch_ids);
        }
    }

    #[test]
    fn duplicate_views_are_not_extra_evidence() {
        let mut scan = Scan::parse_recesses(SCAN).unwrap();
        scan.cameras[1] = scan.cameras[0];
        assert!(scan.segment().is_err());
    }
}
