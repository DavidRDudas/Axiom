//! Recesses on the four principal sides of a measured loft. All lengths
//! and thresholds are in registered world units. No CAD or mesh inputs.
use super::*;
mod details;
mod oblique;
pub use details::{ContourFit, CutProfile, WallStep};
pub use oblique::{InnerWall, ObliqueFit};
const MAX_CUTS: usize = 12;
const MAX_ROWS: usize = 4096;

#[derive(Debug, Serialize)]
pub struct SideFit {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub contour: Option<ContourFit>,
    pub cuts: Vec<SideCut>,
    pub aligned_views: [usize; 4],
    pub bracketed_rows: usize,
    pub declined_groups: usize,
    pub floor_samples: usize,
    pub side_samples: usize,
    #[serde(skip)]
    pub disputed: Vec<V>,
}

#[derive(Debug, Serialize)]
pub struct SideCut {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub oblique: Option<ObliqueFit>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub profile: Option<CutProfile>,
    pub kind: &'static str,
    pub face: usize,
    pub normal_local: V,
    pub outward: V,
    pub entry_m: V,
    pub face_m: f64,
    pub offset_m: f64,
    pub height_m: f64,
    pub width_m: f64,
    pub span_m: f64,
    pub depth_m: f64,
    pub views: usize,
    pub rows: usize,
    pub returns: usize,
    pub backing_points: usize,
    pub retained_backing: usize,
    pub backing_mad_m: f64,
    pub fill: f64,
    pub circle_p80_m: f64,
    pub disputed_samples: usize,
}

struct Hit {
    p: V,
    u: f64,
    y: f64,
    d: f64,
}
struct Strip {
    eye: usize,
    y: f64,
    left: f64,
    right: f64,
    edges: [V; 2],
    hits: Vec<Hit>,
}
impl Strip {
    fn linked(&self, other: &Self, t: f64) -> bool {
        (self.y - other.y).abs() < 2.5 * t
            && self.left.max(other.left) < self.right.min(other.right)
    }
}

struct Face {
    index: usize,
    center: V,
    frame: DMat3,
    normal: V,
    extent: f64,
    t: f64,
}
impl Face {
    fn strips(&self, scan: &Scan, views: &[usize], body: &Housing) -> Result<Vec<Strip>> {
        let t = self.t;
        let normal = self.frame * self.normal;
        let tangent = normal.cross(self.frame.y_axis);
        let origin = self.center;
        let mut strips = Vec::new();
        for &eye in views {
            let f = &scan.frames[eye];
            let z = (f.origin_m - origin).dot(normal);
            if z <= self.extent {
                continue;
            }
            let mut rows: BTreeMap<i64, Vec<Hit>> = BTreeMap::new();
            for i in f.indices() {
                let ray = f.direction(i);
                let cos = -normal.dot(ray);
                if cos < 0.75 {
                    continue;
                }
                let delta = f.origin_m - origin + ray * ((z - self.extent) / cos);
                let y = self.frame.y_axis.dot(delta);
                if y < body.rear_m + t || y > body.deck_m - t {
                    continue;
                }
                let u = tangent.dot(delta);
                let p = f.origin_m + ray * (f.depth_mm[i] / 1000.);
                let d = self.extent - normal.dot(p - origin);
                rows.entry((y / (0.85 * t)).floor() as i64)
                    .or_default()
                    .push(Hit { u, y, d, p });
            }
            for (_, mut row) in rows {
                row.sort_by(|a, b| a.u.total_cmp(&b.u));
                let mut edge = None;
                let mut hits = Vec::<Hit>::new();
                for hit in row {
                    if hit.d.abs() <= 2. * t {
                        if let Some((left, p)) = edge
                            && !hits.is_empty()
                        {
                            let right = hit.u;
                            if right - left >= 1.5 * t && right - left <= body.link_m * 4. {
                                let y = q(hits.iter().map(|p| p.y).collect(), 50);
                                if strips.len() == MAX_ROWS {
                                    return Err("side strip budget exhausted".into());
                                }
                                strips.push(Strip {
                                    eye,
                                    y,
                                    left,
                                    right,
                                    edges: [p, hit.p],
                                    hits: std::mem::take(&mut hits),
                                });
                            }
                        }
                        hits.clear();
                        edge = Some((hit.u, hit.p));
                    } else if edge.is_some()
                        && hit.d > 2.5 * t
                        && hit.d < self.extent - body.recess.radius_m - t * 0.5
                    {
                        hits.push(hit);
                    }
                }
            }
        }
        Ok(strips)
    }

    fn propose(&self, rows: &[Strip], ids: &[usize], angled: bool) -> Option<(SideCut, Vec<V>)> {
        let t = self.t;
        let mut cameras = BTreeMap::new();
        for &i in ids {
            let row = &rows[i];
            *cameras.entry(row.eye).or_insert(0usize) += row.hits.len();
        }
        let views = cameras.values().filter(|&&n| n >= 4).count();
        let hits: Vec<_> = ids.iter().flat_map(|&i| &rows[i].hits).collect();
        if views < 2 || ids.len() < 5 || hits.len() < 14 {
            return None;
        }
        let bound = |f: fn(&Strip) -> f64, p| q(ids.iter().map(|&i| f(&rows[i])).collect(), p);
        let left = bound(|r| r.left, 15) + 0.3 * t;
        let right = bound(|r| r.right, 85) - 0.3 * t;
        let bottom = bound(|r| r.y, 3) - 0.45 * t;
        let top = bound(|r| r.y, 97) + 0.45 * t;
        let (mut width_m, mut span_m) = (right - left, top - bottom);
        if width_m.min(span_m) < 2.4 * t {
            return None;
        }
        let offset_m = (left + right) * 0.5;
        let height_m = (bottom + top) * 0.5;
        let fill = ids
            .iter()
            .map(|&i| (rows[i].right - rows[i].left - 0.6 * t).min(width_m))
            .sum::<f64>()
            / (ids.len() as f64 * width_m);
        let aspect = width_m.min(span_m) / width_m.max(span_m);
        // Only call a round opening when its chords taper towards both ends.
        let central = |row: &Strip| (row.y - height_m).abs() < 0.25 * span_m;
        let narrow = |row: &Strip| row.right - row.left - 0.6 * t < 0.80 * width_m;
        let tapered = |sign: f64| {
            ids.iter()
                .filter(|&&i| {
                    let r = &rows[i];
                    (r.y - height_m) * sign > 0.30 * span_m && narrow(r)
                })
                .count()
                >= 2
        };
        let radius = 0.25 * (width_m + span_m);
        let mut rim_errors = Vec::new();
        for &i in ids {
            let row = &rows[i];
            for x in [row.left + 0.3 * t, row.right - 0.3 * t] {
                rim_errors.push(((x - offset_m).hypot(row.y - height_m) - radius).abs())
            }
        }
        let circle_p80_m = q(rim_errors, 80);
        let kind = if aspect > 0.80
            && circle_p80_m <= t * 0.8
            && fill < 0.9
            && tapered(1.)
            && tapered(-1.)
            && ids.iter().any(|&i| central(&rows[i]) && !narrow(&rows[i]))
        {
            width_m = (width_m + span_m) * 0.5;
            span_m = width_m;
            "circular"
        } else if aspect < 0.60 {
            "slot"
        } else {
            "rectangular"
        };
        let mut depth_m = q(hits.iter().map(|h| h.d).collect(), 80);
        if angled {
            let deep = q(hits.iter().map(|h| h.d).collect(), 90);
            if deep - depth_m > 3. * t
                || hits
                    .iter()
                    .filter(|p| (p.d - depth_m).abs() <= 1.5 * t)
                    .count()
                    * 6
                    < hits.len()
            {
                depth_m = deep
            }
        }
        let backing: Vec<_> = hits
            .iter()
            .filter(|p| (p.d - depth_m).abs() <= 1.5 * t)
            .collect();
        if depth_m < 3. * t
            || backing.len() < 8
            || backing.len() * if angled { 12 } else { 6 } < hits.len()
        {
            return None;
        }
        let backing_mad_m = q(backing.iter().map(|p| (p.d - depth_m).abs()).collect(), 50);
        let normal_local = self.normal;
        let local =
            normal_local * self.extent + normal_local.cross(V::Y) * offset_m + V::Y * height_m;
        let entry_m = self.center + self.frame * local;
        Some((
            SideCut {
                oblique: None,
                profile: None,
                kind,
                face: self.index,
                normal_local,
                outward: self.frame * normal_local,
                entry_m,
                face_m: self.extent,
                offset_m,
                height_m,
                width_m,
                span_m,
                depth_m,
                views,
                rows: ids.len(),
                returns: hits.len(),
                backing_points: backing.len(),
                retained_backing: 0,
                backing_mad_m,
                fill,
                circle_p80_m,
                disputed_samples: 0,
            },
            hits.iter()
                .map(|p| p.p)
                .chain(ids.iter().flat_map(|&i| rows[i].edges))
                .collect(),
        ))
    }
}
impl Housing {
    /// Infer lateral cuts from separate registered frames and regenerate the
    /// program only after a successful search. The caller checks the result.
    pub fn with_side_views(self, scan: &Scan) -> Result<Self> {
        self.fit_sides(scan, false, None)
    }
    /// Also fit bounded section corrections and nested wall profiles.
    pub fn with_detailed_side_views(self, scan: &Scan) -> Result<Self> {
        self.fit_sides(scan, true, None)
    }
    /// Refine side features using additional, independent angled rays.
    pub fn with_oblique_views(self, scan: &Scan, angles: &Scan) -> Result<Self> {
        angles.cloud().validate_samples(65536)?;
        if scan.shares_camera(angles)
            || angles
                .frames
                .iter()
                .enumerate()
                .any(|(i, f)| angles.frames[..i].iter().any(|a| a.origin_m == f.origin_m))
        {
            return Err("oblique cameras must be distinct from side cameras and each other".into());
        }
        self.fit_sides(scan, true, Some(angles))
    }
    fn fit_sides(mut self, scan: &Scan, details: bool, angles: Option<&Scan>) -> Result<Self> {
        if self.sides.is_some() {
            return Err("side features already fitted".into());
        }
        scan.cloud().validate_samples(65536)?;
        let mut eyes = Vec::new();
        for f in &scan.frames {
            if eyes.contains(&f.origin_m) {
                return Err("duplicate side cameras".into());
            }
            eyes.push(f.origin_m);
        }
        let center = self.recess.entry_m;
        let frame = orientation::cylinder_frame(self.recess.outward);
        let t = self.tolerance_m;
        let boundary: Vec<V> = self
            .sections
            .iter()
            .flat_map(|s| s.radii_m.iter().enumerate().map(|(i, &r)| ray(i) * r))
            .collect();
        let [_, (small, _), (large, mut axis)] =
            orientation::axes(orientation::covariance(&boundary));
        if small > 0.95 * large {
            return Err("unresolved lateral axes".into());
        }
        if axis.x < 0. {
            axis = -axis
        }
        let cross = axis.cross(V::Y);
        let mut sides = SideFit {
            contour: None,
            cuts: Vec::new(),
            aligned_views: [0; 4],
            bracketed_rows: 0,
            declined_groups: 0,
            floor_samples: 0,
            side_samples: 0,
            disputed: Vec::new(),
        };
        let mut attempts = 0;
        for (index, normal) in [axis, -axis, cross, -cross].into_iter().enumerate() {
            let world = frame * normal;
            let mut views: Vec<_> = scan
                .frames
                .iter()
                .enumerate()
                .filter_map(|(i, f)| (-world.dot(f.forward) > 0.96).then_some(i))
                .collect();
            views.sort_by(|&a, &b| order(&eyes[a], &eyes[b]));
            sides.aligned_views[index] = views.len();
            if views.len() < 2 {
                continue;
            }
            let predicted = q(boundary.iter().map(|p| p.dot(normal)).collect(), 97);
            let heights: Vec<_> = scan
                .pixels
                .iter()
                .filter(|p| views.iter().any(|&i| p.eye == eyes[i]))
                .map(|p| world.dot(p.p - center))
                .filter(|h| (*h - predicted).abs() <= 3. * t)
                .collect();
            if heights.len() < 48 {
                continue;
            }
            let extent = q(heights, 50);
            let face = Face {
                index,
                center,
                frame,
                normal,
                extent,
                t,
            };
            let rows = face.strips(scan, &views, &self)?;
            sides.bracketed_rows += rows.len();
            let mut visited = vec![false; rows.len()];
            for seed in 0..rows.len() {
                if visited[seed] {
                    continue;
                }
                let mut ids = vec![seed];
                visited[seed] = true;
                let mut k = 0;
                while k < ids.len() {
                    for (j, row) in rows.iter().enumerate() {
                        if !visited[j] && rows[ids[k]].linked(row, t) {
                            ids.push(j);
                            visited[j] = true;
                        }
                    }
                    k += 1;
                }
                let Some((mut cut, points)) = face.propose(&rows, &ids, angles.is_some()) else {
                    sides.declined_groups += 1;
                    continue;
                };
                if sides.cuts.len() >= MAX_CUTS {
                    return Err("more than twelve supported side regions".into());
                }
                if details {
                    attempts += 1;
                    if attempts > 32 {
                        return Err("side profile search budget exhausted".into());
                    }
                    let bracket = [cut.width_m, cut.span_m];
                    face.fit_profile(&mut cut, scan, &views, &rows, &ids, &self);
                    if let Some(extra) = angles {
                        face.oblique(&mut cut, bracket, scan, extra, &self);
                    }
                }
                if cut.backing_points * 6 < cut.returns
                    && cut.oblique.as_ref().is_none_or(|o| o.wall.is_none())
                {
                    sides.declined_groups += 1;
                    continue;
                }
                // Test visibility independently of the material removed by
                // the candidate. Inconsistent measurements stay in the audit.
                let (disputed, retained): (Vec<_>, Vec<_>) = points.into_iter().partition(|&p| {
                    views.iter().any(|&j| {
                        scan.frames[j]
                            .depth_difference(p)
                            .is_some_and(|d| d > 3. * t)
                    })
                });
                cut.retained_backing = retained
                    .iter()
                    .filter(|&&p| ((cut.entry_m - p).dot(world) - cut.depth_m).abs() <= 1.5 * t)
                    .count();
                if disputed.len() > retained.len() || cut.retained_backing < 8 {
                    sides.declined_groups += 1;
                    continue;
                }
                if let Some(step) = cut.profile.as_mut().and_then(|p| p.step.as_mut()) {
                    step.retained_ledge = retained
                        .iter()
                        .filter(|&&p| {
                            ((cut.entry_m - p).dot(world) - step.depth_m).abs() <= 1.5 * t
                        })
                        .count();
                    if step.retained_ledge < 8 {
                        sides.declined_groups += 1;
                        continue;
                    }
                }
                cut.disputed_samples = disputed.len();
                sides.disputed.extend(disputed);
                sides.floor_samples += cut.retained_backing;
                sides.side_samples += retained.len();
                self.samples.extend(retained);
                sides.cuts.push(cut);
            }
        }
        if sides.cuts.is_empty() {
            return Err("no lateral opening with measured backing and support in two views".into());
        }
        // Project the cutter bounds onto the same two principal axes.
        // Conservative rectangular bounds also enclose the circular cutters.
        let bounds = |cut: &SideCut| {
            let n = cut.normal_local;
            let u = n.cross(V::Y);
            let center = n * (cut.face_m + 0.5 * (self.link_m - cut.depth_m))
                + u * cut.offset_m
                + V::Y * cut.height_m;
            let project = |dir: V| {
                let radius = 0.5
                    * ((self.link_m + cut.depth_m) * dir.dot(n).abs()
                        + cut.width_m * dir.dot(u).abs()
                        + cut.span_m * dir.y.abs());
                let middle = center.dot(dir);
                (middle - radius, middle + radius)
            };
            [axis, cross, V::Y].map(project)
        };
        for (i, cut) in sides.cuts.iter().enumerate() {
            if sides.cuts[..i].iter().any(|other| {
                bounds(cut)
                    .into_iter()
                    .zip(bounds(other))
                    .all(|((a, b), (c, d))| a <= d && c <= b)
            }) {
                return Err("overlapping lateral tool bounds".into());
            }
        }
        sides.cuts.sort_by(|a, b| {
            a.face
                .cmp(&b.face)
                .then(a.offset_m.total_cmp(&b.offset_m))
                .then(a.height_m.total_cmp(&b.height_m))
        });
        self.samples.sort_by(order);
        if details {
            if angles.is_some() && sides.cuts.iter().all(|c| c.oblique.is_none()) {
                return Err("need distinct oblique views of at least one supported opening".into());
            }
            sides.contour = Some(self.refine_contour(scan, frame, angles));
        }
        self.sides = Some(sides);
        self.source = self.program();
        Ok(self)
    }
}
impl SideCut {
    pub(super) fn write_tool(&self, s: &mut String, i: usize, margin: f64) {
        let theta = (-self.normal_local.z)
            .atan2(self.normal_local.x)
            .to_degrees();
        for (name, value) in [
            ("reach", self.depth_m),
            ("offset", self.offset_m),
            ("level", self.height_m),
        ] {
            writeln!(s, "param {name}{i} = {}", metres(value)).unwrap();
        }
        if let Some(profile) = &self.profile {
            self.profile_tools(profile, s, i, margin, theta);
            return;
        }
        let length = format!("reach{i} + {}", metres(margin));
        let tool = if self.kind == "circular" {
            writeln!(s, "param port{i} = {}", metres(self.width_m * 0.5)).unwrap();
            format!("cylinder(port{i},{length},64) | rotate(0deg,0deg,90deg)")
        } else {
            writeln!(
                s,
                "param span{i} = {}\nparam slot{i} = {}",
                metres(self.span_m),
                metres(self.width_m)
            )
            .unwrap();
            format!("box({length},span{i},slot{i})")
        };
        writeln!(s,"side{i} = {tool} | translate({} * spread + ({} - reach{i}) / 2,level{i},offset{i}) | rotate(0deg,{theta}deg,0deg)",metres(self.face_m),metres(margin)).unwrap();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const BODY: &str = include_str!("../../../../artifacts/m10/housings/05-00.json");
    const SIDES: &str = include_str!("../../../../artifacts/m10/lateral/05-a.json");
    fn body() -> Housing {
        Scan::parse_recesses(BODY).unwrap().infer_housing().unwrap()
    }

    #[test]
    fn independent_cameras_and_reproducible_order() {
        let scan = Scan::parse_recesses(SIDES).unwrap();
        let result = body().with_side_views(&scan).unwrap();
        let mut data: serde_json::Value = serde_json::from_str(SIDES).unwrap();
        data["views"].as_array_mut().unwrap().reverse();
        let reversed = Scan::parse_recesses(&data.to_string()).unwrap();
        assert!(scan.shares_camera(&reversed));
        let other = body().with_side_views(&reversed).unwrap();
        assert_eq!(result.samples, other.samples);
        assert_eq!(result.source, other.source);
        assert_eq!(
            serde_json::to_value(&result.sides).unwrap(),
            serde_json::to_value(&other.sides).unwrap()
        );
        assert!(result.with_side_views(&scan).is_err());
    }

    #[test]
    fn repeated_or_one_sided_observations_cannot_create_a_cut() {
        let mut data: serde_json::Value = serde_json::from_str(SIDES).unwrap();
        let first = data["views"][0].clone();
        for views in [vec![first.clone()], vec![first.clone(), first]] {
            data["views"] = serde_json::json!(views);
            let side = Scan::parse_recesses(&data.to_string()).unwrap();
            assert!(body().with_side_views(&side).is_err());
        }
    }
}
